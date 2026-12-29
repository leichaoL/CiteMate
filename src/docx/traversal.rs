//! 段落树遍历样板：修订视图过滤、字段指令与可见文字分离、文本框/脚注锚点发现。
//!
//! 这些函数共享同一套"跳过被修订删除/插入文字、跳过文本框内容、递归子元素"
//! 的遍历策略，统一由 [`walk_visible`] 实现；改动修订视图行为时优先只调整这一个函数。

use crate::model::{FieldCode, RevisionView};
use roxmltree::Node;
use std::collections::BTreeSet;

use super::styles::StyleCatalog;
use super::xml::{active_children, attr, direct_child, is_named, local_name, parse_u8};

/// 统一可见遍历：按修订视图跳过被隐藏的子树、（可选）跳过文本框内容，
/// 对每个可见元素调用 `visit`；`visit` 返回 `false` 时不深入该元素的子节点。
///
/// 可见内容遍历函数（`visible_segments`/`field_codes`/
/// `visible_note_references`/`outer_textboxes`）都以本函数为骨架；
/// `highlight` 模块也复用它，保证高亮定位与提取的文本一致。
fn walk_visible<'a, 'input>(
    node: Node<'a, 'input>,
    view: RevisionView,
    skip_textboxes: bool,
    visit: &mut dyn FnMut(Node<'a, 'input>) -> bool,
) {
    let name = local_name(node);
    if skip_textboxes && name == "txbxContent" {
        return;
    }
    if matches!(name, "del" | "moveFrom") && view == RevisionView::Final {
        return;
    }
    if matches!(name, "ins" | "moveTo") && view == RevisionView::Original {
        return;
    }
    if !visit(node) {
        return;
    }
    for child in active_children(node) {
        walk_visible(child, view, skip_textboxes, visit);
    }
}

/// 一个可见字符片段的来源和它在段落中的 UTF-8 字节范围。
#[derive(Debug, Clone, Copy)]
pub(crate) struct TextSegment<'a, 'input> {
    pub start: usize,
    pub end: usize,
    pub kind: SegmentKind,
    pub node: Node<'a, 'input>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SegmentKind {
    Text,
    Tab,
    Break,
    Hyphen,
}

// 注释和处理指令可以把同一个 Word 元素的文字分成多个节点。
fn append_direct_text(node: Node<'_, '_>, out: &mut String) {
    for child in node.children().filter(Node::is_text) {
        out.push_str(child.text().unwrap());
    }
}

/// 解析与高亮共享同一份可见字符映射。文本框作为独立段落处理。
pub(crate) fn visible_segments<'a, 'input>(
    node: Node<'a, 'input>,
    view: RevisionView,
) -> (String, Vec<TextSegment<'a, 'input>>) {
    let mut text = String::new();
    let mut segments = Vec::new();
    walk_visible(node, view, true, &mut |current| {
        let start = text.len();
        let kind = match local_name(current) {
            "instrText" => return false,
            "delText" if view == RevisionView::Final => return false,
            "t" | "delText" => {
                append_direct_text(current, &mut text);
                SegmentKind::Text
            }
            "tab" => {
                text.push('\t');
                SegmentKind::Tab
            }
            "br" | "cr" => {
                text.push('\n');
                SegmentKind::Break
            }
            "noBreakHyphen" => {
                text.push('-');
                SegmentKind::Hyphen
            }
            _ => return true,
        };
        if text.len() > start {
            segments.push(TextSegment {
                start,
                end: text.len(),
                kind,
                node: current,
            });
        }
        false
    });
    (text, segments)
}

/// 判断文字片段是否位于上标 run（rPr/vertAlign=superscript）中。
fn superscript_run(current: Node<'_, '_>) -> bool {
    current
        .parent()
        .filter(|parent| is_named(*parent, "r"))
        .and_then(|run| direct_child(run, "rPr"))
        .and_then(|properties| direct_child(properties, "vertAlign"))
        .and_then(|vertical| attr(vertical, "val"))
        == Some("superscript")
}

/// 把上标文字片段合并为连续范围列表（等价于旧的 `superscript_chunks` 语义：
/// 相邻上标文字合并为一段）。
pub(crate) fn superscript_ranges(segments: &[TextSegment<'_, '_>]) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut current: Option<(usize, usize)> = None;
    for segment in segments
        .iter()
        .filter(|segment| superscript_run(segment.node))
    {
        match current {
            Some((start, end)) if end == segment.start => current = Some((start, segment.end)),
            Some(range) => {
                ranges.push(range);
                current = Some((segment.start, segment.end));
            }
            None => current = Some((segment.start, segment.end)),
        }
    }
    if let Some(range) = current {
        ranges.push(range);
    }
    ranges
}

