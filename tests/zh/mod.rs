//! 由固定版本八种中文样式的中文布局经 Pandoc 3.8.3 排版，作者与篇名均为虚构。
use super::*;
use citemate::CslMode;

const JOURNALS: [(&str, &str, &str); 8] = [
    (
        "金融研究",
        "（张三,2021）",
        "[1] 张三，2021，《市场定价》，《示例学报》第3期，第42~58页。",
    ),
    (
        "管理世界",
        "（张三,2021）",
        "（1）张三：《市场定价》，《示例学报》，2021年第3期。",
    ),
    (
        "经济研究",
        "（张三,2021）",
        "张三，2021：《市场定价》，《示例学报》第3期。",
    ),
    (
        "会计研究",
        "(张三, 2021)",
        "张三. 2021. 市场定价. 示例学报, 3: 42~58.",
    ),
    (
        "经济学（季刊）",
        "（张三,2021）",
        "[1] 张三，“市场定价”，《示例学报》，2021年第3期，第42－58页。",
    ),
    (
        "中国工业经济",
        "（张三,2021）",
        "[1] 张三. 市场定价[J]. 示例学报, 2021, 16(3):42-58.",
    ),
    (
        "世界经济",
        "（张三,2021）",
        "张三（2021）：《市场定价》，《示例学报》第3期。",
    ),
    (
        "财经研究",
        "（张三,2021）",
        "[1]张三. 市场定价[J]. 示例学报, 2021, 16(3): 42-58.",
    ),
];

fn run(citation: &str, entries: &[&str], mode: CslMode) -> CheckResult {
    check_entries(citation, entries, mode, false)
}

fn check_entries(
    citation: &str,
    entries: &[&str],
    mode: CslMode,
    format_references: bool,
) -> CheckResult {
    let mut body = paragraph(citation) + &paragraph("参考文献");
    for entry in entries {
        body.push_str(&paragraph(entry));
    }
    let bytes = mini_docx(&body);
    let (r, p) = check_fixture(
        &bytes,
        &CheckOptions {
            csl: mode,
            format_references,
            ..Default::default()
        },
    );
    assert_eq!(std::fs::read(p).unwrap(), bytes);
    r
}

#[test]
fn citation_suggestions_combine_changes_within_each_original_span() {
    let entries = [
        "林远、周宁，2024：《甲》，《示例学报》第2期。",
        "李明，2022：《乙》，《示例学报》第3期。",
    ];
    let mode = CslMode::parse("管理世界").unwrap();
    let source = "如（林远和周宁, 2024；李明，2022）。林远与周宁（2024）也有讨论。";
    let r = run(source, &entries, mode.clone());
    let mut revised = source.to_owned();
    let rows: Vec<_> = r
        .rows
        .iter()
        .filter(|row| row.status == "CSL 格式")
        .collect();
    assert_eq!(rows.len(), 2);
    for row in rows.iter().rev() {
        let cite = &r.citations[row.citation_id.unwrap() - 1];
        let (start, end) = cite.span.unwrap();
        let suggested = row.citation_suggestion.as_deref().unwrap();
        revised.replace_range(start..end, suggested);
    }
    assert_eq!(
        revised,
        "如（林远、周宁，2024；李明，2022）。林远、周宁（2024）也有讨论。"
    );
    assert_eq!(r.citations[0].paragraph.text, source);
    let after = run(&revised, &entries, mode);
    assert_eq!(count_status(&after.rows, "诊断", "CSL 格式"), 0);
    assert_eq!(r.stats().matched, after.stats().matched);
}

