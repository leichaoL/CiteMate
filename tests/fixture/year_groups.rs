//! 同一个括号里的年份必须属于原文中各自的作者。
use super::{check_fixture, mini_docx, paragraph, CheckOptions, CheckResult};
use citemate::CitationStatus;

#[test]
fn a_hyphenated_pair_has_the_same_suffix_ambiguity_as_a_spelled_out_pair() {
    let pair = "Ledoit, O. &amp; Wolf, M. (2004). Basic.";
    let a = "Ledoit, O. &amp; Wolf, M. (2004a). One.";
    let b = "Ledoit, O. &amp; Wolf, M. (2004b). Two.";
    let body = [
        "Ledoit-Wolf (2004).",
        "Ledoit and Wolf (2004).",
        "Ledoit-Wolf (2004a).",
        "(Ledoit–Wolf, 2004b).",
    ];
    let r = super::author_lists::check(&body, &[pair, a, b]);
    for c in &r.citations[..2] {
        assert_eq!(c.status, CitationStatus::Ambiguous);
        assert_eq!(c.candidate_reference_ids, [1, 2, 3]);
        assert!(c.matched_reference_ids.is_empty());
    }
    assert!(r.references[0].used_by.is_empty());
    assert_eq!(r.references[1].used_by, [3]);
    assert_eq!(r.references[2].used_by, [4]);
    for other in [
        "Ledoit, O. &amp; West, M. (2004b). Other.",
        "Ledoit, O. &amp; Wolf, M. (2004a). Another.",
    ] {
        let r = super::author_lists::check(&body[..2], &[pair, a, other]);
        assert_eq!(r.references[0].used_by, [1, 2]);
    }
    let r = super::author_lists::check(&body[..2], &[pair, a, b, "Ledoit-Wolf, A. (2004). Solo."]);
    assert_eq!(r.references[3].used_by, [1]);
    assert_eq!(r.citations[1].status, CitationStatus::Ambiguous);
}

#[test]
fn a_year_label_followed_by_a_date_unit_is_not_a_missing_author() {
    let r = super::author_lists::check(
        &[
            "模型(2022)年。",
            "版本（2022）年。",
            "样本期（2022）年。",
            "模型（2022）年，另见林远（2022）。",
            "林远（2022）年度报告。",
            "模型（2022）提出。",
        ],
        &["林远，2022，《报告》。"],
    );
    assert_eq!(r.citations.len(), 3);
    assert_eq!(r.references[0].used_by, [1, 2]);
    assert_eq!(r.citations[2].status, CitationStatus::Missing);
    assert!(r.missing_citations().is_empty());
    let r = super::author_lists::check(
        &["模型（2022）年。", "版本（2022）年。"],
        &["模型，2022，《报告》。", "版本，2022，《报告》。"],
    );
    assert_eq!(r.stats().matched, 2);
}

#[test]
fn nested_square_byline_lists_stay_in_review_even_across_semicolons() {
    let r = super::author_lists::check(
        &[
            "(see [Hill et al., 2016, p. 12]).",
            "(see [Hill et al., 2016a, b]).",
            "(see [Hill et al., 2016a, b; Chen and Cole, 2018]).",
            "(see [Hill et al., 2016a, b, p. 32]).",
            "(Lee, 2012; notes [sec]; excerpt from [Hill et al., 2016; Chen and Cole, 2018]; Lee, 2012).",
            "(Chen and Cole, 2018).",
        ],
        &[
            "Hill, T., &amp; Sun, M. (2016). New.",
            "Hill, T., &amp; Moon, M. (2016a). First.",
            "Hill, T., &amp; Moon, M. (2016b). Last.",
            "Chen, R., &amp; Cole, V. (2018). Pair.",
            "Lee, R. (2012). Solo.",
        ],
    );
    assert_eq!(r.citations.len(), 3);
    assert_eq!(r.references[3].used_by, [3]);
    assert_eq!(r.references[4].used_by, [1, 2]);
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 7);
    assert_eq!(hints[0].candidate_ids, [1]);
    assert_eq!(hints[1].candidate_ids, [2, 3]);
    assert_eq!(hints[2].candidate_ids, [2, 3]);
    assert_eq!(hints[3].candidate_ids, [4]);
    assert_eq!(hints[4].candidate_ids, [2, 3]);
    assert_eq!(hints[5].candidate_ids, [1]);
    assert_eq!(hints[6].candidate_ids, [4]);
}

#[test]
fn the_next_surname_owns_its_initial_in_both_review_ranges() {
    let bare = "Wood, B. &amp; Lee, E. (2017). One.";
    let other = "Wood, B. &amp; Lee, E. (2017g). Two.";
    let grove = "Grove, R. &amp; Hill, J. (2019). Tree.";
    for (entries, want) in [
        (vec![bare, grove], vec![1]),
        (vec![other, grove], vec![]),
        (vec![bare, other, grove], vec![1]),
    ] {
        let lines = [
            "(Wood et al., 2017Grove et al., 2019).",
            "(Wood et al., ２０１７Ｇrove et al., ２０１９).",
        ];
        let r = super::author_lists::check(&lines, &entries);
        assert!(r.citations.is_empty());
        let hints = r.missing_citations();
        assert_eq!(hints.len(), 4);
        for (text, pair) in lines.iter().zip(hints.chunks_exact(2)) {
            let at = text.find(['G', 'Ｇ']).unwrap();
            assert_eq!(pair[0].span, (1, at));
            assert_eq!(pair[1].span.0, at);
            assert_eq!(pair[0].candidate_ids, want);
            assert_eq!(pair[1].candidate_ids, [entries.len()]);
        }
        assert!(r.references.iter().all(|v| v.used_by.is_empty()));
    }
}

#[test]
fn a_year_joined_to_a_word_or_another_year_cannot_supply_a_suffix() {
    let r = super::author_lists::check(
        &[
            "(Wood et al., 2017Grove et al., 2019).",
            "(Wood et al., 2017g2017).",
            "(Wood et al., 2017gfor analysis; Grove et al., 2019).",
            "(Wood et al., 2017G; Grove et al., 2019).",
            "(Wood et al., 2017g, Grove et al., 2019).",
            "Wood et al. (2017G).",
        ],
        &[
            "Wood, T., &amp; Sun, M. (2017g). G.",
            "Grove, R., &amp; Hill, T. (2019). Later.",
            "WoodetalG, Q. (2017). Title.",
        ],
    );
    assert_eq!(r.references[0].used_by.len(), 3);
    assert_eq!(r.references[1].used_by.len(), 3);
    assert!(r.references[2].used_by.is_empty());
    assert!(r
        .citations
        .iter()
        .filter(|c| c.paragraph.block_index < 3)
        .all(|c| c.matched_reference_ids.is_empty()));
}

#[test]
fn grant_serials_never_cite_a_homonym_or_hide_the_next_author() {
    let r = super::author_lists::check(
        &[
            "Awards (AB05-XY-2016- 128700) and (XZ-2016-0013).",
            "See (AB05-XY-2016-128700, Grove, 2016; Li-Wang, 2016).",
            "(Grove, 2016; XZ-2016-0013; Grove, 2016, pp. 8–14).",
        ],
        &[
            "ABXY. (2016). Other.",
            "XZ. (2016). Another.",
            "Grove, A. (2016). Work.",
            "Li-Wang, J. (2016). Sample.",
        ],
    );
    assert_eq!(r.citations.len(), 4);
    assert_eq!(r.references[2].used_by, [1, 3, 4]);
    assert_eq!(r.references[3].used_by, [2]);
    assert!(r.references[..2].iter().all(|e| e.used_by.is_empty()));
    assert!(r.missing_citations().is_empty());
}