/// 一条指令只属于一个域。指令中可能含 JSON，按原始片段拼接，保留空白。
pub(crate) fn field_codes(
    node: Node<'_, '_>,
    view: RevisionView,
    segments: &[TextSegment<'_, '_>],
) -> Vec<FieldCode> {
    let mut fields = Vec::new();
    let mut open: Vec<(String, Option<usize>)> = Vec::new();
    let mut offset = 0;
    let mut index = 0;
    walk_visible(node, view, true, &mut |current| {
        if let Some(segment) = segments.get(index).filter(|s| s.node == current) {
            offset = segment.end;
            index += 1;
            return false;
        }
        match local_name(current) {
            "fldSimple" => {
                if let Some(instruction) = attr(current, "instr") {
                    let end = segments[index..]
                        .iter()
                        .take_while(|s| s.node.ancestors().any(|n| n == current))
                        .last()
                        .map_or(offset, |s| s.end);
                    fields.push(FieldCode {
                        instruction: instruction.to_owned(),
                        span: Some((offset, end)),
                    });
                }
            }
            "fldChar" => match attr(current, "fldCharType") {
                Some("begin") => open.push((String::new(), None)),
                Some("separate") => {
                    if let Some((_, start)) = open.last_mut() {
                        *start = Some(offset);
                    }
                }
                Some("end") => {
                    if let Some((instruction, start)) = open.pop() {
                        fields.push(FieldCode {
                            instruction,
                            span: start.map(|x| (x, offset)),
                        });
                    }
                }
                _ => {}
            },
            "instrText" | "delInstrText" => {
                if let Some((code, None)) = open.last_mut() {
                    append_direct_text(current, code);
                } else {
                    let mut instruction = String::new();
                    append_direct_text(current, &mut instruction);
                    fields.push(FieldCode {
                        instruction,
                        span: None,
                    });
                }
                return false;
            }
            _ => {}
        }
        true
    });
    fields.extend(open.into_iter().map(|(instruction, _)| FieldCode {
        instruction,
        span: None,
    }));
    fields
}

/// 段落属性：样式 ID、标题层级（含样式继承）、编号 ID 与层级（含样式继承）。
pub(crate) fn paragraph_properties(
    node: Node<'_, '_>,
    styles: &StyleCatalog,
) -> (Option<String>, Option<u8>, Option<String>, Option<u8>) {
    let properties = direct_child(node, "pPr");
    let style_id = properties
        .and_then(|properties| direct_child(properties, "pStyle"))
        .and_then(|style| attr(style, "val"))
        .map(str::to_owned);
    let mut outline_level = properties
        .and_then(|properties| direct_child(properties, "outlineLvl"))
        .and_then(|outline| attr(outline, "val"))
        .and_then(parse_u8);
    if outline_level.is_none() {
        outline_level = styles.outline_level(style_id.as_deref());
    }

    let number_properties = properties.and_then(|properties| direct_child(properties, "numPr"));
    let mut number_id = number_properties
        .and_then(|properties| direct_child(properties, "numId"))
        .and_then(|number| attr(number, "val"))
        .map(str::to_owned);
    let mut number_level = number_properties
        .and_then(|properties| direct_child(properties, "ilvl"))
        .and_then(|level| attr(level, "val"))
        .and_then(parse_u8);
    if number_id.is_none() {
        if let Some((inherited_id, inherited_level)) =
            styles.numbering_properties(style_id.as_deref())
        {
            number_id = Some(inherited_id);
            number_level = Some(inherited_level);
        }
    } else if number_level.is_none() {
        number_level = Some(0);
    }
    (style_id, outline_level, number_id, number_level)
}

/// 收集可见的脚注/尾注引用 ID（footnoteReference/endnoteReference 的 id 属性）。
pub(crate) fn visible_note_references(
    node: Node<'_, '_>,
    note_type: &str,
    view: RevisionView,
) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    let expected = format!("{note_type}Reference");
    walk_visible(node, view, false, &mut |current| {
        if local_name(current) == expected {
            if let Some(identifier) = attr(current, "id") {
                ids.insert(identifier.to_owned());
            }
            return false;
        }
        true
    });
    ids
}