#[test]
fn citation_suggestions_preserve_names_years_and_ambiguity() {
    for (journal, citation, entry, expected) in [
        (
            "管理世界",
            "（林远和周宁（2024），第35页）",
            "林远、周宁，2024：《甲》，《示例学报》第2期。",
            Some("林远、周宁（2024），第35页"),
        ),
        (
            "管理世界",
            "（林远，周宁, 2024）",
            "林远、周宁，2024：《甲》，《示例学报》第2期。",
            Some("林远、周宁，2024"),
        ),
        (
            "管理世界",
            "（林远和周宁,2024）",
            "林远、周宁，2024：《甲》，《示例学报》第2期。",
            Some("林远、周宁，2024"),
        ),
        (
            "管理世界",
            "(Hill et al., 2024)",
            "Hill, K., Smith, J., &amp; Young, L. (2024). Evidence. Journal, 1, 12-34.",
            Some("Hill et al.，2024"),
        ),
        (
            "经济研究",
            "（林远、周宁, 2024a）",
            "林远、周宁，2024a：《甲》，《示例学报》第2期。",
            Some("林远和周宁，2024a"),
        ),
        (
            "管理世界",
            "（林远, 2021a）",
            "林远，2021a：《甲》，《示例学报》第2期。",
            Some("林远，2021a"),
        ),
        (
            "管理世界",
            "（林远等, 2024）",
            "林远、周宁，2024：《甲》，《示例学报》第2期。",
            None,
        ),
        (
            "apa",
            "(Smith and Jones,2024)",
            "Smith, K., &amp; Jones, J. (2024). Evidence. Journal, 1, 12-34.",
            Some("Smith & Jones, 2024"),
        ),
        (
            "ieee",
            "如[1,2]。",
            "[1] 林远. 市场研究[J]. 示例学报, 2024, 18(2): 1-4.",
            Some("[1], [2]"),
        ),
    ] {
        let r = run(citation, &[entry], CslMode::parse(journal).unwrap());
        let row = r.rows.iter().find(|row| row.status == "CSL 格式").unwrap();
        assert_eq!(
            row.citation_suggestion.as_deref(),
            expected,
            "{citation} {}",
            row.message
        );
    }
}

#[test]
fn optional_doi_changes_only_the_matching_language_in_a_bilingual_journal() {
    let entries = [
        "刘涛. 样本边界[J]. 示例学报, 2015, 16(1):23-30. DOI:10.1234/cn.",
        "林远. 另一组数据[J]. 示例学报, 2016, 17(2):35-39.",
        "Marlow, J. (2021). Market tests. Journal of Examples, 8(2), 12–15. https://doi.org/10.1234/en",
        "Reed, S. (2020). A control. Journal of Examples, 5(1), 7–11.",
    ];
    let mut result = check_entries(
        "见（刘涛，2015；林远，2016）和 (Marlow, 2021; Reed, 2020)。",
        &entries,
        CslMode::parse("zh:国际新闻界").unwrap(),
        true,
    );
    for append in [false, true, false] {
        result.set_optional_doi(append);
        let records = &result.bibliography;
        assert_eq!(records.len(), 4);
        for (index, r) in records.iter().enumerate() {
            assert_eq!(r.doi_required, Some(index >= 2));
            assert_eq!(r.missing_required_doi(), index == 3);
        }
        let text = |n: usize| {
            &records[n]
                .suggestion
                .as_ref()
                .unwrap()
                .as_ref()
                .unwrap()
                .text
        };
        assert_eq!(text(0).contains("10.1234/cn"), append);
        assert!(!text(1).contains("10.1234/"));
        assert_eq!(text(2).matches("https://doi.org/10.1234/en").count(), 1);
        assert!(records[3].suggestion.as_ref().unwrap().is_err());
    }
}

#[test]
fn journal_suggestions_render_the_papers_own_fields() {
    let raw = "林远, 周宁. 市场流动性与资产定价[J]. 示例学报, 2023, 18(4):35-52.";
    for (journal, expected) in [
        (
            "经济研究",
            "林远、周宁，2023：《市场流动性与资产定价》，《示例学报》第4期。",
        ),
        (
            "管理世界",
            "（1）林远、周宁：《市场流动性与资产定价》，《示例学报》，2023年第4期。",
        ),
    ] {
        let result = check_entries(
            "（林远和周宁，2023）",
            &[raw],
            CslMode::parse(journal).unwrap(),
            true,
        );
        let b = &result.bibliography[0];
        assert_eq!(b.raw, raw);
        assert_eq!(
            b.suggestion.as_ref().unwrap().as_ref().unwrap().text,
            expected
        );
    }
    for mode in [CslMode::Off, CslMode::Recommend] {
        let result = check_entries("（林远和周宁，2023）", &[raw], mode, true);
        assert!(result.bibliography[0].suggestion.is_none());
    }
}

