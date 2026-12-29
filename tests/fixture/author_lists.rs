//! 多人署名要核对每位具名作者，保留原文位置和双向关系。
use super::{check_fixture, mini_docx, paragraph, CheckOptions, CheckResult};
use citemate::CitationStatus;

pub(super) fn check(body: &[&str], entries: &[&str]) -> CheckResult {
    let xml = body
        .iter()
        .copied()
        .chain(["参考文献"])
        .chain(entries.iter().copied())
        .map(paragraph)
        .collect::<String>();
    check_fixture(&mini_docx(&xml), &CheckOptions::default()).0
}

#[test]
fn an_adjacent_year_alone_cannot_move_a_coauthor_to_first_position() {
    let r = check(
        &[
            "林远和周宁（2020）。",
            "林远（2020）。",
            "林远和周宁（2021）。",
            "夏安（2022）。",
        ],
        &[
            "程海、林远，2021，《甲》。",
            "程海、夏安、林远，2019，《乙》。",
            "周宁、林远，2018，《丙》。",
            "夏安、陶然，2021，《丁》。",
        ],
    );
    assert_eq!(r.citations.len(), 4);
    assert_eq!(r.citations[0].candidate_reference_ids, [3]);
    assert!(r.citations[1].candidate_reference_ids.is_empty());
    assert!(r.citations[2].candidate_reference_ids.contains(&1));
    assert_eq!(r.citations[3].candidate_reference_ids, [4]);
    assert!(r.references.iter().all(|r| r.used_by.is_empty()));
    let only = check(&["林远和周宁（2020）。"], &["程海、林远，2021，《甲》。"]);
    let c = &only.citations[0];
    assert_eq!(c.status, CitationStatus::Missing);
    assert!(c.candidate_reference_ids.is_empty());
    assert!(only.rows.iter().all(|row| !row.pending_confirmation()));
    assert!(only.references[0].used_by.is_empty());
}

#[test]
fn narrative_spans_include_the_whole_list_without_the_introductory_words() {
    let body = [
        "本文参考林远、周宁、程海、夏安（2010）的结论。",
        "See Hayes, Cole, Jensen, and West (2011) for details.",
        "参见（林远，周宁，程海，夏安，2010；Hayes, Cole, Jensen and West, 2011）。",
        "See also Hayes, Cole, et al. (2011) for a comparison.",
        "（详见林远、周宁、程海、夏安（2010））。",
    ];
    let r = check(&body, &[
        "林远、周宁、程海、夏安，2010，《虚构气象记录》，《示例学报》第1期。",
        "Hayes, J., Cole, B., Jensen, K., &amp; West, T. (2011). Sample data. Example Review, 1, 3-12.",
    ]);
    let zh = ["林远", "周宁", "程海", "夏安"];
    let en = ["hayes", "cole", "jensen", "west"];
    let expected = [
        ("林远、周宁、程海、夏安（2010）", &zh[..], 1),
        ("Hayes, Cole, Jensen, and West (2011)", &en[..], 2),
        ("林远，周宁，程海，夏安，2010", &zh[..], 1),
        ("Hayes, Cole, Jensen and West, 2011", &en[..], 2),
        ("Hayes, Cole, et al. (2011)", &en[..2], 2),
        ("林远、周宁、程海、夏安（2010）", &zh[..], 1),
    ];
    assert_eq!(r.citations.len(), expected.len());
    for (c, (text, names, id)) in r.citations.iter().zip(expected) {
        let (start, end) = c.span.unwrap();
        assert_eq!(&c.paragraph.text[start..end], text);
        assert_eq!(c.authors, names, "{text}");
        assert_eq!(c.matched_reference_ids, [id], "{text}");
    }
    assert_eq!(r.references[0].used_by, [1, 3, 6]);
    assert_eq!(r.references[1].used_by, [2, 4, 5]);
}

