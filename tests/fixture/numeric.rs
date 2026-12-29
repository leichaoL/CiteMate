//! 同段的图表标签、区间和引文可能使用相同的数字。
use super::{
    check_document, check_fixture, highlighted_document_xml, mini_docx, paragraph,
    write_highlighted_docx, CheckOptions,
};

#[test]
fn superscript_digits_inside_a_number_do_not_cite_another_entry() {
    use citemate::{CitationStyle, CslMode, NumericDelimiter};
    let raised = |n: &str| {
        format!(
            r#"</w:t></w:r><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:t>{n}</w:t></w:r><w:r><w:t>"#
        )
    };
    let two = raised("2");
    let four = raised("４");
    let twelve = raised("12");
    let mut xml = [
        format!("参考[1{two}]。"),
        format!("参考［{twelve}］。"),
        format!("参考（1{two}）。"),
        format!("图[{two}]、置信区间[1,{two}]、年份(202{two})、模型(202{two})年。"),
        format!("参考[1,{twelve}]。"),
        format!("参考[12]{two}，再见[12]。"),
        format!("（另见研究{two}）。"),
        format!("[p. {two}]、[pp. 1–{two}]、(p. {two})、［Ｐ． {two}］。"),
        format!("另见[12 p. {two}]。"),
        format!("[note; see p. 1{two}] [图 1；ＳＥＥ 1{two}] [note; see 1{two}–14]。"),
        format!("[note; see Smith{two}] [note; see earlier work{two}]。"),
        format!("[note; see 1{two} in Smith{two}] [note; see 3, 1{two}]。"),
        format!("［说明；ＳＥＥ １２－２{four} in Smith{two}］。"),
    ]
    .iter()
    .map(|s| paragraph(s))
    .collect::<String>();
    xml.push_str(&paragraph("参考文献"));
    for i in 1..=12 {
        xml.push_str(&paragraph(&format!("[{i}] Reference {i}.")));
    }
    let opt = CheckOptions {
        citation_style: CitationStyle::Numeric,
        numeric_delimiter: NumericDelimiter::Both,
        ..Default::default()
    };
    let (r, path) = check_fixture(&mini_docx(&xml), &opt);
    let ids = |r: &super::CheckResult| {
        r.citations
            .iter()
            .map(|c| c.number.unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&r), [12, 12, 12, 1, 12, 12, 2, 12, 2, 12, 2, 2, 2, 2]);
    assert!(r.missing_citations().iter().all(|h| h.block_index != 4));
    assert_eq!(r.references[1].used_by, [7, 9, 11, 12, 13, 14]);
    assert_eq!(r.references[11].used_by, [1, 2, 3, 5, 6, 8, 10]);
    let only = CheckOptions {
        numeric_delimiter: NumericDelimiter::Superscript,
        ..opt
    };
    assert_eq!(
        ids(&check_document(&path, &only).unwrap()),
        [12, 2, 2, 2, 2, 2, 2]
    );
    let csl = path.with_extension("csl");
    std::fs::write(&csl, r#"<style xmlns="http://purl.org/net/xbiblio/csl" class="in-text" version="1.0">
        <info><title>Superscript</title><id>https://example.org/raised</id><category citation-format="numeric"/></info>
        <citation><layout vertical-align="sup"><text variable="citation-number"/></layout></citation>
        </style>"#).unwrap();
    let auto = CheckOptions {
        csl: CslMode::File(csl),
        ..Default::default()
    };
    assert_eq!(
        ids(&check_document(&path, &auto).unwrap()),
        [12, 12, 1, 12, 12, 2, 12, 2, 12, 2, 2, 2, 2]
    );
}

#[test]
fn long_bracket_range_needs_a_complete_numbered_bibliography() {
    let check = |numbers: Vec<usize>| {
        let mut body = paragraph("See [11, 25–157]. Invalid [1-2147483647], [159–25].");
        body.push_str(&paragraph("References"));
        for n in numbers {
            body.push_str(&paragraph(&format!("[{n}] Reference {n}.")));
        }
        check_fixture(&mini_docx(&body), &CheckOptions::default()).0
    };
    let r = check((1..=157).collect());
    assert_eq!(r.citations.len(), 134);
    for (c, id) in r.citations.iter().zip(std::iter::once(11).chain(25..=157)) {
        assert_eq!(c.matched_reference_ids, [id]);
        assert_eq!(r.references[id - 1].used_by, [c.citation_id]);
    }
    let hole = check((1..=158).filter(|&n| n != 50).collect());
    assert!(hole.citations.is_empty());
    let double = check((1..=157).chain([50]).collect());
    let c = &double.citations[26];
    assert_eq!(c.status, citemate::CitationStatus::Ambiguous);
    assert_eq!(c.candidate_reference_ids, [50, 158]);
    assert!(double.references[49].used_by.is_empty());
    assert!(double.references[157].used_by.is_empty());
}

#[test]
fn an_unclosed_bracket_and_an_english_range_do_not_hide_real_citations() {
    let (r, colored) = check_highlight(
        &[
            "A note [unfinished, compare [1, 3].",
            "Measured in the range [0, 2]. A range of studies [1, 2].",
            "A note ［unfinished, compare ［2］[3].",
        ],
        &CheckOptions::default(),
    );
    assert_eq!(colored.concat(), "[1, 3][1, 2]［2］[3]");
    assert_eq!(r.references[1].used_by, [4, 5]);
}

#[test]
fn explanatory_notes_keep_the_text_and_count_only_the_trailing_reference() {
    let (r, colored) = check_highlight(
        &[
            "Local [i.e. choose at each step; se</w:t></w:r><w:r><w:t>e 2] and [1].",
            "全角［这是一段说明；SEE ALSO ３］。",
            "See [another explanation; see here 2].",
        ],
        &CheckOptions::default(),
    );
    assert_eq!(r.references[0].used_by, [2]);
    assert_eq!(r.references[1].used_by, [1, 4]);
    assert_eq!(r.references[2].used_by, [3]);
    assert_eq!(r.citations[0].raw, "[i.e. choose at each step; see 2]");
    assert_eq!(
        colored.concat(),
        "[i.e. choose at each step; see 2][1]［这是一段说明；SEE ALSO ３］[another explanation; see here 2]"
    );
}

#[test]
fn explanatory_notes_require_a_single_printed_number_and_an_explicit_cue() {
    let r = check_fixture(
        &numbered_example(&[
            "[text; 1] [1; see 2] [; see 1] [note, see 2] [note; foresee 2].",
            "[note; see Fig. 2] [note; see p. 1] [note; see 2 pages] [note; see 1, 2].",
            "[note; see 2018] [note; see 0] [note; see 1-2] [note; see 25].",
            "[Fig. 1; see 2] [图 1；see 2] [see 1, 3; see 2] [pp. 1, 3; see 2].",
            "Figure [note; see 1] and [p. 3; see 2]. Plain [see 25].",
            "Use [an explanation; see 3].",
        ]),
        &CheckOptions {
            csl: citemate::CslMode::parse("ieee").unwrap(),
            ..Default::default()
        },
    )
    .0;
    assert_eq!(r.citations.len(), 2);
    assert_eq!(r.citations[0].raw, "[see 25]");
    assert!(r.citations[0].matched_reference_ids.is_empty());
    assert_eq!(r.references[2].used_by, [2]);
    assert!(r
        .rows
        .iter()
        .all(|row| !row.message.contains("按当前编号应写作")));
}

#[test]
fn explanatory_notes_do_not_link_a_raised_digit_or_resolve_duplicate_numbers() {
    use citemate::{CitationStatus, CitationStyle, NumericDelimiter};
    let mut xml = paragraph(
        r#"Local [a greedy choice; see 2</w:t></w:r><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:t>4</w:t></w:r><w:r><w:t>]."#,
    );
    xml.push_str(&paragraph("References"));
    xml.push_str(&paragraph("[4] West, A. (2001). Unrelated."));
    let mut options = CheckOptions {
        citation_style: CitationStyle::Numeric,
        numeric_delimiter: NumericDelimiter::Both,
        ..Default::default()
    };
    let check = |text: &str, opt: &CheckOptions| check_fixture(&mini_docx(text), opt).0;
    assert!(check(&xml, &options).citations.is_empty());
    xml.push_str(&paragraph("[24] Young, A. (2002). Methods."));
    let r = check(&xml, &options);
    assert_eq!(r.citations.len(), 1);
    assert_eq!(r.citations[0].matched_reference_ids, [2]);
    xml.push_str(&paragraph("[24] Bell, A. (2003). Other."));
    let r = check(&xml, &options);
    assert_eq!(r.citations.len(), 1);
    assert_eq!(r.citations[0].status, CitationStatus::Ambiguous);
    assert_eq!(r.citations[0].candidate_reference_ids, [2, 3]);
    assert!(r.references.iter().all(|r| r.used_by.is_empty()));
    options.numeric_delimiter = NumericDelimiter::Superscript;
    assert!(check(&xml, &options).citations.is_empty());
}

#[test]
fn explanatory_notes_keep_independent_superscripts_before_the_cue_and_after_the_bracket() {
    use citemate::{CitationStyle, NumericDelimiter};
    let raised = r#"</w:t></w:r><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:t>2</w:t></w:r><w:r><w:t>"#;
    let text = format!("[Earlier work{raised}; see p. 1{raised}]. Other work{raised}.");
    let r = check_fixture(
        &numbered_example(&[&text]),
        &CheckOptions {
            citation_style: CitationStyle::Numeric,
            numeric_delimiter: NumericDelimiter::Both,
            ..Default::default()
        },
    )
    .0;
    assert_eq!(r.references[1].used_by, [1, 2]);
    let spans: Vec<_> = r.citations.iter().map(|c| c.span.unwrap().0).collect();
    assert_eq!(
        spans,
        [
            "[Earlier work".len(),
            "[Earlier work2; see p. 12]. Other work".len()
        ]
    );
}

#[test]
fn bracket_locators_and_see_notes_neither_cite_pages_nor_suggest_removing_them() {
    let r = check_fixture(
        &numbered_example(&[
            "See [1 p. 2], [3 pp. 2–4] and [p. 2, see also 1].",
            "Refer to [see 1] and [see here 3].",
            "Ignore [p. 1], [see 2016], [1 p. 2, 3] and [3 p. 1 text].",
            r#"Page [1 p. </w:t></w:r><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:t>2</w:t></w:r><w:r><w:t>]."#,
        ]),
        &CheckOptions { csl: citemate::CslMode::parse("ieee").unwrap(), ..Default::default() },
    ).0;
    assert_eq!(r.references[0].used_by, [1, 3, 4, 6]);
    assert!(r.references[1].used_by.is_empty());
    assert_eq!(r.references[2].used_by, [2, 5]);
    assert_eq!(r.citations.len(), 6);
    assert_eq!(r.citations[0].raw, "[1 p. 2]");
    assert!(r
        .rows
        .iter()
        .all(|row| !row.message.contains("按当前编号应写作")));
}

fn numbered_example(body: &[&str]) -> Vec<u8> {
    let parts: String = body
        .iter()
        .copied()
        .chain([
            "参考文献",
            "[1] 周宁. 书屋借阅量[J]. 阅读观察, 2020, 1(1): 12-18.",
            "[2] 林远. 图书统计[J]. 阅读观察, 2021, 2(2): 15-24.",
            "[3] 李可. 跨日登记[J]. 阅读观察, 2023, 4(1): 19-24.",
        ])
        .map(paragraph)
        .collect();
    mini_docx(&parts)
}

fn check_highlight(body: &[&str], options: &CheckOptions) -> (super::CheckResult, Vec<String>) {
    let bytes = numbered_example(body);
    let (r, path) = check_fixture(&bytes, options);
    let out = path.with_extension("review.docx");
    let summary = write_highlighted_docx(
        &path,
        &out,
        &r.citations,
        &r.references,
        options.revision_view,
    )
    .unwrap();
    assert_eq!(
        (summary.highlighted, summary.skipped),
        (r.citations.len(), 0)
    );
    assert_eq!(check_document(&out, options).unwrap().stats(), r.stats());
    assert_eq!(std::fs::read(path).unwrap(), bytes);

    let xml = highlighted_document_xml(&out);
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let colored = doc
        .descendants()
        .filter(|n| n.has_tag_name("p"))
        .take(body.len())
        .flat_map(|p| {
            p.children().filter(|run| {
                run.has_tag_name("r") && run.descendants().any(|n| n.has_tag_name("shd"))
            })
        })
        .flat_map(|run| {
            run.children()
                .filter(|n| n.has_tag_name("t"))
                .filter_map(|n| n.text().map(str::to_owned))
        })
        .collect();
    (r, colored)
}

#[test]
fn internal_labels_and_counts_do_not_cite_the_bibliography() {
    let body = &[
        "详见图[1]和表[2]，式[3]见下。",
        "共[1,2]人。样本共 ［１，２］ 人。",
        "图 ［1］中标明，表 [2] 所列。公式[3]给出定义。",
        "Fig. [1] and Table [2] compare the samples. See Eq. [3].",
        "Figure [1], TABLE [2], equation [3].",
        "如图（1）所示，见表(2)与公式（3）。",
        "区间（[1,2]）、[1,2]内的收益和[1,2]之间的数据。",
    ];
    for options in [
        CheckOptions::default(),
        CheckOptions {
            citation_style: citemate::CitationStyle::Numeric,
            numeric_delimiter: citemate::NumericDelimiter::Both,
            ..Default::default()
        },
    ] {
        let (r, colored) = check_highlight(body, &options);
        assert!(colored.is_empty());
        assert_eq!(r.citations.len(), 0);
        assert!(r.missing_citations().is_empty());
        assert_eq!(r.stats().uncited, 3);
        assert!(r.references.iter().all(|e| e.used_by.is_empty()));
    }
}

#[test]
fn stated_intervals_and_appendix_labels_do_not_use_real_entries() {
    let body = &[
        "95%置信区间为[1,2]，取值范围是 ［２，３］。值域为：[1,2]。",
        "范围：[1,2]。变量的取值区间是 [2, 3]。区间＝[1,2]。",
        "年度样本[2019,2020]。样本期为[2019,2020]。",
        "The 95% confidence interval is [1, 2]. The 99% CI was [2,3].",
        "详见附图［１］、附表［２］和公式［３］。根据附图[1]与附表[2]。",
        "参照图[1]、表[2]。参照地图[1]、列表[2]和格式[3]。",
        "文献[1,2]之间有差异。置信区间为[1,2]，构造方法见[3]。",
        "据两篇文章[2,3]，取值范围为[2,3]。",
    ];
    let (r, highlighted) = check_highlight(body, &CheckOptions::default());
    assert_eq!(highlighted, ["[1]", "[2]", "[3]", "[1,2]", "[3]", "[2,3]"]);
    assert_eq!(r.references[0].used_by, [1, 4]);
    assert_eq!(r.references[1].used_by, [2, 5, 7]);
    assert_eq!(r.references[2].used_by, [3, 6, 8]);
    assert!(r.missing_citations().is_empty());
}

#[test]
fn enumerated_bracket_numbers_require_a_citation_cue() {
    let body = &[
        "文献[1、2]之间。参见［１、２－３］。",
        "两篇文章[2、3]，两项研究[1、2]和论文[1、3]。",
        "附图[1、2]和图[2、3]。选项[1、2]。样本期[2019、2020]。",
        "文献[1、、2]，文献[1、]，文献[、2]，文献（1、2）。",
        "文献[1、9]。另见【1、2】。",
    ];
    for options in [
        CheckOptions::default(),
        CheckOptions {
            citation_style: citemate::CitationStyle::Numeric,
            numeric_delimiter: citemate::NumericDelimiter::Both,
            ..Default::default()
        },
    ] {
        let (r, highlighted) = check_highlight(body, &options);
        assert_eq!(
            highlighted,
            [
                "[1、2]",
                "［１、２－３］",
                "[2、3]",
                "[1、2]",
                "[1、3]",
                "[1、9]"
            ]
        );
        assert_eq!(r.references[0].used_by, [1, 3, 8, 10, 12]);
        assert_eq!(r.references[1].used_by, [2, 4, 6, 9]);
        assert_eq!(r.references[2].used_by, [5, 7, 11]);
        assert_eq!(r.citations.len(), 13);
        assert_eq!(r.citations[12].number, Some(9));
        assert!(r.citations[12].matched_reference_ids.is_empty());
        let hints = r.missing_citations();
        assert_eq!(hints.len(), 1);
        assert_eq!(hints[0].candidate_ids, [1, 2]);
    }
}

#[test]
fn enumerated_bracket_numbers_keep_their_cue_before_range_endings() {
    let (r, colored) = check_highlight(
        &[
            "详见[1、2]内的讨论。参见[1、2]之间的差异。",
            "文献[1、2]之间。选项[1、2]之间。区间[1,2]内的取值。",
        ],
        &CheckOptions::default(),
    );
    assert_eq!(colored, ["[1、2]"; 3]);
    assert_eq!(r.references[0].used_by, [1, 3, 5]);
    assert_eq!(r.references[1].used_by, [2, 4, 6]);
}

#[test]
fn enumerated_bracket_numbers_keep_ambiguous_and_missing_items_separate() {
    let body = concat!(
        "<w:p><w:r><w:t>文献[1</w:t></w:r><w:r><w:t>、2、9]。</w:t></w:r>",
        "<w:r><w:t>文献</w:t></w:r><w:r><w:rPr><w:vertAlign w:val=\"superscript\"/>",
        "</w:rPr><w:t>1、2</w:t></w:r></w:p>"
    );
    let refs = [
        "参考文献",
        "[1] 林远，2019，《甲》。",
        "[2] 吴晨，2020，《乙》。",
        "[2] 周宁，2020，《丙》。",
    ]
    .map(paragraph)
    .concat();
    let options = CheckOptions {
        citation_style: citemate::CitationStyle::Numeric,
        numeric_delimiter: citemate::NumericDelimiter::Both,
        ..Default::default()
    };
    let (r, _) = check_fixture(&mini_docx(&format!("{body}{refs}")), &options);
    assert_eq!(r.citations.len(), 3);
    assert_eq!(r.stats().matched, 1);
    assert_eq!(r.references[0].used_by, [1]);
    assert!(r.references[1..].iter().all(|e| e.used_by.is_empty()));
    assert_eq!(r.citations[1].candidate_reference_ids, [2, 3]);
    assert!(r.citations[1..]
        .iter()
        .all(|c| c.matched_reference_ids.is_empty()));
}

#[test]
fn explicit_references_take_precedence_over_interval_endings() {
    let bytes = numbered_example(&[
        "文献[1,2]内容一致，文献[1,2]内的说明。",
        "文献［１，２］之间存在差异。比较[1,2]。",
        "[1,2]内的收益。区间为[1,2]之间。",
    ]);
    let (r, _) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(r.citations.len(), 8);
    assert_eq!(r.references[0].used_by, [1, 3, 5, 7]);
    assert_eq!(r.references[1].used_by, [2, 4, 6, 8]);
    assert!(r.references[2].used_by.is_empty());
    assert!(r.missing_citations().is_empty());
}

#[test]
fn between_publications_is_not_a_numeric_range() {
    let (r, colored) = check_highlight(
        &[
            "两篇文章[1,2]之间的观点存在差异。两篇论文[1,2]之间存在差异。",
            "两项研究[1,2]之间的分歧。",
            "在[1,2]之间取值，区间[1,2]之间。",
            "取值[1,2]之间，研究[1,2]之间的函数取值。",
        ],
        &CheckOptions::default(),
    );
    assert_eq!(colored, ["[1,2]"; 3]);
    assert_eq!(r.references[0].used_by, [1, 3, 5]);
    assert_eq!(r.references[1].used_by, [2, 4, 6]);
    assert!(r.missing_citations().is_empty());
}

#[test]
fn content_words_are_not_interval_endings() {
    let (r, colored) = check_highlight(
        &[
            "引自原文[1,2]内容。参见[1,2]内容摘要。",
            "两项研究[1,2]内容不同。研究[1,2]内生性问题。",
            "在[1,2]内变化。在[1,2]内取值。[1,2]内的增幅。取值限于[1,2]内。",
        ],
        &CheckOptions::default(),
    );
    assert_eq!(colored, ["[1,2]"; 4]);
    assert_eq!(r.references[0].used_by, [1, 3, 5, 7]);
    assert_eq!(r.references[1].used_by, [2, 4, 6, 8]);
    assert!(r.missing_citations().is_empty());
}

#[test]
fn figure_labels_can_follow_chinese_punctuation_and_words() {
    let (r, colored) = check_highlight(
        &[
            "注意！表[2]列出了结果。为何？表[2]展示了变化。",
            "参见Fig. [1]及Table [2]。结果见Equation.                    [3]。",
            "Stable [1], Étable [2], 另见[3]。根据公式[2]计算。",
        ],
        &CheckOptions::default(),
    );
    assert_eq!(colored, ["[1]", "[2]", "[3]"]);
    assert_eq!(r.stats().matched, 3);
    assert!(r.missing_citations().is_empty());
}

#[test]
fn a_leading_preposition_must_not_come_from_the_middle_of_a_word() {
    let (r, colored) = check_highlight(
        &[
            "据图[1]可见，由图[2]可得，按表[3]可知。",
            "从表[1]可知，由式[2]得到，代入公式[3]可得。",
            "从图[1]、表[2]和公式[3]中可见。可根据图[1]和表[2]验证。",
            "依据图[1]计算，详见图[3]，另见文献[3]。",
            "数据表[1]、自由式[2]、依据[3]。新数据表[2]与特定格式[1]。",
        ],
        &CheckOptions::default(),
    );
    assert_eq!(colored, ["[3]", "[1]", "[2]", "[3]", "[2]", "[1]"]);
    assert_eq!(r.references[0].used_by, [2, 6]);
    assert_eq!(r.references[1].used_by, [3, 5]);
    assert_eq!(r.references[2].used_by, [1, 4]);
    assert!(r.missing_citations().is_empty());
}

#[test]
fn citations_keep_their_spans_next_to_label_like_words() {
    let body = &[
        "详见[1]和文献[2]。另见研究[3]。共[1,2]两篇文献。",
        "地图[1]、列表[2]和格式[3]。统计图[1]与时间表[2]。",
        "比较[1,2]。该式来源于[3]。数字列表[2,3]。",
        "Stable [1] and configurable [2]. 图[1,2]。图[1–1]。",
        "见图[3]，文献[3]。格式（2）与表（1）。",
    ];
    let opt = CheckOptions {
        citation_style: citemate::CitationStyle::Numeric,
        numeric_delimiter: citemate::NumericDelimiter::Both,
        ..Default::default()
    };
    let (r, highlighted) = check_highlight(body, &opt);
    let numbers: Vec<_> = r
        .citations
        .iter()
        .map(|c| {
            let (a, b) = c.span.unwrap();
            assert_eq!(c.paragraph.text[a..b], c.raw);
            assert_eq!(c.matched_reference_ids, [c.number.unwrap() as usize]);
            c.number.unwrap()
        })
        .collect();
    assert_eq!(
        numbers,
        [1, 2, 3, 1, 2, 1, 2, 3, 1, 2, 1, 2, 3, 2, 3, 1, 2, 1, 2, 1, 3, 2]
    );
    assert_eq!(
        highlighted,
        [
            "[1]", "[2]", "[3]", "[1,2]", "[1]", "[2]", "[3]", "[1]", "[2]", "[1,2]", "[3]",
            "[2,3]", "[1]", "[2]", "[1,2]", "[1–1]", "[3]", "（2）"
        ]
    );
}

#[test]
fn mixed_sentence_only_highlights_the_literature_across_runs() {
    let (r, colored) = check_highlight(
        &["见图[1]和表［2］，式[3]根据文献[1,</w:t></w:r><w:r><w:t>2]得出，另见[3]。"],
        &CheckOptions::default(),
    );
    assert_eq!(r.citations.len(), 3);
    let last = r.citations.last().unwrap();
    let start = last.paragraph.text.rfind("[3]").unwrap();
    assert_eq!(last.span, Some((start, start + 3)));
    for (index, entry) in r.references.iter().enumerate() {
        assert_eq!(entry.used_by, [index + 1]);
    }
    assert!(r.missing_citations().is_empty());
    assert_eq!(colored.concat(), "[1,2][3]");
}
