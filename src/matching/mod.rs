//! 严格匹配决定双向引用关系，近似、歧义和缺失保留候选供人工确认。

mod candidates;
mod fuzzy;
mod index;

#[cfg(test)]
mod tests;

use crate::model::{CandidateEvidence, Citation, CitationStatus, CitationStyle, ReferenceEntry};
use crate::parse::{base_year, english_et_al_re, first_year, normalize_surname, NAME_DASHES};
use candidates::{
    citation_key_missing_message, compare_candidates, initial_difference,
    suggest_et_al_count_mismatch, suggest_lowercase_initial_first_author,
    suggest_organization_abbreviations, suggest_second_author_fuzzy, suggest_year_off_by_one,
};
use fuzzy::similar_enough;
use index::ReferenceMatchIndex;
use std::collections::HashSet;

/// 旧稿中的“A and B et al.”保留明确并列的双作者关系。逗号列举的“A, B, et al.”仍需其他作者。
fn paired_et_al(citation: &Citation) -> bool {
    if citation.authors.len() != 2 {
        return false;
    }
    let Some(marker) = english_et_al_re().find(&citation.raw) else {
        return false;
    };
    let names = citation.raw[..marker.start()].trim_end();
    !names.ends_with(',')
        && (names.contains('&')
            || names
                .split_whitespace()
                .any(|s| s.eq_ignore_ascii_case("and")))
}

fn supports_et_al(citation: &Citation, reference: &ReferenceEntry) -> bool {
    reference.authors_more
        || reference.authors.len() > citation.authors.len()
        || (reference.authors.len() == 2 && paired_et_al(citation))
}

// 首位作者已由索引核对。列出多人时须核对其顺序、人数和省略标记。
fn fits_byline(c: &Citation, entry: &ReferenceEntry) -> bool {
    // 全称索引仍需逐词核对正文，不能把同键的连写短名当成机构。
    if c.authors.first() != entry.authors.first() {
        return c.authors.len() == 1
            && !c.et_al
            && c.initials.is_empty()
            && first_year(&c.raw).is_some_and(|year| {
                let lead = c.raw[..year.start()].trim_end_matches(|c: char| {
                    c.is_whitespace() || matches!(c, ',' | '，' | '(' | '（')
                });
                crate::parse::organization_at_end(lead, entry).is_some()
            });
    }
    if c.et_al {
        entry.authors.starts_with(&c.authors) && supports_et_al(c, entry)
    } else {
        c.authors.len() == 1 || (entry.authors == c.authors && !entry.authors_more)
    }
}

// 同稿混排 2018、2018a、2018b 时，裸年本身不能排除两种不同的后缀。
// 只查裸年的索引键。明确不同的署名和首字母不构成竞争。
fn competing_suffixes(
    c: &Citation,
    key: &(String, String),
    references: &[ReferenceEntry],
    index: &ReferenceMatchIndex,
    compatible: impl Fn(&ReferenceEntry) -> bool,
) -> Option<Vec<usize>> {
    let group = index.by_first_base_year.get(key)?;
    if group.len() < 3 {
        return None;
    }
    let mut years = HashSet::new();
    let mut alternatives = Vec::new();
    for &i in group {
        let entry = &references[i];
        if entry.year.as_ref() != Some(&key.1)
            && compatible(entry)
            && !matches!(
                initial_difference(c, entry),
                Some(crate::CandidateDifference::DifferentInitials(..))
            )
        {
            years.insert(&entry.year);
            alternatives.push(i);
        }
    }
    (years.len() > 1).then_some(alternatives)
}

fn resolve_unique(
    citation: &mut Citation,
    references: &mut [ReferenceEntry],
    found: usize,
    alternatives: Option<Vec<usize>>,
) {
    let Some(others) = alternatives else {
        link(citation, &mut references[found]);
        return;
    };
    citation.status = CitationStatus::Ambiguous;
    citation.candidate_reference_ids =
        ReferenceMatchIndex::merge_in_order([std::slice::from_ref(&found), others.as_slice()])
            .iter()
            .map(|&i| references[i].entry_id)
            .collect();
    citation.explain(CandidateEvidence::MissingSuffix {
        selected: citation.candidate_reference_ids.clone(),
        examples: others
            .iter()
            .take(3)
            .map(|&i| references[i].entry_id)
            .collect(),
    });
}

