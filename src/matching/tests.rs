use super::*;
use crate::model::{
    CandidateDifference, CandidateHint, Citation, CitationStatus, ComparedField, Paragraph,
};

fn candidate_mismatch_ids(references: &[ReferenceEntry], indices: &[usize]) -> String {
    indices
        .iter()
        .take(3)
        .map(|&i| format!("#{}", references[i].entry_id))
        .collect::<Vec<_>>()
        .join("、")
}

fn test_paragraph(text: &str) -> Paragraph {
    Paragraph {
        text: text.to_owned(),
        story: "正文".to_owned(),
        location: "正文段落 1".to_owned(),
        block_index: 1,
        root_order: Some(0),
        is_top_level: true,
        style_id: None,
        outline_level: None,
        auto_number: None,
        paragraph_id: String::new(),
        note_type: None,
        superscript_spans: Vec::new(),
        table_cell: None,
        field_codes: Vec::new(),
        section: String::new(),
    }
}

fn test_reference(entry_id: usize, authors: &[&str], year: Option<&str>) -> ReferenceEntry {
    ReferenceEntry {
        entry_id,
        text: String::new(),
        location: String::new(),
        paragraph_ids: Vec::new(),
        number: None,
        authors: authors.iter().map(|author| (*author).to_owned()).collect(),
        year: year.map(str::to_owned),
        authors_more: false,
        used_by: Vec::new(),
    }
}

fn test_citation(citation_id: usize, authors: &[&str], year: &str, et_al: bool) -> Citation {
    Citation {
        citation_id,
        raw: format!("{} ({year})", authors.join(", ")),
        paragraph: test_paragraph("测试").into(),
        kind: "测试".to_owned(),
        source_format: crate::CitationFormat::AuthorYear,
        initials: Vec::new(),
        alternative_first: None,
        authors: authors.iter().map(|author| (*author).to_owned()).collect(),
        year: Some(year.to_owned()),
        et_al,
        number: None,
        status: CitationStatus::Unmatched,
        matched_reference_ids: Vec::new(),
        candidate_reference_ids: Vec::new(),
        message: String::new(),
        span: None,
        evidence: None,
        format_issue: false,
    }
}

#[test]
fn joined_byline_needs_one_complete_pair_and_prefers_the_actual_surname() {
    let mut entries = vec![
        test_reference(1, &["smith", "jones", "lee"], Some("2019")),
        test_reference(2, &["smith", "jones"], Some("2020")),
        test_reference(3, &["smith", "jones"], Some("2021")),
        test_reference(4, &["smithjones"], Some("2021")),
        test_reference(5, &["smith", "jones"], Some("2022")),
        test_reference(6, &["smith", "jones"], Some("2022")),
    ];
    entries[1].authors_more = true;
    let mut citations = (2019..=2022)
        .enumerate()
        .map(|(i, year)| {
            let mut c = test_citation(i + 1, &["smithjones"], &year.to_string(), false);
            c.raw = format!("Smith-Jones, {year}");
            c
        })
        .collect::<Vec<_>>();
    match_author_year_citations(&mut citations, &mut entries);
    assert!(citations[..2]
        .iter()
        .all(|c| c.status == CitationStatus::Missing));
    assert_eq!(citations[2].matched_reference_ids, [4]);
    assert_eq!(citations[3].status, CitationStatus::Ambiguous);
    assert_eq!(citations[3].candidate_reference_ids, [5, 6]);
    assert_eq!(entries.iter().filter(|e| !e.used_by.is_empty()).count(), 1);
}

#[test]
fn year_suffix_examples_are_distinct_from_the_selected_author_key() {
    let mut references = [
        test_reference(1, &["smith"], Some("2020a")),
        test_reference(2, &["smith"], Some("2020b")),
        test_reference(3, &["smith"], Some("2020c")),
        test_reference(4, &["smith", "west"], Some("2020")),
    ];
    let mut citations = [test_citation(1, &["smith", "lee"], "2020", false)];
    match_author_year_citations(&mut citations, &mut references);
    let c = &citations[0];
    assert_eq!(c.status, CitationStatus::Ambiguous);
    assert_eq!(c.candidate_reference_ids, [4]);
    assert_eq!(
        c.candidate_evidence(),
        Some(&CandidateEvidence::MissingSuffix {
            selected: vec![4],
            examples: vec![1, 2, 3],
        })
    );
    assert!(c.message.contains("候选：#1、#2、#3）"));
    assert!(references.iter().all(|r| r.used_by.is_empty()));
}

