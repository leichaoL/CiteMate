//! 改写核查副本，再次导出。验证批注、底纹、原文和作者的标记。
use super::*;
use citemate::{write_review_docx, CommentScope, HighlightPalette, ReviewOptions};
use roxmltree::Document;
use std::path::Path;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const REF: &str = "[1] Marsh, A. (2020). A fictional experiment.";

fn export(path: &Path, scope: CommentScope, only: bool) -> PathBuf {
    let data = std::fs::read(path).unwrap();
    let result = check_document(path, &CheckOptions::default()).unwrap();
    let out = path.with_extension("review.docx");
    write_review_docx(
        path,
        &out,
        &result,
        RevisionView::Final,
        HighlightPalette::default(),
        false,
        ReviewOptions {
            comments: scope,
            issues_only: only,
        },
    )
    .unwrap();
    let reread = check_document(&out, &CheckOptions::default()).unwrap();
    assert_eq!(
        reread.body.iter().map(|p| &p.text).collect::<Vec<_>>(),
        result.body.iter().map(|p| &p.text).collect::<Vec<_>>()
    );
    assert_eq!(std::fs::read(path).unwrap(), data);
    out
}

fn edit(path: &Path, transform: impl Fn(&str, String) -> String) -> PathBuf {
    let mut src = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let out = path.with_extension("edited.docx");
    let mut dst = zip::ZipWriter::new(std::fs::File::create_new(&out).unwrap());
    for i in 0..src.len() {
        let mut f = src.by_index(i).unwrap();
        let mut s = String::new();
        f.read_to_string(&mut s).unwrap();
        let name = f.name().unwrap();
        dst.start_file(&name, zip::write::SimpleFileOptions::default())
            .unwrap();
        dst.write_all(transform(&name, s).as_bytes()).unwrap();
    }
    dst.finish().unwrap();
    out
}

fn draft(body: &str) -> PathBuf {
    check_fixture(
        &mini_docx(&format!(
            "{body}{}{}",
            paragraph("References"),
            paragraph(REF)
        )),
        &CheckOptions::default(),
    )
    .1
}

fn count(xml: &str, name: &str) -> usize {
    Document::parse(xml)
        .unwrap()
        .descendants()
        .filter(|n| n.has_tag_name((W, name)))
        .count()
}

fn counts(path: &Path, notes: usize, shades: usize) {
    let body = highlighted_document_xml(path);
    let xml = highlighted_part_xml(path, "word/comments.xml");
    assert_eq!(count(&xml, "comment"), notes, "{xml}");
    for name in ["commentRangeStart", "commentRangeEnd", "commentReference"] {
        assert_eq!(count(&body, name), notes, "{body}");
    }
    assert_eq!(count(&body, "shd"), shades, "{body}");
}

#[test]
fn repeat_then_fix_all_or_disable_annotations() {
    let first = export(&draft(&paragraph("See [2].")), CommentScope::All, false);
    counts(&first, 2, 2);
    let again = export(&first, CommentScope::All, false);
    counts(&again, 2, 2);
    let off = export(&again, CommentScope::Off, true);
    counts(&off, 0, 2);
    let fixed = edit(&again, |part, s| {
        if part == "word/document.xml" {
            s.replace("[2]", "[1]")
        } else {
            s
        }
    });
    counts(&export(&fixed, CommentScope::All, true), 0, 0);
    counts(&export(&off, CommentScope::Format, false), 0, 2);
}

#[test]
fn restore_user_shading_after_a_split_and_preserve_the_same_color_elsewhere() {
    let path = draft(
        r#"<w:p><w:r><w:rPr><w:i/><w:shd xmlns:x="urn:custom" x:tag="a&amp;b" w:val="diagStripe" w:themeFill="accent2" w:fill="FFAABB"/></w:rPr><w:t>See [1].</w:t></w:r><w:r><w:rPr><w:shd w:val="clear" w:color="auto" w:fill="B65C5C"/></w:rPr><w:t>My text.</w:t></w:r></w:p>"#,
    );
    let first = export(&path, CommentScope::Off, false);
    let xml = highlighted_document_xml(&first);
    assert_eq!(count(&xml, "shd"), 4, "{xml}");
    let restored = export(&first, CommentScope::Off, true);
    let xml = highlighted_document_xml(&restored);
    let doc = Document::parse(&xml).unwrap();
    assert_eq!(count(&xml, "shd"), 4);
    assert_eq!(count(&xml, "i"), 3);
    assert_eq!(
        doc.descendants()
            .filter(|n| n.attribute(("urn:custom", "tag")) == Some("a&b")
                && n.attribute((W, "val")) == Some("diagStripe")
                && n.attribute((W, "themeFill")) == Some("accent2"))
            .count(),
        3
    );
    assert_eq!(xml.matches("B65C5C").count(), 1);
}

