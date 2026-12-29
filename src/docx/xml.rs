//! OOXML 树遍历的通用辅助函数。

use roxmltree::{Document, Node};

pub(crate) const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

pub(crate) fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

// 仅为新建的 Word 标记声明前缀，保留来源元素自己的绑定。
pub(crate) fn word_binding(scope: Node<'_, '_>) -> String {
    let word = scope
        .document()
        .root_element()
        .tag_name()
        .namespace()
        .unwrap_or(WORD);
    if scope.lookup_namespace_uri(Some("w")) == Some(word) {
        String::new()
    } else {
        format!(r#" xmlns:w="{}""#, escape_attr(word))
    }
}

pub(crate) fn is_word_element(node: Node<'_, '_>) -> bool {
    node.is_element()
        && node.tag_name().namespace() == node.document().root_element().tag_name().namespace()
}

// 按 Word 展开名读取属性，兼容已有的未限定属性。
pub(crate) fn word_attr<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<&'a str> {
    if !is_word_element(node) {
        return None;
    }
    node.tag_name()
        .namespace()
        .and_then(|uri| node.attribute((uri, name)))
        .or_else(|| node.attribute(name))
}

pub(crate) fn is_xml_marker(node: Node<'_, '_>) -> bool {
    node.is_pi() || node.is_comment()
}

pub(crate) fn local_name<'a, 'input>(node: Node<'a, 'input>) -> &'input str {
    node.tag_name().name()
}

pub(crate) fn is_named(node: Node<'_, '_>, name: &str) -> bool {
    node.is_element() && local_name(node) == name
}

/// 收集文档中所有指定本地名的元素节点。
pub(crate) fn collect_by_name<'a, 'input>(
    document: &'a Document<'input>,
    name: &str,
) -> Vec<Node<'a, 'input>> {
    document
        .descendants()
        .filter(|node| is_named(*node, name))
        .collect()
}

pub(crate) fn attr<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|attribute| attribute.name() == name)
        .map(|attribute| attribute.value())
}

pub(crate) fn direct_child<'a, 'input>(
    node: Node<'a, 'input>,
    name: &str,
) -> Option<Node<'a, 'input>> {
    node.children().find(|child| is_named(*child, name))
}

pub(crate) fn parse_u8(value: &str) -> Option<u8> {
    value.parse().ok()
}

/// 展开子元素，`mc:AlternateContent` 只取一个活动分支（Choice 优先、Fallback 兜底），
/// 防止跨版本 Office 文档中的兼容分支被重复计数。
pub(crate) fn active_children<'a, 'input>(node: Node<'a, 'input>) -> Vec<Node<'a, 'input>> {
    let mut result = Vec::new();
    for child in node.children().filter(|child| child.is_element()) {
        if !is_named(child, "AlternateContent") {
            result.push(child);
            continue;
        }
        let choice = child
            .children()
            .find(|candidate| is_named(*candidate, "Choice"));
        let fallback = child
            .children()
            .find(|candidate| is_named(*candidate, "Fallback"));
        if let Some(selected) = choice.or(fallback) {
            result.extend(active_children(selected));
        }
    }
    result
}

/// 从样式名称推断标题层级：`Heading 1` / `标题 1` 等，返回 0 起算的层级。
pub(crate) fn heading_level_from_name(value: &str) -> Option<u8> {
    let lower = value.to_lowercase();
    let compact: String = lower
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    for prefix in ["heading", "标题"] {
        if let Some(rest) = compact.strip_prefix(prefix) {
            if let Some(value) = rest
                .chars()
                .next()
                .and_then(|character| character.to_digit(10))
            {
                if (1..=9).contains(&value) {
                    return Some((value - 1) as u8);
                }
            }
        }
    }
    None
}