#[test]
fn introductory_notes_end_before_the_complete_author_expression() {
    let r = super::author_lists::check(
        &[
            "(RRID:SCR_004227, Grove, 2014; Fields, 2011).",
            "(as stated in earlier studies: Grove, 2014).",
            "(but see Hill et al., 2016, for discussion).",
            "(for a discussion, see Hill et al., 2016).",
            "(areas, based on a local atlas, Hill et al., 2016).",
            "(for details, see W. Hill et al., 2016).",
            "(Grove, Hill et al., 2016).",
            "(Grove and Hill, 2016).",
            "Compare (Fields, 2011; data 0.2 [Hill et al., 2016] in use; Grove, 2014).",
        ],
        &[
            "Grove, H. (2014). Clear.",
            "Fields, W. (2011). Case.",
            "Hill, J., Moon, G., &amp; James, M. (2016). Data.",
        ],
    );
    assert_eq!(r.citations.len(), 11);
    assert_eq!(r.references[0].used_by, [1, 3, 11]);
    assert_eq!(r.references[1].used_by, [2, 10]);
    assert_eq!(r.references[2].used_by, [4, 5, 6]);
    for c in &r.citations[3..6] {
        let (a, b) = c.span.unwrap();
        assert_eq!(&c.paragraph.text[a..b], "Hill et al., 2016");
    }
    assert_eq!(r.citations[6].authors, ["hill"]);
    assert_eq!(r.citations[6].candidate_reference_ids, [3]);
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 1);
    assert_eq!(hints[0].candidate_ids, [3]);
}

#[test]
fn a_plain_year_with_two_compatible_suffixes_is_unresolved_even_with_an_exact_year() {
    let a = "Cairn, F. (2018a). One.";
    let b = "Cairn, F. (2018b). Two.";
    let bare = "Cairn, F. (2018). Three.";
    let r = super::author_lists::check(
        &["Cairn (2018).", "(F. Cairn, 2018).", "Cairn (2018a, b)."],
        &[a, bare, b],
    );
    for c in &r.citations[..2] {
        assert_eq!(c.status, CitationStatus::Ambiguous);
        assert_eq!(c.candidate_reference_ids, [1, 2, 3]);
        assert!(c.matched_reference_ids.is_empty());
    }
    assert_eq!(r.references[0].used_by, [3]);
    assert!(r.references[1].used_by.is_empty());
    assert_eq!(r.references[2].used_by, [4]);
    for other in [a, "Cairn, D. (2018b). Different."] {
        let r = super::author_lists::check(&["F. Cairn (2018)."], &[bare, a, other]);
        assert_eq!(r.citations[0].matched_reference_ids, [1]);
    }
    let pair = "Cairn, F., &amp; Lin, B. (2018). Pair.";
    let r = super::author_lists::check(&["Cairn and Lin (2018)."], &[pair, a, b]);
    assert_eq!(r.citations[0].matched_reference_ids, [1]);
    let r = super::author_lists::check(
        &["Cairn and Lin (2018).", "Cairn et al. (2018)."],
        &[
            pair,
            "Cairn, F., &amp; Lin, B. (2018a). One.",
            "Cairn, F., &amp; Lin, B. (2018b). Two.",
            "Cairn, F., Yu, M., &amp; Fang, C. (2018). Three.",
        ],
    );
    assert!(r
        .citations
        .iter()
        .all(|c| c.status == CitationStatus::Ambiguous));
    assert!(r.references.iter().all(|e| e.used_by.is_empty()));
}

#[test]
fn english_dates_and_introductory_phrases_stay_outside_the_byline() {
    let r = super::author_lists::check(
        &[
            "(updated to Summer 2019; Summer, 2019).",
            "(updated to December 2018 included).",
            "(e.g., the period for an article published in June 2015 runs to May 2017).",
            "See (the earlier description, also see Jiang et al., 2022).",
            "A scheme (termed ‘rule two’ in Jiang et al., 2022).",
            "A scheme (termed ‘rule two’ in V. Jiang et al., 2022).",
            "Derived (an estimate, referred to as the primary model by Lin and Ho (2020)).",
        ],
        &[
            "Summer, R. (2019). Study.",
            "Updated to Summer. (2019). Other.",
            "Jiang, H., &amp; Moon, G. (2022). Data.",
            "Lin, P., &amp; Ho, M. (2020). Complete.",
            "Ho, T. (2020). Solo.",
        ],
    );
    assert_eq!(r.citations.len(), 5);
    assert_eq!(r.references[0].used_by, [1]);
    assert!(r.references[1].used_by.is_empty());
    assert_eq!(r.references[2].used_by, [2, 3]);
    assert_eq!(r.citations[3].candidate_reference_ids, [3]);
    assert_eq!(r.references[3].used_by, [5]);
    assert!(r.references[4].used_by.is_empty());
    let (a, b) = r.citations[4].span.unwrap();
    assert_eq!(&r.body[6].text[a..b], "Lin and Ho (2020)");
}

const ENTRIES: [&str; 8] = [
    "林远，2019，《春山》，《示例学报》第3期。",
    "林远，2020，《空谷》，《示例学报》第2期。",
    "陶然，2020，《星河》，《示例学报》第1期。",
    "Chen, J. (2019). Alpha. Example Journal, 16(3), 11–31.",
    "Chen, J. (2020). Beta. Example Journal, 5, 1–3.",
    "Lee, F. (2020). Gamma. Example Journal, 3, 6–7.",
    "Chen, J. (2001). Archives. Example Journal, 3, 9–12.",
    "Lee, F. (2021). Later. Example Journal, 3, 11–15.",
];

fn check(body: &str, extra: &[&str]) -> CheckResult {
    let bibliography: String = ENTRIES.iter().chain(extra).map(|s| paragraph(s)).collect();
    let parts = format!("{body}{}{bibliography}", paragraph("参考文献"));
    check_fixture(&mini_docx(&parts), &CheckOptions::default()).0
}

fn links(r: &CheckResult) -> Vec<(&str, &[usize])> {
    r.citations
        .iter()
        .map(|c| {
            let (a, b) = c.span.unwrap();
            (&c.paragraph.text[a..b], c.matched_reference_ids.as_slice())
        })
        .collect()
}

#[test]
fn marked_pages_keep_a_single_hint_for_all_named_years_and_suffixes() {
    let r = check(
        concat!(
            "<w:p><w:r><w:t>Park (2020a,</w:t></w:r>",
            "<w:r><w:t xml:space=\"preserve\"> b, p. 8). 方晨（２０２０ａ、ｂ，第６页）。</w:t></w:r>",
            "<w:r><w:t>Chen (2019, 2020, pp. 2001–2020) and Lee (2021).</w:t></w:r></w:p>"
        ),
        &SUFFIX_ENTRIES,
    );
    assert_eq!(links(&r), [("Lee (2021)", &[8][..])]);
    assert_eq!(r.stats().matched, 1);
    assert!(r
        .references
        .iter()
        .filter(|e| e.entry_id != 8)
        .all(|e| e.used_by.is_empty()));
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 3);
    for (h, (raw, ids)) in hints.iter().zip([
        ("Park (2020a, b, p. 8)", [9, 10]),
        ("方晨（２０２０ａ、ｂ，第６页）", [11, 12]),
        ("Chen (2019, 2020, pp. 2001–2020)", [4, 5]),
    ]) {
        assert_eq!(&r.body[0].text[h.span.0..h.span.1], raw);
        assert_eq!(h.candidate_ids, ids);
    }
    assert_eq!(
        r.rows
            .iter()
            .filter(|row| row.status == "疑似漏识别")
            .count(),
        3
    );
}

#[test]
fn marked_pages_can_find_only_the_later_work_without_guessing_at_page_numbers() {
    let r = check(
        &paragraph(concat!(
            "Park (2020a, b, p. 2001). Grey (2018, 2019, p. 7). ",
            "Park (2020a, b, b, p. 3). Chen (2019, x, p. 8). ",
            "Chen (2019,,2020, p. 4). 时间窗口（2019、2020，第9页）。"
        )),
        &[
            SUFFIX_ENTRIES[1],
            "Park, B. (2001). An old work. Journal, 7, 2.",
        ],
    );
    assert!(r.citations.is_empty());
    assert!(r.references.iter().all(|e| e.used_by.is_empty()));
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 3);
    assert_eq!(hints[0].candidate_ids, [9]);
    assert!(hints[1].candidate_ids.is_empty());
    assert_eq!(hints[2].candidate_ids, [9]);
    assert_eq!(
        r.rows
            .iter()
            .filter(|row| row.status == "疑似漏识别")
            .count(),
        2
    );
}

