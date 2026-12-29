//! 候选提示只读取引文和条目，返回供人工核对的差异。

use super::{similar_enough, supports_et_al};
use crate::model::{
    CandidateDifference, CandidateEvidence, CandidateHint, Citation, ComparedField, ReferenceEntry,
};
use crate::parse::{base_year, lowercase_initial_first_author_re, normalize_surname};

fn difference(
    field: ComparedField,
    cited: Option<&String>,
    found: Option<&String>,
) -> Option<CandidateDifference> {
    use CandidateDifference::*;
    use ComparedField::*;
    match (cited, found) {
        (Some(a), Some(b)) if a == b => None,
        (Some(a), Some(b)) if field == FirstAuthor && similar_enough(a, b) => {
            Some(SimilarFirstAuthor(a.clone(), b.clone()))
        }
        (Some(a), Some(b)) if field == Year && base_year(a) == base_year(b) => {
            Some(YearSuffix(a.clone(), b.clone()))
        }
        (Some(a), Some(b)) => Some(Different(field, a.clone(), b.clone())),
        (Some(a), None) => Some(OnlyInCitation(field, a.clone())),
        (None, Some(b)) if matches!(field, FirstAuthor | Year) => {
            Some(OnlyInReference(field, b.clone()))
        }
        _ => None,
    }
}

/// 每位具名作者都要能核实。条目只有 J. 无法排除 J. B.，也不能据此认定就是 J. B.。
pub(super) fn initial_difference(
    c: &Citation,
    entry: &ReferenceEntry,
) -> Option<CandidateDifference> {
    if c.initials.is_empty() {
        return None;
    }
    let names = crate::parse::reference_initials(entry);
    let mut unknown = None;
    for (i, cited) in &c.initials {
        if c.authors.get(*i) != entry.authors.get(*i) {
            continue;
        }
        let Some(cited) = cited else {
            return Some(CandidateDifference::UnclearByline);
        };
        if let Some(found) = names.as_ref().and_then(|names| names.get(*i)) {
            let key = normalize_surname(cited);
            if found.starts_with(&key) {
                continue;
            }
            if !key.starts_with(found) {
                return Some(CandidateDifference::DifferentInitials(
                    *i + 1,
                    cited.clone(),
                    found.clone(),
                ));
            }
        }
        unknown = Some(CandidateDifference::UnconfirmedInitials(*i + 1));
    }
    unknown
}

