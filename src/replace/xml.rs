use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use roxmltree::{Document, Node, NodeId};
use similar::{ChangeTag, TextDiff};

use super::{Edit, BIBLIOGRAPHY};
use crate::docx::traversal::{visible_segments, SegmentKind, TextSegment};
use crate::docx::xml::{
    direct_child, is_named, is_word_element, is_xml_marker, local_name, word_attr, word_binding,
};
use crate::RevisionView;

pub(super) struct Protected {
    range: Range<usize>,
    reason: &'static str,
}

/// Word 的复杂域可能嵌套或跨段，域结果与指令均由文献管理器或 Word 维护。
pub(super) fn protected_ranges(doc: &Document<'_>) -> Vec<Protected> {
    const FIELD: &str = "涉及 Word 域或文献管理器域，请在原工具中更新。";
    let mut result = Vec::new();
    let mut fields = Vec::new();
    let mut bookmarks = HashMap::new();
    for node in doc.descendants().filter(Node::is_element) {
        let mut range = node.range();
        let reason = match local_name(node) {
            "fldChar" => match word_attr(node, "fldCharType") {
                Some("begin") => {
                    fields.push(range.start);
                    continue;
                }
                Some("end") => {
                    range.start = fields.pop().unwrap_or(0);
                    FIELD
                }
                _ => FIELD,
            },
            "fldSimple" | "instrText" | "delInstrText" => FIELD,
            "bookmarkStart" => {
                if let (Some(id), Some(name)) = (word_attr(node, "id"), word_attr(node, "name")) {
                    let name = name.trim_start_matches('_').to_ascii_uppercase();
                    if [
                        "ZOTERO",
                        "MENDELEY",
                        "ENDNOTE",
                        "EN.CITE",
                        "EN.REFLIST",
                        "CSL_",
                    ]
                    .into_iter()
                    .any(|prefix| name.starts_with(prefix))
                    {
                        bookmarks.insert(id, range.start);
                    }
                }
                "修改范围跨越书签，请手动调整。"
            }
            "bookmarkEnd" => {
                if let Some(start) = word_attr(node, "id").and_then(|id| bookmarks.remove(id)) {
                    range.start = start;
                    FIELD
                } else {
                    "修改范围跨越书签，请手动调整。"
                }
            }
            "ins" | "del" | "moveFrom" | "moveTo" | "delText" | "rPrChange" | "pPrChange"
            | "trPrChange" => {
                // 行、段落标记和字符格式的修订位于属性节点中。
                if node
                    .parent_element()
                    .is_some_and(|parent| matches!(local_name(parent), "rPr" | "pPr" | "trPr"))
                {
                    if let Some(owner) = node
                        .ancestors()
                        .find(|ancestor| matches!(local_name(*ancestor), "r" | "p" | "tr"))
                    {
                        range = owner.range();
                    }
                }
                "涉及修订文字，请先在 Word 中复核修订。"
            }
            "sdt" | "customXml" | "hyperlink" | "AlternateContent" => {
                "涉及内容控件、链接或兼容内容，请手动调整。"
            }
            "vanish" | "webHidden" | "specVanish" if is_word_element(node) => {
                if matches!(word_attr(node, "val"), Some("false" | "off" | "0")) {
                    continue;
                }
                if let Some(run) = node.ancestors().find(|n| is_named(*n, "r")) {
                    range = run.range();
                }
                "涉及隐藏文字，请在 Word 中复核。"
            }
            "sym" | "softHyphen" | "ptab" | "ruby" | "oMath" | "oMathPara" => {
                "修改范围包含符号、公式或特殊排版，请手动调整。"
            }
            "commentRangeStart" | "commentRangeEnd" | "commentReference" | "footnoteReference"
            | "endnoteReference" => "修改范围跨越书签或注释锚点，请手动调整。",
            "drawing" | "object" | "pict" => {
                // 外层引文不能跨越对象。内部文本框有独立段落，可以按块号定位。
                range.end = range.start + 1;
                "修改范围跨越嵌入对象，请手动调整。"
            }
            _ => continue,
        };
        result.push(Protected { range, reason });
    }
    for start in fields.into_iter().chain(bookmarks.into_values()) {
        result.push(Protected {
            range: start..doc.input_text().len(),
            reason: FIELD,
        });
    }
    result
}

fn touched(segments: &[TextSegment<'_, '_>], range: &Range<usize>) -> Range<usize> {
    segments.partition_point(|s| s.end <= range.start)
        ..segments.partition_point(|s| s.start < range.end)
}

