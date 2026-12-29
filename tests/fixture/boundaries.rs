//! 只有明确署名、题名或紧随的出版年支持新条目。原段落仍用于定位和高亮。
use super::{check_fixture, mini_docx, paragraph, CheckOptions, CheckResult};
use citemate::{AuditKind, CitationStyle, ReferenceStatus};

fn check(lines: &[&str], citation_style: CitationStyle) -> CheckResult {
    let body = lines.iter().map(|line| paragraph(line)).collect::<String>();
    check_fixture(
        &mini_docx(&body),
        &CheckOptions {
            citation_style,
            ..CheckOptions::default()
        },
    )
    .0
}

#[test]
fn late_publication_year_keeps_a_long_reference_separate_from_its_neighbors() {
    for title in [
        "文".repeat(360),
        "文".repeat(390),
        "文".repeat(490),
        format!("2008年{}", "文".repeat(490)),
    ] {
        let long = format!("林远. {title}[J]. 馆务札记, 2020a, 5(3): 21-26.");
        let body = [
            "核查（周宁，2021；林远，2020；林远，2020a）。",
            "参考文献",
            "周宁. 按周汇总借阅量[J]. 阅读观察, 2021, 6(2): 12-18.",
            long.as_str(),
            "林远. 夜间还书的多次登记[J]. 阅读观察, 2020b,",
            "7(1): 35-39.",
        ]
        .map(paragraph)
        .concat();
        let (r, path) = check_fixture(&mini_docx(&body), &CheckOptions::default());
        assert_eq!(r.references.len(), 3, "题名长度 {}", title.chars().count());
        assert_eq!(r.references[0].year.as_deref(), Some("2021"));
        assert_eq!(r.references[0].paragraph_ids, ["段落 3"]);
        assert_eq!(r.references[0].used_by, [1]);
        assert_eq!(r.references[1].text, long);
        assert_eq!(r.references[1].year.as_deref(), Some("2020a"));
        assert_eq!(r.references[1].paragraph_ids, ["段落 4"]);
        assert_eq!(r.references[1].used_by, [3]);
        assert_eq!(r.references[2].paragraph_ids, ["段落 5", "段落 6"]);
        assert!(r.references[2].used_by.is_empty());
        let c = &r.citations[1];
        assert_eq!(c.status, citemate::CitationStatus::Ambiguous);
        assert!(c.matched_reference_ids.is_empty());
        assert_eq!(c.candidate_reference_ids, [2, 3]);
        let report = path.with_extension("csv");
        citemate::write_report(&r.rows, &report, &path, false).unwrap();
        let mut csv = csv::Reader::from_path(report).unwrap();
        let row = csv
            .records()
            .map(Result::unwrap)
            .find(|row| &row[2] == "歧义")
            .unwrap();
        assert_eq!(row.len(), 13);
        assert_eq!(row[5].split(" | ").count(), 2);
        assert!(row[5].contains(&long) && row[5].contains("夜间还书的多次登记"));
    }
}

#[test]
fn a_late_year_in_a_summary_after_blank_paragraphs_does_not_extend_the_bibliography() {
    for repeats in [1, 34] {
        let summary = format!(
            "{}，调查截至2020年。",
            "本节逐日汇总各书屋的归还记录".repeat(repeats)
        );
        let r = check(
            &[
                "见（周宁和林远，2021）。",
                "参考文献",
                "周宁，林远. 借阅量[J]. 阅读观察, 2021, 6(2): 12-18.",
                "",
                "",
                &summary,
            ],
            CitationStyle::Auto,
        );
        assert_eq!(r.references.len(), 1);
        assert_eq!(r.references[0].paragraph_ids, ["段落 3"]);
        assert_eq!(r.references[0].authors, ["周宁", "林远"]);
        assert_eq!(r.references[0].used_by, [1]);
    }
}

