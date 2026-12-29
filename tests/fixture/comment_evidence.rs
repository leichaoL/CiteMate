//! 批注须解释所在位置的判定，同段重文与共用范围分别核对。
use super::{
    check_document, check_fixture, highlighted_part_xml, mini_docx, paragraph, word_field,
    CheckOptions, CheckResult, MENDELEY, ZOTERO,
};
use citemate::{
    write_review_docx, AuditKind, CommentScope, CslMode, HighlightPalette, ReviewOptions,
};
use std::path::Path;

fn comments(
    source: &Path,
    result: &CheckResult,
    opts: &CheckOptions,
    scope: CommentScope,
) -> Vec<String> {
    let path = source.with_extension(format!("{scope:?}.docx"));
    let before = std::fs::read(source).unwrap();
    let info = write_review_docx(
        source,
        &path,
        result,
        opts.revision_view,
        HighlightPalette::default(),
        false,
        ReviewOptions {
            issues_only: false,
            comments: scope,
        },
    )
    .unwrap();
    assert_eq!(info.comments_skipped, 0);
    assert_eq!(std::fs::read(source).unwrap(), before);
    assert_eq!(check_document(&path, opts).unwrap().stats(), result.stats());
    let xml = highlighted_part_xml(&path, "word/comments.xml");
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let notes: Vec<String> = doc
        .root_element()
        .children()
        .filter(|n| n.is_element())
        .map(|n| {
            n.descendants()
                .filter(|t| t.is_text())
                .map(|t| t.text().unwrap())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect();
    assert_eq!(info.comments, notes.len());
    notes
}

#[test]
fn repeated_words_receive_only_their_own_field_conflict() {
    let other = ZOTERO.replace("Smith", "Hayes").replace("Alpha", "Gamma");
    for shown in ["Jones(2021)", "Jones (2021)", "(Jones, 2021)"] {
        let fields = [ZOTERO, MENDELEY, &other]
            .map(|code| word_field(code, shown))
            .join("<w:r><w:t>；</w:t></w:r>");
        let body = format!(
            "<w:p>{fields}</w:p>{}{}",
            paragraph("References"),
            paragraph("Jones, J. (2021). Beta.")
        );
        let opts = CheckOptions::default();
        let (result, source) = check_fixture(&mini_docx(&body), &opts);
        assert_eq!(result.references[0].used_by, [1, 2, 3]);
        let wanted: Vec<_> = result
            .rows
            .iter()
            .filter(|r| r.engine_kind() == Some(AuditKind::FieldConflict))
            .map(|r| {
                assert!(r.citation_id.is_none());
                r.message.clone()
            })
            .collect();
        assert_eq!(wanted.len(), 2);
        assert!(wanted[0].contains("Smith") && wanted[1].contains("Hayes"));
        let notes = comments(&source, &result, &opts, CommentScope::All);
        assert_eq!(notes, wanted, "{shown}");
        assert!(!notes.join("").contains("private/path"));
    }
}

#[test]
fn repeated_csl_differences_stay_with_their_citation_and_skip_normal_fields() {
    let body = format!(
        "<w:p>{}<w:r><w:t>；</w:t></w:r>{}<w:r><w:t>；(Jones, 2021)</w:t></w:r></w:p>{}{}",
        word_field(ZOTERO, "(Jones, 2021)"),
        word_field(MENDELEY, "(Jones, 2021)"),
        paragraph("References"),
        paragraph("Jones, J. (2021). Beta.")
    );
    let opts = CheckOptions {
        csl: CslMode::parse("the-quarterly-journal-of-economics").unwrap(),
        ..Default::default()
    };
    let (result, src) = check_fixture(&mini_docx(&body), &opts);
    let notes = comments(&src, &result, &opts, CommentScope::Format);
    assert_eq!(notes.len(), 3);
    for (index, note) in notes.iter().enumerate() {
        assert_eq!(
            note.matches("The Quarterly Journal of Economics").count(),
            1
        );
        assert_eq!(note.contains("Smith"), index == 0);
        assert!(!note.contains("Mendeley"));
    }
}

#[test]
fn one_field_with_two_visible_citations_explains_both_but_not_the_handwritten_one() {
    let code = r#" ADDIN CSL_CITATION {"properties":{"plainCitation":"(Lee, 2019; Jones, 2021)"},"citationItems":[{"itemData":{"author":[{"family":"Lee"}],"issued":{"date-parts":[[2019]]}}},{"itemData":{"author":[{"family":"Jones"}],"issued":{"date-parts":[[2021]]}}}]} "#;
    let body = format!(
        "<w:p>{}<w:r><w:t>；(Smith, 2020)</w:t></w:r></w:p>{}{}{}",
        word_field(code, "(Smith, 2020; Jones, 2021)"),
        paragraph("References"),
        paragraph("Smith, J. (2020). Alpha."),
        paragraph("Jones, J. (2021). Beta.")
    );
    let opts = CheckOptions::default();
    let (result, src) = check_fixture(&mini_docx(&body), &opts);
    assert_eq!(result.stats().matched, 3);
    let conflict = result
        .rows
        .iter()
        .find(|r| r.engine_kind() == Some(AuditKind::FieldConflict))
        .unwrap();
    let notes = comments(&src, &result, &opts, CommentScope::Format);
    assert_eq!(
        notes,
        [conflict.message.as_str(), conflict.message.as_str()]
    );
}

#[test]
fn field_characters_forbidden_in_xml_are_visible_only_in_new_comments() {
    let code = ZOTERO.replace(
        "Alpha",
        r"Al\u0000\u000b\u001f\ufffe\uffff\t\u6c49\ud83d\ude80\u003c\u0026\u003epha",
    );
    let body = format!(
        "<w:p>{}</w:p>{}{}",
        word_field(&code, "(Jones, 2021)"),
        paragraph("References"),
        paragraph("Jones, J. (2021). Beta.")
    );
    let opts = CheckOptions::default();
    let (result, src) = check_fixture(&mini_docx(&body), &opts);
    let original = &result
        .rows
        .iter()
        .find(|r| r.engine_kind() == Some(AuditKind::FieldConflict))
        .unwrap()
        .message;
    let title = "Al\0\u{b}\u{1f}\u{fffe}\u{ffff}\t汉🚀<&>pha";
    assert!(original.contains(title));
    let wanted = original.replace(
        title,
        "Al[U+0000][U+000B][U+001F][U+FFFE][U+FFFF]\t汉🚀<&>pha",
    );
    for scope in [CommentScope::Format, CommentScope::All] {
        let notes = comments(&src, &result, &opts, scope);
        assert_eq!(notes, std::slice::from_ref(&wanted));
        let output = src.with_extension(format!("{scope:?}.docx"));
        let xml = highlighted_part_xml(&output, "word/document.xml");
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let retained: String = doc
            .descendants()
            .filter(|n| n.tag_name().name() == "instrText")
            .map(|n| n.text().unwrap())
            .collect();
        assert_eq!(retained, code);
    }
}

#[test]
fn shared_range_lists_each_missing_number_but_the_common_format_only_once() {
    let body = paragraph("见[1, 2]及[3]。") + &paragraph("参考文献") + &paragraph("[3] 文献甲");
    let opts = CheckOptions {
        csl: CslMode::parse("gb-numeric").unwrap(),
        ..Default::default()
    };
    let (result, src) = check_fixture(&mini_docx(&body), &opts);
    assert_eq!(result.stats().missing, 2);
    let rule = result
        .rows
        .iter()
        .find(|r| r.engine_kind() == Some(AuditKind::CslCitation) && r.citation_id == Some(1))
        .unwrap();
    for scope in [CommentScope::All, CommentScope::Links, CommentScope::Format] {
        let notes = comments(&src, &result, &opts, scope);
        for c in &result.citations[..2] {
            assert_eq!(
                notes[0].matches(&c.message).count(),
                usize::from(scope != CommentScope::Format)
            );
        }
        assert_eq!(
            notes[0].matches(&rule.message).count(),
            usize::from(scope != CommentScope::Links)
        );
    }
}

#[test]
fn moving_display_labels_cannot_move_mixed_style_evidence() {
    let opts = CheckOptions::default();
    for text in ["(Jones, 2021)；[1]。", "(Jones, 2021)；[1]；[1]。"] {
        let body =
            paragraph(text) + &paragraph("References") + &paragraph("[1] Jones, J. (2021). Beta.");
        let (mut result, src) = check_fixture(&mini_docx(&body), &opts);
        let mut expected = Vec::new();
        for row in &mut result.rows {
            if matches!(
                row.engine_kind(),
                Some(AuditKind::StyleUncertain | AuditKind::StyleDeviation)
            ) {
                assert!(row.citation_id.is_none());
                expected.push(row.message.clone());
                row.location.clear();
                row.raw_text.clear();
                row.status.clear();
            }
        }
        assert!(!expected.is_empty());
        assert_eq!(
            comments(&src, &result, &opts, CommentScope::Format),
            expected
        );
    }
}
