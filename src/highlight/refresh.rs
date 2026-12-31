//! 在内存中还原上一轮导出的格式，供本轮重新定位。只处理能确认来源的标记。
mod notes;

use super::{comments::COMMENTS, Parts};
use crate::docx::{
    read_archive_text,
    xml::{escape_attr, is_word_element, local_name, word_attr},
};
use anyhow::{ensure, Context, Result};
use roxmltree::{Document, Node};
use sha2::{Digest, Sha256};
use std::{fs::File, ops::Range};
use zip::ZipArchive;

const CM: &str = "urn:citemate:review:v1";
const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const BODY: &str = "word/document.xml";

// 声明放在新建的元素上，不改动文稿原来的前缀和兼容性设置。
fn mark(key: &str, value: &str) -> String {
    format!(
        r#" xmlns:cm="{CM}" xmlns:mc="{MC}" mc:Ignorable="cm" mc:PreserveAttributes="cm:{key}" cm:{key}="{}""#,
        escape_attr(value)
    )
}

fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text))
}

pub(super) fn comment_mark(text: &str) -> String {
    mark("note", &digest(text))
}

// 只保存原底纹本身和属性用到的命名空间，避免复制文稿的文本、路径或样式表。
pub(super) fn shade_mark(fill: &str, prior: Option<Node<'_, '_>>) -> String {
    let mut value = fill.to_owned();
    if let Some(shade) = prior {
        let ns = shade.tag_name().namespace().unwrap_or_default();
        value.push_str(&format!(r#" <shd xmlns="{}""#, escape_attr(ns)));
        let mut prefixes = std::collections::BTreeSet::new();
        for a in shade.attributes() {
            let key = &shade.document().input_text()[a.range_qname()];
            if let Some((prefix, _)) = key.split_once(':') {
                if prefix != "xml" && prefixes.insert(prefix) {
                    value.push_str(&format!(
                        r#" xmlns:{prefix}="{}""#,
                        escape_attr(a.namespace().unwrap())
                    ));
                }
            }
            value.push_str(&format!(r#" {key}="{}""#, escape_attr(a.value())));
        }
        value.push_str("/>");
    }
    mark("shade", &value)
}

fn original(shade: Node<'_, '_>, value: &str) -> Result<Option<String>> {
    let (fill, prior) = value.split_once(' ').unwrap_or((value, ""));
    if !plain_fill(shade).is_some_and(|color| color.eq_ignore_ascii_case(fill)) {
        // 用户在副本中改了颜色或图案。
        return Ok(None);
    }
    if !prior.is_empty() {
        // 来自外部文档的属性不能直接拼进正文。只接受独立的单个 Word 底纹。
        let parsed = Document::parse(prior).context("无法读取副本中的原始底纹")?;
        let root = parsed.root_element();
        ensure!(
            root.tag_name() == shade.tag_name()
                && !root.has_children()
                && root.range() == (0..prior.len()),
            "副本中的原始底纹格式有误"
        );
    }
    Ok(Some(prior.to_owned()))
}

fn plain_fill<'a>(shade: Node<'a, '_>) -> Option<&'a str> {
    if word_attr(shade, "val") != Some("clear")
        || word_attr(shade, "color").is_some_and(|color| color != "auto")
        || shade.attributes().any(|a| {
            a.namespace() == shade.tag_name().namespace()
                && !matches!(a.name(), "val" | "color" | "fill")
        })
    {
        return None;
    }
    word_attr(shade, "fill")
}

fn old_color(shade: Node<'_, '_>) -> bool {
    // 0.22.9 的亮暗主题。只有原批注范围或已叠加的底纹提供归属证据。
    shade.attributes().len() == 3
        && word_attr(shade, "color") == Some("auto")
        && matches!(
            plain_fill(shade),
            Some("3F8F6B" | "A8792E" | "B65C5C" | "75B99A" | "D0A86A" | "D58A8A")
        )
}

type Changes = Vec<(Range<usize>, String)>;

fn apply(xml: &str, mut changes: Changes) -> String {
    changes.sort_unstable_by_key(|(r, _)| r.start);
    let mut out = String::with_capacity(xml.len());
    let mut cursor = 0;
    for (r, value) in changes {
        out.push_str(&xml[cursor..r.start]);
        out.push_str(&value);
        cursor = r.end;
    }
    out.push_str(&xml[cursor..]);
    out
}

fn clean_shades(doc: &Document<'_>, legacy: &[Range<usize>], changes: &mut Changes) -> Result<()> {
    for props in doc.descendants().filter(|&n| {
        is_word_element(n)
            && local_name(n) == "rPr"
            && n.parent()
                .is_some_and(|p| is_word_element(p) && local_name(p) == "r")
    }) {
        let mut shades = props
            .children()
            .filter(|&n| is_word_element(n) && local_name(n) == "shd")
            .peekable();
        let Some(first) = shades.peek().copied() else {
            continue;
        };
        // 旧版每轮在原底纹之后追加一层。多轮批注范围重合时也只清对应的层数。
        let layers = legacy
            .iter()
            .filter(|r| r.contains(&first.range().start))
            .count();
        let first_is_overlay = layers > 0 && shades.clone().count() <= layers;
        for shade in shades {
            if let Some(mark) = shade.attribute((CM, "shade")) {
                if let Some(prior) = original(shade, mark)? {
                    changes.push((shade.range(), prior));
                } else {
                    // 手工换色后不再沿用旧标识，下轮把新底纹当作作者的排版。
                    for a in shade.attributes() {
                        if matches!(
                            (a.namespace(), a.name(), a.value()),
                            (Some(CM), "shade", _)
                                | (Some(MC), "Ignorable", "cm")
                                | (Some(MC), "PreserveAttributes", "cm:shade")
                        ) {
                            changes.push((a.range(), String::new()));
                        }
                    }
                }
            } else if (first_is_overlay || first != shade) && old_color(shade) {
                changes.push((shade.range(), String::new()));
            }
        }
    }
    Ok(())
}

pub(super) fn prepare(
    archive: &mut ZipArchive<File>,
    replacements: &mut Parts,
    citations: &[crate::Citation],
    references: &[crate::ReferenceEntry],
) -> Result<Parts> {
    let mut input = Parts::new();
    let comments = read_archive_text(archive, COMMENTS)?;
    // 上轮标记可能在本轮已没有任何引文或可见脚注锚点的部件中。
    for name in [BODY, "word/footnotes.xml", "word/endnotes.xml"] {
        let Some(mut xml) = read_archive_text(archive, name)? else {
            continue;
        };
        let notes = comments.as_deref().filter(|_| name == BODY);
        if notes.is_some() || xml.contains("shd") {
            let doc = Document::parse(&xml).with_context(|| format!("无法解析 {name}"))?;
            let mut changes = Vec::new();
            let mut legacy = Vec::new();
            if let Some(notes) = notes {
                let evidence = notes::Evidence::new(citations, references);
                legacy =
                    notes::remove(archive, &doc, notes, &evidence, replacements, &mut changes)?;
            }
            clean_shades(&doc, &legacy, &mut changes)?;
            if !changes.is_empty() {
                xml = apply(&xml, changes);
                replacements.insert(name, xml.clone());
            }
        }
        input.insert(name, xml);
    }
    Ok(input)
}