#[test]
fn fullwidth_years_keep_their_byte_ranges_and_suffixes_across_runs() {
    let r = check(
        concat!(
            "<w:p><w:r><w:t>（林远，２０</w:t></w:r>",
            "<w:r><w:t>２0：１７–１９，陶然，２02０；方晨，２０２０Ａ，ｂ，Lee, 20２１）。</w:t></w:r></w:p>"
        ),
        &SUFFIX_ENTRIES,
    );
    assert_eq!(
        links(&r),
        vec![
            ("林远，２０２0：１７–１９", &[2][..]),
            ("陶然，２02０", &[3]),
            ("方晨，２０２０Ａ，ｂ", &[11]),
            ("方晨，２０２０Ａ，ｂ", &[12]),
            ("Lee, 20２１", &[8]),
        ]
    );
    assert_eq!(r.references[10].used_by, [3]);
    assert_eq!(r.references[11].used_by, [4]);
    assert!(r.missing_citations().is_empty());
}

#[test]
fn fullwidth_date_marks_and_page_abbreviations_preserve_the_following_author() {
    let r = check(
        &paragraph(concat!(
            "（林远，２０１９，２０２０：１－２月，陶然，２０２０；",
            "林远，２０１９，２０２０：１７／３０，陶然，２０２０；",
            "Chen, ２０１９, pｐ．１７－１９, Lee, ２０２１；",
            "Park, ２０２０ａ，ｐ．１７，Lee, ２０２１）。"
        )),
        &SUFFIX_ENTRIES,
    );
    assert_eq!(
        links(&r),
        vec![
            ("林远，２０１９", &[1][..]),
            ("陶然，２０２０", &[3]),
            ("林远，２０１９", &[1]),
            ("陶然，２０２０", &[3]),
            ("Chen, ２０１９, pｐ．１７－１９", &[4]),
            ("Lee, ２０２１", &[8]),
            ("Park, ２０２０ａ，ｐ．１７", &[9]),
            ("Lee, ２０２１", &[8]),
        ]
    );
    assert!(r.references[1].used_by.is_empty());
    assert!(r.missing_citations().is_empty());
}

#[test]
fn fullwidth_digits_outside_years_and_serial_numbers_are_not_citations() {
    let r = check(
        &paragraph(concat!(
            "（林远，2020５；林远，５2020；林远，２０２０５）。",
            "京发（２０２０）５号，国办发〔２0２０〕第５号。",
            "另见（林远，２０１９，教育部〔２０２０〕５号，陶然，２０２０）。"
        )),
        &[],
    );
    assert_eq!(
        links(&r),
        vec![("林远，２０１９", &[1][..]), ("陶然，２０２０", &[3])]
    );
    assert!(r.references[1].used_by.is_empty());
    assert!(r.missing_citations().is_empty());
}

#[test]
fn fullwidth_suffix_does_not_grant_a_match_to_a_plain_year() {
    let r = check(
        &paragraph("（林远，2020ａ）。另见林远（２０２０ａ）。"),
        &[],
    );
    assert_eq!(r.citations.len(), 2);
    for c in &r.citations {
        assert_eq!(c.year.as_deref(), Some("2020a"));
        assert!(c.matched_reference_ids.is_empty());
        assert_eq!(c.candidate_reference_ids, [2]);
    }
    assert!(r.references[1].used_by.is_empty());
}

#[test]
fn authors_in_one_pair_keep_independent_text_and_reciprocal_links() {
    let result = check(
        &paragraph(
            "例（林远，2019，陶然，2020；Chen, 2019, Lee, 2020）。另见（林远，2019、陶然，2020）。",
        ),
        &[],
    );
    assert_eq!(
        links(&result),
        vec![
            ("林远，2019", &[1][..]),
            ("陶然，2020", &[3]),
            ("Chen, 2019", &[4]),
            ("Lee, 2020", &[6]),
            ("林远，2019", &[1]),
            ("陶然，2020", &[3]),
        ]
    );
    assert_eq!(result.references[0].used_by, [1, 5]);
    assert_eq!(result.references[2].used_by, [2, 6]);
    assert!(result.references[1].used_by.is_empty());
    assert!(result.references[4].used_by.is_empty());
    assert!(result.missing_citations().is_empty());
}

#[test]
fn unavailable_and_ambiguous_second_authors_never_use_the_first_authors_entry() {
    let r = check(
        &paragraph("（林远，2019，陈青，2020；Chen, 2019, Lee, 2020）"),
        &["Lee, E. (2020). Other. Example Journal, 8, 23–26."],
    );
    assert_eq!(r.citations.len(), 4);
    assert_eq!(r.citations[1].authors, ["陈青"]);
    assert_eq!(r.citations[1].status, CitationStatus::Missing);
    assert_eq!(r.citations[3].status, CitationStatus::Ambiguous);
    assert_eq!(r.citations[3].candidate_reference_ids, [6, 9]);
    for id in [2, 5, 6, 9] {
        assert!(r.references[id - 1].used_by.is_empty());
    }
}

#[test]
fn explicit_pages_are_not_extra_publication_years() {
    let r = check(&paragraph("（林远，2019，第2001–2020页；Chen, 2019, pp. 2001–2020, Lee, 2021）。另见 (Chen, 2019, 2020, p. 2001)."), &[]);
    assert_eq!(
        links(&r),
        vec![
            ("林远，2019，第2001–2020页", &[1][..]),
            ("Chen, 2019, pp. 2001–2020", &[4]),
            ("Lee, 2021", &[8]),
            ("Chen, 2019, 2020, p. 2001", &[4]),
            ("Chen, 2019, 2020, p. 2001", &[5]),
        ]
    );
    assert!(r.references[6].used_by.is_empty());
    assert!(r.missing_citations().is_empty());
    let narrative = check(&paragraph("Chen (2019, pp. 2001–2020)."), &[]);
    assert!(narrative.citations.is_empty());
    let suspects = narrative.missing_citations();
    assert_eq!(suspects.len(), 1);
    assert_eq!(suspects[0].candidate_ids, [4]);
}

#[test]
fn pages_before_a_new_author_stay_with_the_preceding_citation() {
    let r = check(
        concat!(
            "<w:p><w:r><w:t>见（林远，2019，17–19，陶</w:t></w:r>",
            "<w:r><w:t>然，2020；Chen, 2019, 8, 20–23, Lee, 2021）。</w:t></w:r></w:p>",
        ),
        &[],
    );
    assert_eq!(
        links(&r),
        vec![
            ("林远，2019，17–19", &[1][..]),
            ("陶然，2020", &[3]),
            ("Chen, 2019, 8, 20–23", &[4]),
            ("Lee, 2021", &[8]),
        ]
    );
    assert_eq!(r.references[2].used_by, [2]);
    assert_eq!(r.references[7].used_by, [4]);
    assert!(r.missing_citations().is_empty());
}

#[test]
fn repeated_years_with_their_own_page_markers_share_the_full_span() {
    let r = check(
        &paragraph(concat!(
            "（林远，2019：17–19，2020：21–23，陶然，2020；",
            "Chen, 2019, pp. 17–19, 2001, p. 21, 2020, pp. 25–28, Lee, 2021）。",
            "（林远，2019，第17–19页，2020，第21–23页）。",
            "(Park, 2020a, p. 8, 2020b, p. 9, Lee, 2020)."
        )),
        &[
            "Park, K. (2020a). North. Example Journal, 5, 2–6.",
            "Park, K. (2020b). South. Example Journal, 6, 3–9.",
        ],
    );
    let zh = "林远，2019：17–19，2020：21–23";
    let en = "Chen, 2019, pp. 17–19, 2001, p. 21, 2020, pp. 25–28";
    let units = "林远，2019，第17–19页，2020，第21–23页";
    let suffix = "Park, 2020a, p. 8, 2020b, p. 9";
    assert_eq!(
        links(&r),
        vec![
            (zh, &[1][..]),
            (zh, &[2]),
            ("陶然，2020", &[3]),
            (en, &[4]),
            (en, &[7]),
            (en, &[5]),
            ("Lee, 2021", &[8]),
            (units, &[1]),
            (units, &[2]),
            (suffix, &[9]),
            (suffix, &[10]),
            ("Lee, 2020", &[6]),
        ]
    );
    assert_eq!(r.references[1].used_by, [2, 9]);
    assert!(r.missing_citations().is_empty());
}