fn author_year_differences(
    citation: &Citation,
    reference: &ReferenceEntry,
) -> Vec<CandidateDifference> {
    use ComparedField::*;
    let mut reasons = [
        difference(
            FirstAuthor,
            citation.authors.first(),
            reference.authors.first(),
        ),
        difference(Year, citation.year.as_ref(), reference.year.as_ref()),
        difference(
            SecondAuthor,
            citation.authors.get(1),
            reference.authors.get(1),
        ),
        difference(
            ThirdAuthor,
            citation.authors.get(2),
            reference.authors.get(2),
        ),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    // 姓名全部参与匹配，较长名单只补充前 3 位之后的首个差异。
    if let Some(reason) = citation
        .authors
        .iter()
        .enumerate()
        .skip(3)
        .find_map(|(i, name)| difference(LaterAuthor(i + 1), Some(name), reference.authors.get(i)))
    {
        reasons.push(reason);
    }
    reasons.extend(initial_difference(citation, reference));
    if citation.et_al && !supports_et_al(citation, reference) {
        reasons.push(CandidateDifference::EtAlCount(reference.authors.len()));
    } else if !citation.et_al
        && citation.authors.len() > 1
        && reference.authors.starts_with(&citation.authors)
        && (reference.authors_more || reference.authors.len() > citation.authors.len())
    {
        reasons.push(CandidateDifference::AdditionalAuthors(
            citation.authors.len(),
        ));
    }
    if reasons.is_empty() {
        reasons.push(CandidateDifference::UnconfirmedKey);
    }
    reasons
}

pub(super) fn compare_candidates(
    citation: &Citation,
    references: &[ReferenceEntry],
    indices: &[usize],
) -> CandidateEvidence {
    CandidateEvidence::Compared(
        indices
            .iter()
            .take(3)
            .map(|&i| {
                let entry = &references[i];
                (entry.entry_id, author_year_differences(citation, entry))
            })
            .collect(),
    )
}

pub(super) fn citation_key_missing_message(citation: &Citation) -> String {
    match (citation.authors.first(), citation.year.as_deref()) {
        (Some(author), None) => format!("引文缺少年份（已识别首位作者“{author}”）。"),
        (None, Some(year)) => format!("引文缺少首位作者（已识别年份“{year}”）。"),
        (None, None) => "引文同时缺少首位作者和年份。".to_owned(),
        (Some(_), Some(_)) => unreachable!("作者—年份键完整时不应进入缺失说明"),
    }
}

/// 候选提示规则：首位作者近似且年份相差恰为 1 年。
pub(super) fn suggest_year_off_by_one(
    references: &[ReferenceEntry],
    candidate_indices: &[usize],
    first_author: &str,
    year: &str,
    hints: &mut Vec<(usize, CandidateHint)>,
) {
    let Some(cited_base) = base_year(year).parse::<i32>().ok() else {
        return;
    };
    for &index in candidate_indices {
        let reference = &references[index];
        let Some(reference_base) = reference
            .year
            .as_deref()
            .map(base_year)
            .and_then(|value| value.parse::<i32>().ok())
        else {
            continue;
        };
        if (cited_base - reference_base).abs() != 1 {
            continue;
        }
        if reference
            .authors
            .first()
            .is_some_and(|author| author == first_author || similar_enough(first_author, author))
        {
            hints.push((
                index,
                CandidateHint::AdjacentYear(cited_base, reference_base),
            ));
        }
    }
}

/// 候选提示规则：引文用 et al.，而条目只列出 1 位作者且未标注“等/et al.”。
///
/// 只有未截断的单作者条目使用漏列提示。多人名单按具名顺序和人数另行比较。
pub(super) fn suggest_et_al_count_mismatch(
    citation: &Citation,
    references: &[ReferenceEntry],
    candidate_indices: &[usize],
    first_author: &str,
    year: &str,
    hints: &mut Vec<(usize, CandidateHint)>,
) {
    if !citation.et_al {
        return;
    }
    let Some(cited_base) = base_year(year).parse::<i32>().ok() else {
        return;
    };
    for &index in candidate_indices {
        let reference = &references[index];
        let Some(reference_base) = reference
            .year
            .as_deref()
            .map(base_year)
            .and_then(|value| value.parse::<i32>().ok())
        else {
            continue;
        };
        if (cited_base - reference_base).abs() > 1 {
            continue;
        }
        let author_close = reference
            .authors
            .iter()
            .any(|author| author == first_author || similar_enough(first_author, author));
        if author_close && reference.authors.len() == 1 && !reference.authors_more {
            hints.push((index, CandidateHint::SingleAuthor));
        }
    }
}

/// 候选提示规则：首位作者接近、年份差 ≤1，且第二作者姓氏近似（或条目作者数不足）。
pub(super) fn suggest_second_author_fuzzy(
    citation: &Citation,
    references: &[ReferenceEntry],
    candidate_indices: &[usize],
    first_author: &str,
    year: &str,
    hints: &mut Vec<(usize, CandidateHint)>,
) {
    let Some(cited_second) = citation.authors.get(1) else {
        return;
    };
    let Some(cited_base) = base_year(year).parse::<i32>().ok() else {
        return;
    };
    for &index in candidate_indices {
        let reference = &references[index];
        let Some(reference_base) = reference
            .year
            .as_deref()
            .map(base_year)
            .and_then(|value| value.parse::<i32>().ok())
        else {
            continue;
        };
        if (cited_base - reference_base).abs() > 1 {
            continue;
        }
        let first_close = reference
            .authors
            .first()
            .is_some_and(|author| author == first_author || similar_enough(first_author, author));
        if !first_close {
            continue;
        }
        match reference.authors.get(1) {
            Some(reference_second)
                if cited_second != reference_second
                    && similar_enough(cited_second, reference_second) =>
            {
                hints.push((
                    index,
                    CandidateHint::SimilarSecondAuthor(
                        cited_second.clone(),
                        reference_second.clone(),
                    ),
                ));
            }
            None => {
                hints.push((index, CandidateHint::FewerAuthors(citation.authors.len())));
            }
            _ => {}
        }
    }
}

/// 在署名未完整解析时按首姓和年份提供人工线索。
pub(super) fn suggest_lowercase_initial_first_author(
    references: &[ReferenceEntry],
    candidate_indices: &[usize],
    first_author: &str,
    hints: &mut Vec<(usize, CandidateHint)>,
) {
    for &index in candidate_indices {
        let reference = &references[index];
        let Some(captures) = lowercase_initial_first_author_re().captures(&reference.text) else {
            continue;
        };
        let surname = normalize_surname(&captures["family"]);
        if surname == first_author || similar_enough(first_author, &surname) {
            hints.push((index, CandidateHint::LowercaseInitial(surname)));
        }
    }
}

pub(super) fn suggest_organization_abbreviations(
    citation: &Citation,
    references: &[ReferenceEntry],
    same_year: &[usize],
    hints: &mut Vec<(usize, CandidateHint)>,
) {
    if citation.et_al {
        return;
    }
    let abbreviations = citation
        .raw
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|s| s.len() >= 2 && s.bytes().all(|b| b.is_ascii_uppercase()))
        .collect::<Vec<_>>();
    if abbreviations.len() != citation.authors.len()
        || !abbreviations
            .iter()
            .zip(&citation.authors)
            .all(|(name, key)| name.eq_ignore_ascii_case(key))
    {
        return;
    }
    for &index in same_year {
        let item = &references[index];
        if citation.year != item.year
            || item.authors_more
            || item.authors.len() != citation.authors.len()
        {
            continue;
        }
        let Some(aliases) = crate::parse::printed_abbreviations(item) else {
            continue;
        };
        if aliases == abbreviations {
            hints.push((
                index,
                CandidateHint::OrganizationAbbreviations(
                    aliases.into_iter().map(str::to_owned).collect(),
                ),
            ));
        }
    }
}