#[test]
fn english_abstract_after_the_last_entry_stays_out_of_the_highlighted_reference() {
    for (first, last, title) in [
        (
            "林远（2020）",
            "林远. 海岛记录[J]. 阅读观察, 2020, 3: 1-9.",
            "Reading on the Islands",
        ),
        (
            "结果[2]",
            "[1] Lee P. A short note. Example, 2020: 1-9.",
            "Library Fees: A Survey",
        ),
        (
            "结果[2]",
            "[1] Lee P. A short note. Example, 2020: 1-9.",
            "",
        ),
    ] {
        for gap in ["", "<w:p/>"] {
            let xml = format!(
                "{}{gap}{}{}{}",
                [first, "参考文献", last].map(paragraph).concat(),
                paragraph(title),
                paragraph("Abstract:We compare results for 2021."),
                paragraph("Key words: books, travel"),
            );
            let options = CheckOptions::default();
            let (r, path) = check_fixture(&mini_docx(&xml), &options);
            assert_eq!(r.references.len(), 1);
            let item = &r.references[0];
            assert_eq!(item.text, last);
            assert_eq!(item.paragraph_ids, ["段落 3"]);
            let cited = item.number.is_none();
            assert_eq!(item.used_by.as_slice(), if cited { &[1][..] } else { &[] });
            let marked = path.with_extension("marked.docx");
            citemate::write_highlighted_docx(
                &path,
                &marked,
                &r.citations,
                &r.references,
                options.revision_view,
            )
            .unwrap();
            let xml = super::highlighted_document_xml(&marked);
            let doc = roxmltree::Document::parse(&xml).unwrap();
            let mut paragraphs = doc.descendants().filter(|p| p.has_tag_name("p")).skip(2);
            let shaded = |p: roxmltree::Node| p.descendants().any(|n| n.has_tag_name("shd"));
            assert_eq!(shaded(paragraphs.next().unwrap()), !cited);
            assert!(!paragraphs.any(shaded));
            let reread = citemate::check_document(&marked, &options).unwrap();
            assert_eq!(reread.references[0].text, last);
        }
    }
}

#[test]
fn an_abstract_label_alone_cannot_cut_off_the_bibliography() {
    let last = "Lee, P. (2020). Abstract: Keywords and Sources. Example, 14.";
    let other = "Cole, J. (2021). The second entry. Example, 16.";
    for tail in [
        vec!["Library Research", "Abstract: an annotation."],
        vec![
            "Library Research",
            "Abstract: an annotation.",
            "Keywords: book",
            other,
        ],
        vec!["Vol. 19, 11–22.", "Abstract: notes.", "Keywords: books."],
        vec!["Vol. 7, No. 5", "Abstract: notes.", "Keywords: books."],
        vec!["Book V", "Abstract: notes.", "Keywords: books."],
        vec![
            "Oxford University Press",
            "Abstract: notes.",
            "Keywords: books.",
        ],
        vec![
            "London: University of London Press",
            "Abstract: notes.",
            "Keywords: books.",
        ],
        vec![
            "New York: City Press",
            "Abstract: notes.",
            "Keywords: books.",
        ],
        vec![
            "https://example.org/data",
            "Abstract: notes.",
            "Keywords: books.",
        ],
    ] {
        let r = check(
            &[&["Lee (2020)", "References", last][..], &tail].concat(),
            CitationStyle::Auto,
        );
        assert!(r.references[0].text.contains(tail[0]), "{tail:?}");
        if tail.contains(&other) {
            assert_eq!(r.references[1].text, other);
        }
    }
    let parts = [
        "Lee (2020)",
        "References",
        last,
        "Field Notes",
        "Abstract: results",
        "Keywords: results",
    ];
    let custom = CheckOptions {
        reference_end_heading: Some("Abstract".into()),
        ..CheckOptions::default()
    };
    let (r, _) = check_fixture(&mini_docx(&parts.map(paragraph).concat()), &custom);
    assert!(r.references[0].text.ends_with("Field Notes"));
}

#[test]
fn numbered_abstract_and_keyword_titles_are_real_entries() {
    let r = check(
        &[
            "见[1, 2, 3]",
            "References",
            "1. Lee, J. (2021). Wharves.",
            "2. Abstract: A Short Note.",
            "3. Keywords: A Vocabulary.",
        ],
        CitationStyle::Auto,
    );
    assert_eq!(r.references.len(), 3);
    assert!(r
        .references
        .iter()
        .all(|entry| entry.used_by == [entry.entry_id]));
}

#[test]
fn word_numbering_on_either_label_keeps_the_entries_in_the_bibliography() {
    use super::{numbered_docx, numbered_paragraph};
    for (summary, keywords) in [(true, true), (true, false), (false, true)] {
        let both = summary && keywords;
        let line = |automatic: bool, text: &str| {
            if automatic {
                numbered_paragraph(text)
            } else {
                paragraph(text)
            }
        };
        let body = [
            paragraph(if both { "见[7, 8, 9]" } else { "见[7, 8]" }),
            paragraph("References"),
            numbered_paragraph("Lee, J. (2021). Wharves."),
            line(summary, "Abstract: A Short Note."),
            line(keywords, "Keywords: A Vocabulary."),
        ]
        .concat();
        let (r, _) = check_fixture(&numbered_docx(&body), &CheckOptions::default());
        assert_eq!(
            r.references.len(),
            if both { 3 } else { 2 },
            "{summary}/{keywords}"
        );
        assert!(r
            .references
            .iter()
            .all(|entry| entry.used_by == [entry.entry_id]));
        assert!(r
            .references
            .iter()
            .any(|entry| entry.text.contains("Abstract: A Short Note.")));
        assert!(r
            .references
            .last()
            .unwrap()
            .text
            .ends_with("Keywords: A Vocabulary."));
    }
}