#[test]
fn page_lists_and_range_endpoints_cannot_supply_a_publication_year() {
    let r = check(
        &paragraph(concat!(
            "(Chen, 2019, pp. 12, 2001, 2020, Lee, 2021; ",
            "Chen, 2019, 2001–2020, Lee, 2021; ",
            "Chen, 2019, pp. 2001–2020, pp. 10–20, Lee, 2021).",
            "（林远，2019：17–19，2020，陶然，2020；林远，2019，17–19，样本期，2020）。"
        )),
        &[],
    );
    let ids: Vec<_> = r
        .citations
        .iter()
        .map(|c| c.matched_reference_ids.clone())
        .collect();
    assert_eq!(ids, [[4], [8], [4], [8], [4], [8], [1], [3], [1]]);
    for id in [2, 5, 7] {
        assert!(r.references[id - 1].used_by.is_empty());
    }
    assert!(r.missing_citations().is_empty());
}

#[test]
fn dates_percentages_and_chapter_numbers_are_not_pages_for_another_year() {
    let r = check(
        &paragraph(concat!(
            "（林远，2019：12，2020：1–2月；林远，2019：12，2020：15日；",
            "林远，2019：12，2020，第3季度；林远，2019：12，2020，第3章；",
            "林远，2019：12，2020：11:30；林远，2019：12，2020：17/30；",
            "林远，2019：12，2020：3.5%；林远，2019：12，2020：21–23%）。"
        )),
        &[],
    );
    assert_eq!(r.citations.len(), 8);
    assert!(r.citations.iter().all(|c| c.matched_reference_ids == [1]));
    assert!(r.references[1].used_by.is_empty());
}

#[test]
fn a_second_page_unit_or_a_later_date_cannot_hide_a_citation() {
    let r = check(
        concat!(
            "<w:p><w:r><w:t>（林远，2019：18–21，2020，35–39页，陶然，2020；",
            "林远，2019：17–19，2020：13–17，2021：1–2月，陶</w:t></w:r>",
            "<w:r><w:t>然，2020；林远，2019，第18、2020、35页，陶然，2020；",
            "林远，2019：18–21，2020，35–39，陶然，2020）。</w:t></w:r></w:p>"
        ),
        &["林远，2021，《海边》，《示例学报》第1期。"],
    );
    let unit = "林远，2019：18–21，2020，35–39页";
    let before_date = "林远，2019：17–19，2020：13–17";
    assert_eq!(
        links(&r),
        vec![
            (unit, &[1][..]),
            (unit, &[2]),
            ("陶然，2020", &[3]),
            (before_date, &[1]),
            (before_date, &[2]),
            ("陶然，2020", &[3]),
            ("林远，2019，第18、2020、35页", &[1]),
            ("陶然，2020", &[3]),
            ("林远，2019：18–21，2020，35–39", &[1]),
            ("陶然，2020", &[3]),
        ]
    );
    assert_eq!(r.references[1].used_by, [2, 5]);
    assert_eq!(r.references[2].used_by, [3, 6, 8, 10]);
    assert!(r.references[8].used_by.is_empty());
    assert!(r.missing_citations().is_empty());
}

#[test]
fn a_date_between_citations_never_borrows_the_first_author() {
    for pages in ["", "，17–19", "，第17–19页", "，第2020页", "：2020"] {
        let left = format!("林远，2019{pages}");
        let r = check(
            &paragraph(&format!("（{left}，2020：1–2月，陶然，2020）。")),
            &[],
        );
        assert_eq!(
            links(&r),
            vec![(left.as_str(), &[1][..]), ("陶然，2020", &[3])],
        );
        assert!(r.references[1].used_by.is_empty());
        assert_eq!(r.references[2].used_by, [2]);
        assert!(r.missing_citations().is_empty());
    }
    for (left, note) in [
        ("林远，2019，2020：21", ""),
        ("林远，2019，2020", "，2021：1–2月"),
    ] {
        let r = check(&paragraph(&format!("（{left}{note}，陶然，2020）。")), &[]);
        assert_eq!(
            links(&r),
            vec![(left, &[1][..]), (left, &[2]), ("陶然，2020", &[3])],
        );
        assert_eq!(r.references[1].used_by, [2]);
        assert_eq!(r.references[2].used_by, [3]);
    }
}

#[test]
fn numerical_notes_between_full_citations_do_not_absorb_either_neighbor() {
    let r = check(
        concat!(
            "<w:p><w:r><w:t>（林远，2019：17–19，2020：1–2月，陶</w:t></w:r>",
            "<w:r><w:t>然，2020；林远，2019，17–19%，陶然，2020；",
            "林远，2019，第3章，陶然，2020；",
            "Chen, 2019, pp. 12, 2020:3.5%, Lee, 2021）。</w:t></w:r></w:p>"
        ),
        &[],
    );
    assert_eq!(
        links(&r),
        vec![
            ("林远，2019：17–19", &[1][..]),
            ("陶然，2020", &[3]),
            ("林远，2019", &[1]),
            ("陶然，2020", &[3]),
            ("林远，2019", &[1]),
            ("陶然，2020", &[3]),
            ("Chen, 2019, pp. 12", &[4]),
            ("Lee, 2021", &[8])
        ]
    );
    assert_eq!(r.references[2].used_by, [2, 4, 6]);
    assert!(r.references[1].used_by.is_empty());
    let large = check(
        &paragraph("（林远，2019：2019，2020年为样本期，陶然，2020）。"),
        &[],
    );
    assert_eq!(
        links(&large),
        vec![("林远，2019：2019", &[1][..]), ("陶然，2020", &[3])]
    );
    let reverse = check(
        &paragraph(
            "（林远，2019，陶然，2020：1–2月，Lee, 2021；林远，2019，17–19%，样本期，2020）。",
        ),
        &[],
    );
    assert_eq!(reverse.citations.len(), 4);
    assert_eq!(reverse.references[2].used_by, [2]);
    assert_eq!(reverse.references[7].used_by, [3]);
    assert!(reverse.references[1].used_by.is_empty());
}

#[test]
fn repeated_page_groups_can_include_shared_suffixes_and_further_years() {
    let r = check(
        &paragraph(concat!(
            "(Chen, 2019, pp. 4–17, 2020a,b, pp. 8–23, Lee, 2021). ",
            "（林远，2019：17–19，2020：21–23，2021：35–38，陶然，2020）。"
        )),
        &[
            "Chen, J. (2020a). Far. Example Journal, 5, 1–3.",
            "Chen, J. (2020b). Wide. Example Journal, 5, 4–6.",
            "林远，2021，《春草》，《示例学报》第4期。",
        ],
    );
    let en = "Chen, 2019, pp. 4–17, 2020a,b, pp. 8–23";
    let zh = "林远，2019：17–19，2020：21–23，2021：35–38";
    assert_eq!(
        links(&r),
        vec![
            (en, &[4][..]),
            (en, &[9]),
            (en, &[10]),
            ("Lee, 2021", &[8]),
            (zh, &[1]),
            (zh, &[2]),
            (zh, &[11]),
            ("陶然，2020", &[3])
        ]
    );
    assert!(r.missing_citations().is_empty());
}

#[test]
fn pages_do_not_promote_the_next_authors_candidates() {
    let r = check(
        &paragraph("（林远，2019，17–19，陶然，2021；Chen, 2019, 12–14, Lee, 2020）。"),
        &["Lee, E. (2020). Other. Example Journal, 8, 23–26."],
    );
    assert_eq!(r.citations.len(), 4);
    assert_eq!(r.citations[1].status, CitationStatus::Missing);
    assert_eq!(r.citations[1].candidate_reference_ids, [3]);
    assert_eq!(r.citations[3].status, CitationStatus::Ambiguous);
    assert_eq!(r.citations[3].candidate_reference_ids, [6, 9]);
    for id in [3, 6, 9] {
        assert!(r.references[id - 1].used_by.is_empty());
    }
}

