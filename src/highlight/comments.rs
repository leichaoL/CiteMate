//! 在高亮拆分后的正文 run 边界插入 Word 批注，保留原有批注和关系。
use super::{
    covered_runs, direct_child, escape_text, paragraph_runs, refresh, visible_segments,
    CommentScope, Parts,
};
use crate::docx::{
    flow::collect_paragraph_nodes,
    read_archive_text,
    xml::{word_attr, word_binding, WORD},
};
use crate::{
    AuditKind, AuditRow, Citation, CitationStatus, ReferenceEntry, ReferenceStatus, RevisionView,
    APP_NAME,
};
use anyhow::{ensure, Context, Result};
use roxmltree::{Document, Node};
use std::{collections::BTreeMap, fmt::Write, fs::File};
use zip::ZipArchive;

pub(super) const COMMENTS: &str = "word/comments.xml";
const RELS: &str = "word/_rels/document.xml.rels";
const TYPES: &str = "[Content_Types].xml";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";

// 合法的域指令可以用 JSON 转义表示 XML 1.0 禁止的字符。
fn escape_comment_text(line: &str) -> String {
    let mut text = String::with_capacity(line.len());
    for ch in line.chars() {
        match ch {
            '\t' | '\n' | '\r' | '\u{20}'..='\u{fffd}' | '\u{10000}'.. => text.push(ch),
            _ => write!(text, "[U+{:04X}]", ch as u32).unwrap(),
        }
    }
    escape_text(&text)
}

fn append(xml: &str, element: &str) -> Result<String> {
    let doc = Document::parse(xml)?;
    let root = doc.root_element();
    let range = root.range();
    let tag = &xml[range.clone()];
    let mut out = xml.to_string();
    if tag.ends_with("/>") {
        let name = tag[1..].split([' ', '/', '\t', '\r', '\n']).next().unwrap();
        out.replace_range(range.end - 2..range.end, &format!(">{element}</{name}>"));
    } else {
        let idx = range.start + tag.rfind("</").context("文档部件缺少结束标签")?;
        out.insert_str(idx, element);
    }
    Document::parse(&out)?;
    Ok(out)
}

fn link_issue(c: &Citation, refs: &[ReferenceEntry]) -> String {
    let mut lines = vec![format!("{}。{}", c.status.as_str(), c.message)];
    for id in &c.candidate_reference_ids {
        if let Some(item) = refs.iter().find(|e| e.entry_id == *id) {
            lines.push(format!("候选 #{id}　{}", item.text));
        }
    }
    lines.join("\n")
}

struct Anchor {
    start_binding: String,
    end_binding: String,
    messages: Vec<String>,
    diagnostics: Vec<String>,
}

fn anchor<'a>(
    ranges: &'a mut BTreeMap<(usize, usize), Anchor>,
    first: Node<'_, '_>,
    last: Node<'_, '_>,
) -> &'a mut Anchor {
    // 锚点是 run 的兄弟节点，只继承插入位置父元素的声明。
    ranges
        .entry((first.range().start, last.range().end))
        .or_insert_with(|| Anchor {
            start_binding: word_binding(first.parent().unwrap()),
            end_binding: word_binding(last.parent().unwrap()),
            messages: Vec::new(),
            diagnostics: Vec::new(),
        })
}