#[test]
fn later_authors_disambiguate_without_linking_a_partial_or_wrong_list() {
    let r = check(
        &[
            "参见（林远、周宁、程海、夏安，2010；林远、周宁、程海、刘文，2010）。",
            "参见林远、周宁、程海、夏安（2011）提出的方法。",
            "See Hayes, Cole, Jensen, and West (2012) for details.",
            "参见（林远、周宁、程海、夏安、刘南，2013）。",
            "参见（林远、周宁、程海、夏安，2014）。",
            "See (Hayes, Cole, Jensen, &amp; West, 2015).",
        ],
        &[
            "林远、周宁、程海、夏安，2010，《甲》。",
            "林远、周宁、程海、徐风，2010，《乙》。",
            "程海、夏安，2011，《丙》。",
            "Cole, B., Jensen, K., &amp; West, T. (2012). Short byline.",
            "林远、周宁、程海、夏安、刘北，2013，《丁》。",
            "林远、周宁、程海等，2014，《戊》。",
            "Hayes, J., Cole, B., Jensen, K., &amp; North, T. (2015). Another report.",
        ],
    );
    assert_eq!(r.citations.len(), 7);
    assert_eq!(r.stats().matched, 1);
    assert_eq!(r.citations[0].matched_reference_ids, [1]);
    assert_eq!(r.references[0].used_by, [1]);
    assert!(r.references[1..].iter().all(|e| e.used_by.is_empty()));
    let c = &r.citations[1];
    assert_eq!(c.candidate_reference_ids, [1, 2]);
    assert!(!c.message.contains("a/b"));
    assert!(
        c.message.contains("第 4 位作者") && c.message.contains("刘文"),
        "{}",
        c.message
    );
    for (i, entry, reason) in [
        (4, 5, "第 5 位作者"),
        (5, 6, "第 4 位作者"),
        (6, 7, "第 4 位作者"),
    ] {
        let c = &r.citations[i];
        assert_eq!(c.status, CitationStatus::Approximate);
        assert_eq!(c.candidate_reference_ids, [entry]);
        assert!(c.message.contains(reason), "{}", c.message);
    }
}

#[test]
fn a_long_byline_retains_the_ninth_author_and_never_matches_just_the_tail() {
    let listed = "林远、周宁、程海、夏安、刘南、林勇、李楠、王萍、刘雨";
    let long = format!("{}{}", "林远、周宁、程海、".repeat(19), "夏安、刘南");
    let r = check(
        &[
            &format!("参见（{listed}等，2010；{listed}等，2011；{listed}等，2012）。"),
            &format!("详见{long}（2013）。"),
        ],
        &[
            &format!("{listed}、叶敏，2010，《甲》。"),
            &format!("{listed}，2011，《乙》。"),
            &format!("{}、叶敏，2012，《丙》。", listed.replace("刘雨", "刘雪")),
            "夏安、刘南，2013，《丁》。",
            &format!("{long}，2013，《戊》。"),
        ],
    );
    assert_eq!(r.citations.len(), 4);
    assert_eq!(r.citations[0].authors.len(), 9);
    assert_eq!(r.references[0].authors.len(), 10);
    assert_eq!(r.citations[0].matched_reference_ids, [1]);
    assert_eq!(r.citations[1].candidate_reference_ids, [2]);
    assert!(
        r.citations[2].message.contains("第 9 位作者"),
        "{}",
        r.citations[2].message
    );
    assert_eq!(r.citations[3].authors.len(), 59);
    assert_eq!(r.citations[3].matched_reference_ids, [5]);
    assert!(r.references[1..4].iter().all(|e| e.used_by.is_empty()));
}

