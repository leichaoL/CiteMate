use super::*;
use crate::docx::xml::WORD;
use crate::APP_NAME;
use std::collections::{HashMap, HashSet};

const PARA: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const EXT: &str = "word/commentsExtended.xml";
const IDS: &str = "word/commentsIds.xml";
const MORE: &str = "word/commentsExtensible.xml";

// 旧版没有摘要。只认完整的程序提示，手写的同名、同开头批注照常保留。
fn legacy_message(line: &str) -> bool {
    if let Some(tail) = line.strip_prefix("缺失条目。参考文献列表中不存在正文引文编号 [")
    {
        let Some((number, reason)) = tail.split_once("]；") else {
            return false;
        };
        return number.parse::<u32>().is_ok()
            && reason == format!("未找到编号为 {number} 的参考文献条目。");
    }
    // 将旧版文案固定在这里，避免将用户改写过的文字当作新版可刷新的标记。
    static MESSAGE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(concat!(
        r"^(?:未被引用。正文中没有找到与该条目严格对应的引文（作者—年份或编号均未对应）。",
        r"|缺失条目。未找到首位作者“[^”]+”与年份“[^”]+”同时一致的参考文献条目；未发现可供人工核对的近似候选。",
        r"|缺失条目。未在参考文献列表中找到严格匹配；候选 #[0-9]+：作者接近但年份相差 1 年（引文 [0-9]{4} vs 条目 [0-9]{4}）。需人工核对。",
        r"|歧义。(?:多个参考文献与该引文的首位作者和年份相同|连字符并列作者写法对应多个同年参考文献条目)（候选：#[0-9]+(?:、#[0-9]+)*），无法确定唯一条目。",
        r"|歧义。首字可能是姓氏或引述词，两种读法都有同年文献。请核对署名和题名（候选：#[0-9]+(?:、#[0-9]+)*）。",
        r"|歧义。同一首位作者同年存在多个带 a/b 后缀的条目（候选：#[0-9]+(?:、#[0-9]+)*），引文未提供年份后缀，无法确定唯一条目。",
        r"|歧义。参考文献编号 \[[0-9]+\] 重复（对应条目：#[0-9]+(?:、#[0-9]+)*），无法确定唯一参考文献。",
        r"|该引文使用(?:作者—年份制|方括号数字制|圆括号数字制|上标数字制)(?:，推断主格式为(?:作者—年份制|数字编号制)|；文档中存在多种格式，主格式不确定)。",
        r"|疑似漏识别。报告标题后附有年份，请确认是否需要列入参考文献。",
        r"|疑似漏识别。首位作者和年份与文末条目相符，含页码或方括号的写法尚未计入引文。请核对。)$"
    )).unwrap()
    });
    MESSAGE.is_match(line)
}

enum Origin {
    Marked,
    Legacy { shaded: bool },
}

// 旧候选批注没有摘要，作者可能在理由或候选原文后补记。逐行核对本次文稿。
pub(super) struct Evidence<'a> {
    reasons: HashSet<String>,
    entries: HashSet<&'a str>,
}

impl<'a> Evidence<'a> {
    pub(super) fn new(
        citations: &[crate::Citation],
        references: &'a [crate::ReferenceEntry],
    ) -> Self {
        Self {
            reasons: citations
                .iter()
                .filter(|c| !c.candidate_reference_ids.is_empty())
                .map(|c| format!("{}。{}", c.status.as_str(), c.message))
                .collect(),
            entries: references.iter().map(|r| r.text.as_str()).collect(),
        }
    }

    fn candidate(&self, line: &str) -> bool {
        let Some((number, text)) = line.strip_prefix("候选 #").and_then(|s| s.split_once('　'))
        else {
            return false;
        };
        number.parse::<usize>().is_ok() && self.entries.contains(text)
    }
}

fn origin(note: Node<'_, '_>, evidence: &Evidence<'_>) -> Option<Origin> {
    if word_attr(note, "author") != Some(APP_NAME)
        || note.descendants().any(|n| {
            is_word_element(n)
                && matches!(
                    local_name(n),
                    "drawing"
                        | "object"
                        | "pict"
                        | "ins"
                        | "del"
                        | "hyperlink"
                        | "altChunk"
                        | "tbl"
                        | "sdt"
                        | "customXml"
                        | "fldSimple"
                )
        })
    {
        return None;
    }
    let lines: Vec<String> = note
        .children()
        .filter(|p| p.has_tag_name((WORD, "p")))
        .map(|p| {
            p.descendants()
                .filter(|n| n.has_tag_name((WORD, "t")))
                .filter_map(|n| n.text())
                .collect()
        })
        .collect();
    if let Some(hash) = note.attribute((CM, "note")) {
        return (digest(&super::super::escape_text(&lines.concat())) == hash)
            .then_some(Origin::Marked);
    }
    (!lines.is_empty()
        && lines.iter().enumerate().all(|(i, s)| {
            legacy_message(s) || evidence.reasons.contains(s) || (i > 0 && evidence.candidate(s))
        }))
    .then(|| Origin::Legacy {
        shaded: !lines[0].starts_with("疑似漏识别。"),
    })
}

