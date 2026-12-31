//! 用展开名核对副本，避免前缀同名却指向错误的命名空间。

use super::*;
use citemate::{write_review_docx, HighlightPalette};
use roxmltree::Document;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const EFFECT: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const REF: &str = "[1] Marsh, A. (2020). A fictional experiment.";

fn review(path: &std::path::Path, result: &CheckResult, comments: bool) -> PathBuf {
    let out = path.with_extension(if comments { "notes.docx" } else { "color.docx" });
    let summary = write_review_docx(
        path,
        &out,
        result,
        RevisionView::Final,
        HighlightPalette::default(),
        false,
        comments,
    )
    .unwrap();
    assert_eq!(summary.highlighted, result.citations.len());
    assert_eq!(summary.skipped, 0);
    assert_eq!(summary.comments, usize::from(comments));
    out
}

#[test]
fn local_bindings_on_split_and_whole_runs_survive_in_body_and_notes() {
    let run = |text: &str| {
        format!(
            r#"<w:r xmlns:x="{EFFECT}"><w:rPr><x:glow x:rad="38100"/></w:rPr><w:t>{text}</w:t></w:r>"#
        )
    };
    let body = format!(
        r#"<w:p xmlns:x="urn:outer">{}<w:r><w:footnoteReference w:id="1"/></w:r><w:r><w:endnoteReference w:id="2"/></w:r></w:p>{}{}"#,
        run("[1]正文"),
        paragraph("References"),
        paragraph(REF)
    );
    let foot = format!(
        r#"<w:footnotes xmlns:w="{W}"><w:footnote w:id="1"><w:p>{}</w:p></w:footnote></w:footnotes>"#,
        run("[1]")
    );
    let end = format!(
        r#"<w:endnotes xmlns:w="{W}"><w:endnote w:id="2"><w:p>{}</w:p></w:endnote></w:endnotes>"#,
        run("尾注[1]")
    );
    let bytes = mini_docx_with_notes(&body, &foot, &end);
    let (result, path) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(result.stats().matched, 3);
    let out = review(&path, &result, false);
    for (part, count) in [("document", 2), ("footnotes", 1), ("endnotes", 2)] {
        let xml = highlighted_part_xml(&out, &format!("word/{part}.xml"));
        let doc = Document::parse(&xml).unwrap();
        assert_eq!(
            doc.descendants()
                .filter(|n| n.has_tag_name((EFFECT, "glow"))
                    && n.attribute((EFFECT, "rad")) == Some("38100"))
                .count(),
            count
        );
    }
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

#[test]
fn default_namespace_leaves_attributes_qualified_and_preserves_foreign_properties() {
    let xml = format!(
        r#"<document xmlns="{W}" xmlns:a="{W}" xmlns:x="urn:outside"><body>
        <p><r><rPr><b a:val="1"/></rPr><t>引[1]</t></r></p>
        <p><r><x:rPr x:keep="yes"/><t>[1]</t></r></p>
        <p><r><t>References</t></r></p><p><r><t>{REF}</t></r></p>
    </body></document>"#
    );
    let bytes = mini_docx_from_parts(&xml, MINIMAL_FOOTNOTES, MINIMAL_ENDNOTES);
    let (result, path) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(result.stats().matched, 2);
    let out = review(&path, &result, false);
    let xml = highlighted_document_xml(&out);
    let doc = Document::parse(&xml).unwrap();
    assert_eq!(
        doc.descendants()
            .filter(|n| n.has_tag_name((W, "b")) && n.attribute((W, "val")) == Some("1"))
            .count(),
        2
    );
    assert_eq!(
        doc.descendants()
            .filter(|n| n.has_tag_name((W, "shd")) && n.attribute((W, "fill")).is_some())
            .count(),
        2
    );
    assert!(doc
        .descendants()
        .any(|n| n.has_tag_name(("urn:outside", "rPr"))
            && n.attribute(("urn:outside", "keep")) == Some("yes")));
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

#[test]
fn comment_range_and_reference_resolve_at_their_own_insertion_points() {
    let xml = format!(
        r#"<q:document xmlns:q="{W}"><q:body>
        <q:p><q:hyperlink xmlns:w="urn:other"><q:r xmlns:w="{W}"><q:t>[</q:t></q:r></q:hyperlink><q:r><q:t>2]</q:t></q:r></q:p>
        <q:p><q:r><q:t>[1]</q:t></q:r></q:p><q:p><q:r><q:t>References</q:t></q:r></q:p><q:p><q:r><q:t>{REF}</q:t></q:r></q:p>
    </q:body></q:document>"#
    );
    let bytes = mini_docx_from_parts(&xml, MINIMAL_FOOTNOTES, MINIMAL_ENDNOTES);
    let (mut result, mut path) = check_fixture(&bytes, &CheckOptions::default());
    let source = path.clone();
    for _ in 1..=2 {
        assert_eq!(result.stats().missing, 1);
        path = review(&path, &result, true);
        let xml = highlighted_document_xml(&path);
        let doc = Document::parse(&xml).unwrap();
        let comments = highlighted_part_xml(&path, "word/comments.xml");
        let notes = Document::parse(&comments).unwrap();
        let ids: Vec<_> = notes
            .descendants()
            .filter(|n| n.has_tag_name((W, "comment")))
            .map(|n| n.attribute((W, "id")).unwrap())
            .collect();
        assert_eq!(ids.len(), 1);
        for tag in ["commentRangeStart", "commentRangeEnd", "commentReference"] {
            assert_eq!(
                doc.descendants()
                    .filter(|n| n.has_tag_name((W, tag)))
                    .count(),
                1
            );
        }
        for &id in &ids {
            let marker = |tag: &str| {
                doc.descendants()
                    .find(|n| n.has_tag_name((W, tag)) && n.attribute((W, "id")) == Some(id))
                    .unwrap()
            };
            let start = marker("commentRangeStart");
            let end = marker("commentRangeEnd");
            assert!(marker("commentReference")
                .parent_element()
                .unwrap()
                .has_tag_name((W, "r")));
            let text: String = doc
                .descendants()
                .filter(|n| {
                    n.has_tag_name((W, "t"))
                        && start.range().end <= n.range().start
                        && n.range().end <= end.range().start
                })
                .filter_map(|n| n.text())
                .collect();
            assert_eq!(text, "[2]");
        }
        result = check_document(&path, &CheckOptions::default()).unwrap();
    }
    assert_eq!(std::fs::read(source).unwrap(), bytes);
}

#[test]
fn instructions_and_xml_comments_keep_their_order_across_split_text() {
    let body = format!(
        r#"<?lab first?><w:p><w:r><w:t>[1]</w:t><?pin x?><!--inside--><w:t>尾</w:t></w:r></w:p>{}{}"#,
        paragraph("References"),
        paragraph(REF)
    );
    let (result, path) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(result.stats().matched, 1);
    let out = review(&path, &result, false);
    let xml = highlighted_document_xml(&out);
    let doc = Document::parse(&xml).unwrap();
    let instructions: Vec<_> = doc
        .descendants()
        .filter_map(|n| n.pi())
        .map(|pi| (pi.target, pi.value))
        .collect();
    assert_eq!(instructions, [("lab", Some("first")), ("pin", Some("x"))]);
    assert_eq!(xml.matches("<!--inside-->").count(), 1);
    let pos = xml.find("<?pin x?><!--inside-->").unwrap();
    assert!(xml.find("[1]").unwrap() < pos && pos < xml.find('尾').unwrap());
}

#[test]
fn xml_markers_never_truncate_text_or_produce_partial_shading() {
    let cases = [
        (
            "<w:t>前e\u{301}[1]<?pin x?>尾</w:t>",
            "前e\u{301}[1]尾",
            1,
            0,
        ),
        ("<w:t>[<!--k-->1]</w:t>", "[1]", 1, 1),
        ("<w:t>[1]<?pin x?>再[1]</w:t>", "[1]再[1]", 2, 0),
        ("<w:t><?pin x?></w:t><w:t>文[1]</w:t>", "文[1]", 1, 1),
        (
            "<w:t>甲<?pin x?>乙</w:t><w:t>[1]后</w:t>",
            "甲乙[1]后",
            1,
            1,
        ),
        (
            "<w:rPr><w:b/><!--k--></w:rPr><w:t>文[1]</w:t>",
            "文[1]",
            1,
            0,
        ),
        (
            "<w:t>[</w:t></w:r><w:r><w:t>1]<!--k-->尾</w:t>",
            "[1]尾",
            1,
            0,
        ),
    ];
    for (runs, text, total, highlighted) in cases {
        let bytes = mini_docx(&format!(
            "<w:p><w:r>{runs}</w:r></w:p>{}{}",
            paragraph("References"),
            paragraph(REF)
        ));
        let (result, path) = check_fixture(&bytes, &CheckOptions::default());
        assert_eq!(result.body[0].text, text);
        assert_eq!(result.stats().matched, total);
        for c in &result.citations {
            let (a, b) = c.span.unwrap();
            assert_eq!(&text[a..b], "[1]");
        }
        let out = path.with_extension("mark.docx");
        let summary = write_highlighted_docx(
            &path,
            &out,
            &result.citations,
            &result.references,
            RevisionView::Final,
        )
        .unwrap();
        assert_eq!(
            (summary.highlighted, summary.skipped),
            (highlighted, total - highlighted),
            "{text}"
        );
        let xml = highlighted_document_xml(&out);
        let doc = Document::parse(&xml).unwrap();
        let p = doc
            .descendants()
            .find(|n| n.has_tag_name((W, "p")))
            .unwrap();
        let visible: String = p
            .descendants()
            .filter(|n| n.is_text())
            .filter_map(|n| n.text())
            .collect();
        assert_eq!(visible, text);
        assert_eq!(
            p.descendants()
                .filter(|n| n.has_tag_name((W, "shd")))
                .count(),
            highlighted
        );
        for marker in ["<?pin x?>", "<!--k-->"] {
            assert_eq!(xml.matches(marker).count(), runs.matches(marker).count());
        }
        assert_eq!(
            check_document(&out, &CheckOptions::default())
                .unwrap()
                .stats()
                .matched,
            total
        );
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn whole_run_keeps_xml_markers_around_properties_in_document_order() {
    let bytes=mini_docx(&format!(
        "<w:p><w:r><?first x?><!--a--><w:rPr><?second y?><w:b/></w:rPr><!--b--><w:t>[1]</w:t></w:r></w:p>{}{}",
        paragraph("References"),paragraph(REF)
    ));
    let (result, path) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(result.stats().matched, 1);
    let xml = highlighted_document_xml(&review(&path, &result, false));
    let doc = Document::parse(&xml).unwrap();
    let markers: Vec<_> = doc
        .descendants()
        .filter(|n| n.is_pi() || n.is_comment())
        .map(|n| &xml[n.range()])
        .collect();
    assert_eq!(
        markers,
        ["<?first x?>", "<!--a-->", "<?second y?>", "<!--b-->"]
    );
    let props = doc
        .descendants()
        .find(|n| n.has_tag_name((W, "rPr")))
        .unwrap();
    assert!(props.children().any(|n| n.has_tag_name((W, "b"))));
    assert!(props.children().any(|n| n.has_tag_name((W, "shd"))));
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

#[test]
fn whole_run_still_executes_nested_textbox_shading_and_comment_plans() {
    for inside in ["[<!--m-->2]", "前[2]后"] {
        let bytes=mini_docx(&format!(
            "<w:p><w:r><w:t>[1]</w:t><w:pict><w:txbxContent><w:p><w:r><w:t>{inside}</w:t></w:r></w:p></w:txbxContent></w:pict></w:r></w:p>{}{}",
            paragraph("References"),paragraph(REF)
        ));
        let (result, path) = check_fixture(&bytes, &CheckOptions::default());
        assert_eq!((result.stats().matched, result.stats().missing), (1, 1));
        for comments in [false, true] {
            let out = review(&path, &result, comments);
            let xml = highlighted_document_xml(&out);
            let doc = Document::parse(&xml).unwrap();
            let colored: Vec<_> = doc
                .descendants()
                .filter(|n| n.has_tag_name((W, "shd")))
                .map(|n| {
                    let run = n.parent_element().unwrap().parent_element().unwrap();
                    let text: String = run
                        .children()
                        .filter(|t| t.has_tag_name((W, "t")))
                        .flat_map(|t| t.children())
                        .filter(|c| c.is_text())
                        .filter_map(|c| c.text())
                        .collect();
                    (text, n.attribute((W, "fill")).unwrap())
                })
                .collect();
            assert_eq!(
                colored,
                [("[1]".into(), "3F8F6B"), ("[2]".into(), "B65C5C")]
            );
            if comments {
                let textbox = doc
                    .descendants()
                    .find(|n| n.has_tag_name((W, "txbxContent")))
                    .unwrap();
                for tag in ["commentRangeStart", "commentRangeEnd", "commentReference"] {
                    assert_eq!(
                        textbox
                            .descendants()
                            .filter(|n| n.has_tag_name((W, tag)))
                            .count(),
                        1
                    );
                }
            }
            let checked = check_document(&out, &CheckOptions::default()).unwrap();
            assert_eq!(
                checked.body.iter().map(|p| &p.text).collect::<Vec<_>>(),
                result.body.iter().map(|p| &p.text).collect::<Vec<_>>()
            );
            assert_eq!((checked.stats().matched, checked.stats().missing), (1, 1));
        }
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn comment_ids_use_the_word_namespace_in_notes_and_anchors() {
    for attrs in [r#"x:id="0" w:id="1""#, r#"w:id="1" x:id="0""#] {
        let body = format!(
            r#"<w:p xmlns:x="urn:ext"><w:commentRangeStart {attrs}/><w:r><w:t>[1]</w:t></w:r><w:commentRangeEnd {attrs}/><w:r><w:commentReference {attrs}/></w:r></w:p>{}{}{}"#,
            paragraph("[2]"),
            paragraph("References"),
            paragraph(REF)
        );
        let extra = if attrs.starts_with("w:") {
            r#"<x:comment x:id="9"/>"#
        } else {
            ""
        };
        let notes = format!(
            r#"<w:comments xmlns:w="{W}" xmlns:x="urn:ext"><w:comment {attrs}><w:p><w:r><w:t>已有批注</w:t></w:r></w:p></w:comment>{extra}</w:comments>"#
        );
        let mut zip = zip::ZipWriter::new_append(std::io::Cursor::new(mini_docx(&body))).unwrap();
        zip.start_file(
            "word/comments.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(notes.as_bytes()).unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        let (result, path) = check_fixture(&bytes, &CheckOptions::default());
        assert_eq!(result.stats().missing, 1);
        let out = review(&path, &result, true);
        let check = |xml: &str, tag: &str| {
            let doc = Document::parse(xml).unwrap();
            let ids: Vec<_> = doc
                .descendants()
                .filter(|n| n.has_tag_name((W, tag)))
                .map(|n| (n.attribute((W, "id")), n.attribute(("urn:ext", "id"))))
                .collect();
            assert_eq!(ids, [(Some("1"), Some("0")), (Some("2"), None)], "{tag}");
        };
        let xml = highlighted_document_xml(&out);
        for tag in ["commentRangeStart", "commentRangeEnd", "commentReference"] {
            check(&xml, tag);
        }
        let comments = highlighted_part_xml(&out, "word/comments.xml");
        assert!(comments.contains("已有批注"));
        check(&comments, "comment");
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}

const DRAWING: &str = "urn:drawing";

fn drawing(text: &str) -> String {
    format!(
        r#"<w:drawing><a:r xmlns:a="{DRAWING}" a:key="keep"><a:t>{text}</a:t></a:r></w:drawing>"#
    )
}

#[test]
fn markup_skips_entire_citation_if_any_part_requires_writing_in_a_drawing() {
    let cases = [
        drawing("[2]"),
        format!("{}<w:t>2]</w:t>", drawing("[")),
        format!("<w:t>[2</w:t>{}", drawing("]")),
        format!("<w:t>[</w:t>{}<w:t>]</w:t>", drawing("2")),
        format!(
            "<w:t>[</w:t></w:r><w:r>{}</w:r><w:r><w:t>]</w:t>",
            drawing("2")
        ),
        format!(r#"<w:t>[</w:t><a:t xmlns:a="{DRAWING}" a:key="keep">2</a:t><w:t>]</w:t>"#),
        format!("<w:t>[2]</w:t>{}<w:t>尾</w:t>", drawing("图形")),
    ];
    for inner in cases {
        let body = format!(
            "<w:p><w:r>{inner}</w:r><w:hyperlink><w:r><w:t>[1]</w:t></w:r></w:hyperlink></w:p>{}{}",
            paragraph("References"),
            paragraph(REF)
        );
        let bytes = mini_docx(&body);
        let (result, path) = check_fixture(&bytes, &CheckOptions::default());
        assert_eq!(
            (result.stats().matched, result.stats().missing),
            (1, 1),
            "{inner}"
        );
        let out = path.with_extension("draw.docx");
        let summary = write_review_docx(
            &path,
            &out,
            &result,
            RevisionView::Final,
            HighlightPalette::default(),
            false,
            true,
        )
        .unwrap();
        assert_eq!((summary.highlighted, summary.skipped), (1, 1), "{inner}");
        assert_eq!(
            (summary.comments, summary.comments_skipped),
            (0, 1),
            "{inner}"
        );
        let xml = highlighted_document_xml(&out);
        let doc = Document::parse(&xml).unwrap();
        let draws: Vec<_> = doc
            .descendants()
            .filter(|n| n.attribute((DRAWING, "key")) == Some("keep"))
            .collect();
        assert_eq!(draws.len(), 1, "{inner}");
        assert!(draws[0]
            .descendants()
            .all(|n| n.tag_name().namespace() != Some(W)));
        assert!(!doc
            .descendants()
            .any(|n| n.has_tag_name((W, "commentReference"))));
        let mut shades = doc.descendants().filter(|n| n.has_tag_name((W, "shd")));
        let shade = shades.next().unwrap();
        assert_eq!(shade.attribute((W, "fill")), Some("3F8F6B"));
        assert!(shade.ancestors().any(|n| n.has_tag_name((W, "hyperlink"))));
        assert!(shades.next().is_none());
        let again = check_document(&out, &CheckOptions::default()).unwrap();
        assert_eq!(again.body[0].text, result.body[0].text);
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn markup_on_uncited_entries_never_reaches_nested_paragraphs_or_graphics() {
    let box_xml =
        "<w:pict><w:txbxContent><w:p><w:r><w:t>独立说明</w:t></w:r></w:p></w:txbxContent></w:pict>";
    for (inner, marked) in [
        (format!("<w:t>{REF}</w:t>{box_xml}{}", drawing("图形")), 1),
        (format!("{box_xml}{}", drawing(REF)), 0),
    ] {
        let bytes = mini_docx(&format!(
            "{}{}<w:p><w:r>{inner}</w:r></w:p>",
            paragraph("[2]"),
            paragraph("References")
        ));
        let (result, path) = check_fixture(&bytes, &CheckOptions::default());
        assert_eq!((result.stats().missing, result.stats().uncited), (1, 1));
        let out = path.with_extension("entry.docx");
        let summary = write_review_docx(
            &path,
            &out,
            &result,
            RevisionView::Final,
            HighlightPalette::default(),
            false,
            true,
        )
        .unwrap();
        assert_eq!(
            (summary.highlighted, summary.skipped, summary.red_references),
            (1, 0, marked)
        );
        assert_eq!(
            (summary.comments, summary.comments_skipped),
            (1 + marked, 1 - marked)
        );
        let xml = highlighted_document_xml(&out);
        let doc = Document::parse(&xml).unwrap();
        let text_box = doc
            .descendants()
            .find(|n| n.has_tag_name((W, "txbxContent")))
            .unwrap();
        let graphic = doc
            .descendants()
            .find(|n| n.has_tag_name((DRAWING, "r")))
            .unwrap();
        assert_eq!(graphic.attribute((DRAWING, "key")), Some("keep"));
        for node in [graphic, text_box] {
            assert!(!node
                .descendants()
                .any(|n| n.has_tag_name((W, "rPr")) || n.tag_name().name().starts_with("comment")));
        }
        let red = doc
            .descendants()
            .filter(|n| n.has_tag_name((W, "shd")) && n.attribute((W, "fill")) == Some("B65C5C"))
            .count();
        assert_eq!(red, 1 + marked);
        let again = check_document(&out, &CheckOptions::default()).unwrap();
        assert_eq!(again.references[0].text, result.references[0].text);
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn split_instruction_keeps_damaged_csl_and_ordinary_field_notices() {
    let run = |split: bool| {
        let broken = word_field("ADDIN CSL_CITATION {broken", "(Jones, 2021)");
        let ordinary = word_field("ADDIN EndNote local-record-27", "(Jones, 2021)");
        let mut body = format!(
            "<w:p>{broken}</w:p><w:p>{ordinary}</w:p>{}{}",
            paragraph("References"),
            paragraph("Jones, J. (2021). Beta.")
        );
        if split {
            body = body
                .replace("CSL_", "CSL_<!--cut-->")
                .replace("EndNote", "End<?cut?>Note");
            assert_eq!(body.matches("cut").count(), 2);
        }
        let (result, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
        assert_eq!(result.references[0].used_by, [1, 2]);
        assert!(result
            .citations
            .iter()
            .all(|c| c.paragraph.text == "(Jones, 2021)"));
        let pending: Vec<_> = result
            .rows
            .iter()
            .filter(|r| r.kind() == Some(citemate::AuditKind::FieldPending))
            .map(|r| r.message.clone())
            .collect();
        assert_eq!(pending.len(), 1);
        assert!(pending[0].contains("JSON"));
        assert_eq!(
            result
                .warnings
                .iter()
                .filter(|w| w.contains("未解析字段"))
                .count(),
            1
        );
        assert!(!result
            .warnings
            .iter()
            .any(|w| w.contains("local-record-27")));
        (pending, result.warnings)
    };
    assert_eq!(run(true), run(false));
}

#[test]
fn split_instruction_keeps_the_same_evidence_and_annotations() {
    let zotero = ZOTERO.replace(r#""id":87"#, r#""id":"local-only-27""#);
    let field = word_field(&zotero, "(Jones, 2021)");
    let mendeley = word_field(MENDELEY, "(Jones, 2021)");
    let body = format!(
        "<w:p><w:r><w:t>前缀</w:t></w:r>{field}</w:p><w:p>{mendeley}</w:p>{}{}",
        paragraph("References"),
        paragraph("Jones, J. (2021). Beta.")
    );
    let options = CheckOptions::default();
    let report = |result: &CheckResult, path: &std::path::Path| {
        let csv = path.with_extension("csv");
        write_report(&result.rows, &csv, path, false).unwrap();
        std::fs::read_to_string(csv).unwrap()
    };
    let (control, src) = check_fixture(&mini_docx(&body), &options);
    let expected = report(&control, &src);
    assert!(expected.contains("字段冲突") && expected.contains("Mendeley"));
    assert!(expected.contains("10.1234/alpha"));

    let split = body
        .replace("ADDIN ", "ADDIN <!--anchor-->")
        .replace("CSL_CITATION", "CSL_<?step?>CITATION")
        .replace("Alpha", "Al<!--title-->pha");
    let bytes = mini_docx(&split);
    let (found, path) = check_fixture(&bytes, &options);
    assert_eq!(found.references[0].used_by, [1, 2]);
    for (a, b) in found.citations.iter().zip(&control.citations) {
        assert_eq!(a.paragraph.text, b.paragraph.text);
        assert_eq!(a.span, b.span);
        assert_eq!(a.matched_reference_ids, b.matched_reference_ids);
    }
    assert_eq!(found.stats(), control.stats());
    assert_eq!(report(&found, &path), expected);
    let out = review(&path, &found, true);
    let notes = highlighted_part_xml(&out, "word/comments.xml");
    let xml = highlighted_document_xml(&out);
    assert_eq!(xml.matches("<!--anchor-->").count(), 2);
    assert_eq!(xml.matches("<?step?>").count(), 2);
    assert_eq!(xml.matches("<!--title-->").count(), 1);
    let doc = Document::parse(&xml).unwrap();
    let instructions: Vec<String> = doc
        .descendants()
        .filter(|n| n.has_tag_name((W, "p")))
        .take(2)
        .map(|p| {
            p.descendants()
                .filter(|n| n.has_tag_name((W, "instrText")))
                .flat_map(|n| n.children().filter(|child| child.is_text()))
                .map(|child| child.text().unwrap())
                .collect()
        })
        .collect();
    assert_eq!(instructions, [zotero.as_str(), MENDELEY]);
    for private in ["private/path", "local-only-27"] {
        assert!(!expected.contains(private) && !notes.contains(private));
        assert!(!format!("{:?}", found.rows).contains(private));
    }
    let back = check_document(&out, &options).unwrap();
    assert_eq!(report(&back, &out), expected);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}
