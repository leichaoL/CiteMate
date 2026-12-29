//! 刊名的直接字体设置按可见文字取证，不能因 Word 分片丢失或借用相邻文字。
use super::{check_fixture, mini_docx, paragraph, CheckOptions, CheckResult};
use citemate::{CslMode, FormatRule};

const QJE: &str = "the-quarterly-journal-of-economics";

const TAIL: &str = "<w:r><w:t>, 14(2), 11-18. https://doi.org/10.1234/demo</w:t></w:r>";

fn check(entry: &str, style: &str) -> CheckResult {
    let body = format!(
        "{}{}<w:p>{entry}</w:p>",
        paragraph("(Smith 2021)"),
        paragraph("References"),
    );
    let options = CheckOptions {
        csl: CslMode::parse(style).unwrap(),
        ..Default::default()
    };
    let bytes = mini_docx(&body);
    let (doc, path) = check_fixture(&bytes, &options);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert_eq!(doc.references.len(), 1);
    assert_eq!(doc.citations.len(), 1);
    assert_eq!(doc.citations[0].matched_reference_ids, [1]);
    assert_eq!(doc.references[0].used_by, [1]);
    doc
}

fn assert_journal(entry: &str, name: &str, style: &str, expected: Option<bool>) -> CheckResult {
    let doc = check(&format!("{entry}{TAIL}"), style);
    let record = &doc.bibliography[0];
    assert_eq!(record.container.as_deref(), Some(name), "{entry}");
    assert_eq!(record.italic, expected, "{entry}");
    let warnings = doc
        .rows
        .iter()
        .filter(|row| row.format_rules().contains(&FormatRule::ItalicJournal))
        .count();
    assert_eq!(
        warnings,
        usize::from(style == QJE && expected == Some(false)),
        "{entry}"
    );
    doc
}

fn run(text: &str, italic: &str) -> String {
    format!(r#"<w:r><w:rPr>{italic}</w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}

const LEAD: &str = r#"<w:r><w:t xml:space="preserve">Smith, J. (2021). Alpha. </w:t></w:r>"#;
const OFF: &str = r#"<w:i w:val="0"/>"#;
const ON: &str = "<w:i/>";

#[test]
fn same_setting_survives_text_and_run_boundaries() {
    let name = "Revue d’Été";
    for (left, right, expected) in [
        (OFF, r#"<w:i w:val="off"/>"#, false),
        (ON, r#"<w:i w:val="1"/>"#, true),
    ] {
        for (i, _) in name.char_indices().skip(1) {
            let (a, b) = name.split_at(i);
            let texts = run(
                &format!(r#"{a}</w:t><w:t/><w:t xml:space="preserve">{b}"#),
                left,
            );
            let runs = format!(
                r#"{}<w:proofErr w:type="spellStart"/><w:bookmarkStart w:id="5" w:name="mark"/>{}<w:bookmarkEnd w:id="5"/><w:proofErr w:type="spellEnd"/>"#,
                run(a, left),
                run(b, right)
            );
            for content in [texts, runs] {
                assert_journal(&format!("{LEAD}{content}"), name, QJE, Some(expected));
            }
        }
    }
}

#[test]
fn mixed_and_uncovered_characters_do_not_supply_a_setting() {
    for gap in ["", ON] {
        let entry = format!(
            "{LEAD}{}{}{}",
            run("Journal", OFF),
            run(" ", gap),
            run("of Examples", OFF)
        );
        assert_journal(&entry, "Journal of Examples", QJE, None);
    }
    let entry = format!("{LEAD}{}{}", run("Journal of ", OFF), run("Examples", OFF));
    assert_journal(&entry, "Journal of Examples", "apa", Some(false));
}

#[test]
fn word_properties_and_explicit_values_are_required() {
    for (properties, expected) in [
        (r#"<x:i w:val="0"/>"#, None),
        (r#"<w:i x:val="0"/>"#, Some(true)),
        (r#"<w:i x:val="on" w:val="false"/>"#, Some(false)),
        (r#"<v:i v:val="on"/>"#, Some(true)),
        (r#"<w:i w:val="maybe"/>"#, None),
        (r#"<w:i/><w:i w:val="0"/>"#, None),
        (r#"<w:i w:val="true"/>"#, Some(true)),
    ] {
        let entry = format!(
            r#"{LEAD}<w:r xmlns:x="urn:extension" xmlns:v="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:rPr>{properties}</w:rPr><w:t>Journal of Examples</w:t></w:r>"#
        );
        assert_journal(&entry, "Journal of Examples", QJE, expected);
    }
}

fn repeated_name(title: &str, actual: &str, separator: &str, prefix: &str) -> String {
    format!(
        r#"<w:r><w:t xml:space="preserve">　 Smith, J. (2021). {prefix}</w:t></w:r>{title}{separator}{actual}"#
    )
}

#[test]
fn actual_journal_after_the_title_supplies_the_setting() {
    let name = "Journal of Examples";
    for (title_format, journal_format, expected) in [
        (ON, OFF, Some(false)),
        (OFF, ON, Some(true)),
        (OFF, "", None),
    ] {
        for prefix in ["News about ", ""] {
            let entry = repeated_name(
                &run(name, title_format),
                &run(name, journal_format),
                &run(". ", ""),
                prefix,
            );
            assert_journal(&entry, name, QJE, expected);
        }
    }
}

#[test]
fn a_later_paragraph_cannot_borrow_the_title_setting() {
    let name = "Journal of Examples";
    let entry = repeated_name(
        &run(name, OFF),
        &run(name, ON),
        "<w:r><w:t>.</w:t></w:r></w:p><w:p>",
        "News about ",
    );
    let checked = assert_journal(&entry, name, QJE, None);
    assert_eq!(checked.references[0].paragraph_ids.len(), 2);
    assert_eq!(
        checked.bibliography[0].title.as_deref(),
        Some("News about Journal of Examples")
    );
}

#[test]
fn multiple_possible_locations_leave_italic_unknown() {
    let name = "Journal of Examples";
    let body = format!("{LEAD}{}", run(name, OFF));
    // 文章后附说明第二次提及同一刊名。
    let trailing = format!("{body}{TAIL}{}{}", run(" Reprinted by ", ""), run(name, ON));
    let doc = check(&trailing, QJE);
    let record = &doc.bibliography[0];
    assert_eq!(record.container.as_deref(), Some(name));
    assert_eq!(record.italic, None);
    assert!(doc
        .rows
        .iter()
        .all(|row| !row.format_rules().contains(&FormatRule::ItalicJournal)));
}

#[test]
fn a_name_in_a_link_is_not_a_second_journal() {
    for suffix in [
        "https://doi.org/10.7554/eLife.12345",
        "DOI: 10.7554/eLife.12345",
        "10.7554/eLife.12345",
        "https://doi.org/10.7554%2feLife.12345",
        "https://example.org/eLife",
    ] {
        let entry = format!(
            "{LEAD}{}{}",
            run("eLife", OFF),
            run(&format!(", 14(2), 11-18. {suffix}"), "")
        );
        let doc = check(&entry, QJE);
        let record = &doc.bibliography[0];
        assert_eq!(record.container.as_deref(), Some("eLife"));
        assert_eq!(record.italic, Some(false), "{suffix}");
        assert!(doc
            .rows
            .iter()
            .any(|r| r.format_rules().contains(&FormatRule::ItalicJournal)));
    }
}