#[test]
fn clear_notes_after_the_last_note_citations_disappear() {
    let body = format!(
        r#"<w:p><w:r><w:t>See [1].</w:t></w:r><w:r><w:footnoteReference w:id="1"/><w:endnoteReference w:id="1"/></w:r></w:p>{}{}"#,
        paragraph("References"),
        paragraph(REF)
    );
    let note = |tag: &str| {
        format!(
            r#"<w:{tag}s xmlns:w="{W}"><w:{tag} w:id="1">{}</w:{tag}></w:{tag}s>"#,
            paragraph("[2]")
        )
    };
    let path = check_fixture(
        &mini_docx_with_notes(&body, &note("footnote"), &note("endnote")),
        &CheckOptions::default(),
    )
    .1;
    let first = export(&path, CommentScope::Off, false);
    let edited = edit(&first, |_, s| s.replace("[2]", "plain"));
    let last = export(&edited, CommentScope::Off, true);
    for name in ["word/footnotes.xml", "word/endnotes.xml"] {
        assert_eq!(count(&highlighted_part_xml(&first, name), "shd"), 1);
        assert_eq!(count(&highlighted_part_xml(&last, name), "shd"), 0);
    }
}

#[test]
fn edited_comments_and_manual_color_changes_belong_to_the_user() {
    let first = export(&draft(&paragraph("See [2].")), CommentScope::All, false);
    let edited = edit(&first, |part, s| match part {
        "word/comments.xml" => s.replacen("</w:t>", " My decision.</w:t>", 1),
        "word/document.xml" => s
            .replacen("w:fill=\"B65C5C\"", "w:fill=\"ABCDEF\"", 1)
            .replace("[2]", "[1]"),
        _ => s,
    });
    let out = export(&edited, CommentScope::Off, true);
    counts(&out, 1, 1);
    assert!(highlighted_part_xml(&out, "word/comments.xml").contains("My decision."));
    assert!(highlighted_document_xml(&out).contains("ABCDEF"));
    let extra = export(&out, CommentScope::Off, false);
    let restore = export(&extra, CommentScope::Off, true);
    let xml = highlighted_document_xml(&restore);
    assert!(xml.contains("ABCDEF"));
    assert!(!xml.contains("cm:shade"), "{xml}");
}