#[test]
fn explanatory_years_do_not_borrow_an_earlier_name() {
    let r=check(&paragraph("（林远，2019，样本期，2020；林远，2019，数据截至2020年；林远，2019，参见表3，2020；Chen, 2019, revised 2020）。"),&[]);
    assert_eq!(r.citations.len(), 4);
    assert!(r
        .citations
        .iter()
        .all(|c| c.year.as_deref() == Some("2019")));
    assert!(r.references[1].used_by.is_empty() && r.references[4].used_by.is_empty());
}

#[test]
fn repeated_years_and_coauthors_keep_their_own_structure() {
    let r = check(
        &paragraph("（林远，2019，2020；Chen, 2019, 2020；周云，何舟，2020a，2020b；Lee, 2021）。"),
        &[
            "周云、何舟，2020a，《小径》，《甲刊》第1期。",
            "周云、何舟，2020b，《群山》，《乙刊》第2期。",
        ],
    );
    assert_eq!(r.citations.len(), 7);
    assert_eq!(r.citations[4].authors, ["周云", "何舟"]);
    assert_eq!(r.citations[5].year.as_deref(), Some("2020b"));
    for i in [0, 2, 4] {
        assert_eq!(r.citations[i].span, r.citations[i + 1].span);
    }
    assert_eq!(r.citations[6].matched_reference_ids, [8]);
}

#[test]
fn nested_references_leave_their_peers_and_connectives_alone() {
    let r=check(&paragraph("📝（林远，2019；见陶然（2020）及陈青（2021）；许楠，2022）。见（林远（2019）和陶然（2020）的比较）。(see Chen (2019) and Lee (2020))."),
        &["陈青，2021，《阅读》，《乙刊》第2期。","许楠，2022，《回顾》，《丙刊》第3期。"]);
    assert_eq!(
        links(&r),
        vec![
            ("林远，2019", &[1][..]),
            ("陶然（2020）", &[3]),
            ("陈青（2021）", &[9]),
            ("许楠，2022", &[10]),
            ("林远（2019）", &[1]),
            ("陶然（2020）", &[3]),
            ("Chen (2019)", &[4]),
            ("Lee (2020)", &[6]),
        ]
    );
    assert!(r.missing_citations().is_empty());
    assert!(r.references[1].used_by.is_empty() && r.references[4].used_by.is_empty());
}

#[test]
fn nested_parenthetical_sources_do_not_double_count_or_absorb_explanations() {
    let body=concat!(
        "<w:p><w:r><w:t>依据（见（林</w:t></w:r><w:r><w:t>远，2019）和(陶然，20</w:t></w:r><w:ins w:id=\"1\"><w:r><w:t>20）</w:t></w:r></w:ins>",
        "<w:del w:id=\"2\"><w:r><w:delText>19）</w:delText></w:r></w:del><w:r><w:t>）以及（样本期（2019，2020））。</w:t></w:r></w:p>"
    );
    let r = check(body, &[]);
    assert_eq!(
        links(&r),
        vec![("林远，2019", &[1][..]), ("陶然，2020", &[3])]
    );
}

#[test]
fn adjacent_parenthetical_and_narrative_items_have_disjoint_spans() {
    let r = check(&paragraph("（林远，2019，陶然（2020））。(Chen, 2019, Lee (2020)). （见（林远，2019）及陶然，2020）。(Chen (2019), Lee, 2020)."), &[]);
    assert_eq!(
        links(&r),
        vec![
            ("林远，2019", &[1][..]),
            ("陶然（2020）", &[3]),
            ("Chen, 2019", &[4]),
            ("Lee (2020)", &[6]),
            ("林远，2019", &[1]),
            ("陶然，2020", &[3]),
            ("Chen (2019)", &[4]),
            ("Lee, 2020", &[6]),
        ]
    );
    assert!(r
        .citations
        .windows(2)
        .all(|c| c[0].span.unwrap().1 <= c[1].span.unwrap().0));
}

#[test]
fn years_in_explanatory_tails_and_actual_year_lists_are_distinct() {
    let r = check(&paragraph("（林远，2019，2020–2021年为样本期；林远，2019，2020年数据另列；林远，2019年、2020年；Chen, 2019, 2020, &amp; 2001）。"), &[]);
    assert_eq!(
        links(&r),
        vec![
            ("林远，2019", &[1][..]),
            ("林远，2019", &[1]),
            ("林远，2019年、2020年", &[1]),
            ("林远，2019年、2020年", &[2]),
            ("Chen, 2019, 2020, & 2001", &[4]),
            ("Chen, 2019, 2020, & 2001", &[5]),
            ("Chen, 2019, 2020, & 2001", &[7])
        ]
    );
}

#[test]
fn new_names_can_follow_a_conjunction_or_a_comma_in_harvard_style() {
    let r = check(
        &paragraph("（林远，2019及陶然，2020；Chen, 2019, and Lee, 2020；Chen 2019, Lee 2020）。"),
        &[],
    );
    assert_eq!(
        links(&r),
        vec![
            ("林远，2019", &[1][..]),
            ("陶然，2020", &[3]),
            ("Chen, 2019", &[4]),
            ("Lee, 2020", &[6]),
            ("Chen 2019", &[4]),
            ("Lee 2020", &[6]),
        ]
    );
}

#[test]
fn a_single_report_year_keeps_the_title_instead_of_a_suffix_as_author() {
    let text = "Background (based on the Research Report on Lake and Meadow Transit Council (2020) issued by the Guild).";
    let r = check(&paragraph(text), &[]);
    assert!(r.citations.is_empty());
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 1);
    let (a, b) = hints[0].span;
    let p = &r.body[0].text;
    assert_eq!(p, text);
    assert_eq!(
        &p[a..b],
        "Research Report on Lake and Meadow Transit Council (2020)"
    );
    assert!(hints[0].candidate_ids.is_empty());
    let rows = r
        .rows
        .iter()
        .filter(|row| row.kind() == Some(citemate::AuditKind::PossibleMiss))
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].raw_text, &p[a..b]);
    assert!(rows[0].message.contains("报告"));
}

#[test]
fn english_report_titles_keep_their_full_span_and_only_exact_title_candidates() {
    let title = "Research Report on the Growth and Design of Island’s Reading Rooms";
    let cited = format!("{title} (2020)");
    let text = format!("According to {cited}, see Lee (2021).");
    let split = text.replace("Design of", "Design</w:t></w:r><w:r><w:t> of");
    let r = check(
        &paragraph(&split),
        &[
            &format!("Vale, Q. (2020). {title}. Example Press."),
            &format!("Finn, J. (2020). {title} Abroad. Example Press."),
            &format!("Finn, J. (2019). {title}. Example Press."),
            "Reading Rooms, K. (2020). Other notes. Example Press.",
        ],
    );
    assert_eq!(links(&r), vec![("Lee (2021)", &[8][..])]);
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 1);
    let (a, b) = hints[0].span;
    assert_eq!(&r.body[0].text[a..b], cited);
    assert_eq!(hints[0].candidate_ids, [9]);
    assert!(r.references[8..].iter().all(|item| item.used_by.is_empty()));
    let row = r
        .rows
        .iter()
        .find(|row| row.kind() == Some(citemate::AuditKind::PossibleMiss))
        .unwrap();
    assert_eq!(row.raw_text, cited);
    assert!(row.candidates.contains("#9:") && !row.candidates.contains("#10:"));
}