/// 返回容器内参与文档流布局的顶级子元素（段落/表格/altChunk），
/// 并穿透修订标记与 sdt/customXml 包装。
pub(crate) fn flow_children<'a, 'input>(
    container: Node<'a, 'input>,
    view: RevisionView,
) -> Vec<Node<'a, 'input>> {
    fn walk<'a, 'input>(
        node: Node<'a, 'input>,
        view: RevisionView,
        output: &mut Vec<Node<'a, 'input>>,
    ) {
        for child in active_children(node) {
            let name = local_name(child);
            match name {
                "p" | "tbl" | "altChunk" => output.push(child),
                "del" | "moveFrom" if view != RevisionView::Final => walk(child, view, output),
                "ins" | "moveTo" if view != RevisionView::Original => walk(child, view, output),
                "sdt" | "sdtContent" | "customXml" | "smartTag" => walk(child, view, output),
                _ => {}
            }
        }
    }

    let mut output = Vec::new();
    walk(container, view, &mut output);
    output
}

/// 发现外层文本框内容节点（txbxContent）。
pub(crate) fn outer_textboxes<'a, 'input>(
    node: Node<'a, 'input>,
    view: RevisionView,
) -> Vec<Node<'a, 'input>> {
    let mut output = Vec::new();
    walk_visible(node, view, false, &mut |current| {
        if local_name(current) == "txbxContent" {
            output.push(current);
            return false;
        }
        true
    });
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use roxmltree::Document;

    #[test]
    fn split_instruction_preserves_direct_text_across_revision_views() {
        let doc = Document::parse(concat!(
            r#"<w:p xmlns:w="urn:word"><w:r><w:fldChar w:fldCharType="begin"/></w:r>"#,
            "<w:r><w:instrText> x &amp; <!--x-->y </w:instrText></w:r>",
            "<w:del><w:r><w:delInstrText>旧<?p?>稿 </w:delInstrText></w:r></w:del>",
            "<w:ins><w:r><w:instrText>新<!--i-->稿 </w:instrText></w:r></w:ins>",
            r#"<w:r><w:fldChar w:fldCharType="separate"/><w:t>结果</w:t><w:fldChar w:fldCharType="end"/></w:r>"#,
            "<w:r><w:instrText/><w:instrText><!--a--> 孤立<?p z?>指令 </w:instrText></w:r></w:p>"
        )).unwrap();
        let p = doc.root_element();
        for (view, code) in [
            (RevisionView::Final, " x & y 新稿 "),
            (RevisionView::Original, " x & y 旧稿 "),
            (RevisionView::All, " x & y 旧稿 新稿 "),
        ] {
            let (text, segments) = visible_segments(p, view);
            assert_eq!(text, "结果");
            let fields = field_codes(p, view, &segments);
            assert_eq!(fields.len(), 3);
            assert_eq!(fields[0].instruction, code);
            assert_eq!(fields[0].span, Some((0, text.len())));
            assert_eq!(fields[1].instruction, "");
            assert_eq!(fields[2].instruction, " 孤立指令 ");
            assert_eq!(fields[2].span, None);
        }
    }

    #[test]
    fn markers_do_not_shift_revisions_superscripts_or_field_results() {
        let doc = Document::parse(concat!(
            r#"<w:p xmlns:w="urn:word"><w:r><w:t>前<!--q-->缀</w:t></w:r>"#,
            "<w:del><w:r><w:delText>删<?pin x?>除</w:delText></w:r></w:del>",
            "<w:ins><w:r><w:t>添<!--a-->加</w:t></w:r></w:ins>",
            r#"<w:fldSimple w:instr="TEST"><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr>"#,
            "<w:t>1<?n x?>2</w:t></w:r></w:fldSimple>",
            "<w:r><w:instrText>hidden</w:instrText><w:t>e<!--q-->\u{301}</w:t></w:r></w:p>"
        ))
        .unwrap();
        let p = doc.root_element();
        for (view, prefix) in [
            (RevisionView::Final, "前缀添加"),
            (RevisionView::Original, "前缀删除"),
            (RevisionView::All, "前缀删除添加"),
        ] {
            let (text, segments) = visible_segments(p, view);
            assert_eq!(text, format!("{prefix}12e\u{301}"));
            let span = (prefix.len(), prefix.len() + 2);
            assert_eq!(superscript_ranges(&segments), [span]);
            let fields = field_codes(p, view, &segments);
            assert_eq!(fields[0].span, Some(span));
            assert_eq!(fields[1].instruction, "hidden");
            let last = segments.last().unwrap();
            assert_eq!(&text[last.start..last.end], "e\u{301}");
        }
    }
}