// 只拆署名中的连字符。右半边决定作者键的分界，避免把 see 等引述词算入首位作者。
fn joined_pair(c: &Citation) -> Option<[String; 2]> {
    if c.et_al || c.authors.len() != 1 || !c.initials.is_empty() {
        return None;
    }
    let byline = &c.raw[..first_year(&c.raw)?.start()];
    let (_, right) = byline.split_once(NAME_DASHES)?;
    if right.contains(NAME_DASHES) {
        return None;
    }
    let second = normalize_surname(right);
    let first = c.authors[0].strip_suffix(&second)?;
    (!first.is_empty() && !second.is_empty()).then(|| [first.to_owned(), second])
}

/// 给别的 et al. 引文消歧时，若这两人也是更长名单的开头，仍须保留歧义。
fn explicitly_cited_pairs(
    citations: &[Citation],
    references: &[ReferenceEntry],
    index: &ReferenceMatchIndex,
) -> HashSet<usize> {
    citations
        .iter()
        .filter(|c| c.number.is_none() && !c.et_al && c.authors.len() == 2)
        .filter_map(|c| {
            let key = (c.authors[0].clone(), c.year.clone()?);
            let mut matches = index
                .by_first_year
                .get(&key)?
                .iter()
                .copied()
                .filter(|&i| references[i].authors.starts_with(&c.authors));
            let i = matches.next()?;
            let entry = &references[i];
            (matches.next().is_none()
                && entry.authors.len() == 2
                && !entry.authors_more
                && initial_difference(c, entry).is_none()
                && competing_suffixes(c, &key, references, index, |r| fits_byline(c, r)).is_none())
            .then_some(i)
        })
        .collect()
}

fn link(citation: &mut Citation, reference: &mut ReferenceEntry) {
    citation.status = CitationStatus::Matched;
    citation.matched_reference_ids = vec![reference.entry_id];
    reference.used_by.push(citation.citation_id);
}

/// 自动模式下两种制式共用引用关系，候选均不写入 used_by。
pub(crate) fn match_citations(
    citations: &mut [Citation],
    references: &mut [ReferenceEntry],
    style: CitationStyle,
) {
    if style != CitationStyle::Numeric {
        match_author_year_citations(citations, references);
    }
    if style != CitationStyle::AuthorYear && citations.iter().any(|c| c.number.is_some()) {
        match_numeric_citations(citations, references);
    }
}