fn paragraphs<'a, 'i: 'a>(note: Node<'a, 'i>) -> impl Iterator<Item = &'a str> + 'a {
    note.children()
        .filter(|n| n.has_tag_name((WORD, "p")))
        .filter_map(|n| n.attribute((PARA, "paraId")))
}

fn attr<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.attribute((n.tag_name().namespace()?, name))
}

fn threads(xml: &str) -> Result<HashSet<String>> {
    let doc = Document::parse(xml)?;
    let mut keep = HashSet::new();
    for item in doc.root_element().children().filter(Node::is_element) {
        if let Some(parent) = attr(item, "paraIdParent") {
            keep.insert(parent.to_ascii_uppercase());
            if let Some(child) = attr(item, "paraId") {
                keep.insert(child.to_ascii_uppercase());
            }
        }
    }
    Ok(keep)
}

// Word 保存过的副本可能另存批注段落 ID 和持久 ID。只移除已退出的批注对应行。
fn prune_metadata(
    archive: &mut ZipArchive<File>,
    parts: &mut Parts,
    extended: Option<String>,
    removed: &HashSet<String>,
) -> Result<()> {
    let mut durable = HashSet::new();
    for (name, key, xml) in [
        (EXT, "paraId", extended),
        (IDS, "paraId", read_archive_text(archive, IDS)?),
        (MORE, "durableId", read_archive_text(archive, MORE)?),
    ] {
        let Some(xml) = xml else { continue };
        let doc = Document::parse(&xml)?;
        let mut edits = Vec::new();
        for n in doc.root_element().children().filter(Node::is_element) {
            let Some(id) = attr(n, key) else { continue };
            let ids = if name == MORE { &durable } else { removed };
            if ids.contains(&id.to_ascii_uppercase()) {
                if name == IDS {
                    if let Some(d) = attr(n, "durableId") {
                        durable.insert(d.to_ascii_uppercase());
                    }
                }
                edits.push((n.range(), String::new()));
            }
        }
        if !edits.is_empty() {
            parts.insert(name, apply(&xml, edits));
        }
    }
    Ok(())
}

#[derive(Default)]
struct Anchors<'a, 'i> {
    start: Option<Node<'a, 'i>>,
    end: Option<Node<'a, 'i>>,
    reference: Option<Node<'a, 'i>>,
    repeated: bool,
}

// Word 可能把批注引用和正文合到同一 run 中。
fn reference_range(node: Node<'_, '_>) -> Range<usize> {
    let run = node.parent_element().unwrap();
    if run.has_tag_name((WORD, "r"))
        && run.children().filter(Node::is_element).all(|n| {
            n == node
                || (n.has_tag_name((WORD, "rPr"))
                    && n.children()
                        .filter(Node::is_element)
                        .all(|c| c.has_tag_name((WORD, "rStyle"))))
        })
    {
        run.range()
    } else {
        node.range()
    }
}

pub(super) fn remove(
    archive: &mut ZipArchive<File>,
    body: &Document<'_>,
    xml: &str,
    evidence: &Evidence<'_>,
    parts: &mut Parts,
    edits: &mut Changes,
) -> Result<Vec<Range<usize>>> {
    let comments = Document::parse(xml)?;
    let extended = read_archive_text(archive, EXT)?;
    let keep = extended
        .as_deref()
        .map(threads)
        .transpose()?
        .unwrap_or_default();
    let mut anchors = HashMap::<_, Anchors>::new();
    for n in body.descendants().filter(|n| {
        matches!(
            local_name(*n),
            "commentRangeStart" | "commentRangeEnd" | "commentReference"
        )
    }) {
        let Some(id) = word_attr(n, "id") else {
            continue;
        };
        let a = anchors.entry(id).or_default();
        let slot = match local_name(n) {
            "commentRangeStart" => &mut a.start,
            "commentRangeEnd" => &mut a.end,
            _ => &mut a.reference,
        };
        a.repeated |= slot.replace(n).is_some();
    }
    let mut gone = Vec::new();
    let mut legacy = Vec::new();
    let mut removed = HashSet::new();
    for note in comments
        .root_element()
        .children()
        .filter(|n| n.has_tag_name((WORD, "comment")))
    {
        let Some(origin) = origin(note, evidence) else {
            continue;
        };
        if paragraphs(note).any(|id| keep.contains(&id.to_ascii_uppercase())) {
            continue;
        }
        let Some(id) = word_attr(note, "id") else {
            continue;
        };
        let Some(Anchors {
            start,
            end,
            reference: Some(reference),
            repeated: false,
        }) = anchors.remove(id)
        else {
            continue;
        };
        if let Origin::Legacy { shaded } = origin {
            let (Some(start), Some(end)) = (start, end) else {
                continue;
            };
            if start.range().end > end.range().start {
                continue;
            }
            if shaded {
                legacy.push(start.range().end..end.range().start);
            }
        }
        removed.extend(paragraphs(note).map(str::to_ascii_uppercase));
        gone.push((note.range(), String::new()));
        edits.push((reference_range(reference), String::new()));
        for marker in start.into_iter().chain(end) {
            edits.push((marker.range(), String::new()));
        }
    }
    if !gone.is_empty() {
        parts.insert(COMMENTS, apply(xml, gone));
        if !removed.is_empty() {
            prune_metadata(archive, parts, extended, &removed)?;
        }
    }
    Ok(legacy)
}