#[test]
fn named_coauthors_before_an_ellipsis_need_an_extra_author_or_a_truncation_mark() {
    let r = check(
        &[
            "林远、周宁等（2010）也观察到差异。",
            "参见（林远、周宁等，2011；林远、周宁等，2012；林远等，2013）。",
            "参见（林远、周宁、程海等，2014；林远和周宁等，2015）。",
            "See (Hayes, Cole, et al., 2016; Hayes, Cole, Jensen, et al., 2017).",
            "See (Hayes, Cole, et al., 2018; Hayes and Cole et al., 2016).",
            "Hayes &amp; Cole et al. (2016) describe the result.",
            "林远、周宁、程海等（2019）也观察到差异。",
        ],
        &[
            "林远、周宁，2010，《机会平等》。",
            "林远、周宁，2011，《乙》。",
            "林远、周宁、程海，2011，《丙》。",
            "林远、周宁等，2012，《丁》。",
            "林远、周宁，2013，《戊》。",
            "林远、周宁、程海，2014，《己》。",
            "林远、周宁，2015，《庚》。",
            "Hayes, J., &amp; Cole, B. (2016). Sample data.",
            "Hayes, J., Cole, B., &amp; Jensen, P. (2017). More data.",
            "Hayes, J., Cole, B., &amp; West, A. (2018). Further data.",
            "林远、周宁等，2019，《辛》。",
        ],
    );
    let expected = [0, 3, 4, 5, 0, 0, 0, 0, 10, 8, 8, 0];
    assert_eq!(r.citations.len(), expected.len());
    for (i, (c, id)) in r.citations.iter().zip(expected).enumerate() {
        assert!(c.et_al, "{}", c.raw);
        if id != 0 {
            assert_eq!(c.matched_reference_ids, [id], "{}", c.raw);
        } else {
            assert!(c.matched_reference_ids.is_empty(), "{}", c.raw);
            assert_eq!(c.status, CitationStatus::Approximate, "{}", c.raw);
            assert_eq!(c.candidate_reference_ids.len(), 1);
            if i == 11 {
                assert!(c.message.contains("第三作者"));
            } else {
                assert!(c.message.contains("作者数量不一致"), "{}", c.message);
            }
        }
    }
    for entry in &r.references {
        let used: Vec<_> = expected
            .iter()
            .enumerate()
            .filter_map(|(i, &id)| (id == entry.entry_id).then_some(i + 1))
            .collect();
        assert_eq!(entry.used_by, used, "{}", entry.text);
    }
    assert_eq!(r.stats().matched, 6);
}

#[test]
fn a_complete_named_pair_cannot_claim_a_longer_byline() {
    let r = check(
        &[
            "参见（林远、周宁，2010；林远、周宁，2011；林远、周宁，2012）。",
            "参见（林远，2011；林远、周宁、程海，2012）。",
            "See (Hayes, Hayes, and Cole, 2013).",
        ],
        &[
            "林远、周宁，2010，《甲》。",
            "林远、周宁、程海，2010，《乙》。",
            "林远、周宁、程海，2011，《丙》。",
            "林远、周宁等，2012，《丁》。",
            "Hayes, J., Hayes, B., &amp; Cole, A. (2013). Sample data.",
        ],
    );
    assert_eq!(r.citations.len(), 6);
    assert_eq!(r.citations[0].matched_reference_ids, [1]);
    assert_eq!(r.citations[1].candidate_reference_ids, [3]);
    assert!(r.citations[1].message.contains("作者数量不一致"));
    assert_eq!(r.citations[2].candidate_reference_ids, [4]);
    assert!(r.citations[2].message.contains("等"));
    assert_eq!(r.citations[3].matched_reference_ids, [3]);
    assert_eq!(r.citations[4].candidate_reference_ids, [4]);
    assert_eq!(r.citations[5].matched_reference_ids, [5]);
    assert_eq!(r.references[2].used_by, [4]);
    assert!(r.references[1].used_by.is_empty() && r.references[3].used_by.is_empty());
}

