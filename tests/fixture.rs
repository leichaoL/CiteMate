//! 端到端集成测试：内存构造最小 OOXML 夹具，验证只读核查主流程。
//!
//! 夹具方法论：不依赖真实 Word 文件，用 `zip::ZipWriter` 在内存中构造
//! 最小 DOCX（Content_Types/rels/document/styles/footnotes/endnotes），
//! 覆盖修订视图、脚注锚点等关键结构。本包使用虚构文稿。

#[path = "fixture/accuracy/mod.rs"]
mod accuracy;
#[path = "fixture/author_lists.rs"]
mod author_lists;
#[path = "fixture/boundaries.rs"]
mod boundaries;
#[path = "fixture/byline_matrix.rs"]
mod byline_matrix;
#[path = "fixture/chinese_lists.rs"]
mod chinese_lists;
#[path = "fixture/chinese_prose.rs"]
mod chinese_prose;
#[path = "fixture/classification.rs"]
mod classification;
#[path = "fixture/comment_evidence.rs"]
mod comment_evidence;
#[path = "fixture/initials.rs"]
mod initials;
#[path = "fixture/item_data.rs"]
mod item_data;
#[path = "fixture/journal_layout.rs"]
mod journal_layout;
mod missing;
#[path = "fixture/numeric.rs"]
mod numeric;
#[path = "fixture/organizations.rs"]
mod organizations;
#[path = "fixture/output_xml.rs"]
mod output_xml;
#[path = "fixture/periodicals.rs"]
mod periodicals;
#[path = "fixture/reference_corrections.rs"]
mod reference_corrections;
#[path = "fixture/refresh.rs"]
mod refresh;
#[path = "fixture/year_groups.rs"]
mod year_groups;
mod zh;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use citemate::{
    check_document, write_highlighted_docx, write_report, AuditRow, CheckOptions, CheckResult,
    RevisionView,
};

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
  <Override PartName="/word/footnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml"/>
  <Override PartName="/word/endnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.endnotes+xml"/>
</Types>"#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

const DOC_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/endnotes" Target="endnotes.xml"/>
</Relationships>"#;

const MINIMAL_STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>
"#;

const MINIMAL_FOOTNOTES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>
"#;

const MINIMAL_ENDNOTES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:endnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>
"#;

/// 内存构造最小 DOCX，返回字节序列。
fn mini_docx(body: &str) -> Vec<u8> {
    mini_docx_with_notes(body, MINIMAL_FOOTNOTES, MINIMAL_ENDNOTES)
}

fn mini_docx_with_notes(body: &str, footnotes: &str, endnotes: &str) -> Vec<u8> {
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
    );
    mini_docx_from_parts(&document, footnotes, endnotes)
}