#[test]
fn suggestions_keep_the_complete_byline_and_use_the_publication_year() {
    let raw = "[1] Shi Y., Chen S., Liu R. Liquidity during the crash in 2015[J]. Example Journal, 2022, 108: 105771.";
    let r = check_entries("[1]", &[raw], CslMode::parse("zh:管理世界").unwrap(), true);
    let b = &r.bibliography[0];
    assert_eq!(
        b.title.as_deref(),
        Some("Liquidity during the crash in 2015")
    );
    assert_eq!(b.year.as_deref(), Some("2022"));
    let formatted = &b.suggestion.as_ref().unwrap().as_ref().unwrap().text;
    for field in ["Shi", "Chen", "Liu", "2022", "2015", "108", "105771"] {
        assert!(formatted.contains(field), "{formatted}");
    }
    let r = check_entries(
        "（李宁等，2020）",
        &["李宁等，2020：《市场定价》，《示例学报》第4期。"],
        CslMode::parse("经济研究").unwrap(),
        true,
    );
    let rec = &r.bibliography[0];
    assert_eq!(rec.title.as_deref(), Some("市场定价"));
    assert!(rec
        .suggestion
        .as_ref()
        .unwrap()
        .as_ref()
        .unwrap_err()
        .contains("作者"));
}

#[test]
fn suggestions_use_numeric_citation_order_and_honor_local_files() {
    let entries = [
        "[1] 何晴. 交易风险[J]. 示例学报, 2022, 19(3): 21-32.",
        "[2] 林远. 信息传递[J]. 示例学报, 2021, 17(2): 42-58.",
    ];
    let mode = CslMode::File(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets/csl/china-national-standard-gb-t-7714-2015-numeric.csl"),
    );
    let original = run("先见[2]，再见[1]。", &entries, mode.clone());
    let incomplete = check_entries("先见[2]，再见[1]。", &entries, mode.clone(), true);
    assert_eq!(incomplete.rows.len(), original.rows.len());
    for b in &incomplete.bibliography {
        assert_eq!(b.doi_required, Some(true));
        assert!(b
            .suggestion
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap_err()
            .contains("DOI"));
    }
    let complete = [
        format!("{} DOI:10.1234/risk.", entries[0]),
        format!("{} DOI:10.1234/info.", entries[1]),
    ];
    let entries = complete.each_ref().map(String::as_str);
    let original = run("先见[2]，再见[1]。", &entries, mode.clone());
    let r = check_entries("先见[2]，再见[1]。", &entries, mode, true);
    assert_eq!(r.references[0].used_by, original.references[0].used_by);
    assert_eq!(r.rows.len(), original.rows.len());
    for (rec, label) in r.bibliography.iter().zip(["[2]", "[1]"]) {
        let s = &rec.suggestion.as_ref().unwrap().as_ref().unwrap().text;
        assert!(s.starts_with(label), "{s}");
        assert!(s.contains(rec.title.as_ref().unwrap()));
        assert!(s.contains(rec.doi.as_ref().unwrap()));
    }
}

#[test]
fn english_suggestions_survive_sorting_and_preserve_initials_and_accents() {
    let r = check_entries(
        "(Zhou, 2022; André, 2020)",
        &[
            "Zhou, J. K. (2022). Return and risk. Finance Journal, 12(3), 18-35. DOI:10.1234/return.",
            "André, É., &amp; Long, M. (2020). Some evidence. Test Journal, 1(2), 35-42. https://doi.org/10.1234/demo.",
            "Chen, H. (2019).",
        ],
        CslMode::parse("apa").unwrap(),
        true,
    );
    let entry = |i: usize| {
        r.bibliography[i]
            .suggestion
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
    };
    assert!(
        entry(0)
            .text
            .starts_with("Zhou, J. K. (2022). Return and risk."),
        "{:?}",
        entry(0)
    );
    assert!(!entry(0).italics.is_empty());
    assert!(entry(0).text.contains("https://doi.org/10.1234/return"));
    assert!(
        entry(1).text.contains("André, É., & Long, M."),
        "{:?}",
        entry(1)
    );
    assert!(entry(1).text.contains("10.1234/demo"));
    assert!(r.bibliography[2]
        .suggestion
        .as_ref()
        .unwrap()
        .as_ref()
        .unwrap_err()
        .contains("题名"));
}