#[test]
fn adjacent_year_belongs_only_to_the_immediately_preceding_byline() {
    for style in [CitationStyle::Auto, CitationStyle::AuthorYear] {
        let result = check(
            &[
                "曾欣（2020）和于莉（2021）分别论证。",
                "参考文献",
                "曾欣，2020，《原理》，示例出版社。",
                "刘涵：《数据手册》，示例出版社。",
                "王星. 调查附录[J]. 示例学报.",
                "于莉：《研究方法》，《虚构月刊》，",
                "2021年第3期，16–22页。",
                "补充材料见附表。",
                "附录",
                "陈维，2022，表格说明。",
            ],
            style,
        );
        let entries = &result.references;
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].paragraph_ids, ["段落 3"]);
        assert_eq!(entries[1].authors, ["刘涵"]);
        assert_eq!(entries[2].authors, ["王星"]);
        for r in &entries[1..3] {
            assert!(r.year.is_none() && r.used_by.is_empty());
            assert_eq!(r.status(), ReferenceStatus::Unparseable);
            assert_eq!(result.bibliography[r.entry_id - 1].year, None);
        }
        assert_eq!(entries[3].paragraph_ids, ["段落 6", "段落 7", "段落 8"]);
        assert_eq!(entries[3].year.as_deref(), Some("2021"));
        assert_eq!(entries[3].used_by, [2]);
        assert_eq!(result.stats().matched, 2);
    }
}

#[test]
fn name_only_and_volume_lines_need_separate_evidence() {
    let result = check(
        &[
            "The model (Frost and Green, 2010).",
            "References",
            "West, A. (2018). First record. Quarterly, 12, 3–7.",
            "Frost, E., and Green, M.",
            "(2010). A study. Annual Review,",
            "14(1), 19–28.",
        ],
        CitationStyle::Auto,
    );
    assert_eq!(result.references.len(), 2);
    assert_eq!(
        result.references[1].paragraph_ids,
        ["段落 4", "段落 5", "段落 6"]
    );
    assert_eq!(result.references[1].authors, ["frost", "green"]);
    assert_eq!(result.references[1].used_by, [1]);

    for style in [CitationStyle::Auto, CitationStyle::Numeric] {
        let r = check(
            &[
                "文中[1]。",
                "参考文献",
                "[1] 林涛. 估算[J]. 范例期刊, 2020,",
                "18(3): 9–13.",
                "刘涵：《补记》，示例出版社。",
            ],
            style,
        );
        assert_eq!(r.references.len(), 1);
        assert_eq!(r.references[0].used_by, [1]);
        assert!(r
            .rows
            .iter()
            .any(|row| row.engine_kind() == Some(AuditKind::PossibleMiss)
                && row.paragraph_id == "段落 5"));
    }
}

#[test]
fn page_ranges_and_a_new_byline_cannot_lend_a_year() {
    let result = check(
        &[
            "见（梁明，2023）。",
            "参考文献",
            "谢山：《观察资料》，示例出版社。",
            "2019–2020页。",
            "梁明. 2017年调查[J]. 示例月报, 2023, 18(2): 14–32.",
            "",
            "",
            "Abstract",
            "A description of the results.",
        ],
        CitationStyle::Auto,
    );
    assert_eq!(result.references.len(), 2);
    assert_eq!(result.references[0].year, None);
    assert_eq!(result.bibliography[0].year, None);
    assert_eq!(result.references[0].paragraph_ids, ["段落 3", "段落 4"]);
    assert_eq!(result.references[1].year.as_deref(), Some("2023"));
    assert_eq!(result.references[1].used_by, [1]);
}

#[test]
fn an_unfinished_title_is_a_hint_and_cannot_lead_an_entry() {
    let result = check(
        &[
            "何丰（2018）提出一例。",
            "参考文献",
            "何丰，2018，《甲刊》，示例出版社。",
            "陈晨：《材料来源",
            "及其他说明》。",
            "雷平，2023，《乙刊》，示例出版社。",
        ],
        CitationStyle::Auto,
    );
    assert_eq!(result.references.len(), 2);
    assert_eq!(
        result.references[0].paragraph_ids,
        ["段落 3", "段落 4", "段落 5"]
    );
    assert_eq!(result.references[0].year.as_deref(), Some("2018"));
    assert!(result
        .rows
        .iter()
        .any(|row| row.engine_kind() == Some(AuditKind::PossibleMiss)
            && row.paragraph_id == "段落 4"));
}