fn mini_docx_from_parts(document: &str, footnotes: &str, endnotes: &str) -> Vec<u8> {
    let cursor = std::io::Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(cursor);
    zip.start_file(
        "[Content_Types].xml",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(CONTENT_TYPES.as_bytes()).unwrap();
    zip.start_file("_rels/.rels", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(ROOT_RELS.as_bytes()).unwrap();
    zip.start_file(
        "word/_rels/document.xml.rels",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(DOC_RELS.as_bytes()).unwrap();
    zip.start_file(
        "word/document.xml",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(document.as_bytes()).unwrap();
    zip.start_file("word/styles.xml", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(MINIMAL_STYLES.as_bytes()).unwrap();
    zip.start_file(
        "word/footnotes.xml",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(footnotes.as_bytes()).unwrap();
    zip.start_file(
        "word/endnotes.xml",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(endnotes.as_bytes()).unwrap();
    zip.finish().unwrap().into_inner()
}

fn paragraph(text: &str) -> String {
    format!("<w:p><w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r></w:p>")
}

/// 把夹具字节写入唯一临时 .docx 文件并执行核查。
fn check_fixture(bytes: &[u8], options: &CheckOptions) -> (CheckResult, PathBuf) {
    // 并行测试可能读到同一时间戳，进程内再按序号区分文稿及其输出。
    static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);
    let sequence = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join("citemate_fixtures");
    std::fs::create_dir_all(&dir).unwrap();
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = dir.join(format!(
        "fixture-{}-{unique}-{sequence}.docx",
        std::process::id()
    ));
    std::fs::write(&path, bytes).unwrap();
    let result = check_document(&path, options).expect("夹具核查应成功");
    for row in &result.rows {
        let kind = row.engine_kind().expect("核查结果必须带明确分类");
        assert_eq!(kind.category().label(), row.category);
        assert_eq!(kind.label(), row.status);
        assert_eq!(kind.severity().as_str(), row.severity);
    }
    (result, path)
}

fn count_status(rows: &[AuditRow], category: &str, status: &str) -> usize {
    rows.iter()
        .filter(|row| row.category == category && row.status == status)
        .count()
}

#[test]
fn citation_paragraph_can_be_borrowed_or_edited_locally() {
    use citemate::Paragraph;
    use std::sync::Arc;

    let sentence = "First [1], then [1].";
    let body = [
        paragraph(sentence),
        paragraph("References"),
        paragraph("[1] Marsh, A. (2020). A fictional experiment."),
    ]
    .concat();
    let (mut result, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(result.stats().matched, 2);
    let (first, rest) = result.citations.split_first_mut().unwrap();
    let other = &rest[0];
    let p: &Paragraph = &first.paragraph;
    assert_eq!(p.text, sentence);
    assert!(Arc::ptr_eq(&first.paragraph, &other.paragraph));
    assert_ne!(first.span, other.span);

    let owned: Paragraph = first.paragraph.as_ref().clone();
    Arc::make_mut(&mut first.paragraph).text.push('!');
    assert_eq!(first.paragraph.text, format!("{sentence}!"));
    assert_eq!(owned.text, sentence);
    assert_eq!(other.paragraph.text, sentence);
    assert_eq!(result.body[0].text, sentence);
}

#[test]
fn preview_reads_visible_opening_without_changing_the_document() {
    let body = format!(
        r#"<w:p/><w:p><w:r><w:instrText>PRIVATE</w:instrText></w:r>
        <w:del><w:r><w:delText>原题</w:delText></w:r></w:del>
        <w:ins><w:r><w:t>新题</w:t></w:r></w:ins></w:p>{}{}{}{}"#,
        paragraph("研究表明（张三，2022）。"),
        paragraph(&"汉字".repeat(800)),
        paragraph("参考文献"),
        paragraph("张三，2022，文章。")
    );
    let bytes = mini_docx(&body);
    let (_, path) = check_fixture(&bytes, &CheckOptions::default());
    for (view, first) in [
        (RevisionView::Original, "原题"),
        (RevisionView::Final, "新题"),
    ] {
        let lines = citemate::preview_document(&path, view).unwrap();
        assert_eq!(lines[0], first);
        assert_eq!(lines[1], "研究表明（张三，2022）。");
        assert!(lines[2].ends_with('…'));
        assert!(lines.iter().map(|s| s.chars().count()).sum::<usize>() <= 1201);
        assert_eq!(lines.len(), 3);
    }
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

#[test]
fn short_preview_includes_the_bibliography_but_stays_bounded() {
    let preview = |lines: &[&str]| {
        let text = lines.iter().map(|s| paragraph(s)).collect::<String>();
        let bytes = mini_docx(&text);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("预览.docx");
        std::fs::write(&path, &bytes).unwrap();
        let version = std::fs::metadata(&path).unwrap().modified().unwrap();
        let opening = citemate::preview_document(&path, RevisionView::Final).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            version
        );
        opening
    };
    let lines = include_str!("fixture/author-review.txt")
        .lines()
        .collect::<Vec<_>>();
    assert_eq!(preview(&lines), lines);
    let mut short = vec!["正文"; 15];
    short.extend([" ", "第十六段"]);
    let whole = preview(&short);
    assert_eq!(whole.len(), 16);
    assert_eq!(whole.last().unwrap(), "第十六段");
    short.push("不在预览内");
    assert_eq!(preview(&short), whole);
    let opening = "字".repeat(1199);
    assert_eq!(preview(&[&opening, "末"]), [opening.as_str(), "末"]);
    assert_eq!(preview(&[&opening, "末尾"]), [opening.as_str(), "末…"]);
}

#[test]
fn fixture_csl_narrative_spaces_preserve_positions() {
    for phrase in ["张三等（2020）", "张三 等 (2020)", "张三\u{a0}等（2020）"] {
        let body = [
            format!("例如{phrase}。"),
            "参考文献".into(),
            "张三, 李四, 2020. 丁文[J].".into(),
        ]
        .iter()
        .map(|s| paragraph(s))
        .collect::<String>();
        let (result, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
        assert_eq!(result.stats().matched, 1, "{phrase}");
        let c = &result.citations[0];
        let (start, end) = c.span.unwrap();
        assert_eq!(&c.paragraph.text[start..end], phrase);
    }
}

#[test]
fn fixture_csl_quarters_are_dates() {
    let body = [
        "The event occurred (Q1 2022). Another (Q4, 2022). See (Quinn, 2022).",
        "References",
        "Quinn, T. (2022). Test.",
    ]
    .map(paragraph)
    .concat();
    let (result, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!((result.citations.len(), result.stats().matched), (1, 1));
}

#[test]
fn fixture_csl_distinct_coauthors_resolve_colliding_keys() {
    let body = ["(张三, 李四, 2020; 张三, 王五, 2020) (Smith, Jones, et al., 2020; Smith, Brown, et al., 2020)",
        "References", "张三, 李四, 2020. 丁文[J].", "张三, 王五, 2020. 戊文[J].",
        "Smith, J., Jones, M., &amp; Lee, L. (2020). Alpha.", "Smith, J., Brown, B., &amp; Wong, J. (2020). Beta."].map(paragraph).concat();
    let (result, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(result.stats().matched, 4);
    assert_eq!(count_status(&result.rows, "诊断", "重复参考键"), 0);
    assert_eq!(result.citations[2].authors, ["smith", "jones"]);
}

#[test]
fn fixture_et_al_distinguishes_a_separately_cited_author_pair() {
    let pair = "Lin, J., &amp; Ray, D. (2023). Alpha.";
    let team = "Lin, J., Chen, R., Yu, H., &amp; Li, T. (2023). Beta.";
    for lines in [
        [
            "(Lin and Ray, 2023)",
            "(Lin et al., 2023)",
            "References",
            team,
            pair,
        ],
        [
            "Lin et al. (2023)",
            "(Lin &amp; Ray, 2023)",
            "References",
            pair,
            team,
        ],
    ] {
        let body = lines.map(paragraph).concat();
        let (result, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
        assert_eq!(result.stats().matched, 2);
        assert_eq!(result.stats().cited, 2);
        for (citation, reference) in result.citations.iter().zip(result.references.iter().rev()) {
            assert_eq!(citation.matched_reference_ids, [reference.entry_id]);
            assert!(citation.candidate_reference_ids.is_empty());
            assert_eq!(reference.used_by, [citation.citation_id]);
        }
    }
}

#[test]
fn fixture_et_al_preserves_ambiguity_without_unique_evidence() {
    let pair = "Lin, J., &amp; Ray, D. (2023). Alpha.";
    let team = "Lin, J., Chen, R., &amp; Yu, H. (2023). Beta.";
    for (text, other) in [
        ("(Lin et al., 2023)", pair),
        ("(Lin et al., 2023; Lin and Ray, 2023a)", pair),
        ("(Lin et al., 2023; Lin and Ray et al., 2023)", pair),
        (
            "(Lin et al., 2023; Lin and Chen, 2023)",
            "Lin, J., &amp; Chen, R. (2023). Epsilon.",
        ),
        (
            "(Lin et al., 2023; Lin and Ray, 2023)",
            "Lin, J., Ray, D., &amp; Li, T. (2023). Gamma.",
        ),
        (
            "(Lin et al., 2023; Lin and Ray, 2023)",
            "Lin, J., Ray, D., et al. (2023). Delta.",
        ),
        ("(Lin等, 2023; Lin and Ray, 2023)", pair),
    ] {
        let body = [text, "References", team, other].map(paragraph).concat();
        let (result, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
        let citation = &result.citations[0];
        assert_eq!(
            citation.status,
            citemate::CitationStatus::Ambiguous,
            "{body}"
        );
        assert_eq!(citation.candidate_reference_ids, [1, 2]);
        assert!(result.references[0].used_by.is_empty());
    }
}

#[test]
fn fixture_unrecognized_positions_are_review_only() {
    let body = [
        "See Smith (2020, p. 12) and Smith [2020].",
        "详见张三（2019，第8页）。",
        "详见《年度经济研究报告》（2022）。",
        "已识别 (Lee, 2021)；日期 (2020-06-01)，季度 (Q1 2020)，区间 [4,20]。Brown (2020, p. 1).",
        "References",
        "Smith, J. (2020). Alpha.",
        "张三：《乙文》，2019年。",
        "Lee, K. (2021). Gamma.",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    let hints: Vec<_> = r.rows.iter().filter(|r| r.status == "疑似漏识别").collect();
    assert_eq!(hints.len(), 4, "{hints:?}");
    assert_eq!(
        hints
            .iter()
            .filter(|r| r.candidates.contains("Alpha"))
            .count(),
        2
    );
    assert!(hints
        .iter()
        .any(|r| r.raw_text == "张三（2019，第8页）" && r.candidates.contains("乙文")));
    assert!(hints
        .iter()
        .any(|r| r.raw_text.contains("研究报告") && r.candidates.is_empty()));
    assert!(hints
        .iter()
        .all(|r| r.needs_review() && r.severity == "警告"));
    assert_eq!(r.stats().total_citations, 1);
    assert_eq!(r.stats().matched, 1);
    assert_eq!(r.stats().cited, 1);
    assert!(r.references[0].used_by.is_empty());
}

fn word_field(instruction: &str, visible: &str) -> String {
    let split = instruction.len() / 2;
    let at = instruction.floor_char_boundary(split);
    let (start, rest) = instruction.split_at(at);
    format!(
        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r>
    <w:r><w:instrText>{start}</w:instrText></w:r><w:r><w:instrText>{rest}</w:instrText></w:r>
    <w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>{visible}</w:t></w:r>
    <w:r><w:fldChar w:fldCharType="end"/></w:r>"#
    )
}

const ZOTERO: &str = r#" ADDIN ZOTERO_ITEM CSL_CITATION {"properties":{"plainCitation":"(Smith, 2020)"},"citationItems":[{"id":87,"uris":["private/path"],"itemData":{"title":"Alpha","author":[{"family":"Smith"}],"issued":{"date-parts":[[2020]]},"DOI":"10.1234/alpha"}}]} "#;
const MENDELEY: &str = r#" ADDIN CSL_CITATION {"citationItems":[{"id":"r2","itemData":{"title":"Beta","author":[{"family":"Jones"}],"issued":{"date-parts":[["2021"]]}}}]} "#;

#[test]
fn fixture_fields_keep_split_instructions_separate_and_preserve_handwritten_text() {
    let body = format!(
        "<w:p><w:r><w:t>中文前缀</w:t></w:r>{}<w:r><w:t> (Lee, 2018) </w:t></w:r>{}</w:p>{}",
        word_field(ZOTERO, "(Smith, 2020)"),
        word_field(MENDELEY, "(Jones, 2021)"),
        [
            "References",
            "Smith, J. (2020). Alpha. https://doi.org/10.1234/alpha",
            "Lee, L. (2018). Handwritten.",
            "Jones, J. (2021). Beta."
        ]
        .map(paragraph)
        .concat()
    );
    let bytes = mini_docx(&body);
    let (r, path) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(r.stats().matched, 3);
    assert_eq!(r.stats().cited, 3);
    assert!(!r.has_errors());
    let fields: Vec<_> = r
        .rows
        .iter()
        .filter(|row| row.status == "引文字段")
        .collect();
    assert_eq!(fields.len(), 2);
    assert!(fields.iter().any(|row| row.raw_text == "(Smith, 2020)"
        && row.message.contains("Zotero")
        && row.message.contains("10.1234/alpha")));
    assert!(fields.iter().any(|row| row.raw_text == "(Jones, 2021)"
        && row.message.contains("Mendeley")
        && row.message.contains("Beta")));
    assert!(!format!("{:?}", r.rows).contains("private/path"));
    assert!(!r.warnings.iter().any(|s| s.contains("未解析字段")));
    let out = path.with_extension("fields.docx");
    let summary = write_highlighted_docx(
        &path,
        &out,
        &r.citations,
        &r.references,
        RevisionView::Final,
    )
    .unwrap();
    assert_eq!(summary.highlighted, 3);
    let again = check_document(&out, &CheckOptions::default()).unwrap();
    assert_eq!(
        again
            .rows
            .iter()
            .filter(|row| row.status == "引文字段")
            .count(),
        2
    );
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn fixture_field_conflict_keeps_visible_links_and_explains_metadata_candidate() {
    let body = format!(
        "<w:p>{}</w:p>{}",
        word_field(ZOTERO, "(Smith, 2021)"),
        [
            "References",
            "Smith, J. (2020). Alpha. https://doi.org/10.1234/ALPHA",
            "Smith, J. (2021). Other."
        ]
        .map(paragraph)
        .concat()
    );
    let (r, path) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(r.citations[0].matched_reference_ids, [2]);
    assert!(r.references[0].used_by.is_empty());
    let row = r.rows.iter().find(|r| r.status == "字段冲突").unwrap();
    assert!(row.candidates.contains("#1:") && row.message.contains("2020"));
    assert_eq!(row.severity, "错误");
    let out = path.with_extension("fields.docx");
    write_highlighted_docx(
        &path,
        &out,
        &r.citations,
        &r.references,
        RevisionView::Final,
    )
    .unwrap();
    assert!(highlighted_document_xml(&out).contains("B65C5C"));
}

#[test]
fn fixture_simple_field_candidate_never_marks_a_reference_used() {
    let instr = ZOTERO
        .replace(
            r#""plainCitation":"(Smith, 2020)""#,
            r#""plainCitation":"ibid.""#,
        )
        .replace('"', "&quot;");
    let body = format!(
        r#"<w:p><w:fldSimple w:instr="{instr}"><w:r><w:t>ibid.</w:t></w:r></w:fldSimple></w:p>{}"#,
        [
            "References",
            "Brown, T. (2020). Alpha. doi:10.1234/alpha.",
            "Smith, J. (2020). Other. doi:10.1234/alpha2."
        ]
        .map(paragraph)
        .concat()
    );
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert!(r.citations.is_empty());
    assert_eq!(r.stats().cited, 0);
    let row = r.rows.iter().find(|r| r.status == "字段待核对").unwrap();
    assert_eq!(row.raw_text, "ibid.");
    assert!(row.candidates.contains("#1:") && !row.candidates.contains("#2:"));
}

#[test]
fn fixture_broken_and_hidden_csl_fields_are_isolated() {
    let broken = word_field("ADDIN CSL_CITATION {broken", "(Jones, 2021)");
    let hidden = word_field(ZOTERO, "(Smith, 2020)");
    let body = format!(
        "<w:p><w:del>{hidden}</w:del>{broken}</w:p>{}<w:p>{hidden}</w:p>",
        ["References", "Jones, J. (2021). Beta."]
            .map(paragraph)
            .concat()
    );
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(r.stats().matched, 1);
    assert_eq!(
        r.rows
            .iter()
            .filter(|r| r.status == "字段待核对" && r.message.contains("JSON"))
            .count(),
        1
    );
    assert!(!r.rows.iter().any(|r| r.message.contains("Zotero")));
}

#[test]
fn fixture_numeric_field_doi_mismatch_and_unresolved_items_need_review() {
    let numeric = ZOTERO.replace("(Smith, 2020)", "[1]");
    let incomplete = r#"ADDIN CSL_CITATION {"citationItems":[{"id":"library-id"}]}"#;
    let body = format!(
        "<w:p>{}<w:r><w:t>  </w:t></w:r>{}</w:p>{}",
        word_field(&numeric, "[1]"),
        word_field(incomplete, "[2]"),
        [
            "References",
            "[1] Smith, J. (2020). Wrong. doi:10.1234/alpha2.",
            "[2] Jones, K. (2021). Other."
        ]
        .map(paragraph)
        .concat()
    );
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(r.stats().matched, 2);
    assert!(r.rows.iter().any(|row| row.status == "字段冲突"
        && row.message.contains("DOI")
        && row.raw_text == "[1]"));
    assert!(r
        .rows
        .iter()
        .any(|row| row.status == "字段待核对" && row.raw_text == "[2]"));
}

#[test]
fn fixture_field_items_compare_as_a_set_across_reordered_clusters() {
    let instr = r#"ADDIN ZOTERO_ITEM CSL_CITATION {"citationItems":[{"itemData":{"author":[{"family":"Smith"}],"issued":{"date-parts":[[2020]]}}},{"itemData":{"author":[{"family":"Jones"}],"issued":{"date-parts":[[2021]]}}}]}"#;
    let body = format!(
        "<w:p>{}</w:p>{}",
        word_field(instr, "(Jones, 2021; Smith, 2020a)"),
        [
            "References",
            "Smith, J. (2020a). Alpha.",
            "Jones, J. (2021). Beta."
        ]
        .map(paragraph)
        .concat()
    );
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(r.stats().matched, 2);
    assert!(r
        .rows
        .iter()
        .any(|r| r.status == "引文字段" && r.message.contains("2 项")));
    assert!(!r.has_errors());
}

#[test]
fn fixture_journal_author_lists_compare_all_named_authors() {
    for (text, reference) in [
        (
            "Smith, Jones, and Lee (2020)",
            "Smith, John, Mary Jones, and Li Lee, 2020, Alpha.",
        ),
        (
            "(Smith, Jones, and Lee 2020)",
            "Smith, John, Mary Jones, and Li Lee, “Alpha,” (2020).",
        ),
    ] {
        let body = [text, &text.replace("Lee", "Wong"), "References", reference]
            .map(paragraph)
            .concat();
        let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
        assert_eq!(r.citations[0].authors, ["smith", "jones", "lee"]);
        assert_eq!(r.references[0].authors, r.citations[0].authors);
        assert_eq!(r.stats().matched, 1);
        assert!(r.citations[1].matched_reference_ids.is_empty());
        assert!(r.citations[1].message.contains("第三作者"));
    }
}

#[test]
fn fixture_recommendation_reads_extra_number_forms_as_evidence_only() {
    for (raw,expected) in [
        (paragraph("(1)"),"Science"),
        (r#"<w:p><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:t>1</w:t></w:r></w:p>"#.into(),"Nature"),
        (paragraph("No citation."),"未识别"),
    ] {
        let body = raw+&paragraph("References")+&paragraph("1. Alpha.");
        let (r,_) = check_fixture(&mini_docx(&body), &CheckOptions{csl:citemate::CslMode::Recommend,..Default::default()});
        assert!(r.citations.is_empty());
        assert!(r.references[0].used_by.is_empty());
        assert!(r.csl_summary().unwrap().contains(expected));
    }
}

#[test]
fn fixture_recommendation_retains_ties_and_original_matches() {
    let body = ["(Smith, 2020)", "References", "Smith, J. (2020). Alpha."]
        .map(paragraph)
        .concat();
    let (plain, path) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    let r = check_document(
        &path,
        &CheckOptions {
            csl: citemate::CslMode::Recommend,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        plain.citations[0].matched_reference_ids,
        r.citations[0].matched_reference_ids
    );
    assert_eq!(plain.stats().needs_review, r.stats().needs_review);
    let text = r.csl_summary().unwrap();
    assert!(
        text.contains("APA") && text.contains("GB/T") && text.contains("并列"),
        "{text}"
    );
}

#[test]
fn fixture_recommendation_ranks_all_chinese_styles_and_retains_ties() {
    let body = [
        "（张三、李四，2020）",
        "参考文献",
        "张三、李四：《甲文》，《测试期刊》2020年第1期。",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(
        &mini_docx(&body),
        &CheckOptions {
            csl: citemate::CslMode::Recommend,
            ..Default::default()
        },
    );
    let rank = r.csl_ranking.as_ref().unwrap();
    let library = citemate::csl_catalog();
    let management = library.resolve("管理世界").unwrap();
    let finance = library.resolve("金融研究").unwrap();
    assert_eq!(rank.score(management), Some(1));
    assert_eq!(rank.score(finance), Some(0));
    assert!(rank.example(finance).unwrap().contains("作者"));
    assert!(r.csl_summary().unwrap().contains("管理世界"));
    assert!(r.rows.iter().all(|row| row.status != "CSL 格式"));
}

#[test]
fn fixture_csl_dependent_file_resolves_local_parent_and_preserves_journal_title() {
    let body = ["(Smith, 2020)", "References", "Smith, J. (2020). Alpha."]
        .map(paragraph)
        .concat();
    let (_, path) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    let csl = path.with_extension("csl");
    std::fs::write(
        &csl,
        r#"<style xmlns="http://purl.org/net/xbiblio/csl" version="1.0"><info>
        <title>示例从属期刊</title><id>urn:journal:example</id>
        <link rel="independent-parent" href="http://www.zotero.org/styles/apa"/>
        </info></style>"#,
    )
    .unwrap();
    let result = check_document(
        &path,
        &CheckOptions {
            csl: citemate::CslMode::File(csl),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(result.csl_summary().unwrap().starts_with("示例从属期刊"));
    assert!(!result.has_errors());
}

#[test]
fn fixture_recommendation_scores_number_groups_once() {
    let body = [
        "[1] [2] [3]",
        "References",
        "[1] One.",
        "[2] Two.",
        "[3] Three.",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(
        &mini_docx(&body),
        &CheckOptions {
            csl: citemate::CslMode::Recommend,
            ..Default::default()
        },
    );
    assert!(r.csl_summary().unwrap().contains("IEEE"));
    assert_eq!(r.stats().matched, 3);
    assert!(!r.has_errors());
}

#[test]
fn fixture_csl_numeric_layout_reports_once_without_losing_links() {
    let body = ["文献[1, 2, 3]。", "参考文献", "[1] 甲", "[2] 乙", "[3] 丙"]
        .map(paragraph)
        .concat();
    let opt = CheckOptions {
        csl: citemate::CslMode::parse("gb-numeric").unwrap(),
        ..Default::default()
    };
    let (r, path) = check_fixture(&mini_docx(&body), &opt);
    assert_eq!(r.stats().matched, 3);
    assert_eq!(r.stats().cited, 3);
    let issues: Vec<_> = r
        .rows
        .iter()
        .filter(|row| row.status == "CSL 格式")
        .collect();
    assert_eq!(issues.len(), 1);
    assert!(issues[0].message.contains("[1–3]") && issues[0].message.contains("上标"));
    assert_eq!(issues[0].raw_text, "[1, 2, 3]");
    let out = path.with_extension("layout.docx");
    write_highlighted_docx(&path, &out, &r.citations, &r.references, opt.revision_view).unwrap();
    assert!(highlighted_document_xml(&out).contains("B65C5C"));
}

#[test]
fn fixture_chinese_library_switches_layout_per_citation_and_keeps_visible_links() {
    let text = [
        "（张三和李四，2020；Smith &amp; Jones, 2021）",
        "参考文献",
        "张三、李四：《甲文》，《测试期刊》2020年第1期。",
        "Smith, J., &amp; Jones, R. (2021). Beta.",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(
        &mini_docx(&text),
        &CheckOptions {
            csl: citemate::CslMode::parse("zh:经济研究").unwrap(),
            ..Default::default()
        },
    );
    assert_eq!(r.stats().matched, 2);
    assert!(
        r.csl_summary().unwrap().contains("0 处格式差异"),
        "{:?}",
        r.rows
    );
    let bad = text
        .replace("张三和李四，2020", "张三等，2020")
        .replace("Jones, 2021", "Jones 2021");
    let (r, _) = check_fixture(
        &mini_docx(&bad),
        &CheckOptions {
            csl: citemate::CslMode::parse("经济研究").unwrap(),
            ..Default::default()
        },
    );
    assert_eq!(r.stats().matched, 2);
    assert_eq!(
        r.rows.iter().filter(|row| row.status == "CSL 格式").count(),
        2
    );
}

#[test]
fn fixture_chinese_catalog_and_manual_csl_m_import_respect_name_overrides() {
    let data = [
        "（张三和李四，2020）",
        "参考文献",
        "张三、李四：《甲文》，《测试期刊》2020年第1期。",
    ]
    .map(paragraph)
    .concat();
    let (r, p) = check_fixture(
        &mini_docx(&data),
        &CheckOptions {
            csl: citemate::CslMode::parse("金融研究").unwrap(),
            ..Default::default()
        },
    );
    assert_eq!(r.stats().matched, 1);
    assert!(!r.has_errors());
    let path = p.with_extension("csl");
    std::fs::write(&path,r#"<style xmlns="http://purl.org/net/xbiblio/csl" class="in-text" version="1.0">
    <info><title>中文覆盖</title><id>urn:test:dual</id><category citation-format="author-date"/></info>
    <macro name="zh"><names variable="author"><name and="text" et-al-min="3"/></names></macro>
    <citation et-al-min="2" et-al-use-first="1"><layout locale="zh-CN"><group delimiter="，"><text macro="zh"/><date variable="issued"/></group></layout><layout><group delimiter=", "><names variable="author"/><date variable="issued"/></group></layout></citation>
    <bibliography><layout locale="zh"/><layout/></bibliography></style>"#).unwrap();
    let r = check_document(
        &p,
        &CheckOptions {
            csl: citemate::CslMode::File(path),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(r.csl_summary().unwrap().contains("0 处格式差异"));
}

#[test]
fn fixture_csl_local_numeric_layout_adds_only_requested_form() {
    let body = ["Evidence (1), year (2020).", "References", "[1] First."]
        .map(paragraph)
        .concat();
    let (plain, path) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert!(plain.citations.is_empty());
    let csl = path.with_extension("csl");
    std::fs::write(&csl,r#"<style xmlns="http://purl.org/net/xbiblio/csl" class="in-text" version="1.0">
        <info><title>Numbers</title><id>https://example.org/num</id><category citation-format="numeric"/></info>
        <citation><layout prefix="(" suffix=")" delimiter=", "><text variable="citation-number"/></layout></citation>
        </style>"#).unwrap();
    let options = CheckOptions {
        csl: citemate::CslMode::File(csl),
        ..Default::default()
    };
    let r = check_document(&path, &options).unwrap();
    assert_eq!(r.citations.len(), 1);
    assert_eq!(r.stats().matched, 1);
    assert!(!r.has_errors());
}

#[test]
fn fixture_csl_year_suffix_requires_evidence_and_retains_ambiguity() {
    let body = [
        "(Smith, 2020)",
        "References",
        "Smith, J. (2020a). Alpha.",
        "Smith, J. (2020b). Beta.",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(
        &mini_docx(&body),
        &CheckOptions {
            csl: citemate::CslMode::parse("apa").unwrap(),
            ..Default::default()
        },
    );
    assert_eq!(r.stats().matched, 0);
    assert_eq!(r.citations[0].candidate_reference_ids.len(), 2);
    assert!(r.rows.iter().any(|row| row.status == "CSL 格式"
        && row.message.contains("2020a")
        && row.message.contains("2020b")));
}

#[test]
fn fixture_csl_author_rules_are_opt_in() {
    let body = [
        "(Smith et al., 2020) (Smith 2020)",
        "References",
        "Smith, J., &amp; Jones, M. (2020). Work.",
    ]
    .map(paragraph)
    .concat();
    let bytes = mini_docx(&body);
    let (ordinary, path) = check_fixture(&bytes, &CheckOptions::default());
    let r = check_document(
        &path,
        &CheckOptions {
            csl: citemate::CslMode::parse("apa").unwrap(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(ordinary.stats().matched, r.stats().matched);
    assert!(!ordinary.has_errors());
    assert_eq!(count_status(&r.rows, "诊断", "CSL 格式"), 2);
    assert!(r.rows.iter().any(|row| row.message.contains("省略")));
    assert!(r.rows.iter().any(|row| row.message.contains("分隔")));
}

#[test]
fn fixture_author_year_bidirectional_matching() {
    let body = format!(
        "{}{}{}",
        paragraph("已有研究支持该结论（张三，2020）。"),
        paragraph("参考文献"),
        paragraph("[1] 张三：《示例标题》，《示例期刊》2020年第1期。"),
    );
    let bytes = mini_docx(&body);
    let (result, _path) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(result.citations.len(), 1, "应识别 1 条文内引文");
    assert_eq!(result.references.len(), 1, "应识别 1 条参考文献");
    assert_eq!(
        count_status(&result.rows, "文内引文", "已匹配"),
        1,
        "正文引文应与参考文献匹配"
    );
    assert_eq!(
        count_status(&result.rows, "参考文献", "已引用"),
        1,
        "参考文献应被正文引用"
    );
}

#[test]
fn fixture_numeric_style_matching() {
    let body = format!(
        "{}{}{}",
        paragraph("相关机制见文末[1]。"),
        paragraph("参考文献"),
        paragraph("[1] 张三：《示例标题》，《示例期刊》2020年第1期。"),
    );
    let bytes = mini_docx(&body);
    let options = CheckOptions {
        citation_style: citemate::CitationStyle::Numeric,
        ..CheckOptions::default()
    };
    let (result, _path) = check_fixture(&bytes, &options);
    assert_eq!(result.citations.len(), 1);
    assert_eq!(
        count_status(&result.rows, "文内引文", "已匹配"),
        1,
        "数字引文应按编号匹配"
    );
}

#[test]
fn fixture_reference_number_variants() {
    for label in ["[7]", "［７］", "7. ", "７） "] {
        let body = format!(
            "{}{}{}",
            paragraph("相关研究[7]。"),
            paragraph("参考文献"),
            paragraph(&format!("{label}张三. 标题[J]. 期刊, 2020."))
        );
        for style in [
            citemate::CitationStyle::Auto,
            citemate::CitationStyle::Numeric,
        ] {
            let options = CheckOptions {
                citation_style: style,
                ..CheckOptions::default()
            };
            let (result, _) = check_fixture(&mini_docx(&body), &options);
            assert_eq!(result.references[0].number, Some(7), "{label}");
            assert_eq!(
                count_status(&result.rows, "文内引文", "已匹配"),
                1,
                "{label}"
            );
        }
    }
}

fn numbered_paragraph(text: &str) -> String {
    format!(
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
    )
}

fn numbered_docx(body: &str) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new_append(std::io::Cursor::new(mini_docx(body))).unwrap();
    zip.start_file(
        "word/numbering.xml",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(br#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="7"/><w:numFmt w:val="decimal"/><w:lvlText w:val="[%1]"/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#).unwrap();
    zip.finish().unwrap().into_inner()
}

#[test]
fn fixture_word_automatic_reference_numbers() {
    let body = [
        paragraph("相关研究[7]。"),
        paragraph("参考文献"),
        numbered_paragraph("张三. 标题[J]. 期刊, 2020."),
    ]
    .concat();
    let bytes = numbered_docx(&body);
    for style in [
        citemate::CitationStyle::Auto,
        citemate::CitationStyle::Numeric,
    ] {
        let (result, _) = check_fixture(
            &bytes,
            &CheckOptions {
                citation_style: style,
                ..CheckOptions::default()
            },
        );
        assert_eq!(result.references[0].number, Some(7));
        assert_eq!(count_status(&result.rows, "文内引文", "已匹配"), 1);
    }
}

#[test]
fn fixture_terminal_initials_author_year_matching() {
    let body = format!(
        "{}{}{}",
        paragraph("Smith and Doe (2020) agree."),
        paragraph("References"),
        paragraph("Smith J, Doe J. 2020. Title. Journal.")
    );
    let (result, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(result.references[0].authors, vec!["smith", "doe"]);
    assert_eq!(count_status(&result.rows, "文内引文", "已匹配"), 1);
}

#[test]
fn fixture_numeric_intervals_are_not_citations() {
    let body = format!(
        "{}{}{}{}{}{}",
        paragraph(
            "区间（[4,20]）的收益、[4,20]内的收益、范围[0,1]之间。文献[4,20]支持结论，另见[4]。"
        ),
        "<w:tbl><w:tr><w:tc><w:p><w:r><w:t>CAR[4,20]</w:t></w:r></w:p></w:tc></w:tr></w:tbl>",
        paragraph("参考文献"),
        paragraph("[4] 张三. 标题[J]. 2020."),
        paragraph("[20] 李四. 标题[J]. 2021."),
        paragraph("附录")
    );
    let (result, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(result.citations.len(), 3);
    assert_eq!(count_status(&result.rows, "文内引文", "已匹配"), 3);
}

#[test]
fn fixture_auto_detects_mixed_citation_formats_and_ignores_formula_like_numbers() {
    // 最小混用夹具：作者—年份与方括号数字各出现；圆括号数字和纯数字上标
    // 模拟公式/表格编号，不应进入自动引文列表。
    let body = format!(
        r#"<w:p><w:r><w:t xml:space="preserve">作者研究（张三，2020）；方括号[2]、[3]；圆括号（4）；上标</w:t></w:r><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:t>5</w:t></w:r><w:r><w:t>。</w:t></w:r></w:p>{}{}{}{}{}{}"#,
        paragraph("参考文献"),
        paragraph("[1] 张三：《示例标题》，《示例期刊》2020年第1期。"),
        paragraph("[2] 李四：《第二篇》，《示例期刊》2019年第2期。"),
        paragraph("[3] 王五：《第三篇》，《示例期刊》2018年第3期。"),
        paragraph("[4] 赵六：《第四篇》，《示例期刊》2017年第4期。"),
        paragraph("[5] 周七：《第五篇》，《示例期刊》2016年第5期。"),
    );
    let bytes = mini_docx(&body);
    let (result, path) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(
        result.citations.len(),
        3,
        "自动模式只应识别作者—年份和方括号数字"
    );
    assert!(result
        .citations
        .iter()
        .all(|citation| citation.status == citemate::CitationStatus::Matched));
    assert!(result.references.iter().all(|reference| {
        reference.number.is_some() && reference.year.is_some() && !reference.authors.is_empty()
    }));
    assert_eq!(
        count_status(&result.rows, "诊断", "格式混用"),
        1,
        "混用汇总诊断应只生成一行"
    );
    assert_eq!(
        result.citation_style,
        citemate::CitationStyle::Numeric,
        "方括号数字应推断为数字编号主格式"
    );
    assert_eq!(
        count_status(&result.rows, "诊断", "偏离主格式"),
        1,
        "作者—年份引文应是唯一偏离主格式的位置"
    );
    assert_eq!(count_status(&result.rows, "诊断", "主格式不确定"), 0);
    assert!(result
        .rows
        .iter()
        .filter(|row| row.category == "文内引文")
        .all(|row| row.status == "已匹配"));

    let out = path.with_extension("highlight-mixed.docx");
    let summary = write_highlighted_docx(
        &path,
        &out,
        &result.citations,
        &result.references,
        RevisionView::Final,
    )
    .expect("混用高亮输出应成功");
    assert_eq!(summary.highlighted, 3);
    assert_eq!(summary.skipped, 0);
    assert_eq!(std::fs::read(&path).unwrap(), bytes, "源 DOCX 必须保持只读");
    let xml = highlighted_document_xml(&out);
    assert!(xml.matches("w:fill=\"B65C5C\"").count() >= 1);
}

#[test]
fn fixture_numeric_range_format_diagnostic_is_not_repeated_per_number() {
    let body = format!(
        "{}{}{}{}",
        paragraph("作者研究（张三，2020）；数字列表[2, 3]。"),
        paragraph("参考文献"),
        paragraph("[1] 张三：《示例标题》，《示例期刊》2020年第1期。"),
        paragraph("[2] 李四：《第二篇》，《示例期刊》2019年第2期。"),
    );
    let (result, _path) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(result.citations.len(), 3, "数字列表应展开为两个可匹配编号");
    assert_eq!(count_status(&result.rows, "诊断", "格式混用"), 1);
    assert_eq!(
        count_status(&result.rows, "诊断", "偏离主格式"),
        1,
        "同一数字列表表面位置只能生成一条格式诊断"
    );
}

#[test]
fn fixture_tied_formats_preserve_matches_and_count_separate_diagnostics() {
    let body = [
        paragraph("作者研究（张三，2020），数字引用[2]。"),
        paragraph("参考文献"),
        paragraph("[1] 张三：《示例标题》，《示例期刊》2020年第1期。"),
        paragraph("[2] 李四：《第二篇》，《示例期刊》2019年第2期。"),
    ]
    .concat();
    let (result, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    let stats = result.stats();
    assert_eq!(result.citation_style, citemate::CitationStyle::Auto);
    assert_eq!((stats.matched, stats.cited, stats.missing), (2, 2, 0));
    assert_eq!(count_status(&result.rows, "诊断", "主格式不确定"), 2);
    assert_eq!(stats.needs_review, 3);
    assert!(result.has_errors());
}

#[test]
fn fixture_duplicate_diagnostics_follow_first_appearance_and_keep_candidates_uncited() {
    let body = [
        "已有研究[7, 2]。",
        "参考文献",
        "[7] 甲",
        "[2] 乙",
        "[2] 丙",
        "[7] 丁",
    ]
    .into_iter()
    .map(paragraph)
    .collect::<String>();
    let (result, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    let duplicates: Vec<_> = result
        .rows
        .iter()
        .filter(|row| row.status == "重复参考键")
        .map(|row| row.reference_id.as_str())
        .collect();
    assert_eq!(duplicates, ["1;4", "2;3"]);
    let stats = result.stats();
    assert_eq!((stats.ambiguous, stats.matched, stats.uncited), (2, 0, 4));
    assert!(result.references.iter().all(|r| r.used_by.is_empty()));
}

#[test]
fn fixture_auto_infers_main_format_before_reporting_deviation() {
    let body = format!(
        "{}{}{}{}{}",
        paragraph("作者研究（张三，2020）；另一项研究（李四，2019）；数字引用[3]。"),
        paragraph("参考文献"),
        paragraph("[1] 张三：《示例标题》，《示例期刊》2020年第1期。"),
        paragraph("[2] 李四：《第二篇》，《示例期刊》2019年第2期。"),
        paragraph("[3] 王五：《第三篇》，《示例期刊》2018年第3期。"),
    );
    let (result, _path) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(result.citation_style, citemate::CitationStyle::AuthorYear);
    assert_eq!(count_status(&result.rows, "诊断", "格式混用"), 1);
    assert_eq!(count_status(&result.rows, "诊断", "偏离主格式"), 1);
    assert_eq!(count_status(&result.rows, "诊断", "主格式不确定"), 0);
    assert!(result
        .rows
        .iter()
        .filter(|row| row.category == "文内引文")
        .all(|row| row.status == "已匹配"));
}

#[test]
fn fixture_final_view_ignores_deleted_text() {
    // 最终版视图下，del 修订文字不应进入正文
    let deleted_para = r#"<w:p><w:del w:id="1"><w:r><w:delText>被删除的引文（李四，2019）。</w:delText></w:r></w:del><w:r><w:t>正常正文。</w:t></w:r></w:p>"#
        .to_string();
    let body = format!(
        "{}{}{}",
        deleted_para,
        paragraph("参考文献"),
        paragraph("[1] 张三：《示例标题》，《示例期刊》2020年第1期。"),
    );
    let bytes = mini_docx(&body);
    let (result, _path) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(result.citations.len(), 0, "最终版视图不应把删除文字当引文");
    assert_eq!(result.references.len(), 1, "参考文献区应正常识别");
}

#[test]
fn fixture_missing_reference_flagged() {
    let body = format!(
        "{}{}{}",
        paragraph("（张三，2020）发现水温上升。"),
        paragraph("参考文献"),
        paragraph("[1] 李四：《另一篇》，《期刊B》2019年第2期。"),
    );
    let bytes = mini_docx(&body);
    let (result, _path) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(
        count_status(&result.rows, "文内引文", "缺失条目"),
        1,
        "正文有引用而列表无对应时应标记缺失"
    );
    assert_eq!(
        count_status(&result.rows, "参考文献", "未被引用"),
        1,
        "列表有条目而正文未引用时应标记未引用"
    );
}

#[test]
fn fixture_mixed_width_parentheses_keep_following_citations() {
    // 回归：虚构中文用例中“全角开括号 + 半角闭括号”的混配对 `（2006)`
    // 曾让孤儿左括号残留在栈上，导致其后所有括号引文（梁星禾/白清阳等）
    // 全部丢失、对应参考文献被误判“未被引用”。
    let body = format!(
        "{}{}{}{}{}{}",
        paragraph("叶城和秦澜（2003）、郭亦松和杜启航（2006)发现水温上升；梁星禾（2003）观察到降温；白清阳（2004）另有记录。"),
        paragraph("参考文献"),
        paragraph("[1] 叶城，秦澜：《标题一》，《期刊A》2003年第1期。"),
        paragraph("[2] 郭亦松，杜启航：《标题二》，《期刊B》2006年第2期。"),
        paragraph("[3] 梁星禾：《标题三》，《期刊C》2003年第3期。"),
        paragraph("[4] 白清阳：《标题四》，《期刊D》2004年第4期。"),
    );
    let bytes = mini_docx(&body);
    let (result, _path) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(result.citations.len(), 4, "混配括号不应抑制其后引文的解析");
    assert_eq!(
        count_status(&result.rows, "参考文献", "已引用"),
        4,
        "四条参考文献都应被正文引用"
    );
}

#[test]
fn fixture_both_exports_protect_the_input_through_hard_links() {
    let body = ["引文[1]", "参考文献", "[1] 示例"]
        .into_iter()
        .map(paragraph)
        .collect::<String>();
    let bytes = mini_docx(&body);
    let (result, path) = check_fixture(&bytes, &CheckOptions::default());
    let csv = path.with_extension("alias.csv");
    let docx = path.with_extension("alias.docx");
    std::fs::hard_link(&path, &csv).unwrap();
    std::fs::hard_link(&path, &docx).unwrap();
    assert!(citemate::preflight_report_path(&csv, &path, true).is_err());
    assert!(citemate::preflight_highlight_path(&docx, &path, true).is_err());
    assert!(write_report(&result.rows, &csv, &path, true).is_err());
    assert!(citemate::write_highlighted_docx_with_palette_and_overwrite(
        &path,
        &docx,
        &result.citations,
        &result.references,
        RevisionView::Final,
        Default::default(),
        true,
    )
    .is_err());
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn fixture_write_report_preserves_source_sha() {
    let body = format!(
        "{}{}{}",
        paragraph("（张三，2020）的结论。"),
        paragraph("参考文献"),
        paragraph("[1] 张三：《示例标题》，《示例期刊》2020年第1期。"),
    );
    let bytes = mini_docx(&body);
    let (result, path) = check_fixture(&bytes, &CheckOptions::default());
    let report = path.with_extension("report.csv");
    write_report(&result.rows, &report, &path, true).expect("写报告应成功");
    // 源文件只读：核查后字节不变
    assert_eq!(std::fs::read(&path).unwrap(), bytes, "源 DOCX 必须保持只读");
}

/// 读取高亮 DOCX 的 word/document.xml 文本。
fn highlighted_document_xml(path: &std::path::Path) -> String {
    highlighted_part_xml(path, "word/document.xml")
}

fn highlighted_part_xml(path: &std::path::Path, part_name: &str) -> String {
    let file = std::fs::File::open(path).expect("高亮文件应可打开");
    let mut archive = zip::ZipArchive::new(file).expect("高亮文件应是 ZIP");
    let mut document = archive
        .by_name(part_name)
        .expect("高亮文件应含目标 XML 部件");
    let mut xml = String::new();
    document.read_to_string(&mut xml).unwrap();
    xml
}

#[test]
fn fixture_highlight_docx_marks_author_year_citations_read_only() {
    let body = format!(
        "{}{}{}{}",
        paragraph("（张三，2020）支持该结论；李四（2019）也认为如此。"),
        paragraph("参考文献"),
        paragraph("[1] 张三：《示例标题》，《示例期刊》2020年第1期。"),
        paragraph("[2] 李四：《另一篇》，《期刊B》2019年第2期。"),
    );
    let bytes = mini_docx(&body);
    let (result, path) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(result.citations.len(), 2, "应识别 2 条文内引文");
    let out = path.with_extension("highlight.docx");
    let summary = write_highlighted_docx(
        &path,
        &out,
        &result.citations,
        &result.references,
        RevisionView::Final,
    )
    .expect("高亮输出应成功");
    assert_eq!(summary.highlighted, 2, "两条引文都应被高亮");
    assert_eq!(summary.skipped, 0);
    // 源文件只读：高亮后字节不变
    assert_eq!(std::fs::read(&path).unwrap(), bytes, "源 DOCX 必须保持只读");
    let xml = highlighted_document_xml(&out);
    let document = roxmltree::Document::parse(&xml).expect("高亮后的 document.xml 应可解析");
    let highlighted_runs = document
        .descendants()
        .filter(|node| {
            node.is_element()
                && node.tag_name().name() == "shd"
                && node.attribute((
                    "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
                    "fill",
                )) == Some("3F8F6B")
        })
        .count();
    assert_eq!(highlighted_runs, 2, "两条引文都应被高亮");
    // 高亮拆分不得改变正文文本：拼接全部 w:t 后仍与原文一致。
    let text: String = document
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "t")
        .map(|node| node.text().unwrap_or_default())
        .collect();
    assert!(
        text.contains("（张三，2020）支持该结论；李四（2019）也认为如此。"),
        "正文文本必须完整保留，实际：{text}"
    );
    roxmltree::Document::parse(&xml).expect("高亮后的 document.xml 应可解析");
}

#[test]
fn fixture_highlight_docx_marks_footnote_and_endnote_citations() {
    let body = format!(
        r#"<w:p><w:r><w:t>正文说明。</w:t></w:r><w:r><w:footnoteReference w:id="1"/></w:r><w:r><w:endnoteReference w:id="2"/></w:r></w:p>{}{}{}"#,
        paragraph("参考文献"),
        paragraph("[1] 张三：《脚注示例》，《示例期刊》2020年第1期。"),
        paragraph("[2] 李四：《尾注示例》，《示例期刊》2019年第2期。"),
    );
    let footnotes = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:footnote w:id="1"><w:p><w:r><w:t>脚注说明（张三，2020）。</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
    let endnotes = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:endnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:endnote w:id="2"><w:p><w:r><w:t>尾注说明（李四，2019）。</w:t></w:r></w:p></w:endnote></w:endnotes>"#;
    let bytes = mini_docx_with_notes(&body, footnotes, endnotes);
    let (result, path) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(result.citations.len(), 2, "脚注和尾注各应识别 1 条引文");
    assert!(result
        .citations
        .iter()
        .all(|citation| citation.paragraph.note_type.is_some()));

    let out = path.with_extension("highlight-notes.docx");
    let summary = write_highlighted_docx(
        &path,
        &out,
        &result.citations,
        &result.references,
        RevisionView::Final,
    )
    .expect("脚注/尾注高亮输出应成功");
    assert_eq!(summary.highlighted, 2, "脚注和尾注引文都应被高亮");
    assert_eq!(summary.skipped, 0, "脚注和尾注不应再计入 skipped");
    assert_eq!(std::fs::read(&path).unwrap(), bytes, "源 DOCX 必须保持只读");

    let document_xml = highlighted_document_xml(&out);
    assert!(
        !document_xml.contains("w:shd"),
        "正文没有引文时不应误加高亮"
    );
    for (part_name, expected_text) in [
        ("word/footnotes.xml", "脚注说明（张三，2020）。"),
        ("word/endnotes.xml", "尾注说明（李四，2019）。"),
    ] {
        let xml = highlighted_part_xml(&out, part_name);
        let document = roxmltree::Document::parse(&xml).expect("高亮 note XML 应可解析");
        let highlighted = document
            .descendants()
            .filter(|node| {
                node.is_element()
                    && node.tag_name().name() == "shd"
                    && node.attribute((
                        "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
                        "fill",
                    )) == Some("3F8F6B")
            })
            .count();
        assert_eq!(highlighted, 1, "{part_name} 中的引文应有一个高亮标记");
        let text: String = document
            .descendants()
            .filter(|node| node.is_element() && node.tag_name().name() == "t")
            .map(|node| node.text().unwrap_or_default())
            .collect();
        assert!(text.contains(expected_text), "{part_name} 文本必须完整保留");
    }
}

#[test]
fn fixture_endnote_after_footnote_without_citations_keeps_its_position() {
    let body = format!(
        r#"<w:p><w:r><w:footnoteReference w:id="1"/><w:endnoteReference w:id="2"/></w:r></w:p>{}{}"#,
        paragraph("参考文献"),
        paragraph("[1] 李四：《示例》，《示例期刊》2019年第2期。"),
    );
    let footnotes = r#"<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:footnote w:id="1"><w:p><w:r><w:t>普通说明</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
    let endnotes = r#"<w:endnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:endnote w:id="2"><w:p><w:r><w:t>尾注引文[1]。</w:t></w:r></w:p></w:endnote></w:endnotes>"#;
    let bytes = mini_docx_with_notes(&body, footnotes, endnotes);
    let (result, path) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(result.citations.len(), 1);
    let out = path.with_extension("highlight.docx");
    let summary = write_highlighted_docx(
        &path,
        &out,
        &result.citations,
        &result.references,
        RevisionView::Final,
    )
    .unwrap();
    assert_eq!((summary.highlighted, summary.skipped), (1, 0));
    assert_eq!(highlighted_part_xml(&out, "word/footnotes.xml"), footnotes);
    let xml = highlighted_part_xml(&out, "word/endnotes.xml");
    let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let marked: Vec<_> = doc
        .descendants()
        .filter(|r| {
            r.has_tag_name((w, "r"))
                && r.descendants().any(|s| {
                    s.has_tag_name((w, "shd")) && s.attribute((w, "fill")) == Some("3F8F6B")
                })
        })
        .map(|r| {
            r.children()
                .find(|t| t.has_tag_name((w, "t")))
                .unwrap()
                .text()
                .unwrap()
        })
        .collect();
    assert_eq!(marked, ["[1]"]);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn fixture_nested_paragraphs_and_revisions_share_visible_coordinates() {
    let body = format!(
        r#"<w:sdt><w:sdtContent><w:tbl>
        <w:tr><w:trPr><w:del/></w:trPr><w:tc><w:p><w:r><w:t>原行[1]</w:t></w:r></w:p></w:tc></w:tr>
        <w:tr><w:trPr><w:ins/></w:trPr><w:tc><w:p><w:r><w:t>新行[2]</w:t></w:r></w:p></w:tc></w:tr>
        <w:tr><w:tc><w:p><w:r><w:t>前缀</w:t><w:tab/><w:br/><w:noBreakHyphen/><w:t>[3]</w:t></w:r>
        <w:r><w:pict><w:txbxContent><w:customXml><w:p>
        <mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006">
        <mc:Choice><w:r><w:t>框内[4]</w:t></w:r></mc:Choice>
        <mc:Fallback><w:r><w:t>备用[5]</w:t></w:r></mc:Fallback>
        </mc:AlternateContent></w:p></w:customXml></w:txbxContent></w:pict></w:r></w:p></w:tc></w:tr>
        </w:tbl></w:sdtContent></w:sdt>{}{}"#,
        paragraph("参考文献"),
        (1..=4)
            .map(|number| paragraph(&format!("[{number}] 文献。")))
            .collect::<String>()
    );
    let bytes = mini_docx(&body);
    for (revision_view, expected) in [
        (RevisionView::Final, vec![2, 3, 4]),
        (RevisionView::Original, vec![1, 3, 4]),
        (RevisionView::All, vec![1, 2, 3, 4]),
    ] {
        let options = CheckOptions {
            revision_view,
            ..CheckOptions::default()
        };
        let (result, path) = check_fixture(&bytes, &options);
        let numbers = |check: &CheckResult| {
            check
                .citations
                .iter()
                .map(|c| c.number.unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(numbers(&result), expected);
        let out = path.with_extension("highlight.docx");
        let summary = write_highlighted_docx(
            &path,
            &out,
            &result.citations,
            &result.references,
            revision_view,
        )
        .unwrap();
        assert_eq!((summary.highlighted, summary.skipped), (expected.len(), 0));
        let xml = highlighted_document_xml(&out);
        let document = roxmltree::Document::parse(&xml).unwrap();
        let highlighted = document
            .descendants()
            .filter(|node| {
                node.has_tag_name("shd")
                    && node.attribute((
                        "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
                        "fill",
                    )) == Some("3F8F6B")
            })
            .map(|node| {
                node.parent()
                    .unwrap()
                    .parent()
                    .unwrap()
                    .descendants()
                    .find(|n| n.has_tag_name("t"))
                    .unwrap()
                    .text()
                    .unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(
            highlighted,
            expected
                .iter()
                .map(|n| format!("[{n}]"))
                .collect::<Vec<_>>()
        );
        assert_eq!(numbers(&check_document(&out, &options).unwrap()), expected);
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
}

#[test]
fn fixture_highlight_docx_marks_numeric_citations_and_split_runs() {
    // 数字引文 + 同一引文文本被拆成多个 run（Word 常见）：高亮应跨 run 生效。
    let body = format!(
        "{}{}{}{}{}",
        r#"<w:p><w:r><w:t>相关机制见文末</w:t></w:r><w:r><w:t>[1]</w:t></w:r><w:r><w:t>与</w:t></w:r><w:r><w:t>[2, 4]</w:t></w:r><w:r><w:t>。</w:t></w:r></w:p>"#,
        paragraph("参考文献"),
        paragraph("[1] 张三：《示例标题》，《示例期刊》2020年第1期。"),
        paragraph("[2] 李四：《另一篇》，《期刊B》2019年第2期。"),
        paragraph("[4] 王五：《第三篇》，《期刊C》2018年第3期。"),
    );
    let bytes = mini_docx(&body);
    let options = CheckOptions {
        citation_style: citemate::CitationStyle::Numeric,
        ..CheckOptions::default()
    };
    let (result, path) = check_fixture(&bytes, &options);
    assert_eq!(result.citations.len(), 3, "应识别 3 条数字引文（1、2、4）");
    let out = path.with_extension("highlight-numeric.docx");
    let summary = write_highlighted_docx(
        &path,
        &out,
        &result.citations,
        &result.references,
        RevisionView::Final,
    )
    .expect("高亮输出应成功");
    assert_eq!(summary.highlighted, 3);
    assert_eq!(std::fs::read(&path).unwrap(), bytes, "源 DOCX 必须保持只读");
    let xml = highlighted_document_xml(&out);
    let document = roxmltree::Document::parse(&xml).expect("高亮后的 document.xml 应可解析");
    let text: String = document
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "t")
        .map(|node| node.text().unwrap_or_default())
        .collect();
    assert!(
        text.contains("相关机制见文末[1]与[2, 4]。"),
        "高亮拆分不得改变正文文本，实际：{text}"
    );
    assert!(
        text.contains("[1] 张三：《示例标题》，《示例期刊》2020年第1期。"),
        "参考文献条目应完整"
    );
    let highlighted_runs = document
        .descendants()
        .filter(|node| {
            node.is_element()
                && node.tag_name().name() == "shd"
                && node.attribute((
                    "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
                    "fill",
                )) == Some("3F8F6B")
        })
        .count();
    assert_eq!(
        highlighted_runs, 2,
        "两个引文区间（[1] 与 [2, 4]）各应有一个高亮标记"
    );
}

#[test]
fn fixture_highlight_rejects_same_path_and_missing_citations() {
    let body = format!(
        "{}{}{}",
        paragraph("（张三，2020）的结论。"),
        paragraph("参考文献"),
        paragraph("[1] 张三：《示例标题》，《示例期刊》2020年第1期。"),
    );
    let bytes = mini_docx(&body);
    let (result, path) = check_fixture(&bytes, &CheckOptions::default());
    // 输出路径与输入相同必须拒绝（防覆盖）
    let error = write_highlighted_docx(
        &path,
        &path,
        &result.citations,
        &result.references,
        RevisionView::Final,
    )
    .expect_err("输出路径等于输入时应报错");
    assert!(
        format!("{error:#}").contains("不能与输入"),
        "错误应提示不能覆盖原稿"
    );
    // 无引文时也能输出（0 高亮，但结构完整）
    let out = path.with_extension("highlight-empty.docx");
    let summary = write_highlighted_docx(&path, &out, &[], &result.references, RevisionView::Final)
        .expect("空引文应可输出");
    assert_eq!(summary.highlighted, 0);
    let xml = highlighted_document_xml(&out);
    roxmltree::Document::parse(&xml).expect("空高亮也应产出合法 XML");
    assert!(!xml.contains("w:shd"), "无引文时不应出现高亮标记");
}

#[test]
fn fixture_highlight_colors_by_status_and_marks_uncited_references_red() {
    // 引文按状态分色：已匹配绿、缺失条目红；未被引用的参考文献整段标红。
    let body = format!(
        "{}{}{}{}",
        paragraph("（张三，2020）支持该结论；（王五，2018）也认为如此。"),
        paragraph("参考文献"),
        paragraph("[1] 张三：《示例标题》，《示例期刊》2020年第1期。"),
        paragraph("[2] 李四：《另一篇》，《期刊B》2019年第2期。"),
    );
    let bytes = mini_docx(&body);
    let (result, path) = check_fixture(&bytes, &CheckOptions::default());
    let out = path.with_extension("highlight-colors.docx");
    let summary = write_highlighted_docx(
        &path,
        &out,
        &result.citations,
        &result.references,
        RevisionView::Final,
    )
    .expect("高亮输出应成功");
    assert_eq!(summary.highlighted, 2);
    assert_eq!(summary.red_references, 1, "李四条目未被引用应标红");
    assert_eq!(std::fs::read(&path).unwrap(), bytes, "源 DOCX 必须保持只读");
    let xml = highlighted_document_xml(&out);
    let document = roxmltree::Document::parse(&xml).expect("高亮后的 document.xml 应可解析");
    let colors: Vec<&str> = document
        .descendants()
        .filter(|node| {
            node.is_element()
                && node.tag_name().name() == "shd"
                && node
                    .attribute((
                        "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
                        "fill",
                    ))
                    .is_some()
        })
        .map(|node| {
            node.attribute((
                "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
                "fill",
            ))
            .unwrap_or_default()
        })
        .collect();
    assert!(
        colors.contains(&"3F8F6B"),
        "已匹配引文应为绿色，实际：{colors:?}"
    );
    assert!(
        colors.contains(&"B65C5C"),
        "缺失引文与未被引用参考文献应为红色，实际：{colors:?}"
    );
}

#[test]
fn fixture_highlight_missing_with_candidate_is_yellow() {
    // 缺失引文但能模糊匹配上（年份±1 给出候选提示）→ 黄色；
    // 与同 run 内已匹配引文的绿色各自着色（回归：同 run 多色拆分）。
    let body = format!(
        "{}{}{}",
        paragraph("（张三，2020）支持该结论；（张三，2019）也认为如此。"),
        paragraph("参考文献"),
        paragraph("[1] 张三：《示例标题》，《示例期刊》2020年第1期。"),
    );
    let bytes = mini_docx(&body);
    let (result, path) = check_fixture(&bytes, &CheckOptions::default());
    // 2020 严格匹配、2019 缺失但有年份±1 候选
    let matched = result
        .citations
        .iter()
        .filter(|c| c.raw.contains("2020"))
        .count();
    let missing_with_candidate = result
        .citations
        .iter()
        .filter(|c| c.raw.contains("2019") && !c.candidate_reference_ids.is_empty())
        .count();
    assert_eq!(matched, 1);
    assert_eq!(missing_with_candidate, 1, "2019 引文应有候选提示");
    let out = path.with_extension("highlight-missing-cand.docx");
    let summary = write_highlighted_docx(
        &path,
        &out,
        &result.citations,
        &result.references,
        RevisionView::Final,
    )
    .expect("高亮输出应成功");
    assert_eq!(summary.highlighted, 2);
    assert_eq!(std::fs::read(&path).unwrap(), bytes, "源 DOCX 必须保持只读");
    let xml = highlighted_document_xml(&out);
    let document = roxmltree::Document::parse(&xml).expect("高亮后的 document.xml 应可解析");
    let colors: Vec<&str> = document
        .descendants()
        .filter(|node| {
            node.is_element()
                && node.tag_name().name() == "shd"
                && node
                    .attribute((
                        "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
                        "fill",
                    ))
                    .is_some()
        })
        .map(|node| {
            node.attribute((
                "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
                "fill",
            ))
            .unwrap_or_default()
        })
        .collect();
    assert!(
        colors.contains(&"3F8F6B"),
        "已匹配引文应为绿色，实际：{colors:?}"
    );
    assert!(
        colors.contains(&"A8792E"),
        "有候选的缺失引文应标黄，实际：{colors:?}"
    );
    assert!(
        !colors.contains(&"B65C5C"),
        "本场景不应出现红色（无未引用参考、缺失引文有候选），实际：{colors:?}"
    );
}

/// 中文条目作者用半角逗号分隔（`林文远,周晴,2014`）时，正文双作者引文必须能严格匹配。
///
/// 回归：引述词用例的这类条目被截断成单作者，正文 `（如林文远，周晴，2014）`
/// 无法匹配，条目被误报「未被引用」。
#[test]
fn fixture_comma_separated_chinese_authors_match() {
    let body = format!(
        "{}{}{}",
        paragraph("较新的记录采取另一种测量方法（如林文远，周晴，2014）。"),
        paragraph("参考文献"),
        paragraph("[1] 林文远,周晴,2014:《星岛海岸标志物的识别、测量与分类》,《示例测量研究》第8期,第236–249页。"),
    );
    let bytes = mini_docx(&body);
    let (result, _path) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(result.references.len(), 1, "应识别 1 条参考文献");
    assert_eq!(
        result.references[0].authors,
        vec!["林文远".to_owned(), "周晴".to_owned()],
        "半角逗号分隔的两位作者都必须解析出来"
    );
    assert_eq!(result.citations.len(), 1, "应识别 1 条文内引文");
    assert_eq!(
        result.citations[0].authors,
        vec!["林文远".to_owned(), "周晴".to_owned()],
        "引文侧同样要拆开逗号分隔的作者"
    );
    assert_eq!(
        count_status(&result.rows, "文内引文", "已匹配"),
        1,
        "双作者引文应严格匹配该条目"
    );
    assert_eq!(
        count_status(&result.rows, "参考文献", "未被引用"),
        0,
        "不得误报未被引用"
    );
}

/// 引用出处类引述词（如/见/参见/根据）在括号式引文中必须剥离，否则首位作者键被
/// 污染，引文误报「缺失条目」且对应条目误报「未被引用」。
///
/// 回归：引述词用例 `（如余青禾和罗南辰，2012；…）`、`（如何田，2001；…）`
/// 解析后，首位作者应分别为余青禾、何田。
#[test]
fn fixture_quotation_lead_in_is_stripped_from_citation() {
    let body = format!(
        "{}{}{}{}",
        paragraph("相关研究给出了不同解释（如余青禾和罗南辰，2012；李四，2019）。"),
        paragraph("参考文献"),
        paragraph("[1] 余青禾，罗南辰，2012：《示例标题》，《示例期刊》第8期。"),
        paragraph("[2] 李四，2019：《另一标题》，《示例期刊》第1期。"),
    );
    let bytes = mini_docx(&body);
    let (result, _path) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(result.citations.len(), 2, "应识别 2 条文内引文");
    assert!(
        result
            .citations
            .iter()
            .all(|citation| citation.authors[0] != "如余青禾"),
        "引述词不得并入首位作者键：{:?}",
        result
            .citations
            .iter()
            .map(|citation| citation.authors.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        count_status(&result.rows, "文内引文", "已匹配"),
        2,
        "剥离引述词后两处引文都应严格匹配"
    );
    assert_eq!(
        count_status(&result.rows, "参考文献", "已引用"),
        2,
        "两条参考文献都应被判为已引用"
    );
    assert_eq!(
        count_status(&result.rows, "参考文献", "未被引用"),
        0,
        "不得因引述词污染作者键而误报未被引用"
    );
}

#[test]
fn fixture_highlight_strips_narrative_connectors_and_stops_at_bracket() {
    // 叙述式引文：中文连接词（本文参考）不应进入高亮，且高亮止于闭括号，
    // 不得扩展到闭括号后的整句（回归：run 部分覆盖曾被误判为整 run 高亮）。
    let body = format!(
        "{}{}{}{}",
        paragraph("本文参考张三（2020）的方法设置观测点。"),
        "<w:p><w:r><w:t>过街时间见张</w:t></w:r><w:r><w:t>三（2020）。</w:t></w:r></w:p>",
        paragraph("参考文献"),
        paragraph("[1] 张三：《示例标题》，《示例期刊》2020年第1期。"),
    );
    let bytes = mini_docx(&body);
    let (result, path) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(result.citations.len(), 2);
    let out = path.with_extension("highlight-connector.docx");
    let summary = write_highlighted_docx(
        &path,
        &out,
        &result.citations,
        &result.references,
        RevisionView::Final,
    )
    .expect("高亮输出应成功");
    assert_eq!(summary.highlighted, 2);
    assert_eq!(std::fs::read(&path).unwrap(), bytes, "源 DOCX 必须保持只读");
    let xml = highlighted_document_xml(&out);
    let document = roxmltree::Document::parse(&xml).expect("高亮后的 document.xml 应可解析");
    let highlighted_text: String = document
        .descendants()
        .filter(|node| {
            node.is_element()
                && node.tag_name().name() == "r"
                && node
                    .descendants()
                    .any(|child| child.tag_name().name() == "shd")
        })
        .flat_map(|run| {
            run.descendants()
                .filter(|node| node.tag_name().name() == "t")
                .map(|node| node.text().unwrap_or_default())
        })
        .collect();
    assert_eq!(
        highlighted_text, "张三（2020）张三（2020）",
        "高亮应精确到作者+括号年份，实际：{highlighted_text}"
    );
    // 正文其余文本完整保留
    let all_text: String = document
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "t")
        .map(|node| node.text().unwrap_or_default())
        .collect();
    assert!(all_text.contains("本文参考张三（2020）的方法设置观测点。"));
    assert!(all_text.contains("过街时间见张三（2020）。"));
}

/// 开发机在同步后指定 CSL_DOMESTIC 存档，按每份真实源文件对照内置规则。
#[test]
#[ignore = "专项：需 CSL_DOMESTIC 指向中文社区源存档"]
fn library_all_chinese_files_match_embedded_profiles() {
    use citemate::{csl_catalog, CslMode};
    let archive = std::fs::File::open(std::env::var_os("CSL_DOMESTIC").unwrap()).unwrap();
    let mut zip = zip::ZipArchive::new(archive).unwrap();
    let prefix = zip
        .by_index(0)
        .unwrap()
        .name()
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .to_string();
    let text = [
        "（张三和李四，2020；Smith &amp; Jones, 2021）和 [1]。",
        "参考文献",
        "[1] 张三、李四：《甲文》，《测试期刊》2020年第1期。",
        "[2] Smith, J., &amp; Jones, R. (2021). Beta.",
    ]
    .map(paragraph)
    .concat();
    let fixture = mini_docx(&text);
    let (_, doc) = check_fixture(&fixture, &CheckOptions::default());
    let folder = doc.with_extension("styles");
    std::fs::create_dir(&folder).unwrap();
    let mut supported = 0;
    let mut unavailable = 0;
    for (i, entry) in csl_catalog()
        .entries()
        .iter()
        .filter(|e| e.is_chinese())
        .enumerate()
    {
        let source = folder.join(format!("{i}.csl"));
        let mut file = std::fs::File::create_new(&source).unwrap();
        std::io::copy(
            &mut zip.by_name(&format!("{prefix}/{}", entry.path)).unwrap(),
            &mut file,
        )
        .unwrap();
        drop(file);
        let check = |mode| {
            check_document(
                &doc,
                &CheckOptions {
                    csl: mode,
                    ..Default::default()
                },
            )
        };
        let local = check(CslMode::File(source));
        if entry.available() {
            let embedded = check(CslMode::parse(&entry.key).unwrap()).unwrap();
            let local = local.unwrap();
            assert_eq!(embedded.csl_summary(), local.csl_summary(), "{}", entry.key);
            let issues = |r: &CheckResult| {
                r.rows
                    .iter()
                    .filter(|row| matches!(row.status.as_str(), "CSL 格式" | "文末格式"))
                    .map(|row| (row.raw_text.clone(), row.message.clone()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(issues(&embedded), issues(&local), "{}", entry.key);
            assert_eq!(embedded.stats().matched, 3, "{}", entry.key);
            supported += 1;
        } else {
            assert!(
                local.is_err() && CslMode::parse(&entry.key).is_err(),
                "{}",
                entry.key
            );
            unavailable += 1;
        }
    }
    assert_eq!((supported, unavailable), (309, 56));
    assert_eq!(std::fs::read(&doc).unwrap(), fixture);
}

#[test]
#[ignore = "专项：全库逐份只读核查同一文稿"]
fn library_every_supported_entry_runs_offline_on_a_word_fixture() {
    use citemate::{csl_catalog, CslMode};
    let text = [
        "(Smith, 2020) [1]",
        "References",
        "[1] Smith, J. (2020). Alpha.",
    ]
    .map(paragraph)
    .concat();
    let (_, doc) = check_fixture(&mini_docx(&text), &CheckOptions::default());
    let mut checked = 0;
    for s in csl_catalog().entries().iter().filter(|s| s.available()) {
        let r = check_document(
            &doc,
            &CheckOptions {
                csl: CslMode::Library(s),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(r.csl_summary().unwrap().starts_with(&s.title), "{}", s.key);
        assert_eq!(r.stats().matched, 2, "{}", s.key);
        checked += 1;
    }
    assert_eq!(checked, 10425);
}

#[test]
fn library_eight_finance_journals_distinguish_correct_and_incorrect_chinese_citations() {
    for journal in [
        "金融研究",
        "经济研究",
        "管理世界",
        "会计研究",
        "中国工业经济",
        "经济学（季刊）",
        "财经研究",
        "世界经济",
    ] {
        let (names, left, sep, right) = match journal {
            "会计研究" => ("张三和李四", "(", ", ", ")"),
            "管理世界" => ("张三、李四", "（", "，", "）"),
            _ => ("张三和李四", "（", "，", "）"),
        };
        let good = format!("{left}{names}{sep}2020{right}。{left}王五等{sep}2021{right}。");
        let bad = format!("{left}张三等{sep}2020{right}。{left}王五等 2021{right}。");
        for (text, errors) in [(good, 0), (bad, 2)] {
            let body = [
                text.as_str(),
                "参考文献",
                "张三、李四：《甲文》，《测试期刊》2020年第1期。",
                "王五、赵六、钱七：《乙文》，《测试期刊》2021年第2期。",
            ]
            .map(paragraph)
            .concat();
            let (r, _) = check_fixture(
                &mini_docx(&body),
                &CheckOptions {
                    csl: citemate::CslMode::parse(journal).unwrap(),
                    ..Default::default()
                },
            );
            assert_eq!(r.stats().matched, 2, "{journal} {text}");
            assert_eq!(r.stats().cited, 2, "{journal} {text}");
            assert_eq!(
                count_status(&r.rows, "诊断", "CSL 格式"),
                errors,
                "{journal} {text}"
            );
        }
    }
}

#[test]
fn reader_keeps_uncited_body_and_nested_paragraphs_in_document_order() {
    let body = format!(
        r#"{}<w:tbl><w:tr><w:tc>{}</w:tc></w:tr></w:tbl>
        <w:p><w:r><w:pict><w:txbxContent>{}</w:txbxContent></w:pict></w:r></w:p>
        <w:p><w:r><w:t>注释锚点</w:t><w:footnoteReference w:id="1"/><w:endnoteReference w:id="2"/></w:r></w:p>
        {}{}{}"#,
        paragraph("无引文段落"),
        paragraph("表格"),
        paragraph("文本框"),
        paragraph("正文结尾"),
        paragraph("参考文献"),
        paragraph("[1] 示例. 2024.")
    );
    let foot = r#"<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:footnote w:id="1"><w:p><w:r><w:t>脚注</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
    let end = r#"<w:endnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:endnote w:id="2"><w:p><w:r><w:t>尾注</w:t></w:r></w:p></w:endnote></w:endnotes>"#;
    let bytes = mini_docx_with_notes(&body, foot, end);
    for include_notes in [true, false] {
        let (result, path) = check_fixture(
            &bytes,
            &CheckOptions {
                include_notes,
                ..Default::default()
            },
        );
        let mut texts = vec!["无引文段落", "表格", "文本框", "注释锚点"];
        if include_notes {
            texts.extend(["脚注", "尾注"]);
        }
        texts.push("正文结尾");
        assert_eq!(
            result
                .body
                .iter()
                .map(|p| p.text.as_str())
                .collect::<Vec<_>>(),
            texts
        );
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}
