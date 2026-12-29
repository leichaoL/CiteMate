//! 仅用虚构稿验证全文查漏，比较段内原始 UTF-8 范围和自动核查结果。
use super::*;

fn snippets(result: &CheckResult) -> Vec<(&str, Vec<usize>)> {
    result
        .missing_citations()
        .into_iter()
        .map(|hit| {
            let p = result
                .body
                .iter()
                .find(|p| p.block_index == hit.block_index)
                .unwrap();
            assert!(!hit.reason.is_empty());
            (&p.text[hit.span.0..hit.span.1], hit.candidate_ids)
        })
        .collect()
}

#[test]
fn joined_years_are_one_reader_clue_with_exact_candidates_and_no_automatic_link() {
    let r = author_lists::check(
        &[
            "See (Hare et al., 2011b</w:t></w:r><w:r><w:t>2011; Cole, 2012).",
            "Hare et al. (2011a). 林远（２０１８ａ２０１８）。",
            "林远（20182018）与林远（2018a2018）。",
        ],
        &[
            "Hare, T. &amp; John, P. (2011a). Earlier.",
            "Hare, T. &amp; White, E. (2011). Later.",
            "Cole, P. (2012). Other.",
            "林远，2018，《秋》。",
            "林远，2018a，《雪》。",
        ],
    );
    assert_eq!(
        snippets(&r),
        [
            ("Hare et al., 2011b2011", vec![2]),
            ("林远（２０１８ａ２０１８）", vec![4, 5]),
            ("林远（20182018）", vec![4]),
            ("林远（2018a2018）", vec![4, 5]),
        ]
    );
    assert!(r
        .missing_citations()
        .iter()
        .all(|h| h.reason.contains("年份可能重复或粘连")));
    assert!(report_snippets(&r).is_empty());
    assert_eq!(r.citations.len(), 2);
    assert_eq!(r.references[0].used_by, [2]);
    assert_eq!(r.references[2].used_by, [1]);
    for i in [1, 3, 4] {
        assert!(r.references[i].used_by.is_empty());
    }
}

#[test]
fn joined_years_inside_a_mixed_note_stay_available_for_review() {
    let r = author_lists::check(
        &["[Hare et al., 2011b2011; see 2]."],
        &[
            "[1] Hare, T. &amp; White, E. (2011). Later.",
            "[2] Cole, P. (2012). Other.",
        ],
    );
    assert_eq!(r.references[1].number, Some(2));
    assert!(r.citations.is_empty());
    assert_eq!(snippets(&r), [("Hare et al., 2011b2011", vec![1])]);
}

#[test]
fn joined_years_do_not_turn_long_ids_or_semicolon_dates_into_citations() {
    let r = author_lists::check(
        &[
            "(Hare et al., 2010; 2012).",
            "标号 20112011，年份（20112011），编号 AB-2011b2011-123。",
            "编号（12011b20118）、其他（20112011）、林远（201120112011）。",
            "林远（2011a2011a2011）。林远（2011b20119）。",
            "林远（2011b2011Grove）。林远（20112011-2020）。",
            "(Hare et al., 2011b2011).",
            "林远（2011，2012）。",
        ],
        &[
            "Hare, T. &amp; John, P. (2010). One.",
            "Hare, T. &amp; White, E. (2012). Two.",
            "林远，2011，《甲》。",
            "林远，2012，《乙》。",
        ],
    );
    assert!(snippets(&r).is_empty());
    assert_eq!(r.citations.len(), 3);
    assert!(r.references[1].used_by.is_empty());
    assert_eq!(r.references[2].used_by, [2]);
    assert_eq!(r.references[3].used_by, [3]);
}