#[test]
fn hint_order_and_multiple_reasons_are_independent_of_entry_order() {
    let mut references = [
        test_reference(41, &["smith"], Some("2019")),
        test_reference(7, &["smith", "west"], Some("2021")),
    ];
    let mut citations = [test_citation(1, &["smith"], "2020", true)];
    match_author_year_citations(&mut citations, &mut references);
    let c = &citations[0];
    assert_eq!(c.status, CitationStatus::Missing);
    assert_eq!(c.candidate_reference_ids, [41, 7]);
    assert_eq!(
        c.candidate_evidence(),
        Some(&CandidateEvidence::Hints(vec![
            (41, CandidateHint::AdjacentYear(2020, 2019)),
            (7, CandidateHint::AdjacentYear(2020, 2021)),
            (41, CandidateHint::SingleAuthor),
        ]))
    );
    assert!(references.iter().all(|r| r.used_by.is_empty()));
}

#[test]
fn missing_keeps_status_but_suggests_year_off_by_one() {
    let mut references = vec![
        test_reference(1, &["smith"], Some("2020")),
        test_reference(2, &["jones"], Some("2019")),
    ];
    let mut citations = vec![test_citation(1, &["smith"], "2021", false)];
    match_author_year_citations(&mut citations, &mut references);
    assert_eq!(citations[0].status, CitationStatus::Missing);
    assert_eq!(citations[0].candidate_reference_ids, vec![1]);
    assert!(citations[0].message.contains("年份相差 1 年"));
    assert_eq!(
        citations[0].candidate_evidence(),
        Some(&CandidateEvidence::Hints(vec![(
            1,
            CandidateHint::AdjacentYear(2021, 2020)
        )]))
    );
}

#[test]
fn candidate_reasons_follow_the_same_et_al_policy_as_strict_matching() {
    let mut references = [
        test_reference(1, &["smith", "jones"], Some("2020a")),
        test_reference(2, &["brown"], Some("2019")),
    ];
    references[1].authors_more = true;
    let mut citations = [
        test_citation(1, &["smith"], "2020", true),
        test_citation(2, &["brown"], "2020", true),
    ];
    match_author_year_citations(&mut citations, &mut references);
    assert_eq!(citations[0].status, CitationStatus::Approximate);
    assert!(citations[0].message.contains("年份后缀不一致"));
    assert!(!citations[0].message.contains("作者数量不一致"));
    assert_eq!(citations[1].status, CitationStatus::Missing);
    assert!(citations[1].message.contains("年份相差 1 年"));
    assert!(!citations[1].message.contains("漏列"));
    assert!(references.iter().all(|r| r.used_by.is_empty()));
}

#[test]
fn approximate_match_explains_second_author_difference() {
    let mut references = vec![test_reference(1, &["smith", "jones"], Some("2020"))];
    let mut citations = vec![test_citation(1, &["smith", "brown"], "2020", false)];
    match_author_year_citations(&mut citations, &mut references);
    assert_eq!(citations[0].status, CitationStatus::Approximate);
    assert_eq!(
        citations[0].candidate_evidence(),
        Some(&CandidateEvidence::Compared(vec![(
            1,
            vec![CandidateDifference::Different(
                ComparedField::SecondAuthor,
                "brown".into(),
                "jones".into()
            )]
        )]))
    );
    assert!(citations[0].message.contains("第二作者不一致"));
    assert!(citations[0].message.contains("引文“brown”"));
    assert!(citations[0].message.contains("条目“jones”"));
}