#[test]
fn review_marks_the_complete_multirun_byline() {
    let bytes = mini_docx(&format!(
        "<w:p><w:r><w:t>本文参考林远、周宁、</w:t></w:r><w:r><w:t>程海、夏</w:t></w:r><w:r><w:t>安（2010）的结论。</w:t></w:r></w:p>{}{}",
        paragraph("参考文献"), paragraph("林远、周宁、程海、徐风，2010，《虚构气象记录》，《示例学报》第1期。")
    ));
    let opts = CheckOptions::default();
    let (r, path) = check_fixture(&bytes, &opts);
    let stamp = std::fs::metadata(&path).unwrap().modified().unwrap();
    assert_eq!(r.citations[0].candidate_reference_ids, [1]);
    assert!(r.references[0].used_by.is_empty());
    let out = path.with_extension("review.docx");
    let info = citemate::write_review_docx(
        &path,
        &out,
        &r,
        opts.revision_view,
        citemate::HighlightPalette::default(),
        false,
        true,
    )
    .unwrap();
    assert_eq!(
        (info.highlighted, info.skipped, info.comments_skipped),
        (1, 0, 0)
    );
    let xml = super::highlighted_document_xml(&out);
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let paragraph = doc.descendants().find(|n| n.has_tag_name("p")).unwrap();
    let mut highlighted = String::new();
    let mut commented = String::new();
    let mut inside = false;
    for node in paragraph.children().filter(|n| n.is_element()) {
        match node.tag_name().name() {
            "commentRangeStart" => inside = true,
            "commentRangeEnd" => inside = false,
            "r" => {
                let text: String = node
                    .children()
                    .filter(|n| n.has_tag_name("t"))
                    .filter_map(|t| t.text())
                    .collect();
                if inside {
                    commented.push_str(&text);
                }
                if node.descendants().any(|n| n.has_tag_name("shd")) {
                    highlighted.push_str(&text);
                }
            }
            _ => {}
        }
    }
    assert_eq!(highlighted, "林远、周宁、程海、夏安（2010）");
    assert_eq!(commented, highlighted);
    let notes = super::highlighted_part_xml(&out, "word/comments.xml");
    assert!(
        notes.contains("第 4 位作者不一致") && notes.contains("夏安") && notes.contains("徐风")
    );
    let again = citemate::check_document(&out, &opts).unwrap();
    assert_eq!(again.stats(), r.stats());
    assert_eq!(again.citations[0].candidate_reference_ids, [1]);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), stamp);
}

#[test]
fn a_journal_format_suggestion_requires_an_exact_fourth_author_before_replacement() {
    let opts = CheckOptions {
        csl: citemate::CslMode::parse("经济研究").unwrap(),
        ..Default::default()
    };
    for (last, other) in [("夏安", false), ("徐风", false), ("徐风", true)] {
        let citation = format!("参见（林远、周宁、程海、{last}, 2010）。");
        let mut body = [
            citation.as_str(),
            "参考文献",
            "林远、周宁、程海、徐风，2010，《虚构气象记录》，《示例学报》第1期。",
        ]
        .map(paragraph)
        .concat();
        if other {
            // 另一篇同年同首位作者的文献需要保留具名列表，只剩分隔符需要调整。
            body.push_str(&paragraph(
                "林远、周宁、程海、吴林，2010，《虚构水文记录》，《示例学报》第2期。",
            ));
        }
        let source = mini_docx(&body);
        let (checked, path) = check_fixture(&source, &opts);
        let stamp = std::fs::metadata(&path).unwrap().modified().unwrap();
        let row = checked
            .rows
            .iter()
            .find(|row| row.engine_kind() == Some(citemate::AuditKind::CslCitation))
            .expect("英文逗号应触发期刊格式提示");
        let edit = citemate::Replacement::citation(&checked, row);
        if last == "夏安" {
            assert_eq!(checked.stats().matched, 0);
            assert!(row.citation_suggestion.is_some());
            assert!(edit.unwrap_err().contains("未唯一匹配"));
        } else if !other {
            assert_eq!(checked.stats().matched, 1);
            assert!(row.citation_suggestion.is_none());
            assert!(edit.unwrap_err().contains("需要人工复核"));
        } else {
            assert_eq!(checked.stats().matched, 1);
            let edit = edit.unwrap();
            assert_eq!(edit.original, "林远、周宁、程海、徐风, 2010");
            assert_eq!(
                citemate::preflight_replacements(&path, opts.revision_view, &[edit]).unwrap(),
                [Ok(())]
            );
        }
        assert_eq!(std::fs::read(&path).unwrap(), source);
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), stamp);
    }
}