#[test]
fn report_titles_compare_apostrophes_without_rewriting_the_original_text() {
    for (raw, title) in [("Island’s", "Island's"), ("Island's", "Island’s")] {
        let cited = format!("Research Report on {raw} Ports (2020)");
        let r = check(
            &paragraph(&cited),
            &[&format!(
                "Vale, Q. (2020). Research Report on {title} Ports. Coastal Press."
            )],
        );
        assert!(r.citations.is_empty());
        let hints = r.missing_citations();
        assert_eq!(hints.len(), 1);
        assert_eq!(hints[0].candidate_ids, [9]);
        let row = r
            .rows
            .iter()
            .find(|row| row.kind() == Some(citemate::AuditKind::PossibleMiss))
            .unwrap();
        assert_eq!(row.raw_text, cited);
        assert!(row.candidates.contains(title));
        assert!(r.references[8].used_by.is_empty());
    }
}

#[test]
fn a_report_in_parentheses_keeps_adjacent_authors_and_an_ordinary_name() {
    let r = check(
        &paragraph("See (Lee, 2021; as noted in the Research Report on Water and Solar Power (2020); Chen, 2019). Report (2020) agrees. According to Lee (2021), this holds."),
        &["Report, T. (2020). A study. Example Press."],
    );
    assert_eq!(
        links(&r),
        vec![
            ("Lee, 2021", &[8][..]),
            ("Chen, 2019", &[4]),
            ("Report (2020)", &[9]),
            ("Lee (2021)", &[8])
        ]
    );
    assert_eq!(r.missing_citations().len(), 1);
    assert_eq!(
        r.rows
            .iter()
            .filter(|row| row.kind() == Some(citemate::AuditKind::PossibleMiss))
            .count(),
        1
    );
}

#[test]
fn report_wording_does_not_hide_the_author_mentioned_after_a_title() {
    let r = check(
        &paragraph("The Research Report on Coastal Ports was reviewed by Lee (2021). Research Report on Coastal Ports by Lee (2021). Research Report on Market Growth cites Lee (2021)."),
        &[],
    );
    assert_eq!(links(&r), vec![("Lee (2021)", &[8][..]); 3]);
    assert!(r.missing_citations().is_empty());
}

#[test]
fn short_and_repeated_report_titles_keep_each_occurrence() {
    let r = check(
        &paragraph("据Research Report on Ports (2020)，参见 Research Report on Ports (2020)。"),
        &[],
    );
    assert!(r.citations.is_empty());
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    assert!(hints[0].span.1 < hints[1].span.0);
    for hint in hints {
        assert_eq!(
            &r.body[0].text[hint.span.0..hint.span.1],
            "Research Report on Ports (2020)"
        );
    }
}

#[test]
fn report_hints_follow_the_order_in_the_paragraph_in_both_views() {
    let expected = [
        "Research Report on Ports (2020)",
        "《交通报告》（2020）",
        "Research Report on Rail (2020)",
    ];
    let r = check(&paragraph(&expected.join("；")), &[]);
    assert!(r.citations.is_empty());
    let rows: Vec<_> = r
        .rows
        .iter()
        .filter(|row| row.kind() == Some(citemate::AuditKind::PossibleMiss))
        .map(|row| row.raw_text.as_str())
        .collect();
    assert_eq!(rows, expected);
    let missing: Vec<_> = r
        .missing_citations()
        .iter()
        .map(|hint| &r.body[0].text[hint.span.0..hint.span.1])
        .collect();
    assert_eq!(missing, expected);
}

#[test]
fn stated_sample_periods_with_pages_do_not_become_reader_hints() {
    let r = check(
        &paragraph("观察期是（2019、2020）。会计年度（2019、2020，第7页）。"),
        &[],
    );
    assert!(r.citations.is_empty());
    assert!(r.missing_citations().is_empty());
    let r = check(
        &paragraph("会计年度（2019、2020，第7页）。"),
        &["会计年度，2020，《乙》。"],
    );
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 1);
    assert_eq!(hints[0].candidate_ids, [9]);
    assert!(r.references[8].used_by.is_empty());
}

#[test]
fn joined_period_labels_preserve_printed_names_and_unlisted_fields_stay_out() {
    let xml = paragraph("报告期（2019，2020）和统计年份（2020）为基期。和统计年份［2020］。");
    let r = check(&xml, &[]);
    assert!(r.citations.is_empty() && r.missing_citations().is_empty());
    let r = check(&xml, &["统计年份，2020，《甲》。"]);
    assert_eq!(r.references[8].used_by, [1]);
    assert_eq!(r.missing_citations()[0].candidate_ids, [9]);
    let r = check(
        &xml,
        &["和统计年份，2019，《乙》。", "统计年份，2020，《甲》。"],
    );
    assert_eq!(r.citations[0].authors, ["和统计年份"]);
    assert!(r.references[9].used_by.is_empty());
    assert!(r
        .missing_citations()
        .iter()
        .all(|h| h.candidate_ids.is_empty()));
}

#[test]
fn statistical_periods_stay_labels_unless_the_bibliography_names_the_author() {
    let r = check(
        &paragraph(concat!(
            "统计期（2020）共十二个月。统计期间（2019，2020）共二十四个月。",
            "本次统计期为（2019，2020）。统计期间为（2019，2020）。",
            "报告期（2019，2020）和统计期（2020）为基期。",
            "统计年度（2020）共十二个月。统计期［2020］。统计期间（2019、2020，第7页）。",
            "（统计期，2020；林远，2019）。",
        )),
        &[],
    );
    assert_eq!(r.citations.len(), 1);
    assert_eq!(r.references[0].used_by, [1]);
    assert!(r.missing_citations().is_empty());

    let r = check(
        &paragraph(concat!(
            "统计期（2019）提出。统计期（2020）。统计期间（2021）。统计年度（2020）。",
            "统计期［2019］。统计期间（2021，第8页）。",
        )),
        &[
            "统计期，2019，《甲》。",
            "统计期间，2021，《乙》。",
            "统计年度，2020，《丙》。",
        ],
    );
    assert_eq!(r.references[8].used_by, [1]);
    // 「统计期」与「统计期间」各相差一年，均只作人工核对线索。
    assert_eq!(r.citations[1].candidate_reference_ids, [9, 10]);
    assert!(r.citations[1].matched_reference_ids.is_empty());
    assert_eq!(r.references[9].used_by, [3]);
    assert_eq!(r.references[10].used_by, [4]);
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    assert_eq!(hints[0].candidate_ids, [9]);
    assert_eq!(hints[1].candidate_ids, [10]);
}

#[test]
fn stated_sample_periods_are_not_named_authors_or_numbers() {
    let r = check(
        &paragraph(concat!(
            "样本期为（2019，2020）。样本年度为（2019、2020）。年度样本（2019，2020）。",
            "观察期是（2019、2020）。报告期为（2019，2020）。报告期（2019，2020）。统计覆盖三个会计年度（2019、2020、2021）。",
            "时间窗口为（2019，2020），详见林远（2019，2020）。",
            "观察期（2019，2020；陶然，2020）。样本期是（林远，2019；陶然，2020）。",
        )),
        &[],
    );
    assert_eq!(r.citations.len(), 5);
    assert_eq!(r.references[0].used_by, [1, 4]);
    assert_eq!(r.references[1].used_by, [2]);
    assert_eq!(r.references[2].used_by, [3, 5]);
    assert!(r.missing_citations().is_empty());

    let r = check(
        &paragraph("会计年度（2019，2020）提出。报告期（2019、2020）也提出。"),
        &[
            "会计年度，2019，《甲》。",
            "会计年度，2020，《乙》。",
            "报告期，2019，《丙》。",
            "报告期，2020，《丁》。",
        ],
    );
    assert_eq!(r.stats().matched, 4);
}

#[test]
fn adjacent_narratives_keep_the_connector_in_the_report_only() {
    let r = check(
        &paragraph("林远（2019）和陶然（2020）与林远（2020）提出。"),
        &[],
    );
    assert_eq!(r.citations[1].raw, "和陶然(2020)");
    assert_eq!(r.citations[2].raw, "与林远(2020)");
    assert_eq!(
        links(&r),
        [
            ("林远（2019）", &[1][..]),
            ("陶然（2020）", &[3]),
            ("林远（2020）", &[2]),
        ]
    );
}