/// 正文写“等”、条目却只有 1 位具名作者且未标注“等”时，仍作为需人工确认的候选。
/// 多人署名不用单作者提示。
#[test]
fn missing_suggests_et_al_count_mismatch() {
    let references = vec![
        test_reference(1, &["smith"], Some("2020")),
        test_reference(2, &["smith", "lee"], Some("2020")),
    ];
    let citations = [test_citation(1, &["smith", "lee"], "2020", true)];
    // 直接调用规则函数验证（完整流程中该场景会先落入近似匹配分支）
    let index = ReferenceMatchIndex::build(&references);
    let candidate_indices = index.base_year_window("2020", 1);
    let mut hints = Vec::new();
    suggest_et_al_count_mismatch(
        &citations[0],
        &references,
        &candidate_indices,
        "smith",
        "2020",
        &mut hints,
    );
    assert_eq!(hints, [(0, CandidateHint::SingleAuthor)]);
}

#[test]
fn missing_suggests_second_author_fuzzy() {
    let references = vec![test_reference(1, &["smith", "johnson"], Some("2020"))];
    let mut citations = [test_citation(1, &["smith", "johnson"], "2020", false)];
    let index = ReferenceMatchIndex::build(&references);
    let candidate_indices = index.base_year_window("2020", 1);
    let mut hints = Vec::new();
    suggest_second_author_fuzzy(
        &citations[0],
        &references,
        &candidate_indices,
        "smith",
        "2020",
        &mut hints,
    );
    // 第二作者一致时不建议；改为近似姓氏验证
    assert!(hints.is_empty());

    citations[0].authors[1] = "johnso".to_owned();
    let mut hints = Vec::new();
    suggest_second_author_fuzzy(
        &citations[0],
        &references,
        &candidate_indices,
        "smith",
        "2020",
        &mut hints,
    );
    assert_eq!(
        hints,
        [(
            0,
            CandidateHint::SimilarSecondAuthor("johnso".into(), "johnson".into())
        )]
    );
}

#[test]
fn fuzzy_rules_never_change_matched_status() {
    let mut references = vec![test_reference(1, &["smith"], Some("2020"))];
    let mut citations = vec![test_citation(1, &["smith"], "2020", false)];
    match_author_year_citations(&mut citations, &mut references);
    assert_eq!(citations[0].status, CitationStatus::Matched);
    assert!(citations[0].candidate_evidence().is_none());
}

/// 仅提供部分署名数据的旧条目仍能给出候选。
#[test]
fn missing_suggests_lowercase_initial_first_author() {
    let mut references = vec![ReferenceEntry {
        entry_id: 1,
        text: "Radley, l., Fairmont, A. M. and Jasper, P., 2005, \"The Arrangement of Field Markers\", Field Record Studies, 26: 21-34."
            .to_owned(),
        location: String::new(),
        paragraph_ids: Vec::new(),
        number: None,
        authors: vec!["fairmont".to_owned(), "jasper".to_owned()],
        year: Some("2005".to_owned()),
        authors_more: false,
        used_by: Vec::new(),
    }];
    let mut citations = vec![test_citation(1, &["radley"], "2005", true)];
    match_author_year_citations(&mut citations, &mut references);
    assert_eq!(citations[0].status, CitationStatus::Missing);
    assert_eq!(citations[0].candidate_reference_ids, vec![1]);
    assert!(
        citations[0].message.contains("小写首字母"),
        "说明应给出小写首字母候选提示：{}",
        citations[0].message
    );
}