pub(super) fn annotate(
    archive: &mut ZipArchive<File>,
    replacements: &mut Parts,
    citations: &[Citation],
    refs: &[ReferenceEntry],
    rows: &[AuditRow],
    view: RevisionView,
    scope: CommentScope,
) -> Result<(usize, usize)> {
    let mut diagnostics: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    if scope != CommentScope::Links {
        for row in rows {
            for &id in row.diagnostic_citations() {
                diagnostics.entry(id).or_default().push(&row.message);
            }
        }
    }
    let mut by_block: BTreeMap<usize, Vec<&Citation>> = BTreeMap::new();
    for c in citations.iter().filter(|c| {
        c.paragraph.note_type.is_none()
            && ((scope != CommentScope::Format && c.status != CitationStatus::Matched)
                || (scope != CommentScope::Links && c.format_issue))
    }) {
        by_block.entry(c.paragraph.block_index).or_default().push(c);
    }
    let xml = match replacements.get("word/document.xml") {
        Some(xml) => xml.clone(),
        None => read_archive_text(archive, "word/document.xml")?.context("缺少正文")?,
    };
    let doc = Document::parse(&xml)?;
    let body = direct_child(doc.root_element(), "body").context("缺少正文 body")?;
    let mut ranges = BTreeMap::new();
    let mut skipped = 0;
    for p in collect_paragraph_nodes(body, view) {
        let targets = by_block.remove(&p.block_index).unwrap_or_default();
        let mut problems = Vec::new();
        if p.is_top_level {
            let pid = p.paragraph_id();
            for row in rows.iter().filter(|r| {
                r.paragraph_id.split(';').next() == Some(&pid)
                    && match r.kind() {
                        Some(AuditKind::CslBibliography) => scope != CommentScope::Links,
                        Some(
                            AuditKind::Reference(ReferenceStatus::Uncited)
                            | AuditKind::PossibleMiss,
                        ) => scope != CommentScope::Format,
                        _ => false,
                    }
            }) {
                problems.push(format!("{}。{}", row.status, row.message));
            }
        }
        if targets.is_empty() && problems.is_empty() {
            continue;
        }
        let (text, segs) = visible_segments(p.node, view);
        let runs = paragraph_runs(p.node, &segs);
        if !problems.is_empty() {
            let mut text_runs = runs.iter().filter(|r| r.has_word_text());
            if let Some(first) = text_runs.next() {
                let last = text_runs.next_back().unwrap_or(first);
                anchor(&mut ranges, first.node, last.node)
                    .messages
                    .extend(problems);
            } else {
                skipped += 1;
            }
        }
        for c in targets {
            let Some((start, end)) = c.span.filter(|_| text == c.paragraph.text) else {
                skipped += 1;
                continue;
            };
            let Some(covered) = covered_runs(&runs, start, end) else {
                skipped += 1;
                continue;
            };
            let first = &runs[covered.start];
            let last = &runs[covered.end - 1];
            if first.start() != start || last.end() != end {
                skipped += 1;
                continue;
            }
            let note = anchor(&mut ranges, first.node, last.node);
            if scope != CommentScope::Format && c.status != CitationStatus::Matched {
                let msg = link_issue(c, refs);
                if !note.messages.contains(&msg) {
                    note.messages.push(msg);
                }
            }
            if scope != CommentScope::Links && c.format_issue {
                // 合写编号逐项保留对应问题，共用的格式要求只写一次。
                let reasons = diagnostics
                    .get(&c.citation_id)
                    .map_or(&["请核对引文格式或 Word 引文字段。"][..], Vec::as_slice);
                for &reason in reasons {
                    if !note.diagnostics.iter().any(|s| s == reason) {
                        note.diagnostics.push(reason.to_owned());
                    }
                }
            }
        }
    }
    skipped += by_block.values().map(Vec::len).sum::<usize>();
    if ranges.is_empty() {
        return Ok((0, skipped));
    }
    let comments = match replacements.remove(COMMENTS) {
        Some(xml) => xml,
        None => read_archive_text(archive, COMMENTS)?
            .unwrap_or_else(|| format!(r#"<w:comments xmlns:w="{WORD}"/>"#)),
    };
    let old = Document::parse(&comments)?;
    let max = old
        .descendants()
        .chain(doc.descendants())
        .filter(|n| {
            matches!(
                n.tag_name().name(),
                "comment" | "commentRangeStart" | "commentRangeEnd" | "commentReference"
            )
        })
        .filter_map(|n| word_attr(n, "id")?.parse::<i64>().ok())
        .max()
        .unwrap_or(-1);
    let count = ranges.len();
    ensure!(
        max <= i32::MAX as i64 - count as i64,
        "批注编号超出 Word 范围"
    );
    let mut tags = BTreeMap::<usize, String>::new();
    let mut added = String::new();
    for (k, ((a, b), anchor)) in ranges.into_iter().enumerate() {
        let Anchor {
            start_binding,
            end_binding,
            messages,
            diagnostics,
        } = anchor;
        let id = max + 1 + k as i64;
        tags.entry(a).or_default().push_str(&format!(
            r#"<w:commentRangeStart{start_binding} w:id="{id}"/>"#
        ));
        tags.entry(b).or_default().push_str(&format!(r#"<w:commentRangeEnd{end_binding} w:id="{id}"/><w:r{end_binding}><w:rPr><w:rStyle w:val="CommentReference"/></w:rPr><w:commentReference w:id="{id}"/></w:r>"#));
        let mut body = String::new();
        let mut text = String::new();
        for line in messages.iter().chain(&diagnostics).flat_map(|m| m.lines()) {
            let line = escape_comment_text(line);
            text.push_str(&line);
            body.push_str(&format!("<w:p><w:r><w:t>{line}</w:t></w:r></w:p>"));
        }
        let mark = refresh::comment_mark(&text);
        added.push_str(&format!(
            r#"<w:comment xmlns:w="{WORD}" w:id="{id}" w:author="{APP_NAME}"{mark}>{body}</w:comment>"#
        ));
    }
    let mut output = String::with_capacity(xml.len() + count * 210);
    let mut cursor = 0;
    for (pos, tag) in tags {
        output.push_str(&xml[cursor..pos]);
        output.push_str(&tag);
        cursor = pos;
    }
    output.push_str(&xml[cursor..]);
    Document::parse(&output)?;
    replacements.insert("word/document.xml", output);
    replacements.insert(COMMENTS, append(&comments, &added)?);
    let rels=read_archive_text(archive,RELS)?.unwrap_or_else(||r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"/>"#.into());
    let links = Document::parse(&rels)?;
    let current = links
        .descendants()
        .find(|n| n.attribute("Type") == Some(REL));
    if let Some(link) = current {
        ensure!(
            matches!(
                link.attribute("Target"),
                Some("comments.xml" | "/word/comments.xml")
            ),
            "批注关系使用非标准路径，请先关闭批注导出"
        );
    } else {
        let ids: std::collections::HashSet<_> = links
            .descendants()
            .filter_map(|n| n.attribute("Id"))
            .collect();
        let id = (1..)
            .map(|i| format!("rIdWrc{i}"))
            .find(|id| !ids.contains(id.as_str()))
            .unwrap();
        replacements.insert(RELS,append(&rels,&format!(r#"<Relationship xmlns="http://schemas.openxmlformats.org/package/2006/relationships" Id="{id}" Type="{REL}" Target="comments.xml"/>"#))?);
    }
    let types = read_archive_text(archive, TYPES)?.context("缺少内容类型声明")?;
    if !Document::parse(&types)?
        .descendants()
        .any(|n| n.attribute("PartName") == Some("/word/comments.xml"))
    {
        replacements.insert(TYPES,append(&types,r#"<Override xmlns="http://schemas.openxmlformats.org/package/2006/content-types" PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/>"#)?);
    }
    Ok((count, skipped))
}