#[test]
fn eight_journal_sources_and_deliberate_citation_errors() {
    for (journal, citation, entry) in JOURNALS {
        for (s, n) in [
            (citation.to_owned(), 0),
            (citation.replace(", ", " ").replace(',', " "), 1),
        ] {
            let r = run(&s, &[entry], CslMode::parse(journal).unwrap());
            assert_eq!((r.citations.len(), r.references.len()), (1, 1), "{journal}");
            assert_eq!(
                count_status(&r.rows, "诊断", "CSL 格式"),
                n,
                "{journal} {s}"
            );
        }
    }
}

#[test]
fn mixed_types_bilingual_and_year_conflict_keep_separate_outcomes() {
    let entries = [
        "张三. 市场定价[M]. 北京: 示例出版社, 2020.",
        "李四. 公司治理[D]. 上海: 示例大学, 2021.",
        "王五. 金融市场报告[R]. 北京: 示例机构, 2022.",
        "Smith, J. (2019). Asset pricing. Journal of Examples, 12(3), 42–58.",
    ];
    let r = run(
        "（张三，2020；李四，2021；王五，2023；Smith, 2019）",
        &entries,
        CslMode::Off,
    );
    assert_eq!(r.references.len(), 4);
    assert_eq!(r.stats().matched, 3);
    assert_eq!(r.stats().missing, 1);
    assert_eq!(r.citations[2].candidate_reference_ids, vec![3]);
    assert!(r.references[2].used_by.is_empty());
}

#[test]
fn parse_real_chinese_journal_layouts_without_losing_punctuation() {
    for (journal, citation, entry) in JOURNALS {
        let r = run(citation, &[entry], CslMode::Off);
        let rec = &r.bibliography[0];
        assert_eq!(rec.raw, entry, "{journal}");
        assert_eq!(rec.title.as_deref(), Some("市场定价"), "{journal}");
        assert_eq!(rec.container.as_deref(), Some("示例学报"), "{journal}");
        assert_eq!(rec.issue.as_deref(), Some("3"), "{journal}");
        assert_eq!(r.stats().matched, 1, "{journal} {:?}", r.references);
    }
}

#[test]
fn csl_json_fields_and_suspicious_continuations() {
    let r = run(
        "（张三，2021）",
        &[
            "[1] 张三. 市场定价[J]. 示例学报, 2021, 16(3): 42-58. https://doi.org/10.1234/demo.",
            "李四. 遗漏年份的文献[J]. 学刊.",
        ],
        CslMode::Off,
    );
    let rec = &r.bibliography[0];
    assert_eq!(rec.doi.as_deref(), Some("10.1234/demo"));
    assert_eq!(rec.volume.as_deref(), Some("16"));
    assert_eq!(rec.pages.as_deref(), Some("42-58"));
    assert_eq!(rec.csl_json()["issued"]["date-parts"][0][0], 2021);
    assert_eq!(count_status(&r.rows, "诊断", "疑似漏识别"), 1);
    let r = run(
        "（张三，2021）",
        &["张三. 市场定价[J]. 示例学报, 2021,", "16(3): 42-58."],
        CslMode::Off,
    );
    assert_eq!(count_status(&r.rows, "诊断", "疑似漏识别"), 0);
    let r = run(
        "（张三，2021）",
        &["张三、李四", "（2021）：《两段文献》，《示例学报》第3期。"],
        CslMode::Off,
    );
    assert!(r
        .rows
        .iter()
        .any(|row| row.status == "疑似漏识别" && row.message.contains("跨段")));
}