#[test]
fn english_introductory_adverbs_are_not_part_of_the_byline_or_highlight() {
    let r = check(
        &[
            "However, Hayes, Cole, Jensen, and West (2010) found this.",
            "Similarly, Hayes and Cole (2011) found this.",
            "Thus, Hayes, Cole, and West (2012) found this.",
            "However, Hayes et al. (2010) found this.",
            "However, Hayes, et al. (2011) found this.",
            "For example, Hayes, Cole, et al. (2012) found this.",
        ],
        &[
            "Hayes, J., Cole, A., Jensen, K., &amp; West, B. (2010). Sample data.",
            "Hayes, J., &amp; Cole, A. (2011). More data.",
            "Hayes, J., Cole, C., &amp; West, B. (2012). Other data.",
        ],
    );
    assert_eq!(r.citations.len(), 6);
    for (i, c) in r.citations.iter().enumerate() {
        let (a, b) = c.span.unwrap();
        let full = &c.paragraph.text;
        assert_eq!(
            &full[a..b],
            &full[full.find("Hayes").unwrap()..=full.find(')').unwrap()]
        );
        assert_eq!(c.matched_reference_ids, [i % 3 + 1], "{}", c.raw);
    }
}

#[test]
fn a_title_containing_deng_before_the_year_is_not_a_truncated_byline() {
    let r = check(
        &["参见（林远、周宁，2010；林远、周宁等，2010；林远、周宁，2011；林远、周宁等，2011）。"],
        &[
            "林远、周宁：《机会平等》，《示例学报》2010年第1期。",
            "林远、周宁等：《机会平等》，《示例学报》2011年第3期。",
        ],
    );
    assert_eq!(r.citations.len(), 4);
    assert!(!r.references[0].authors_more);
    assert!(r.references[1].authors_more);
    assert_eq!(r.references[0].used_by, [1]);
    assert_eq!(r.references[1].used_by, [4]);
    assert_eq!(r.citations[1].candidate_reference_ids, [1]);
    assert_eq!(r.citations[2].candidate_reference_ids, [2]);
}

#[test]
fn deng_ren_omits_authors_instead_of_changing_the_last_name() {
    let r = check(
        &[
            "林远、周宁、程海等人（2018）的分析指出差异。",
            "如（林远、周宁等人，2019；林远、周宁等人，2020）所示。",
        ],
        &[
            "林远、周宁、程海、夏安，2018，《甲》。",
            "林远、周宁，2019，《乙》。",
            "林远、周宁等人，2020，《丙》。",
        ],
    );
    assert_eq!(r.citations.len(), 3);
    assert!(r.citations.iter().all(|c| c.et_al));
    assert_eq!(r.citations[0].authors, ["林远", "周宁", "程海"]);
    assert_eq!(r.references[0].used_by, [1]);
    assert!(r.references[1].used_by.is_empty());
    assert_eq!(r.citations[1].candidate_reference_ids, [2]);
    assert_eq!(r.references[2].authors, ["林远", "周宁"]);
    assert_eq!(r.references[2].used_by, [3]);
}