/// 测试专用朴素 oracle：保留优化前的全量扫描策略，用于验证索引化没有改变
/// 状态、候选、证据和 used_by。
fn naive_match_author_year(citations: &mut [Citation], references: &mut [ReferenceEntry]) {
    let all_indices: Vec<usize> = (0..references.len()).collect();
    for citation in citations {
        let (Some(first_author), Some(year)) = (citation.authors.first(), citation.year.as_ref())
        else {
            citation.status = CitationStatus::Unparseable;
            citation.message = citation_key_missing_message(citation);
            continue;
        };
        let initial: Vec<usize> = all_indices
            .iter()
            .copied()
            .filter(|index| {
                references[*index].authors.first() == Some(first_author)
                    && references[*index].year.as_deref() == Some(year.as_str())
            })
            .collect();
        let agrees = |entry: &ReferenceEntry| {
            let n = citation.authors.len();
            if entry.authors.get(..n) != Some(citation.authors.as_slice()) {
                return false;
            }
            let further = entry.authors_more || entry.authors.len() > n;
            if citation.et_al {
                further || paired_et_al(citation)
            } else {
                n == 1 || !further
            }
        };
        let mut filtered = initial.clone();
        filtered.retain(|&i| agrees(&references[i]));
        match filtered.len() {
            1 => {
                let index = filtered[0];
                // 独立扫描所有条目，核对裸年与不同后缀混排时的歧义及候选顺序。
                let alternatives: Vec<_> = references
                    .iter()
                    .filter(|r| {
                        r.year
                            .as_deref()
                            .is_some_and(|y| y.len() == 5 && y.starts_with(year) && y != year)
                            && agrees(r)
                            && !matches!(
                                initial_difference(citation, r),
                                Some(crate::CandidateDifference::DifferentInitials(..))
                            )
                    })
                    .collect();
                if alternatives.windows(2).any(|w| w[0].year != w[1].year) {
                    citation.status = CitationStatus::Ambiguous;
                    let ids: Vec<_> = alternatives.iter().map(|r| r.entry_id).collect();
                    citation.candidate_reference_ids = references
                        .iter()
                        .filter(|r| {
                            r.entry_id == references[index].entry_id || ids.contains(&r.entry_id)
                        })
                        .map(|r| r.entry_id)
                        .collect();
                    citation.explain(CandidateEvidence::MissingSuffix {
                        selected: citation.candidate_reference_ids.clone(),
                        examples: ids.into_iter().take(3).collect(),
                    });
                    continue;
                }
                citation.status = CitationStatus::Matched;
                citation.matched_reference_ids = vec![references[index].entry_id];
                references[index].used_by.push(citation.citation_id);
                continue;
            }
            count if count > 1 => {
                citation.status = CitationStatus::Ambiguous;
                citation.candidate_reference_ids = filtered
                    .iter()
                    .map(|index| references[*index].entry_id)
                    .collect();
                citation.message = format!(
                    "多个参考文献与该引文的首位作者和年份相同（候选：{}），无法确定唯一条目。",
                    citation
                        .candidate_reference_ids
                        .iter()
                        .map(|id| format!("#{id}"))
                        .collect::<Vec<_>>()
                        .join("、")
                );
                continue;
            }
            _ => {}
        }

        let cited_base_year = base_year(year);
        let base_candidates: Vec<usize> = all_indices
            .iter()
            .copied()
            .filter(|index| {
                references[*index].authors.first() == Some(first_author)
                    && references[*index]
                        .year
                        .as_deref()
                        .is_some_and(|reference_year| base_year(reference_year) == cited_base_year)
            })
            .collect();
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
            let ambiguous =
                !year.ends_with(|c: char| c.is_ascii_alphabetic()) && base_candidates.len() > 1;
            citation.status = if ambiguous {
                CitationStatus::Ambiguous
            } else {
                CitationStatus::Approximate
            };
            if ambiguous
                && base_candidates
                    .iter()
                    .any(|i| references[*i].year.as_ref() != Some(year))
            {
                citation.message = format!(
                    "同一首位作者同年存在多个带 a/b 后缀的条目（候选：{}），引文未提供年份后缀，无法确定唯一条目。",
                    candidate_mismatch_ids(references, &base_candidates)
                );
            } else {
                citation.message =
                    compare_candidates(citation, references, candidate_pool).message();
            }
            continue;
        }

        let pair = joined_pair(citation);
        let joined: Vec<usize> = all_indices
            .iter()
            .copied()
            .filter(|index| {
                let reference = &references[*index];
                reference.year.as_deref() == Some(year.as_str())
                    && !reference.authors_more
                    && pair
                        .as_ref()
                        .is_some_and(|names| reference.authors == *names)
            })
            .collect();
        if joined.len() == 1 {
            let index = joined[0];
            citation.status = CitationStatus::Matched;
            citation.matched_reference_ids = vec![references[index].entry_id];
            citation.message = "按连字符并列作者写法匹配。".to_owned();
            references[index].used_by.push(citation.citation_id);
            continue;
        }
        if joined.len() > 1 {
            citation.status = CitationStatus::Ambiguous;
            citation.candidate_reference_ids = joined
                .iter()
                .map(|index| references[*index].entry_id)
                .collect();
            citation.message = format!(
                "连字符并列作者写法对应多个同年参考文献条目（候选：{}），无法确定唯一条目。",
                candidate_mismatch_ids(references, &joined)
            );
            continue;
        }

        let candidates: Vec<usize> = all_indices
            .iter()
            .copied()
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
            let mut hints = Vec::new();
            let adjacent_years: Vec<usize> = all_indices
                .iter()
                .copied()
                .filter(|index| {
                    references[*index]
                        .year
                        .as_deref()
                        .and_then(|reference_year| {
                            Some((
                                base_year(reference_year).parse::<i32>().ok()?,
                                base_year(year).parse::<i32>().ok()?,
                            ))
                        })
                        .is_some_and(|(reference_year, cited_year)| {
                            (reference_year - cited_year).abs() <= 1
                        })
                })
                .collect();
            let same_year: Vec<usize> = all_indices
                .iter()
                .copied()
                .filter(|index| {
                    references[*index]
                        .year
                        .as_deref()
                        .is_some_and(|reference_year| base_year(reference_year) == cited_base_year)
                })
                .collect();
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
            suggest_lowercase_initial_first_author(
                references,
                &same_year,
                first_author,
                &mut hints,
            );
            let mut fuzzy_ids = hints.iter().map(|(index, _)| *index).collect::<Vec<_>>();
            let evidence = hints
                .iter()
                .map(|(i, h)| format!("候选 #{}：{h}", references[*i].entry_id))
                .collect::<Vec<_>>();
            fuzzy_ids.sort_unstable();
            fuzzy_ids.dedup();
            citation.candidate_reference_ids = fuzzy_ids
                .iter()
                .take(3)
                .map(|index| references[*index].entry_id)
                .collect();
            citation.message = if fuzzy_ids.is_empty() {
                format!(
                    "未找到首位作者“{}”与年份“{}”同时一致的参考文献条目；未发现可供人工核对的近似候选。",
                    first_author, year
                )
            } else {
                format!(
                    "未在参考文献列表中找到严格匹配；{}。需人工核对。",
                    evidence.join("；")
                )
            };
            if !hints.is_empty() {
                citation.evidence = Some(
                    CandidateEvidence::Hints(
                        hints
                            .into_iter()
                            .map(|(i, h)| (references[i].entry_id, h))
                            .collect(),
                    )
                    .into(),
                );
            }
        } else {
            citation.message = compare_candidates(citation, references, &candidates).message();
        }
    }
}