#[test]
fn bibliography_number_format_and_suffix_come_from_selected_style() {
    let r = run(
        "（张三,2021）",
        &["（1）张三，2021，《市场定价》，《示例学报》第3期，第42~58页."],
        CslMode::parse("金融研究").unwrap(),
    );
    assert_eq!(r.stats().matched, 1);
    let row = r.rows.iter().find(|row| row.status == "文末格式").unwrap();
    assert!(
        row.message.contains("[1]") && row.message.contains("句末"),
        "{}",
        row.message
    );
    assert_eq!(row.reference_id, "1");
    assert_eq!(row.paragraph_id, r.references[0].paragraph_ids[0]);
    assert!(!row.location.is_empty());
    for (journal, citation, entry) in JOURNALS {
        let r = run(citation, &[entry], CslMode::parse(journal).unwrap());
        assert!(
            r.rows.iter().all(|row| row.status != "文末格式"),
            "{journal} {:?}",
            r.rows
        );
    }
}

#[test]
fn export_scopes_keep_source_text_and_skip_clean_citations() {
    use citemate::{write_review_docx, CommentScope, HighlightPalette, ReviewOptions};
    let body = paragraph("（张三，2021；李四，2022）")
        + &paragraph("参考文献")
        + &paragraph("张三，《甲》，《学报》2021年第1期。")
        + &paragraph("李四，2021，《乙》，《学报》第1期。");
    let bytes = mini_docx(&body);
    let options = CheckOptions {
        csl: CslMode::parse("金融研究").unwrap(),
        ..Default::default()
    };
    let (r, src) = check_fixture(&bytes, &options);
    assert_eq!(r.stats().matched, 1);
    assert!(r.rows.iter().any(|r| r.status == "文末格式"));
    for scope in [CommentScope::Links, CommentScope::Format] {
        let path = src.with_extension(format!("{scope:?}.docx"));
        let summary = write_review_docx(
            &src,
            &path,
            &r,
            options.revision_view,
            HighlightPalette::default(),
            false,
            ReviewOptions {
                issues_only: true,
                comments: scope,
            },
        )
        .unwrap();
        assert_eq!((summary.highlighted, summary.skipped), (1, 0));
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let mut xml = String::new();
        zip.by_name("word/comments.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        assert_eq!(xml.contains("未被引用"), scope == CommentScope::Links);
        assert_eq!(xml.contains("文末格式"), scope == CommentScope::Format);
        assert_eq!(check_document(&path, &options).unwrap().stats(), r.stats());
    }
    assert_eq!(std::fs::read(src).unwrap(), bytes);
}

#[test]
fn infer_only_a_consistent_delimiter_for_incomplete_journal_entries() {
    let examples = [
        "Hill, T., 2018, New firms, Example Journal 12, 1–19.",
        "Lee, R., 2021, Labor flows, Regional Review 14, 6–30.",
        "Sun, P., 2022, Credit risk, Banking Letters 31(2).",
    ];
    let result = run("(Sun, 2022)", &examples, CslMode::Off);
    let third = &result.bibliography[2];
    assert_eq!(third.title.as_deref(), Some("Credit risk"));
    assert_eq!(third.container.as_deref(), Some("Banking Letters"));
    assert_eq!(third.volume.as_deref(), Some("31"));
    assert_eq!(third.issue.as_deref(), Some("2"));
    assert!(third.pages.is_none());
    let mixed = run(
        "(Sun, 2022)",
        &[
            examples[0],
            "Lee, R. (2021). Labor flows. Regional Review, 14, 6–30.",
            examples[2],
        ],
        CslMode::Off,
    );
    assert!(mixed.bibliography[2].container.is_none());
    assert_eq!(result.stats().matched, mixed.stats().matched);
}

#[test]
fn explicit_chinese_volume_and_issue_are_independent_of_the_year() {
    let r = run(
        "（李明，2021）",
        &["李明，2021，《产业转移》，《学报》第42卷第4期，第33—48页。"],
        CslMode::Off,
    );
    let article = &r.bibliography[0];
    assert_eq!(article.volume.as_deref(), Some("42"));
    assert_eq!(article.issue.as_deref(), Some("4"));
    assert_eq!(article.pages.as_deref(), Some("33—48"));
}

#[test]
fn year_inside_a_title_and_access_date_do_not_supply_missing_publication_year() {
    let r = run(
        "（李明，2019）",
        &["李明. 2019 年的回报[J/OL]. 示例学报, 12(3): 5-11 [2024-06-01]."],
        CslMode::Off,
    );
    assert!(r.bibliography[0].year.is_none());
    assert!(r.references[0].year.is_none());
    assert_eq!(r.stats().matched, 0);
}

#[test]
fn english_volume_directly_after_journal_preserves_question_marks() {
    let references = [
        "Smith, J. 2021. Is credit costly? Risk and Banking 22(3): 41-57. DOI: 10.1234/test.",
        "Lee, P. 2022. Asset pricing. Finance Review 16 (4):221-247.",
        "Jones, R. (2023). How much? A second question? Test Journal, 23(1), 1-42.",
    ];
    let r = run(
        "(Smith, 2021; Lee, 2022; Jones, 2023)",
        &references,
        CslMode::Recommend,
    );
    assert_eq!(r.stats().matched, 3);
    for (b, (name, journal)) in r.bibliography.iter().zip([
        ("Is credit costly?", "Risk and Banking"),
        ("Asset pricing", "Finance Review"),
        ("How much? A second question?", "Test Journal"),
    ]) {
        assert_eq!(b.title.as_deref(), Some(name));
        assert_eq!(b.container.as_deref(), Some(journal));
        assert!(b.volume.is_some() && b.issue.is_some() && b.pages.is_some());
    }
    assert!(!r.csl_summary().unwrap().contains("仅按正文"));
}

#[test]
fn every_finance_style_preserves_bilingual_links_and_disambiguation() {
    for (name, _, _) in JOURNALS {
        let b = [
            "张三，2021a：《甲文》，《示例学报》第1期。",
            "张三，2021b：《乙文》，《示例学报》第2期。",
            "李四. 公司治理[D]. 上海: 示例大学, 2020.",
            "王五. 市场报告[R]. 北京: 测试机构, 2019.",
            "Smith, J. (2018). Pricing. Finance Journal, 12(3), 42-58.",
            "赵六. 资金管理[M]. 北京: 示例出版社, 2017.",
        ];
        let r = run(
            "（张三，2021a；张三，2021b；李四，2020；王五，2019；Smith, 2018；赵六，2017）",
            &b,
            CslMode::parse(name).unwrap(),
        );
        assert_eq!(r.stats().matched, 6, "{name} {:?}", r.citations);
        for (i, c) in r.citations.iter().enumerate() {
            assert_eq!(c.matched_reference_ids, vec![i + 1]);
        }
    }
}

#[test]
fn expanded_chinese_catalog_checks_distinct_authors_years_and_ranges() {
    let cases: std::collections::BTreeMap<String, (u32, String)> =
        serde_json::from_str(include_str!("../../assets/csl/journals.json")).unwrap();
    assert_eq!(cases.len(), 24);
    for (journal, (_, entry)) in cases {
        let entry = entry
            .replace("张三", "李明")
            .replace("市场定价", "银行信用")
            .replace("示例学报", "测试月刊")
            .replace("2021", "2019")
            .replace("42", "61")
            .replace("58", "72");
        let s = citemate::csl_catalog().resolve(&journal).unwrap();
        let c = if s.family_label() == "数字编号" {
            "[1]"
        } else if journal == "会计研究" {
            "(李明, 2019)"
        } else {
            "（李明,2019）"
        };
        let r = check_entries(c, &[&entry], CslMode::Library(s), true);
        assert_eq!(r.stats().matched, 1, "{journal} {entry} {:?}", r.references);
        let b = &r.bibliography[0];
        assert_eq!(
            b.suggestion.as_ref().unwrap().as_ref().unwrap().text,
            entry,
            "{journal}"
        );
        assert_eq!(
            b.title.as_deref(),
            Some("银行信用"),
            "{journal} {entry} {:?}",
            b
        );
        assert_eq!(
            b.container.as_deref(),
            Some("测试月刊"),
            "{journal} {entry}"
        );
        assert_eq!(b.issue.as_deref(), Some("3"), "{journal} {entry}");
        assert!(
            r.rows.iter().all(|row| row.status != "文末格式"),
            "{journal} {entry} {:?}",
            r.rows
        );
        let wrong = entry
            .replace("银行信用", "《银行信用》")
            .replace("《《银行信用》》", "银行信用")
            .replace("“《银行信用》”", "《银行信用》");
        let r = run(c, &[&wrong], CslMode::Library(s));
        assert!(
            r.rows.iter().any(|row| row.status == "文末格式"),
            "{journal} {wrong}"
        );
    }
}

#[test]
fn explicit_word_format_and_doi_use_reachable_bibliography_macros() {
    let body = paragraph("(Smith, 2021)")
        + &paragraph("References")
        + r#"<w:p><w:pPr><w:ind w:hanging="0"/></w:pPr><w:r><w:t>Smith, J. (2021). Alpha. </w:t></w:r><w:r><w:rPr><w:i w:val="0"/></w:rPr><w:t>Journal of Examples</w:t></w:r><w:r><w:t>, 14(2), 11-18. doi:10.1234/demo</w:t></w:r></w:p>"#;
    let bytes = mini_docx(&body);
    let (_, source) = check_fixture(&bytes, &CheckOptions::default());
    let style = source.with_extension("csl");
    std::fs::write(&style,r#"<style xmlns="http://purl.org/net/xbiblio/csl" class="in-text"><info><title>Journal</title><category citation-format="author-date"/></info><macro name="source"><text variable="container-title" font-style="italic"/><text variable="DOI" prefix="https://doi.org/"/></macro><citation et-al-min="3" et-al-use-first="1"><layout><group delimiter=", "><names variable="author"><name/></names><date variable="issued"/></group></layout></citation><bibliography hanging-indent="true"><layout><text macro="source"/></layout></bibliography></style>"#).unwrap();
    let r = check_document(
        &source,
        &CheckOptions {
            csl: CslMode::File(style),
            ..Default::default()
        },
    )
    .unwrap();
    let row = r.rows.iter().find(|r| r.status == "文末格式").unwrap();
    for text in ["斜体", "悬挂缩进", "doi.org"] {
        assert!(row.message.contains(text), "{}", row.message);
    }
}

#[test]
fn word_comments_refresh_split_anchors_and_preserve_report() {
    use citemate::{write_review_docx, HighlightPalette};
    let body = paragraph("正文前缀（张三，2022）后缀")
        + &paragraph("参考文献")
        + &paragraph("张三，2021，《甲》，《学报》第1期。");
    let bytes = mini_docx(&body);
    let opts = CheckOptions::default();
    let (r, src) = check_fixture(&bytes, &opts);
    assert_eq!(r.stats().missing, 1);
    let mut input = src.clone();
    for round in 1..=2 {
        let path = src.with_extension(format!("comment-{round}.docx"));
        let info = write_review_docx(
            &input,
            &path,
            &r,
            opts.revision_view,
            HighlightPalette::default(),
            false,
            true,
        )
        .unwrap();
        assert_eq!((info.comments, info.comments_skipped), (2, 0));
        let mut archive = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        for (part, tag, number) in [
            ("word/document.xml", "commentReference", 2),
            ("word/document.xml", "commentRangeStart", 2),
            ("word/document.xml", "commentRangeEnd", 2),
            ("word/comments.xml", "comment", 2),
            ("word/_rels/document.xml.rels", "Relationship", 1),
            ("[Content_Types].xml", "Override", 1),
        ] {
            let mut xml = String::new();
            archive
                .by_name(part)
                .unwrap()
                .read_to_string(&mut xml)
                .unwrap();
            let doc = roxmltree::Document::parse(&xml).unwrap();
            let items: Vec<_> = doc
                .descendants()
                .filter(|n| n.has_tag_name(tag))
                .filter(|n| match tag {
                    "Relationship" => n.attribute("Target") == Some("comments.xml"),
                    "Override" => n.attribute("PartName") == Some("/word/comments.xml"),
                    _ => true,
                })
                .collect();
            assert_eq!(items.len(), number, "{part}");
            if tag == "commentReference" {
                let mark = doc
                    .descendants()
                    .find(|n| n.has_tag_name("commentRangeStart"))
                    .unwrap();
                let inside: String = mark
                    .next_siblings()
                    .take_while(|n| !n.has_tag_name("commentRangeEnd"))
                    .flat_map(|n| {
                        n.descendants()
                            .filter(|t| t.has_tag_name("t"))
                            .filter_map(|t| t.text())
                    })
                    .collect();
                assert_eq!(inside, "张三，2022");
            }
            if tag == "comment" {
                let w = doc.root_element().lookup_namespace_uri(Some("w")).unwrap();
                assert!(items
                    .iter()
                    .all(|n| n.attribute((w, "author")) == Some("引文助手")));
                assert!(xml.contains("候选 #1") && xml.contains("未被引用"));
                let ids: std::collections::HashSet<_> = items
                    .iter()
                    .map(|n| {
                        n.attribute((
                            "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
                            "id",
                        ))
                        .unwrap()
                    })
                    .collect();
                assert_eq!(ids.len(), number);
            }
        }
        assert_eq!(check_document(&path, &opts).unwrap().stats(), r.stats());
        input = path;
    }
    assert_eq!(std::fs::read(&src).unwrap(), bytes);
}

#[test]
fn chinese_title_before_quoted_journal() {
    let r = run(
        "（张三，2021）",
        &["张三，2021，市场定价，《示例学报》，3：42-58。"],
        CslMode::Off,
    );
    let rec = &r.bibliography[0];
    assert_eq!(rec.title.as_deref(), Some("市场定价"));
    assert_eq!(rec.container.as_deref(), Some("示例学报"));
}

#[test]
fn weighted_recommendations_distinguish_all_eight_in_the_shortlist() {
    let library = citemate::csl_catalog();
    for (journal, citation, entry) in JOURNALS {
        let next = entry
            .replacen('1', "2", usize::from(entry.starts_with(['[', '（'])))
            .replace("2021", "2022")
            .replace("张三", "李四")
            .replace("市场定价", "风险度量");
        let body = format!(
            "{citation}。{}",
            citation.replace("张三", "李四").replace("2021", "2022")
        );
        let r = run(&body, &[entry, &next], CslMode::Recommend);
        assert_eq!(r.stats().matched, 2, "{journal}");
        let rank = r.csl_ranking.unwrap();
        let mut choices: Vec<_> = JOURNALS
            .iter()
            .map(|(name, _, _)| library.resolve(name).unwrap())
            .collect();
        rank.sort(&mut choices);
        assert_eq!(
            choices[0].title,
            journal,
            "{journal} {}",
            rank.details(choices[0])
        );
        assert_eq!(rank.percent(choices[0]), Some(100.0));
        assert!(rank.percent(choices[1]).unwrap() < 100.);
        assert!(!rank.details(choices[0]).contains("文末 —"));
        assert!(rank.example(choices[1]).is_some());
    }
}

#[test]
fn finance_journals_distinguish_same_citation_using_bibliography() {
    for (name, _, entry) in JOURNALS {
        for (target, citation, _) in JOURNALS {
            let r = run(citation, &[entry], CslMode::parse(target).unwrap());
            let differs = r.rows.iter().any(|row| row.status == "文末格式");
            assert_eq!(differs, target != name, "{name} -> {target} {entry}");
            assert_eq!(r.stats().matched, 1);
        }
    }
}

#[test]
fn point_out_specific_journal_errors() {
    for (journal, entry, detail) in [
        (
            "金融研究",
            "[1] 张三，《市场定价》，《示例学报》，2021年第3期，第42~58页。",
            "年份",
        ),
        (
            "中国工业经济",
            "[1] 张三. 市场定价[J]. 示例学报, 2021, 16(3): 42-58.",
            "空格",
        ),
        (
            "世界经济",
            "张三，2021：《市场定价》，《示例学报》第3期。",
            "圆括号",
        ),
        (
            "管理世界",
            "（1）张三：“市场定价”，《示例学报》，2021年第3期。",
            "书名号",
        ),
        (
            "经济学（季刊）",
            "[1] 张三，“市场定价”，《示例学报》，2021年第3期，第42~58页。",
            "页码",
        ),
    ] {
        let r = run("（张三,2021）", &[entry], CslMode::parse(journal).unwrap());
        assert!(
            r.rows
                .iter()
                .any(|row| row.status == "文末格式" && row.message.contains(detail)),
            "{journal} {:?}",
            r.rows
        );
    }
}
