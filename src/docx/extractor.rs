//! 将已定位的 XML 段落转换为核查引擎使用的可见文本和元数据。
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};

use anyhow::Result;
use roxmltree::Node;
use zip::ZipArchive;

use super::flow::{visit_parts, Notes};
use super::numbering::NumberingResolver;
use super::read_archive_text;
use super::styles::StyleCatalog;
use super::traversal::{
    field_codes, paragraph_properties, superscript_ranges, visible_segments, TextSegment,
};
use super::xml::{attr, direct_child, is_named, is_word_element, word_attr};
use crate::model::{CheckOptions, ExtractedDocument, Paragraph};
use crate::text::normalize_text;

pub(crate) fn extract_docx(
    archive: &mut ZipArchive<impl Read + Seek>,
    options: &CheckOptions,
) -> Result<ExtractedDocument> {
    let styles = StyleCatalog::from_xml(read_archive_text(archive, "word/styles.xml")?.as_deref())?;
    let mut numbering =
        NumberingResolver::from_xml(read_archive_text(archive, "word/numbering.xml")?.as_deref())?;
    let mut blocks = Vec::new();
    let mut layouts = HashMap::new();
    let mut citation_fields = HashMap::new();
    let view = options.revision_view;
    let notes = if options.include_notes {
        Notes::Required
    } else {
        Notes::Exclude
    };
    let mut warnings = visit_parts(archive, view, notes, |part, _, nodes| {
        for item in nodes {
            let node = item.node;
            let (style_id, outline_level, number_id, number_level) =
                paragraph_properties(node, &styles);
            let (text, segments) = visible_segments(node, view);
            if item.is_top_level && !matches!(options.csl, crate::CslMode::Off) {
                let hanging = direct_child(node, "pPr")
                    .and_then(|p| direct_child(p, "ind"))
                    .and_then(|ind| {
                        attr(ind, "hanging")
                            .or_else(|| attr(ind, "hangingChars"))
                            .and_then(|v| v.parse::<i32>().ok())
                            .map(|n| n > 0)
                            .or_else(|| attr(ind, "firstLine").map(|_| false))
                    });
                let italic = italic_ranges(&segments);
                if hanging.is_some() || !italic.is_empty() {
                    layouts.insert(
                        item.block_index,
                        crate::model::ParagraphLayout { hanging, italic },
                    );
                }
            }
            let mut codes = Vec::new();
            for field in field_codes(node, view, &segments) {
                if field.instruction.contains("CSL_CITATION") {
                    citation_fields
                        .entry(item.block_index)
                        .or_insert_with(Vec::new)
                        .push(field);
                } else if !field.instruction.trim().is_empty() {
                    codes.push(normalize_text(&field.instruction));
                }
            }
            blocks.push(Paragraph {
                text,
                paragraph_id: item.paragraph_id(),
                story: item.story.to_owned(),
                location: item.location,
                block_index: item.block_index,
                root_order: Some(item.root_order),
                is_top_level: item.is_top_level,
                style_id,
                outline_level,
                auto_number: numbering.next_label(number_id.as_deref(), number_level),
                note_type: part.note_type.map(str::to_owned),
                superscript_spans: superscript_ranges(&segments),
                table_cell: item.table_cell,
                field_codes: codes,
                section: String::new(),
            });
        }
    })?;
    assign_sections(&mut blocks);
    collect_field_warnings(&blocks, &mut warnings);
    Ok(ExtractedDocument {
        layouts,
        paragraphs: blocks,
        citation_fields,
        warnings,
    })
}

fn direct_italic(run: Node<'_, '_>) -> Option<bool> {
    if !is_word_element(run) || !is_named(run, "r") {
        return None;
    }
    let mut switches = run
        .children()
        .filter(|n| is_named(*n, "rPr") && is_word_element(*n))
        .flat_map(|properties| properties.children())
        .filter(|n| is_named(*n, "i") && is_word_element(*n));
    let switch = switches.next()?;
    if switches.next().is_some() {
        return None;
    }
    match word_attr(switch, "val") {
        None | Some("true" | "on" | "1") => Some(true),
        Some("false" | "off" | "0") => Some(false),
        _ => None,
    }
}

fn italic_ranges(segments: &[TextSegment<'_, '_>]) -> Vec<(usize, usize, bool)> {
    let mut ranges = Vec::new();
    for group in segments.chunk_by(|a, b| a.node.parent() == b.node.parent()) {
        let Some(italic) = group[0].node.parent().and_then(direct_italic) else {
            continue;
        };
        // 只合并紧邻的可见文字，未设置的空格也会截断证据。
        for part in group.iter().filter(|s| is_word_element(s.node)) {
            match ranges.last_mut() {
                Some((_, end, value)) if *end == part.start && *value == italic => *end = part.end,
                _ => ranges.push((part.start, part.end, italic)),
            }
        }
    }
    ranges
}

fn assign_sections(blocks: &mut [Paragraph]) {
    let headings: Vec<_> = blocks
        .iter()
        .filter(|p| p.is_top_level && p.outline_level.is_some())
        .filter_map(|p| Some((p.root_order?, normalize_text(&p.text))))
        .filter(|(_, text)| !text.is_empty())
        .collect();
    for paragraph in blocks {
        let Some(order) = paragraph.root_order else {
            continue;
        };
        let count = headings.partition_point(|(heading_order, _)| *heading_order <= order);
        if let Some((_, heading)) = headings[..count].last() {
            paragraph.section.clone_from(heading);
        }
    }
}

fn collect_field_warnings(blocks: &[Paragraph], warnings: &mut Vec<String>) {
    let mut seen = HashSet::new();
    for paragraph in blocks {
        for instruction in &paragraph.field_codes {
            let upper = instruction.to_uppercase();
            if !["CITATION", "BIBLIOGRAPHY", "ZOTERO", "ENDNOTE", "MENDELEY"]
                .iter()
                .any(|marker| upper.contains(marker))
            {
                continue;
            }
            let message = format!(
                "{} 检测到文献管理字段；已按可见结果文字检查，未解析字段私有元数据。",
                paragraph.location
            );
            if seen.insert(message.clone()) {
                warnings.push(message);
            }
        }
    }
}