#[test]
fn sample_period_and_edition_labels_are_not_authors_or_reader_clues() {
    let r = check(
        &paragraph("（林远，2019，样本期间，2020；林远，2019，版本，2020）。"),
        &[],
    );
    assert_eq!(
        links(&r),
        vec![("林远，2019", &[1][..]), ("林远，2019", &[1])]
    );
    assert!(r.missing_citations().is_empty());
}

#[test]
fn separate_ranges_color_the_right_words_and_survive_comments_and_readback() {
    let bytes = mini_docx(&format!(
        "<w:p><w:r><w:t>正文（林</w:t></w:r><w:r><w:t>远，2019，陈青，2020）。</w:t></w:r></w:p>{}{}",
        paragraph("参考文献"), paragraph(ENTRIES[0])
    ));
    let opts = CheckOptions::default();
    let (r, path) = check_fixture(&bytes, &opts);
    let before = std::fs::metadata(&path).unwrap().modified().unwrap();
    let out = path.with_extension("review.docx");
    let summary = citemate::write_review_docx(
        &path,
        &out,
        &r,
        opts.revision_view,
        citemate::HighlightPalette::new([1, 2, 3], [4, 5, 6], [7, 8, 9]),
        false,
        true,
    )
    .unwrap();
    assert_eq!((summary.highlighted, summary.skipped), (2, 0));
    assert_eq!((summary.comments, summary.comments_skipped), (1, 0));
    let xml = super::highlighted_document_xml(&out);
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let body = doc.descendants().find(|n| n.has_tag_name("p")).unwrap();
    let mut green = String::new();
    let mut red = String::new();
    let mut plain = String::new();
    for run in body.children().filter(|n| n.has_tag_name("r")) {
        let color = run
            .descendants()
            .find(|n| n.has_tag_name("shd"))
            .and_then(|n| n.attributes().find(|a| a.name() == "fill"))
            .map(|a| a.value());
        let words = match color {
            Some("010203") => &mut green,
            Some("070809") => &mut red,
            None => &mut plain,
            _ => panic!("意外的底纹 {color:?}"),
        };
        words.extend(
            run.children()
                .filter(|n| n.has_tag_name("t"))
                .filter_map(|n| n.text()),
        );
    }
    assert_eq!(green, "林远，2019");
    assert_eq!(red, "陈青，2020");
    assert_eq!(plain, "正文（，）。");
    assert!(super::highlighted_part_xml(&out, "word/comments.xml").contains("陈青"));
    let again = citemate::check_document(&out, &opts).unwrap();
    assert_eq!(links(&again), links(&r));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        before
    );
}

#[test]
fn replacement_preview_has_two_independent_targets_in_one_pair() {
    check_year_preview("2019", "2020");
}

#[test]
fn fullwidth_years_keep_their_digits_in_the_replacement_preview() {
    check_year_preview("２０1９", "２０２０");
}