#[test]
fn a_comment_extended_in_a_content_control_is_a_user_note() {
    let first = export(&draft(&paragraph("See [2].")), CommentScope::All, false);
    let edited = edit(&first, |name, s| {
        if name == "word/comments.xml" {
            s.replacen("</w:comment>",r#"<w:sdt><w:sdtContent><w:p><w:r><w:t>Author response.</w:t></w:r></w:p></w:sdtContent></w:sdt></w:comment>"#,1)
        } else {
            s
        }
    });
    let out = export(&edited, CommentScope::Off, true);
    assert!(highlighted_part_xml(&out, "word/comments.xml").contains("Author response."));
}

#[test]
fn clear_signed_point_comments_after_the_original_text_was_deleted() {
    let marked = export(&draft(&paragraph("See [2].")), CommentScope::All, false);
    let changed = edit(&marked, |part, s| match part {
        "word/document.xml" => s
            .replace(r#"<w:commentRangeStart w:id="0"/>"#, "")
            .replace(r#"<w:commentRangeEnd w:id="0"/>"#, "")
            .replace("[2]", "[1]"),
        "word/comments.xml" => s.replace("引文助手", "&#x5F15;文助手"),
        _ => s,
    });
    counts(&export(&changed, CommentScope::Off, true), 0, 0);
}

fn with_parts(path: &Path, parts: &[(&str, &str)]) -> PathBuf {
    let mut zip =
        zip::ZipWriter::new_append(std::io::Cursor::new(std::fs::read(path).unwrap())).unwrap();
    for &(name, xml) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
    }
    check_fixture(
        &zip.finish().unwrap().into_inner(),
        &CheckOptions::default(),
    )
    .1
}

#[test]
fn old_export_removes_only_confirmed_notes_and_keeps_the_reference_run_text() {
    let old_shade = r#"<w:shd w:val="clear" w:color="auto" w:fill="B65C5C"/>"#;
    let anchor = |id, text| {
        format!(
            r#"<w:p><w:commentRangeStart w:id="{id}"/><w:r><w:rPr>{old_shade}</w:rPr><w:t>{text}</w:t></w:r><w:commentRangeEnd w:id="{id}"/><w:r><w:commentReference w:id="{id}"/><w:t> extra</w:t></w:r></w:p>"#
        )
    };
    let green = old_shade.replace("B65C5C", "3F8F6B");
    let path = draft(&format!(
        "{}{}{}",
        anchor(7, "[1]").replace(old_shade, &format!("{green}{old_shade}")),
        anchor(8, "manual"),
        anchor(9, "reader")
    ));
    let note = |id, text| {
        format!(
            r#"<w:comment w:id="{id}" w:author="引文助手"><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:comment>"#
        )
    };
    let xml = format!(
        r#"<w:comments xmlns:w="{W}">{}{}{}</w:comments>"#,
        note(
            7,
            "缺失条目。参考文献列表中不存在正文引文编号 [2]；未找到编号为 2 的参考文献条目。"
        ),
        note(8, "缺失条目。参考文献列表中不存在正文引文编号 [2]；我已询问作者，请保留这条待补的参考文献条目。"),
        note(9, "疑似漏识别。这里是我手动写的，请核对是否为引文。")
    );
    let old = with_parts(&path, &[("word/comments.xml", &xml)]);
    let out = export(&old, CommentScope::Off, true);
    counts(&out, 2, 3);
    let body = highlighted_document_xml(&out);
    assert_eq!(body.matches(" extra").count(), 3);
    assert!(body.contains("3F8F6B"));
    let notes = highlighted_part_xml(&out, "word/comments.xml");
    assert!(notes.contains("已询问作者") && notes.contains("我手动写的"));
}

#[test]
fn legacy_whole_paragraph_hint_cannot_claim_the_authors_shading_or_notes() {
    let body = (1..=3).map(|id|format!(r#"<w:p><w:commentRangeStart w:id="{id}"/><w:r><w:rPr><w:shd w:val="clear" w:color="auto" w:fill="3F8F6B"/></w:rPr><w:t>text</w:t></w:r><w:commentRangeEnd w:id="{id}"/><w:r><w:commentReference w:id="{id}"/></w:r></w:p>"#)).collect::<String>();
    let path = draft(&(body + &paragraph("[1]")));
    let mut notes = format!(r#"<w:comments xmlns:w="{W}">"#);
    for (id, text) in [
        (
            1,
            "疑似漏识别。报告标题后附有年份，请确认是否需要列入参考文献。",
        ),
        (2, "歧义。我与作者逐项比对后仍无法确定唯一条目。"),
        (
            3,
            "近似匹配。未找到严格匹配；作者确认保留此写法。需人工核对。",
        ),
    ] {
        notes.push_str(&format!(r#"<w:comment w:id="{id}" w:author="引文助手"><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:comment>"#));
    }
    notes.push_str("</w:comments>");
    let old = with_parts(&path, &[("word/comments.xml", &notes)]);
    let out = export(&old, CommentScope::Off, true);
    counts(&out, 2, 3);
    let xml = highlighted_part_xml(&out, "word/comments.xml");
    assert!(xml.contains("逐项比对") && xml.contains("保留此写法"));
}

#[test]
fn old_candidate_annotations_keep_user_changes_to_the_reason_or_entry() {
    let raw = draft(&paragraph("[1]"));
    let content = check_document(&raw, &CheckOptions::default())
        .unwrap()
        .references[0]
        .text
        .clone();
    let anchor = |id| {
        format!(
            r#"<w:p><w:commentRangeStart w:id="{id}"/><w:r><w:t>[1]</w:t></w:r><w:commentRangeEnd w:id="{id}"/><w:r><w:commentReference w:id="{id}"/></w:r></w:p>"#
        )
    };
    let path = draft(&format!("{}{}{}", anchor(0), anchor(1), anchor(2)));
    let mut notes = format!(r#"<w:comments xmlns:w="{W}">"#);
    for (id, extra, after) in [
        (0, "", ""),
        (1, "编辑补记：已联系作者。", ""),
        (2, "", "读者另有意见。"),
    ] {
        notes.push_str(&format!(r#"<w:comment w:id="{id}" w:author="引文助手"><w:p><w:r><w:t>缺失条目。未在参考文献列表中找到严格匹配；候选 #1：作者接近但年份相差 1 年{extra}（引文 2019 vs 条目 2020）。需人工核对。</w:t></w:r></w:p><w:p><w:r><w:t>候选 #1　{content}{after}</w:t></w:r></w:p></w:comment>"#));
    }
    notes.push_str("</w:comments>");
    let old = with_parts(&path, &[("word/comments.xml", &notes)]);
    let out = export(&old, CommentScope::Off, true);
    counts(&out, 2, 0);
    let text = highlighted_part_xml(&out, "word/comments.xml");
    assert!(text.contains("已联系作者") && text.contains("读者另有意见"));
}

#[test]
fn keep_reply_threads_and_prune_only_the_other_note_from_word_metadata() {
    let first = export(&draft(&paragraph("See [2].")), CommentScope::All, false);
    let edited = edit(&first, |name, s| {
        if name == "word/comments.xml" {
            let s=s.replacen("<w:p>",r#"<w:p xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" w14:paraId="00000001">"#,1)
            .replacen("<w:p>",r#"<w:p xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" w14:paraId="00000002">"#,1);
            s.replace("</w:comments>",r#"<w:comment w:id="99" w:author="Reviewer"><w:p xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" w14:paraId="00000003"><w:r><w:t>Keep thread</w:t></w:r></w:p></w:comment></w:comments>"#)
        } else {
            s
        }
    });
    let ext = "word/commentsExtended.xml";
    let ids = "word/commentsIds.xml";
    let more = "word/commentsExtensible.xml";
    let path = with_parts(
        &edited,
        &[
            (
                ext,
                r#"<w:commentsEx xmlns:w="http://schemas.microsoft.com/office/word/2012/wordml"><w:commentEx w:paraId="00000001"/><w:commentEx w:paraId="00000002"/><w:commentEx w:paraId="00000003" w:paraIdParent="00000001"/></w:commentsEx>"#,
            ),
            (
                ids,
                r#"<w:commentsIds xmlns:w="http://schemas.microsoft.com/office/word/2016/wordml/cid"><w:commentId w:paraId="00000001" w:durableId="11111111"/><w:commentId w:paraId="00000002" w:durableId="22222222"/></w:commentsIds>"#,
            ),
            (
                more,
                r#"<w:commentsExtensible xmlns:w="http://schemas.microsoft.com/office/word/2018/wordml/cex"><w:commentExtensible w:durableId="11111111"/><w:commentExtensible w:durableId="22222222"/></w:commentsExtensible>"#,
            ),
        ],
    );
    let out = export(&path, CommentScope::Off, false);
    let notes = highlighted_part_xml(&out, "word/comments.xml");
    assert_eq!(count(&notes, "comment"), 2);
    assert!(notes.contains("Keep thread"));
    assert_eq!(
        count(&highlighted_document_xml(&out), "commentReference"),
        1
    );
    assert!(highlighted_part_xml(&out, ext).contains("00000003"));
    assert!(!highlighted_part_xml(&out, ext).contains("00000002"));
    for part in [ids, more] {
        let s = highlighted_part_xml(&out, part);
        assert!(s.contains("11111111") && !s.contains("22222222"));
    }
}