/// 作者—年份制匹配：严格匹配（首作者+年份精确+具名作者顺序/人数一致）、
/// 近似匹配、连字符并列作者、以及“候选提示”（候选≠匹配，宁缺毋滥）。
pub(crate) fn match_author_year_citations(
    citations: &mut [Citation],
    references: &mut [ReferenceEntry],
) {
    let index = ReferenceMatchIndex::build(references);
    let named_pairs = explicitly_cited_pairs(citations, references, &index);

    for citation in citations {
        if citation.number.is_some() {
            continue;
        }
        let (Some(first_author), Some(year)) = (citation.authors.first(), citation.year.as_ref())
        else {
            citation.status = CitationStatus::Unparseable;
            citation.message = citation_key_missing_message(citation);
            continue;
        };
        let key = (first_author.clone(), year.clone());
        let initial = index.by_first_year.get(&key).cloned().unwrap_or_default();
        let mut filtered = initial.clone();
        filtered.retain(|&i| fits_byline(citation, &references[i]));
        if let Some(short) = &citation.alternative_first {
            if let Some(other) = index.by_first_year.get(&(short.clone(), year.clone())) {
                if !filtered.is_empty() {
                    citation.status = CitationStatus::Ambiguous;
                    citation.candidate_reference_ids = ReferenceMatchIndex::merge_in_order([
                        filtered.as_slice(),
                        other.as_slice(),
                    ])
                    .into_iter()
                    .map(|i| references[i].entry_id)
                    .collect();
                    citation.explain(CandidateEvidence::AuthorBoundary(
                        citation.candidate_reference_ids.clone(),
                    ));
                    continue;
                }
            }
        }
        if citation.et_al
            && filtered.len() > 1
            && citation.authors.len() == 1
            && citation.initials.is_empty()
            && english_et_al_re().is_match(&citation.raw)
        {
            let others: Vec<_> = filtered
                .iter()
                .copied()
                .filter(|i| !named_pairs.contains(i))
                .collect();
            if others.len() == 1 && references[others[0]].authors.len() >= 3 {
                citation.message = "同首作者同年的双作者文献在文中另有具名引用，et al. 对应唯一的三人及以上合著文献。".to_owned();
                filtered = others;
            }
        }
        if !citation.initials.is_empty() {
            // 同名竞争者只有在首字母明确矛盾时才能排除。唯一剩下的也要有正面证据。
            let mut confirmed = false;
            filtered.retain(|&i| match initial_difference(citation, &references[i]) {
                None => {
                    confirmed = true;
                    true
                }
                Some(crate::CandidateDifference::DifferentInitials(..)) => false,
                Some(_) => true,
            });
            if !confirmed {
                filtered.clear();
            }
        }
        match filtered.len() {
            1 => {
                let others = competing_suffixes(citation, &key, references, &index, |r| {
                    fits_byline(citation, r)
                });
                resolve_unique(citation, references, filtered[0], others);
                continue;
            }
            count if count > 1 => {
                citation.status = CitationStatus::Ambiguous;
                citation.candidate_reference_ids = filtered
                    .iter()
                    .map(|index| references[*index].entry_id)
                    .collect();
                citation.explain(CandidateEvidence::SameAuthorYear(
                    citation.candidate_reference_ids.clone(),
                ));
                continue;
            }
            _ => {}
        }
        let cited_base_year = base_year(year);
        let base_candidates = index
            .by_first_base_year
            .get(&(first_author.clone(), cited_base_year.clone()))
            .cloned()
            .unwrap_or_default();
        let candidate_pool = if initial.is_empty() {
            &base_candidates
        } else {
            &initial
        };
        if !candidate_pool.is_empty() {
            citation.candidate_reference_ids = candidate_pool
                .iter()
                .take(3)
                .map(|index| references[*index].entry_id)
                .collect();
            let ambiguous = !year
                .chars()
                .last()
                .is_some_and(|character| character.is_ascii_alphabetic())
                && base_candidates.len() > 1;
            citation.status = if ambiguous {
                CitationStatus::Ambiguous
            } else {
                CitationStatus::Approximate
            };
            if ambiguous && base_candidates.len() > initial.len() {
                citation.explain(CandidateEvidence::MissingSuffix {
                    selected: citation.candidate_reference_ids.clone(),
                    examples: base_candidates
                        .iter()
                        .take(3)
                        .map(|&i| references[i].entry_id)
                        .collect(),
                });
            } else {
                citation.explain(compare_candidates(citation, references, candidate_pool));
            }
            continue;
        }

        if let Some(pair) = joined_pair(citation) {
            let paired = |entry: &ReferenceEntry| !entry.authors_more && entry.authors == pair;
            let joined: Vec<usize> = index
                .by_year
                .get(year)
                .into_iter()
                .flatten()
                .copied()
                .filter(|&i| paired(&references[i]))
                .collect();
            if joined.len() == 1 {
                let key = (pair[0].clone(), year.clone());
                let others = competing_suffixes(citation, &key, references, &index, paired);
                if others.is_none() {
                    citation.message = "按连字符并列作者写法匹配。".to_owned();
                }
                resolve_unique(citation, references, joined[0], others);
                continue;
            }
            if joined.len() > 1 {
                citation.status = CitationStatus::Ambiguous;
                citation.candidate_reference_ids = joined
                    .iter()
                    .map(|index| references[*index].entry_id)
                    .collect();
                citation.explain(CandidateEvidence::JoinedAuthors(
                    citation.candidate_reference_ids.clone(),
                ));
                continue;
            }
        }

        let author_lists = (citation.authors.len() > 1).then(|| {
            citation
                .authors
                .iter()
                .filter_map(|author| index.by_author.get(author).map(Vec::as_slice))
                .collect::<Vec<_>>()
        });
        let candidate_pool = ReferenceMatchIndex::merge_in_order(
            std::iter::once(
                index
                    .by_base_year
                    .get(&cited_base_year)
                    .map_or(&[][..], Vec::as_slice),
            )
            .chain(author_lists.as_deref().unwrap_or(&[]).iter().copied()),
        );
        let candidates: Vec<usize> = candidate_pool
            .into_iter()
            .filter(|index| {
                let reference = &references[*index];
                let contains_similar_author = reference
                    .authors
                    .iter()
                    .any(|author| author == first_author || similar_enough(first_author, author));
                let same_base_year = reference
                    .year
                    .as_deref()
                    .is_some_and(|reference_year| base_year(reference_year) == cited_base_year);
                // 两名及以上作者都能对应时，即使年份不同也值得列为候选；
                // 单作者则只在年份相同的情况下给出候选，避免泛滥提示。
                let all_named_authors_match = citation.authors.len() > 1
                    && citation.authors.iter().all(|citation_author| {
                        reference
                            .authors
                            .iter()
                            .any(|author| author == citation_author)
                    });
                contains_similar_author && (same_base_year || all_named_authors_match)
            })
            .collect();
        citation.status = CitationStatus::Missing;
        citation.candidate_reference_ids = candidates
            .iter()
            .take(3)
            .map(|index| references[*index].entry_id)
            .collect();
        if candidates.is_empty() {
            // 常规候选为空时，启用“候选提示”规则（候选≠匹配，宁缺毋滥）：
            // 年份±1、et al. 人数差异、第二作者近似。均不改变“缺失条目”主判定。
            let mut hints = Vec::new();
            let adjacent_years = index.base_year_window(year, 1);
            let same_year = index
                .by_base_year
                .get(&cited_base_year)
                .map_or(&[][..], Vec::as_slice);
            suggest_year_off_by_one(references, &adjacent_years, first_author, year, &mut hints);
            suggest_et_al_count_mismatch(
                citation,
                references,
                &adjacent_years,
                first_author,
                year,
                &mut hints,
            );
            suggest_second_author_fuzzy(
                citation,
                references,
                &adjacent_years,
                first_author,
                year,
                &mut hints,
            );
            suggest_lowercase_initial_first_author(references, same_year, first_author, &mut hints);
            suggest_organization_abbreviations(citation, references, same_year, &mut hints);
            let mut fuzzy_ids = hints.iter().map(|(idx, _)| *idx).collect::<Vec<_>>();
            fuzzy_ids.sort_unstable();
            fuzzy_ids.dedup();
            citation.candidate_reference_ids = fuzzy_ids
                .iter()
                .take(3)
                .map(|index| references[*index].entry_id)
                .collect();
            if hints.is_empty() {
                citation.message = format!(
                    "未找到首位作者“{}”与年份“{}”同时一致的参考文献条目；未发现可供人工核对的近似候选。",
                    first_author, year
                );
            } else {
                citation.explain(CandidateEvidence::Hints(
                    hints
                        .into_iter()
                        .map(|(idx, hint)| (references[idx].entry_id, hint))
                        .collect(),
                ));
            }
        } else {
            citation.explain(compare_candidates(citation, references, &candidates));
        }
    }
}

/// 数字编号制匹配：按编号直接查找参考文献条目。
fn match_numeric_citations(citations: &mut [Citation], references: &mut [ReferenceEntry]) {
    let by_number = ReferenceMatchIndex::build_number(references);
    for citation in citations {
        let Some(number) = citation.number else {
            continue;
        };
        let candidates = by_number.get(&number).cloned().unwrap_or_default();
        match candidates.len() {
            1 => {
                let index = candidates[0];
                link(citation, &mut references[index]);
            }
            count if count > 1 => {
                citation.status = CitationStatus::Ambiguous;
                citation.candidate_reference_ids = candidates
                    .iter()
                    .map(|index| references[*index].entry_id)
                    .collect();
                citation.explain(CandidateEvidence::RepeatedNumber(
                    number,
                    citation.candidate_reference_ids.clone(),
                ));
            }
            _ => {
                citation.status = CitationStatus::Missing;
                citation.message = format!(
                    "参考文献列表中不存在正文引文编号 [{}]；未找到编号为 {} 的参考文献条目。",
                    number, number
                );
            }
        }
    }
}