type CitationProjection = (CitationStatus, Vec<usize>, Vec<usize>, String, Vec<String>);
type MatchingProjection = (Vec<CitationProjection>, Vec<Vec<usize>>);

fn matching_projection(
    citations: &[Citation],
    references: &[ReferenceEntry],
) -> MatchingProjection {
    (
        citations
            .iter()
            .map(|citation| {
                (
                    citation.status,
                    citation.matched_reference_ids.clone(),
                    citation.candidate_reference_ids.clone(),
                    citation.message.clone(),
                    citation
                        .candidate_evidence()
                        .map_or_else(Vec::new, CandidateEvidence::hint_lines),
                )
            })
            .collect(),
        references
            .iter()
            .map(|reference| reference.used_by.clone())
            .collect(),
    )
}

fn equivalence_fixture() -> (Vec<Citation>, Vec<ReferenceEntry>) {
    let references = vec![
        test_reference(1, &["smith"], Some("2020")),
        test_reference(2, &["smith"], Some("2020a")),
        test_reference(3, &["smith"], Some("2020b")),
        test_reference(4, &["brown", "lee"], Some("2020")),
        test_reference(5, &["jones"], Some("2019")),
        ReferenceEntry {
            entry_id: 6,
            text: "Radley, l., Fairmont, A. M. and Jasper, P., 2005.".to_owned(),
            location: String::new(),
            paragraph_ids: Vec::new(),
            number: None,
            authors: vec!["fairmont".to_owned(), "jasper".to_owned()],
            year: Some("2005".to_owned()),
            authors_more: false,
            used_by: Vec::new(),
        },
        test_reference(7, &["park", "lee", "fox", "west"], Some("2017")),
        test_reference(8, &["park", "lee", "fox", "north"], Some("2017")),
        test_reference(9, &["hall", "west"], Some("2018")),
        test_reference(10, &["hall", "west", "fox"], Some("2018")),
        test_reference(11, &["dunn"], Some("2016a")),
        test_reference(12, &["dunn"], Some("2016")),
        test_reference(13, &["dunn"], Some("2016a")),
    ];
    let mut unparseable = test_citation(9, &["ignored"], "2000", false);
    unparseable.authors.clear();
    unparseable.year = None;
    let citations = vec![
        test_citation(1, &["smith"], "2020", false),
        test_citation(2, &["smith"], "2020", true),
        test_citation(3, &["smith"], "2021", false),
        test_citation(4, &["brown", "leee"], "2020", false),
        test_citation(5, &["brown", "lee"], "2021", false),
        test_citation(6, &["radley"], "2005", true),
        unparseable,
        test_citation(10, &["park", "lee", "fox", "north"], "2017", false),
        test_citation(11, &["park", "lee", "fox", "east"], "2017", false),
        test_citation(12, &["hall", "west"], "2018", false),
        test_citation(13, &["hall", "west"], "2018", true),
        test_citation(14, &["brown", "lee"], "2020", true),
        test_citation(15, &["dunn"], "2016", false),
    ];
    (citations, references)
}