pub(super) fn check_range(
    segments: &[TextSegment<'_, '_>],
    range: &Range<usize>,
    protected: &[Protected],
) -> Result<(), String> {
    let selected = &segments[touched(segments, range)];
    let start = selected[0].node.range().start;
    let end = selected[selected.len() - 1].node.range().end;
    if let Some(item) = protected
        .iter()
        .find(|p| p.range.start < end && start < p.range.end)
    {
        return Err(item.reason.into());
    }
    for s in selected {
        if s.kind != SegmentKind::Text || !is_named(s.node, "t") || !is_word_element(s.node) {
            return Err("修改范围包含制表符、换行或特殊字符。".into());
        }
        let run = s
            .node
            .parent_element()
            .filter(|n| {
                is_named(*n, "r") && n.tag_name().namespace() == s.node.tag_name().namespace()
            })
            .ok_or("无法确定文字所属的 Word 格式区段。")?;
        if run.children().filter(Node::is_element).any(|n| {
            n.tag_name().namespace() != run.tag_name().namespace()
                || !matches!(
                    local_name(n),
                    "rPr" | "t" | "lastRenderedPageBreak" | "tab" | "br" | "cr"
                )
        }) {
            return Err("文字与复杂 Word 对象共用格式区段，请手动调整。".into());
        }
        // 写入会重建 run 和样式，未选中的其他文字元素则按原文保留。
        if s.node.children().any(is_xml_marker)
            || run.children().any(is_xml_marker)
            || direct_child(run, "rPr").is_some_and(|p| p.descendants().any(is_xml_marker))
        {
            return Err("涉及 XML 注释或处理指令，请手动调整。".into());
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Emphasis {
    bold: bool,
    italic: bool,
}

#[derive(Default)]
struct TextPlan {
    cursor: usize,
    pieces: Vec<(Option<Emphasis>, String)>,
}

impl TextPlan {
    fn append(&mut self, style: Option<Emphasis>, value: &str) {
        if let Some((_, text)) = self.pieces.last_mut().filter(|(s, _)| *s == style) {
            text.push_str(value);
        } else {
            self.pieces.push((style, value.into()));
        }
    }
}

/// 保留相同字符所在的原 run，变更字符沿用被替换位置的字体、字号和其它属性。
fn distribute(
    edit: &Edit<'_>,
    selected: &[TextSegment<'_, '_>],
    plans: &mut HashMap<NodeId, TextPlan>,
) {
    let request = edit.request;
    let suggested = &request.suggested;
    let mut old = edit.range.start;
    let mut new = 0;
    let mut deleted_at = None;
    let diff = TextDiff::from_chars(&request.original, &suggested.text);
    for change in diff.iter_all_changes() {
        let value = change.value();
        let offset = match change.tag() {
            ChangeTag::Delete => {
                deleted_at.get_or_insert(old);
                old += value.len();
                continue;
            }
            ChangeTag::Insert => deleted_at.unwrap_or(old.min(edit.range.end - 1)),
            ChangeTag::Equal => {
                deleted_at = None;
                let position = old;
                old += value.len();
                position
            }
        };
        let segment = &selected[selected.partition_point(|s| s.end <= offset)];
        let emphasis = (request.story == BIBLIOGRAPHY).then(|| Emphasis {
            bold: suggested.bold.iter().any(|r| r.contains(&new)),
            italic: suggested.italics.iter().any(|r| r.contains(&new)),
        });
        plans
            .get_mut(&segment.node.id())
            .unwrap()
            .append(emphasis, value);
        new += value.len();
    }
}

pub(super) struct Patch {
    range: Range<usize>,
    output: String,
}

pub(super) fn render(
    xml: &str,
    text: &str,
    segments: &[TextSegment<'_, '_>],
    edits: &[Edit<'_>],
) -> Vec<Patch> {
    let mut plans: HashMap<NodeId, TextPlan> = HashMap::new();
    let mut runs = BTreeMap::new();
    for edit in edits {
        let selected = &segments[touched(segments, &edit.range)];
        for s in selected {
            let run = s.node.parent_element().unwrap();
            runs.insert(run.range().start, run);
            let plan = plans.entry(s.node.id()).or_insert_with(|| TextPlan {
                cursor: s.start,
                ..Default::default()
            });
            if plan.cursor < edit.range.start {
                plan.append(None, &text[plan.cursor..edit.range.start]);
            }
            plan.cursor = edit.range.end.min(s.end);
        }
        distribute(edit, selected, &mut plans);
    }
    for s in segments {
        if let Some(plan) = plans.get_mut(&s.node.id()) {
            if plan.cursor < s.end {
                plan.append(None, &text[plan.cursor..s.end]);
            }
        }
    }
    runs.into_values()
        .map(|run| Patch {
            range: run.range(),
            output: write_run(xml, run, &plans),
        })
        .collect()
}

fn tags<'a>(xml: &'a str, node: Node<'_, '_>) -> (Cow<'a, str>, Cow<'a, str>) {
    let range = node.range();
    if let Some(first) = node.first_child() {
        let end = node.last_child().unwrap().range().end;
        return (
            xml[range.start..first.range().start].into(),
            xml[end..range.end].into(),
        );
    }
    // 空的属性元素也可能声明局部前缀或携带扩展属性。
    let raw = &xml[range];
    if let Some(open) = raw.strip_suffix("/>") {
        let name = open[1..].split_ascii_whitespace().next().unwrap();
        return (format!("{open}>").into(), format!("</{name}>").into());
    }
    let (start, end) = raw.split_at(raw.rfind("</").unwrap());
    (start.into(), end.into())
}

fn style_xml(
    xml: &str,
    run: Node<'_, '_>,
    original: Option<Node<'_, '_>>,
    style: Emphasis,
) -> String {
    let (mut out, end, binding) = if let Some(rpr) = original {
        let (start, end) = tags(xml, rpr);
        (start.into_owned(), end, word_binding(rpr))
    } else {
        (
            format!("<w:rPr{}>", word_binding(run)),
            "</w:rPr>".into(),
            String::new(),
        )
    };
    let mut tail = String::new();
    if let Some(rpr) = original {
        for child in rpr.children().filter(Node::is_element) {
            let word = child.tag_name().namespace() == rpr.tag_name().namespace();
            match local_name(child) {
                "b" | "bCs" | "i" | "iCs" if word => {}
                "rStyle" | "rFonts" if word => out.push_str(&xml[child.range()]),
                _ => tail.push_str(&xml[child.range()]),
            }
        }
    }
    for (tag, enabled) in [
        ("b", style.bold),
        ("bCs", style.bold),
        ("i", style.italic),
        ("iCs", style.italic),
    ] {
        let value = if enabled { "" } else { r#" w:val="0""# };
        out.push_str(&format!("<w:{tag}{binding}{value}/>"));
    }
    out.push_str(&tail);
    out.push_str(&end);
    out
}

fn write_run(xml: &str, run: Node<'_, '_>, plans: &HashMap<NodeId, TextPlan>) -> String {
    let prefix = run
        .tag_name()
        .namespace()
        .and_then(|uri| run.lookup_prefix(uri))
        .map(|name| format!("{name}:"))
        .unwrap_or_default();
    let (start, end) = tags(xml, run);
    let rpr = direct_child(run, "rPr");
    let mut out = String::new();
    let mut active = None;
    let mut emit = |style: Option<Emphasis>, content: &str| {
        if active != Some(style) {
            if active.is_some() {
                out.push_str(&end);
            }
            out.push_str(&start);
            if let Some(emphasis) = style {
                out.push_str(&style_xml(xml, run, rpr, emphasis));
            } else if let Some(rpr) = rpr {
                out.push_str(&xml[rpr.range()]);
            }
            active = Some(style);
        }
        out.push_str(content);
    };
    for child in run
        .children()
        .filter(|n| n.is_element() && !is_named(*n, "rPr"))
    {
        let Some(plan) = plans.get(&child.id()) else {
            emit(None, &xml[child.range()]);
            continue;
        };
        for (style, value) in &plan.pieces {
            let space =
                if value.starts_with(char::is_whitespace) || value.ends_with(char::is_whitespace) {
                    r#" xml:space="preserve""#
                } else {
                    ""
                };
            let escaped = value
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            emit(*style, &format!("<{prefix}t{space}>{escaped}</{prefix}t>"));
        }
    }
    if active.is_some() {
        out.push_str(&end);
    }
    out
}

pub(super) fn apply(
    doc: &Document<'_>,
    mut patches: Vec<Patch>,
    view: RevisionView,
    mut expected: HashMap<NodeId, String>,
) -> anyhow::Result<String> {
    let xml = doc.input_text();
    patches.sort_by_key(|p| p.range.start);
    let mut out = String::with_capacity(xml.len());
    let mut cursor = 0;
    for patch in patches {
        out.push_str(&xml[cursor..patch.range.start]);
        out.push_str(&patch.output);
        cursor = patch.range.end;
    }
    out.push_str(&xml[cursor..]);
    // 独立回读每个修改段落，同时确认该段其余可见文字没有变化。
    let revised = Document::parse(&out)?;
    let before = doc.descendants().filter(|n| is_named(*n, "p"));
    let after = revised.descendants().filter(|n| is_named(*n, "p"));
    for (old, new) in before.zip(after) {
        if let Some(text) = expected.remove(&old.id()) {
            anyhow::ensure!(
                visible_segments(new, view).0 == text,
                "段落文字与预览不一致。"
            );
        }
    }
    anyhow::ensure!(expected.is_empty(), "无法回读全部修改段落。");
    Ok(out)
}