fn check_year_preview(first: &str, second: &str) {
    let left = format!("林远, {first}");
    let right = format!("陶然, {second}");
    let bytes = mini_docx(
        &[
            format!("如（{left}，{right}）。").as_str(),
            "参考文献",
            ENTRIES[0],
            ENTRIES[2],
        ]
        .map(paragraph)
        .concat(),
    );
    let opts = CheckOptions {
        csl: citemate::CslMode::parse("经济研究").unwrap(),
        ..Default::default()
    };
    let (r, path) = check_fixture(&bytes, &opts);
    let edits: Vec<_> = r
        .rows
        .iter()
        .filter(|row| row.engine_kind() == Some(citemate::AuditKind::CslCitation))
        .map(|row| citemate::Replacement::citation(&r, row).unwrap())
        .collect();
    assert_eq!(
        edits
            .iter()
            .map(|e| e.original.as_str())
            .collect::<Vec<_>>(),
        [left.as_str(), right.as_str()]
    );
    assert!(edits[0].suggested.text.ends_with(first));
    assert!(edits[1].suggested.text.ends_with(second));
    assert_eq!(
        citemate::preflight_replacements(&path, opts.revision_view, &edits).unwrap(),
        [Ok(()), Ok(())]
    );
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn a_page_list_or_sample_year_list_cannot_create_another_link() {
    let r = check(
        &paragraph("（林远，2019，2020、2021页；林远，2019，2020和2021年为样本期）。"),
        &[],
    );
    assert_eq!(
        links(&r),
        vec![("林远，2019，2020、2021页", &[1][..]), ("林远，2019", &[1])]
    );
    assert!(r.references[1].used_by.is_empty());
}

#[test]
fn explicit_year_units_stay_with_each_group() {
    let r = check(&paragraph("（林远，2019年，陶然，2020年）。"), &[]);
    assert_eq!(
        links(&r),
        vec![("林远，2019年", &[1][..]), ("陶然，2020年", &[3])]
    );
}

#[test]
fn one_inner_year_leaves_explanatory_text_outside_the_citation() {
    let r = check(
        &paragraph("（见林远（2019），陶然另有补充）。(see Chen (2019) for details)."),
        &[],
    );
    assert_eq!(
        links(&r),
        vec![("林远（2019）", &[1][..]), ("Chen (2019)", &[4])]
    );
}

#[test]
fn a_nested_document_number_is_removed_as_a_unit() {
    let r = check(&paragraph("（研函（2018）第4号，林远，2019）。"), &[]);
    assert_eq!(links(&r), vec![("林远，2019", &[1][..])]);
    assert!(r.missing_citations().is_empty());
}

#[test]
fn joined_surnames_require_the_separator_at_the_right_position() {
    let r = check(
        &paragraph(concat!(
            "See Ledoit-Wolf (2004). (LedoitWolf, 2004; Ledoit Wolf, 2004; ",
            "Ledoit-Wolf and Lee, 2004; Ledoit-Wolf et al., 2004; ",
            "Ledoitwolf, 2004, pp. 12-15; Ledo-itWolf, 2004; Ledoit and Wolf, 2004). ",
            "（林远周宁，2022；林远和周宁，2022）。"
        )),
        &[
            "Ledoit, A. and Wolf, E. (2004). A. Journal, 7, 1–5.",
            "林远、周宁，2022，《观察》，《期刊》第1期。",
        ],
    );
    assert_eq!(r.citations.len(), 10);
    assert_eq!(r.references[8].used_by, [1, 8]);
    assert_eq!(r.references[9].used_by, [10]);
    assert_eq!(r.stats().matched, 3);
    for c in &r.citations {
        if ![1, 8, 10].contains(&c.citation_id) {
            assert!(c.matched_reference_ids.is_empty(), "{}", c.raw);
        }
    }
}

#[test]
fn narrative_hyphens_keep_the_entire_name_instead_of_citing_the_last_half() {
    let names = ["-", "‐", "‑", "–", "—"].map(|dash| format!("Smith{dash}Jones (2020)"));
    let body: String = names
        .iter()
        .map(|name| paragraph(&format!("参见{name}。")))
        .collect();
    let entries = [
        "Smith, J. and Jones, R. (2020). Title. Journal, 1(2), 1–5.",
        "Jones, R. (2020). Solo. Journal, 2(2), 6–9.",
        "Smith-Jones, F. (2020). Family name. Journal, 3(2), 9–12.",
    ];
    for target in [9, 11] {
        let r = check(&body, &entries[..if target == 9 { 2 } else { 3 }]);
        assert_eq!(r.citations.len(), names.len());
        for ((text, ids), name) in links(&r).into_iter().zip(&names) {
            assert_eq!(text, name);
            assert_eq!(ids, [target]);
        }
        assert!(r.references[9].used_by.is_empty());
    }
    let r = check(
        &paragraph("一种解释——Jones (2020)。编号1X–Jones (2020)。"),
        &entries,
    );
    assert_eq!(links(&r), vec![("Jones (2020)", &[10][..])]);
}

#[test]
fn hyphenated_reference_names_keep_both_halves_around_initials() {
    let r = check(
        &paragraph("(Smith-Jones, 2020; Lee and Smith-Jones, 2021; Jones, 2020)."),
        &[
            "Smith‑Jones A. (2020). Solo. Journal, 1(2), 3–4.",
            "Lee, F., and A. Smith–Jones. (2021). Together. Journal, 1(2), 5–6.",
        ],
    );
    assert_eq!(r.references[8].authors, ["smithjones"]);
    assert_eq!(r.references[9].authors, ["lee", "smithjones"]);
    assert_eq!(r.references[8].used_by, [1]);
    assert_eq!(r.references[9].used_by, [2]);
    assert!(r.citations[2].matched_reference_ids.is_empty());
}

const SUFFIX_ENTRIES: [&str; 4] = [
    "Park, A. (2020a). Paper A. Journal, 1(2), 1–5.",
    "Park, A. (2020b). Paper B. Journal, 1(2), 7–8.",
    "方晨，2020a，《小径》，《甲刊》第1期。",
    "方晨，2020b，《群山》，《乙刊》第2期。",
];

#[test]
fn narrative_suffixes_accept_the_ideographic_comma_between_years() {
    let r = check(
        &paragraph("方晨（2020a、b、2021a、b）。时间窗口（2018、2019、2020）。"),
        &[
            SUFFIX_ENTRIES[2],
            SUFFIX_ENTRIES[3],
            "方晨，2021a，《清晨》，《甲刊》第1期。",
            "方晨，2021b，《夜色》，《乙刊》第2期。",
        ],
    );
    assert_eq!(r.citations.len(), 4);
    for (i, (text, ids)) in links(&r).into_iter().enumerate() {
        assert_eq!(text, "方晨（2020a、b、2021a、b）");
        assert_eq!(ids, [9 + i]);
    }
    assert!(r.missing_citations().is_empty());
}

#[test]
fn abbreviated_years_share_only_their_own_byline_and_page_range() {
    let r = check(
        &paragraph(concat!(
            "📝 (e.g., Park, 2020a,b, Lee, 2021; cf.，方晨，2020a、b)。",
            "Park (2020a, b). 方晨（2020a、b）。",
            "(Park, 2020a,b, pp. 2001–2020, Lee, 2021)."
        )),
        &SUFFIX_ENTRIES,
    );
    assert_eq!(
        links(&r),
        vec![
            ("Park, 2020a,b", &[9][..]),
            ("Park, 2020a,b", &[10]),
            ("Lee, 2021", &[8]),
            ("方晨，2020a、b", &[11]),
            ("方晨，2020a、b", &[12]),
            ("Park (2020a, b)", &[9]),
            ("Park (2020a, b)", &[10]),
            ("方晨（2020a、b）", &[11]),
            ("方晨（2020a、b）", &[12]),
            ("Park, 2020a,b, pp. 2001–2020", &[9]),
            ("Park, 2020a,b, pp. 2001–2020", &[10]),
            ("Lee, 2021", &[8]),
        ]
    );
    assert!(r.missing_citations().is_empty());
    assert_eq!(r.references[9].used_by, [2, 7, 11]);
}

#[test]
fn abbreviated_suffixes_survive_a_new_author_or_an_explanatory_year() {
    let r = check(
        &paragraph("(Park, 2020a,b and Lee, 2021).（方晨，2020a、b，2021年为样本期）。"),
        &SUFFIX_ENTRIES,
    );
    assert_eq!(
        links(&r),
        vec![
            ("Park, 2020a,b", &[9][..]),
            ("Park, 2020a,b", &[10]),
            ("Lee, 2021", &[8]),
            ("方晨，2020a、b", &[11]),
            ("方晨，2020a、b", &[12]),
        ]
    );
}

#[test]
fn an_author_page_word_or_initial_cannot_supply_a_year_suffix() {
    let r = check(
        &paragraph(concat!(
            "(Park, 2020a, p. 7; Park, 2020a, pp. 12–15; Park, 2020a, b. note; ",
            "Park, 2020a, by 2022; Park, 2020a, Lee, 2021; Park, 2020a, B, 2021; Park, 2020, b)."
        )),
        &SUFFIX_ENTRIES,
    );
    assert_eq!(r.citations.len(), 9);
    assert_eq!(r.references[8].used_by, [1, 2, 3, 4, 5, 7]);
    assert!(r.references[9].used_by.is_empty());
    assert_eq!(r.citations[7].authors, ["b"]);
    assert_eq!(r.citations[8].status, CitationStatus::Ambiguous);
    assert_eq!(r.citations[8].candidate_reference_ids, [9, 10]);
}

#[test]
fn sample_sizes_and_confidence_intervals_do_not_create_citations() {
    let bytes = mini_docx(
        &[
            "样本年份（2019，2020），样本量（N = 2020；N＝2019）。",
            "样本年份（2020），另见子样本（样本量 n = 2019）。",
            "95% CI [1,2]. 99% CI: [2, 3].",
            "95% CI = [1,2]. 95％ confidence interval＝　[2, 3].",
            "Prior work [1, 2]. PSCI [2,3]. (CI, 2020). Lee (2020, 2021).",
            "参考文献",
            "[1] CI (2020). Stats. Journal, 1(2), 1–5.",
            "[2] Lee, F. (2020). Gamma. Example Journal, 3, 6–7.",
            "[3] Lee, F. (2021). Later. Example Journal, 3, 11–15.",
        ]
        .map(paragraph)
        .concat(),
    );
    let (r, _) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(r.citations.len(), 7);
    assert_eq!(r.stats().matched, 7);
    assert_eq!(r.references[0].used_by.len(), 2);
    assert_eq!(r.references[1].used_by.len(), 3);
    assert_eq!(r.references[2].used_by.len(), 2);
    assert!(r.missing_citations().is_empty());
}

#[test]
fn one_unresolved_suffix_blocks_replacement_and_marks_the_shared_range() {
    check_unresolved_suffix("2020a", "b");
}

#[test]
fn fullwidth_unresolved_suffix_blocks_replacement_and_marks_the_shared_range() {
    check_unresolved_suffix("２０２０ａ", "ｂ");
}

fn check_unresolved_suffix(year: &str, suffix: &str) {
    let raw = format!("方晨, {year},{suffix}");
    let bytes = mini_docx(&format!(
        "<w:p><w:r><w:t>正文（e.g., 方晨, {year},</w:t></w:r><w:r><w:t>{suffix}）。</w:t></w:r></w:p>{}{}",
        paragraph("参考文献"),
        paragraph(SUFFIX_ENTRIES[2]),
    ));
    let opts = CheckOptions {
        csl: citemate::CslMode::parse("经济研究").unwrap(),
        ..Default::default()
    };
    let (r, path) = check_fixture(&bytes, &opts);
    assert_eq!(
        links(&r),
        vec![(raw.as_str(), &[1][..]), (raw.as_str(), &[])]
    );
    assert_eq!(r.references[0].used_by, [1]);
    assert_eq!(r.citations[1].candidate_reference_ids, [1]);
    let row = r
        .rows
        .iter()
        .find(|row| row.engine_kind() == Some(citemate::AuditKind::CslCitation))
        .unwrap();
    assert!(citemate::Replacement::citation(&r, row)
        .unwrap_err()
        .contains("未唯一匹配"));
    let out = path.with_extension("review.docx");
    let summary = citemate::write_review_docx(
        &path,
        &out,
        &r,
        opts.revision_view,
        citemate::HighlightPalette::new([1, 2, 3], [4, 5, 6], [7, 8, 9]),
        false,
        true,
    )
    .unwrap();
    // 高亮统计按引文数计，二者共用同一段底纹。
    assert_eq!((summary.highlighted, summary.skipped), (2, 0));
    assert_eq!(summary.comments_skipped, 0);
    assert!(summary.comments > 0);
    let xml = super::highlighted_document_xml(&out);
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let colored: String = doc
        .descendants()
        .filter(|n| n.has_tag_name("r") && n.descendants().any(|s| s.has_tag_name("shd")))
        .flat_map(|run| {
            run.children()
                .filter(|n| n.has_tag_name("t"))
                .filter_map(|n| n.text())
        })
        .collect();
    assert_eq!(colored, raw);
    let after = citemate::check_document(&out, &opts).unwrap();
    assert_eq!(links(&after), links(&r));
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}