#[test]
fn fullwidth_years_and_page_ranges_keep_the_original_review_evidence() {
    let body = [
        "详见林远〔２０２０：１７–１９〕。",
        "Smith (２０１９, pp. １７–１９).",
        "据《城市观察报告》（２０１８）。",
        "另见林远［２０２０］。",
        "京发（２０２０）５号，国办发〔２０２０〕第５号。",
        "参考文献",
        "林远，2020，《示例》，《甲刊》第1期。",
        "Smith, J. (2019). Roads. Journal, 5, 1–3.",
        "郑星（2018）《城市观察报告》。",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    let expected = [
        ("林远〔２０２０：１７–１９〕", vec![1]),
        ("Smith (２０１９, pp. １７–１９)", vec![2]),
        ("《城市观察报告》（２０１８）", vec![3]),
        ("林远［２０２０］", vec![1]),
    ];
    assert_eq!(snippets(&r), expected);
    assert_eq!(report_snippets(&r), expected[1..]);
    assert!(r.citations.is_empty());
    assert!(r.references.iter().all(|entry| entry.used_by.is_empty()));
}

#[test]
fn fullwidth_date_separators_exclude_dates_but_keep_the_page_hints() {
    let references = [
        "参考文献",
        "林远，2020，《示例》。",
        "Smith, J. (2019). Roads.",
    ];
    let read = |body: &[&str]| {
        let xml = body
            .iter()
            .chain(&references)
            .map(|text| paragraph(text))
            .collect::<String>();
        check_fixture(&mini_docx(&xml), &CheckOptions::default()).0
    };
    let dates = read(&[
        "林远，２０２０／０５／０１。",
        "林远，２０２０－０５－０１。",
        "林远，２０２０．０５。",
    ]);
    assert!(dates.missing_citations().is_empty());
    assert!(dates.citations.is_empty() && report_snippets(&dates).is_empty());

    let pages = [
        "Smith (２０１９, pp． １７－１９)",
        "Smith (２０１９, ｐｐ．１７－１９)",
        "林远（２０２０，第１７－１９页）",
    ];
    let r = read(&pages);
    assert_eq!(
        snippets(&r),
        [
            (pages[0], vec![2]),
            (pages[1], vec![2]),
            (pages[2], vec![1])
        ]
    );
    assert_eq!(report_snippets(&r), snippets(&r));
    assert!(r.citations.is_empty() && r.references.iter().all(|entry| entry.used_by.is_empty()));
}

#[test]
fn fifth_mention_is_visible_even_when_every_recognized_citation_matched() {
    let body = [
        "已有论证（林远，2021）。林远（2021）也给出证明。",
        "另外两处（林远，2021；林远，2021）。",
        "详见林远〔2021：17–19〕。",
        "参考文献",
        "林远，2021，《虚构题名》，《示例学报》第1期。",
    ]
    .map(paragraph)
    .concat();
    let bytes = mini_docx(&body);
    let (r, path) = check_fixture(&bytes, &CheckOptions::default());
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    assert_eq!((r.stats().total_citations, r.stats().matched), (4, 4));
    assert_eq!(snippets(&r), [("林远〔2021：17–19〕", vec![1])]);
    assert_eq!(r.references[0].used_by, [1, 2, 3, 4]);
    assert!(!r.rows.iter().any(|row| row.status == "疑似漏识别"));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(
        std::fs::metadata(path).unwrap().modified().unwrap(),
        modified
    );
}

#[test]
fn a_missing_middle_item_in_one_pair_of_parentheses_keeps_its_own_range() {
    let body = [
        "文中（Smith, 2020； jones et al., 2021, pp. 3–4 ; Lee, 2022）已有两处被识别。",
        "References",
        "Smith, J. (2020). Alpha.",
        "Jones, A., Ray, B. (2021). Beta.",
        "Lee, K. (2022). Gamma.",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(r.stats().matched, 2);
    assert_eq!(snippets(&r), [("jones et al., 2021, pp. 3–4", vec![2])]);
    assert!(r.references[1].used_by.is_empty());
}

#[test]
fn narrative_pages_before_another_item_and_bracketed_unknown_authors_stay_local() {
    let body = [
        "Smith et al. (2020, p. 8; Lee, 2022).",
        "另见 [Miller 2022] 和【周宁 2022】。详见《年度研究报告》（2020）。",
        "References",
        "Smith, J., Ray, B. (2020). Alpha.",
        "Lee, K. (2022). Beta.",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(r.stats().matched, 1);
    assert_eq!(
        snippets(&r),
        [
            ("Smith et al. (2020, p. 8", vec![1]),
            ("Miller 2022", vec![]),
            ("周宁 2022", vec![]),
            ("《年度研究报告》（2020）", vec![]),
        ]
    );
}

#[test]
fn unmatched_names_and_repeated_printed_text_keep_separate_positions() {
    let body = [
        "王宁等［2023，第 8 页］。Brown et al. (2020, p. 7).",
        "📝 林远[2021]与林远[2021]。",
        "林远[2021]。",
        "参考文献",
        "林远，2021，《虚构题名》，《示例学报》第1期。",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(r.stats().total_citations, 0);
    let hits = r.missing_citations();
    assert_eq!(
        snippets(&r),
        [
            ("王宁等［2023，第 8 页］", vec![]),
            ("Brown et al. (2020, p. 7)", vec![]),
            ("林远[2021]", vec![1]),
            ("林远[2021]", vec![1]),
            ("林远[2021]", vec![1]),
        ]
    );
    assert_eq!(hits[2].block_index, hits[3].block_index);
    assert!(hits[2].span.1 < hits[3].span.0);
    assert_ne!(hits[3].block_index, hits[4].block_index);
}

#[test]
fn a_document_year_never_links_to_the_author_beside_it() {
    let body = [
        "原理见（许楠，2020，另见研函〔2018〕第4号）。",
        "另见（研函〔2018〕第4号，许楠，2020）。",
        "对照（甲函〔2018〕1号乙函〔2019〕2号；许楠，2020）。",
        "参考文献",
        "许楠，2018，《旧书》，示例出版社。",
        "许楠，2020，《方法》，示例出版社。",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(r.citations.len(), 3);
    assert!(r.references[0].used_by.is_empty());
    assert_eq!(r.references[1].used_by, [1, 2, 3]);
    for citation in &r.citations {
        let (start, end) = citation.span.unwrap();
        assert_eq!(&citation.paragraph.text[start..end], "许楠，2020");
    }
    assert!(snippets(&r).is_empty());
}

#[test]
fn document_numbers_are_not_author_year_citations_or_reader_hints() {
    let body = [
        "《办理意见》（研办发〔2016〕18号）提出标准。",
        "《研究报告》（研监发〔2019〕第 4 号；许楠，2020）对照。",
        "参照院函〔2021〕3号、录办发〔2014〕12号和档函（2019）第3号。",
        "时段（2019，2020），样本期（2018，2020），样本期间（2016，2019）。",
        "报告期为2016—2019年。数据截至2019年12月。",
        "许楠（2018，2020）讨论方法，试验所（2019）给出证据。",
        "另见许楠〔2018〕，以及（任杰，2021）。",
        "参考文献",
        "许楠，2018，《试验》，示例出版社。",
        "许楠，2020，《样本》，示例出版社。",
        "试验所，2019，《说明》，示例出版社。",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    let keys = r
        .citations
        .iter()
        .map(|c| {
            (
                c.paragraph.block_index,
                c.authors[0].as_str(),
                c.year.as_deref().unwrap(),
                c.matched_reference_ids.as_slice(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        keys,
        [
            (2, "许楠", "2020", &[2][..]),
            (6, "许楠", "2018", &[1][..]),
            (6, "许楠", "2020", &[2][..]),
            (6, "试验所", "2019", &[3][..]),
            (7, "任杰", "2021", &[][..]),
        ]
    );
    assert_eq!(snippets(&r), [("许楠〔2018〕", vec![1])]);
}

#[test]
fn document_numbers_do_not_become_numeric_citations_or_report_hints() {
    let body = [
        "依照研函[2018]第 10 号和研函［2018］3号。下文见[1,2]。",
        "样本期[2017, 2018]，参照许楠（2018）第3期的说明。",
        "参考文献",
        "[1] 研函，2018，《相关材料》，示例出版社。",
        "[2] 许楠，2018，《方法》，示例出版社。",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(r.citations.len(), 3);
    assert_eq!(
        r.citations
            .iter()
            .filter_map(|c| c.number)
            .collect::<Vec<_>>(),
        [1, 2]
    );
    assert_eq!(r.stats().matched, 3);
    assert!(snippets(&r).is_empty());
    assert!(!r
        .rows
        .iter()
        .any(|row| row.engine_kind() == Some(citemate::AuditKind::PossibleMiss)));
}

#[test]
fn page_lists_preserve_exact_spans_without_approving_a_match() {
    let body = [
        "📝 另见赵西（2019，17–19）。张宁（2021，第 4、9–12 页）。",
        "Dunn (2020, 7–10, 15). Also Dunn (2020, pp. 8–9, 17, 20–22).",
        "参见赵西（2019：17-19，23）和赵西（2019，3）。",
        "Dunn (2020, pp. 8, 9; Lee, 2022).",
        "Brown (2023, pp. 13–17, 24).",
        "参考文献",
        "赵西，2019，《年鉴》，《甲刊》第1期。",
        "张宁，2021，《发展》，《乙刊》第2期。",
        "Dunn, P. (2020). Market evidence. Studies, 6, 1–29.",
        "Lee, K. (2022). Estimates. Letters, 9, 4–8.",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(
        snippets(&r),
        [
            ("赵西（2019，17–19）", vec![1]),
            ("张宁（2021，第 4、9–12 页）", vec![2]),
            ("Dunn (2020, 7–10, 15)", vec![3]),
            ("Dunn (2020, pp. 8–9, 17, 20–22)", vec![3]),
            ("赵西（2019：17-19，23）", vec![1]),
            ("赵西（2019，3）", vec![1]),
            ("Dunn (2020, pp. 8, 9", vec![3]),
            ("Brown (2023, pp. 13–17, 24)", vec![]),
        ]
    );
    assert_eq!(r.stats().matched, 1);
    assert_eq!(r.citations.len(), 1);
    assert_eq!(r.references[3].used_by, [1]);
    assert!(r.references[..3]
        .iter()
        .all(|entry| entry.used_by.is_empty()));
}

#[test]
fn bare_page_numbers_need_evidence_and_cannot_swallow_dates_or_other_years() {
    let body = [
        "赵西（2019，17–19.8%），赵西（2019，3－5月），赵西（2019，3日）。",
        "赵西（2019，9–12〕、赵西〔2019: 9–12）。",
        "赵西（2019，2021）分别讨论。日期（2019，5，6），统计（2019，3）。",
        "March (2019, 1–3). Unknown (2019, 4–7).",
        "参考文献",
        "赵西，2019，《年鉴》，《甲刊》第1期。",
        "赵西，2021，《资料》，《甲刊》第3期。",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(r.stats().matched, 2);
    assert!(snippets(&r).is_empty(), "{:?}", snippets(&r));
}

#[test]
fn special_number_brackets_remain_review_only_and_keep_reading_order() {
    let body = [
        "见文献【2】、〔1–2〕。此外，赵西（2019，17–19）。",
        "另见文献【2，1、2】及［1］和【3】。",
        "参见【２】与【２】。另有文献〔9〕缺项。",
        "参考文献",
        "[1] 赵西，2019，《方法》，示例出版社。",
        "[2] 孙东，2020，《原理》，示例出版社。",
        "[3] 金林，2021，《实践》，示例出版社。",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(
        snippets(&r),
        [
            ("【2】", vec![2]),
            ("〔1–2〕", vec![1, 2]),
            ("赵西（2019，17–19）", vec![1]),
            ("【2，1、2】", vec![2, 1]),
            ("【3】", vec![3]),
            ("【２】", vec![2]),
            ("【２】", vec![2]),
            ("〔9〕", vec![]),
        ]
    );
    let hits = r.missing_citations();
    assert!(hits
        .windows(2)
        .all(|w| w[0].block_index < w[1].block_index || w[0].span.1 <= w[1].span.0));
    assert_eq!(r.citations.len(), 1);
    assert_eq!(r.citations[0].number, Some(1));
    assert_eq!(r.references[0].used_by, [1]);
    assert!(r.references[1..].iter().all(|v| v.used_by.is_empty()));
}

#[test]
fn tables_equations_serials_and_mismatched_brackets_do_not_supply_number_hints() {
    let body = [
        "图【1】、表〔2〕，第【1】章及式〔2〕。例【1】和附录【2】。",
        "样本【2019–2021】，见图 1【2】，见表〔2〕，参见公式【1】。",
        "文献【1）错括号〔1】。文献【0】、【1–99999】及【1，】。",
        "文献【2–1】、【1+2】、【1.2】、【1;2，】。",
        "研发〔2018〕105号。样本组〔1〕。文献【1】章。",
        "参考文献",
        "[1] 赵西，2019，《方法》，示例出版社。",
        "[2] 孙东，2020，《原理》，示例出版社。",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(r.citations.len(), 0);
    assert!(snippets(&r).is_empty(), "{:?}", snippets(&r));
}

#[test]
fn dates_pages_intervals_and_already_detected_missing_references_are_not_new_hints() {
    let body = [
        "日期：2021-03-09；截至2021年3月，样本区间为 [2019, 2021]。",
        "增长率（Q1 2021），May 2021. [2021]，第 2021 页，pp. 2020–2021。",
        "数据来源：2021年统计公报。2021 年第 3 期。样本期 2018—2021。",
        "（周宁，2021）缺少对应文献。林远（2021）已匹配。",
        "参考文献",
        "林远，2021，《虚构题名》，《示例学报》第1期。",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(r.stats().missing, 1);
    assert!(snippets(&r).is_empty());
}

#[test]
fn check_scope_applies_to_tables_text_boxes_and_anchored_notes() {
    let body = format!(
        r#"<w:tbl><w:tr><w:tc>{}</w:tc></w:tr></w:tbl>
        <w:p><w:r><w:pict><w:txbxContent>{}</w:txbxContent></w:pict></w:r></w:p>
        <w:p><w:r><w:t>注释</w:t><w:footnoteReference w:id="1"/><w:endnoteReference w:id="2"/></w:r></w:p>{}{}"#,
        paragraph("林远[2021]"),
        paragraph("林远［2021］"),
        paragraph("参考文献"),
        paragraph("林远，2021，《虚构题名》，《示例学报》第1期。")
    );
    let footnotes = r#"<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:footnote w:id="1"><w:p><w:r><w:t>林远（2021，第1页）</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
    let endnotes = r#"<w:endnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:endnote w:id="2"><w:p><w:r><w:t>林远（2021，第2页）</w:t></w:r></w:p></w:endnote></w:endnotes>"#;
    let bytes = mini_docx_with_notes(&body, footnotes, endnotes);
    let (r, _) = check_fixture(&bytes, &CheckOptions::default());
    let expected = [
        ("林远[2021]", vec![1]),
        ("林远［2021］", vec![1]),
        ("林远（2021，第1页）", vec![1]),
        ("林远（2021，第2页）", vec![1]),
    ];
    assert_eq!(snippets(&r), expected);
    let options = CheckOptions {
        include_notes: false,
        ..Default::default()
    };
    let (r, _) = check_fixture(&bytes, &options);
    assert_eq!(snippets(&r), expected[..2]);
}

fn byline_fixture(xml: &str) -> CheckResult {
    let entries = [
        "参考文献",
        "林远、周宁、程海、夏安，2010，《甲》。",
        "程海、夏安，2010，《乙》。",
        "夏安，2010，《丙》。",
        "Hayes, J., Cole, M., Jensen, S., and West, C. (2011). One. Review, 1(1), 1–9.",
        "West, C. (2011). Two. Review, 1(2), 1–9.",
        "Jensen, S. and West, C. (2011). Three. Review, 1(3), 1–9.",
        "夏安，2012，《丁》。",
    ]
    .map(paragraph)
    .concat();
    check_fixture(
        &mini_docx(&format!("{xml}{entries}")),
        &CheckOptions::default(),
    )
    .0
}

fn report_snippets(r: &CheckResult) -> Vec<(&str, Vec<usize>)> {
    r.rows
        .iter()
        .filter(|row| row.status == "疑似漏识别")
        .map(|row| {
            let ids = row
                .lookup_sources
                .iter()
                .map(|s| match s {
                    citemate::LookupSource::Reference(id) => *id,
                    citemate::LookupSource::Field { .. } => panic!("查漏候选应指向文末条目"),
                })
                .collect();
            (row.raw_text.as_str(), ids)
        })
        .collect()
}

#[test]
fn a_fifth_mention_of_four_authors_does_not_point_to_the_last_pair() {
    let mut xml = paragraph("详见林远、周宁、程海、夏安（2010）。").repeat(4);
    xml.push_str("<w:p><w:r><w:t>📝 详见林远、周宁、</w:t></w:r><w:r><w:t>程海、夏安〔2010：17–19〕。</w:t></w:r></w:p>");
    let r = byline_fixture(&xml);
    assert_eq!(
        (
            r.stats().total_citations,
            r.stats().matched,
            r.stats().cited
        ),
        (4, 4, 1)
    );
    assert_eq!(
        snippets(&r),
        [("林远、周宁、程海、夏安〔2010：17–19〕", vec![1])]
    );
    assert!(report_snippets(&r).is_empty());
    assert_eq!(r.references[0].used_by, [1, 2, 3, 4]);
    assert!(r.references[1..].iter().all(|r| r.used_by.is_empty()));
}

#[test]
fn reader_and_report_use_the_same_complete_byline_and_first_author() {
    let xml = [
        "详见林远、周宁、程海、夏安[2010]。林远、周宁、程海、夏安[2010]。",
        "参见林远、周宁、程海等人（2010，第 7 页）。",
        "See Hayes, Cole, Jensen, and West (2011, p. 19).",
        "However, Hayes, Cole, et al. ［2011］.",
        "Hayes,Cole,and West [2011].",
        "参见林远、周宁、程海、史谦〔2013：8〕。",
        "See Hayes, Cole, et al. (2015, pp. 2–3).",
        "日期为2010年3月，截止至2011-06-01，研字〔2012〕17号。",
    ]
    .map(paragraph)
    .concat();
    let r = byline_fixture(&xml);
    let expected = [
        ("林远、周宁、程海、夏安[2010]", vec![1]),
        ("林远、周宁、程海、夏安[2010]", vec![1]),
        ("林远、周宁、程海等人（2010，第 7 页）", vec![1]),
        ("Hayes, Cole, Jensen, and West (2011, p. 19)", vec![4]),
        ("Hayes, Cole, et al. ［2011］", vec![4]),
        ("Hayes,Cole,and West [2011]", vec![4]),
        ("林远、周宁、程海、史谦〔2013：8〕", vec![]),
        ("Hayes, Cole, et al. (2015, pp. 2–3)", vec![]),
    ];
    assert_eq!(snippets(&r), expected);
    assert_eq!(report_snippets(&r), expected[..6]);
    assert!(r.citations.is_empty());
    assert_eq!(r.stats().cited, 0);
}

#[test]
fn separate_year_brackets_inside_a_group_belong_to_the_reader_only() {
    for parts in [
        [
            "林远，2010",
            "Hayes, Cole, Jensen, and West〔2011:17–19〕",
            "夏安，2012",
        ],
        [
            "Hayes, Cole, Jensen, and West〔2011:17–19〕",
            "林远，2010",
            "夏安，2012",
        ],
        [
            "林远，2010",
            "夏安，2012",
            "Hayes, Cole, Jensen, and West〔2011:17–19〕",
        ],
    ] {
        let r = byline_fixture(&paragraph(&format!("参见（{}）。", parts.join("；"))));
        assert_eq!(
            (r.citations.len(), r.stats().matched, r.stats().cited),
            (2, 2, 2)
        );
        assert_eq!(r.references[0].used_by, [1]);
        assert_eq!(r.references[6].used_by, [2]);
        assert_eq!(
            snippets(&r),
            [("Hayes, Cole, Jensen, and West〔2011:17–19〕", vec![4])]
        );
        assert!(report_snippets(&r).is_empty());
    }
}

#[test]
fn long_reader_byline_keeps_both_same_year_candidates_in_document_order() {
    let list = format!("林远、{}程海、夏安", "周宁、".repeat(45));
    let mention = format!("{list}[2010]");
    let xml = [
        &format!("参考{mention}。"),
        "参考文献",
        &format!("{list}，2010，《甲》。"),
        "程海、夏安，2010，《乙》。",
        "林远、周宁，2010，《丙》。",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&xml), &CheckOptions::default());
    assert_eq!(snippets(&r), [(mention.as_str(), vec![1, 3])]);
    assert_eq!(report_snippets(&r), snippets(&r));
    assert!(r.citations.is_empty());
}

#[test]
fn a_field_on_the_first_author_precludes_an_extra_report_for_the_last_name() {
    let xml = format!(
        "<w:p>{}<w:r><w:t>、周宁、程海、夏安[2010]。</w:t></w:r></w:p>",
        word_field(ZOTERO, "林远")
    );
    let r = byline_fixture(&xml);
    assert!(report_snippets(&r).is_empty());
}

#[test]
fn bracketed_years_keep_neighbours_and_require_their_own_closing_bracket() {
    for (open, close) in [("[", "]"), ("［", "］"), ("【", "】"), ("〔", "〕")] {
        let name = format!("林远、周宁、程海、夏安{open}2010{close}");
        let r = byline_fixture(&paragraph(&format!(
            "（夏安，2012；{name}；West, 2011, p. 2）。"
        )));
        assert_eq!((r.citations.len(), r.stats().matched), (2, 2));
        assert_eq!(snippets(&r), [(name.as_str(), vec![1])]);
        assert_eq!(
            report_snippets(&r).len(),
            usize::from(matches!(open, "[" | "［"))
        );
    }
    let r = byline_fixture(&paragraph("（林远〔2010；夏安，2012；林远【2010〕）。"));
    assert_eq!((r.citations.len(), r.stats().matched), (1, 1));
    assert!(snippets(&r).is_empty());
    assert!(report_snippets(&r).is_empty());
}

#[test]
fn full_width_lists_do_not_link_to_a_reference_for_the_last_author() {
    let xml = [
        "Hayes，Cole，Jensen，and West（2011）。",
        "Hayes, Cole, Jensen ＆ West (2011).",
        "See Hayes，Cole，et al. （2011）。",
        "Hayes ＆ West (2011).",
        "Hayes，Cole,and West（2011）。",
        "Hayes，Cole，Jensen，and West［2011］。",
        "Hayes，Cole，et al. ［2011］。",
        "Hayes，Cole，Jensen ＆ West （2011，p. 7）。",
    ]
    .map(paragraph)
    .concat();
    let r = byline_fixture(&xml);
    assert_eq!(r.references[3].used_by, [1, 2, 3]);
    assert!(r.references[4..]
        .iter()
        .all(|entry| entry.used_by.is_empty()));
    assert_eq!(
        (r.citations.len(), r.stats().matched, r.stats().cited),
        (5, 3, 1)
    );
    for (i, c) in r.citations.iter().enumerate() {
        assert_eq!(c.authors[0], "hayes");
        let (a, b) = c.span.unwrap();
        assert_eq!(
            &c.paragraph.text[a..b],
            c.paragraph
                .text
                .trim_start_matches("See ")
                .trim_end_matches(['。', '.'])
        );
        if i >= 3 {
            assert!(c.matched_reference_ids.is_empty());
            assert_eq!(c.candidate_reference_ids, [4]);
        }
    }
    let expected = [
        ("Hayes，Cole，Jensen，and West［2011］", vec![4]),
        ("Hayes，Cole，et al. ［2011］", vec![4]),
        ("Hayes，Cole，Jensen ＆ West （2011，p. 7）", vec![4]),
    ];
    assert_eq!(snippets(&r), expected);
    assert_eq!(report_snippets(&r), expected);
}

#[test]
fn a_bracketed_hint_does_not_hide_a_following_normal_byline() {
    for (year, ids) in [
        ("[2010]", vec![1]),
        ("〔2010：10〕", vec![1]),
        ("〔2010，12–15〕", vec![1]),
        ("【2010，第 8 页】", vec![1]),
        ("［2010a］", vec![]),
    ] {
        let name = format!("林远、周宁、程海、夏安{year}");
        let r = byline_fixture(&paragraph(&format!("（夏安，2012，{name}，West，2011）。")));
        assert_eq!((r.citations.len(), r.stats().matched), (2, 2), "{name}");
        assert_eq!(r.references[6].used_by, [1]);
        assert_eq!(r.references[4].used_by, [2]);
        assert_eq!(snippets(&r), [(name.as_str(), ids)]);
    }
}

#[test]
fn a_report_title_keeps_internal_semicolons_in_both_review_views() {
    let text = "《2018虚构的模型；云层报告》（2022）";
    let r = byline_fixture(&paragraph(&format!("据{text}说明。")));
    assert_eq!(snippets(&r), [(text, vec![])]);
    assert_eq!(report_snippets(&r), snippets(&r));
    assert!(r.citations.is_empty());
}

#[test]
fn compact_ampersands_and_explicit_omissions_keep_the_first_surname() {
    for (name, len, short) in [
        ("Hayes,Cole,Jensen&West", 4, false),
        ("Hayes，Cole，Jensen＆West", 4, false),
        ("Hayes, Cole, Jensen, & West", 4, false),
        ("Hayes, Cole, Jensen et al.", 3, true),
        ("Hayes，Cole，Jensen et al.", 3, true),
        ("Hayes, Cole, Jensen, et al.", 3, true),
        ("Hayes, Cole and Jensen et al.", 3, true),
    ] {
        let hint = format!("{name} [2011]");
        let pages = format!("{name} （2011，p. 7）");
        let xml = [
            format!("See {name}（2011）。"),
            format!("（{name}, 2011）。"),
            format!("{hint}."),
            format!("{pages}."),
        ]
        .map(|s| paragraph(&s.replace('&', "&amp;")))
        .concat();
        let r = byline_fixture(&xml);
        assert_eq!(r.references[3].used_by, [1, 2], "{name}");
        assert!(r.references[4..]
            .iter()
            .all(|entry| entry.used_by.is_empty()));
        for c in &r.citations {
            assert_eq!(c.authors.len(), len, "{name}");
            assert_eq!(c.et_al, short);
            assert_eq!(c.authors[0], "hayes");
        }
        let expected = [(hint.as_str(), vec![4]), (pages.as_str(), vec![4])];
        assert_eq!(snippets(&r), expected, "{name}");
        assert_eq!(report_snippets(&r), expected, "{name}");
    }
}

#[test]
fn an_introductory_adverb_or_a_surname_ending_in_and_is_not_a_list() {
    let xml = [
        "Moreover, Hayes et al. (2011).",
        "Moreover, Hayes et al. [2011].",
        "Hayes, Cole, Roland West (2011).",
    ]
    .map(paragraph)
    .concat();
    let r = byline_fixture(&xml);
    assert_eq!(r.citations[0].authors, ["hayes"]);
    assert_eq!(r.citations[0].matched_reference_ids, [4]);
    assert_eq!(snippets(&r), [("Hayes et al. [2011]", vec![4])]);
    assert_eq!(r.citations[1].authors, ["rolandwest"]);
    assert!(r.citations[1].matched_reference_ids.is_empty());
}

#[test]
fn compare_normalized_report_titles_but_keep_original_text_and_unused_entries() {
    let mentions = [
        "《2019；模型研究报告》（2021）",
        "《2019;模型研究报告》（2021）",
        "《模型：Ａ组　　年度报告》（2022）",
        "《2019；模型研究报告》（2023）",
        "《其他模型研究报告》（2021）",
    ];
    let xml = mentions
        .into_iter()
        .chain([
            "参考文献",
            "陆春，2021，《2019；模型研究报告》。",
            "杜林，2022，模型:A组 年度报告。",
            "沈星，2022，《2019；模型研究报告》。",
            "林远，2021，《2019；模型交流报告》。",
        ])
        .map(paragraph)
        .collect::<String>();
    let (r, _) = check_fixture(&mini_docx(&xml), &CheckOptions::default());
    assert_eq!(r.references.len(), 4);
    let expected = [
        (mentions[0], vec![1]),
        (mentions[1], vec![1]),
        (mentions[2], vec![2]),
        (mentions[3], vec![]),
        (mentions[4], vec![]),
    ];
    assert_eq!(snippets(&r), expected);
    assert_eq!(report_snippets(&r), expected);
    assert!(r.references.iter().all(|entry| entry.used_by.is_empty()));
    assert_eq!(
        (r.citations.len(), r.stats().matched, r.stats().cited),
        (0, 0, 0)
    );
}

#[test]
fn a_report_candidate_needs_a_whole_title_in_both_views() {
    let mentions = [
        "《经济波动报告》（2021）",
        "《全球经济波动报告》（2021）",
        "《波动报告》（2021）",
        "《经济波动报告》（2022）",
        "《经济波动报告》（2023）",
        "《城乡服务报告》（2024）",
    ];
    let xml = mentions
        .into_iter()
        .chain([
            "参考文献",
            "杜华，2021，《全球经济波动报告》。",
            "叶华，2021，《经济波动报告》。",
            "夏莺，2021，《经济波动报告附录》。",
            "柳叶，2021，《经济波动报告》解读。",
            "程海，2021，经济波动报告。",
            "郑林，2021，《季度，经济波动报告，解读》。",
            "肖海，2021，《季度，“经济波动报告”，解读》。",
            "陆春，2022，全球经济波动报告。",
            "汪雨，2022，“经济波动报告”。",
            "高宁，2022，\"经济波动报告\"。",
            "齐岚，2023，《全球经济波动报告》。",
            "姜宁. 城乡服务报告[R]. 云城: 示例机构, 2024.",
            "章青. 《城乡服务报告》[R/OL]. 云城: 示例机构, 2024.",
            "周平，2024，城乡服务报告存档，《城乡服务报告》。",
            "罗春，2024 《城乡服务报告》。",
            "申涛，2024 城乡服务报告。",
            "赵瑜. 《城乡服务报告》（2024）。",
            "卓林. 《城乡服务报告》 2024。",
            "石林，2024，样本2024城乡服务报告。",
            "林宏，2024，城乡服务报告2024版。",
            "安夏，2024，全球（东亚）城乡服务报告。",
            "丁华，2024，（修订版）城乡服务报告。",
            "齐林，2024，全球（2018）城乡服务报告。",
            "陶青（ 2024 ）《城乡服务报告》。",
            "许杰，2024，全球（2024）城乡服务报告。",
            "董明，2024，样本 2024 城乡服务报告。",
            "卫华（2024）城乡服务报告。",
        ])
        .map(paragraph)
        .collect::<String>();
    let (r, _) = check_fixture(&mini_docx(&xml), &CheckOptions::default());
    assert_eq!(r.references.len(), 27);
    let expected = [
        (mentions[0], vec![2, 5]),
        (mentions[1], vec![1]),
        (mentions[2], vec![]),
        (mentions[3], vec![9, 10]),
        (mentions[4], vec![]),
        (mentions[5], vec![12, 13, 14, 15, 16, 17, 18, 24, 27]),
    ];
    assert_eq!(snippets(&r), expected);
    assert_eq!(report_snippets(&r), expected);
    assert!(r.references.iter().all(|entry| entry.used_by.is_empty()));
    assert_eq!(
        (r.citations.len(), r.stats().matched, r.stats().cited),
        (0, 0, 0)
    );
}