#[test]
fn an_initial_or_an_ambiguous_given_name_never_turns_into_a_surname_only_match() {
    let r = check(
        &["See (Chen, J., and J. Roth, 2015; Hayes, Cole, and J. Roth, 2016)."],
        &[
            "Chen, K., &amp; Roth, T. (2015). Sample data.",
            "Hayes, C., &amp; Roth, J. (2016). Other data.",
        ],
    );
    assert_eq!(r.citations.len(), 2);
    assert_eq!(r.stats().matched, 0);
    assert!(r.references.iter().all(|e| e.used_by.is_empty()));
}

#[test]
fn an_editor_role_after_deng_does_not_hide_the_omission() {
    for role in ["主编", "（编）", "编著", "（译）"] {
        let r = check(&[
            "参见（林远、周宁，2010；林远、周宁等，2010；林远、周宁，2011；林远、周宁等，2011）。",
        ], &[
            &format!("林远、周宁等{role}：《甲》，示例出版社2010年。"),
            &format!("林远、周宁{role}：《机会平等》，示例出版社2011年。"),
        ]);
        assert_eq!(r.citations.len(), 4);
        assert!(r.references[0].authors_more, "{role}");
        assert!(!r.references[1].authors_more, "{role}");
        assert_eq!(r.references[0].used_by, [2]);
        assert_eq!(r.references[1].used_by, [3]);
        assert_eq!(r.citations[0].candidate_reference_ids, [1]);
        assert_eq!(r.citations[3].candidate_reference_ids, [2]);
    }
}

#[test]
fn compact_english_lists_accept_missing_spaces_but_preserve_all_surnames() {
    let r = check(
        &[
            "See (Hayes,Cole, and West, 2010; Hayes,Cole,and West, 2010).",
            "See (Hayes,Cole,&amp;West, 2010; Hayes,Cole,et al., 2010).",
            "Hayes,Cole, and West (2010) and Hayes,Cole and West (2010) agree.",
            "Hayes,Cole,et al. (2010) agree.",
            "See (Hayes,Cole, and North, 2010).",
        ],
        &["Hayes, J., Cole, C., &amp; West, B. (2010). Sample data."],
    );
    assert_eq!(r.citations.len(), 8);
    assert_eq!(r.references[0].used_by, [1, 2, 3, 4, 5, 6, 7]);
    for c in &r.citations {
        assert_eq!(&c.authors[..2], ["hayes", "cole"], "{}", c.raw);
        assert_eq!(c.authors.len(), if c.et_al { 2 } else { 3 });
    }
    assert_eq!(r.citations[7].candidate_reference_ids, [1]);
}

#[test]
fn leading_reference_numbers_do_not_end_the_author_field() {
    for (first, second) in [
        ("1. ", "2. "),
        ("1.", "2."),
        ("[1] ", "[2] "),
        ("(1) ", "(2) "),
    ] {
        let xml = [
            paragraph("详见（林远、周宁，2010；林远、周宁等，2010；林远、周宁等，2011）。"),
            paragraph("参考文献"),
            paragraph(&format!(
                "{first}林远、周宁等主编：《甲》，示例出版社2010年。"
            )),
            paragraph(&format!("{second}林远、周宁等，2011，《乙》。")),
        ]
        .concat();
        let source = mini_docx(&xml);
        for citation_style in [
            citemate::CitationStyle::Auto,
            citemate::CitationStyle::AuthorYear,
        ] {
            let (r, _) = check_fixture(
                &source,
                &CheckOptions {
                    citation_style,
                    ..Default::default()
                },
            );
            assert_eq!(r.references.len(), 2);
            for (i, entry) in r.references.iter().enumerate() {
                assert_eq!(entry.authors, ["林远", "周宁"]);
                assert!(entry.authors_more, "{}", entry.text);
                assert_eq!(entry.used_by, [i + 2]);
            }
            assert_eq!(r.citations[0].candidate_reference_ids, [1]);
            assert_eq!(r.stats().matched, 2);
        }
    }
}