#[test]
fn indexed_matching_matches_naive_oracle() {
    let (mut expected_citations, mut expected_references) = equivalence_fixture();
    naive_match_author_year(&mut expected_citations, &mut expected_references);
    let expected = matching_projection(&expected_citations, &expected_references);

    let (mut actual_citations, mut actual_references) = equivalence_fixture();
    match_author_year_citations(&mut actual_citations, &mut actual_references);
    assert_eq!(
        matching_projection(&actual_citations, &actual_references),
        expected
    );
}

fn stress_fixture() -> (Vec<Citation>, Vec<ReferenceEntry>) {
    let references = (0..1000)
        .map(|index| {
            test_reference(
                index + 1,
                &[Box::leak(format!("author{index}").into_boxed_str())],
                Some(Box::leak((2000 + index).to_string().into_boxed_str())),
            )
        })
        .collect::<Vec<_>>();
    let citations = (0..1000)
        .map(|index| {
            let mut citation = test_citation(
                index + 1,
                &["placeholder"],
                &(2000 + index).to_string(),
                false,
            );
            citation.authors[0] = if index % 2 == 0 {
                format!("author{index}")
            } else {
                format!("author{index}x")
            };
            citation
        })
        .collect();
    (citations, references)
}

#[test]
#[ignore = "性能基准：显式运行 cargo test matching_stress_benchmark -- --ignored --nocapture"]
fn matching_stress_benchmark() {
    use std::time::Instant;

    let mut optimized_times = Vec::new();
    let mut naive_times = Vec::new();
    for _ in 0..5 {
        let (mut citations, mut references) = stress_fixture();
        let start = Instant::now();
        match_author_year_citations(&mut citations, &mut references);
        optimized_times.push(start.elapsed());

        let (mut citations, mut references) = stress_fixture();
        let start = Instant::now();
        naive_match_author_year(&mut citations, &mut references);
        naive_times.push(start.elapsed());
    }
    optimized_times.sort_unstable();
    naive_times.sort_unstable();
    let optimized_p50 = optimized_times[2];
    let optimized_p95 = optimized_times[4];
    let naive_p50 = naive_times[2];
    let naive_p95 = naive_times[4];
    println!(
        "matching 1000x1000: optimized p50={optimized_p50:?}, p95={optimized_p95:?}; \
         naive p50={naive_p50:?}, p95={naive_p95:?}"
    );
    assert!(optimized_p50 < naive_p50);
    assert!(optimized_p95 < naive_p95);
}
