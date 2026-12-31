//! 正文、表格、文本框和注释共享的段落顺序。块编号跨 XML 部件连续。
use std::collections::BTreeMap;
use std::io::{Read, Seek};

use anyhow::{bail, Context, Result};
use roxmltree::{Document, Node};
use zip::ZipArchive;

use super::read_archive_text;
use super::traversal::{flow_children, outer_textboxes, visible_note_references};
use super::xml::{attr, direct_child, is_named, local_name};
use crate::model::{RevisionView, TableCell};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Notes {
    Exclude,
    Required,
    Available,
}

#[derive(Clone, Copy)]
pub(crate) struct Part {
    pub name: &'static str,
    pub note_type: Option<&'static str>,
}

const BODY: Part = Part {
    name: "word/document.xml",
    note_type: None,
};
const NOTE_PARTS: [(&str, &str, &str); 2] = [
    ("word/footnotes.xml", "footnote", "脚注"),
    ("word/endnotes.xml", "endnote", "尾注"),
];

pub(crate) struct ParagraphNode<'a, 'input> {
    pub node: Node<'a, 'input>,
    pub table_cell: Option<TableCell>,
    pub root_order: usize,
    pub block_index: usize,
    pub is_top_level: bool,
    pub story: &'static str,
    pub location: String,
}

impl ParagraphNode<'_, '_> {
    pub fn paragraph_id(&self) -> String {
        format!("段落 {}", self.root_order + 1)
    }
}

#[derive(Default)]
struct Counts {
    block: usize,
    table: usize,
}

struct Walker<'a, 'input, 'state> {
    revision_view: RevisionView,
    counts: &'state mut Counts,
    nodes: Vec<ParagraphNode<'a, 'input>>,
}

impl<'a, 'input> Walker<'a, 'input, '_> {
    fn paragraph(
        &mut self,
        node: Node<'a, 'input>,
        story: &'static str,
        location: String,
        root_order: usize,
        is_top_level: bool,
    ) {
        self.counts.block += 1;
        let index = self.nodes.len();
        self.nodes.push(ParagraphNode {
            table_cell: None,
            node,
            root_order,
            block_index: self.counts.block,
            is_top_level,
            story,
            location,
        });
        for (textbox_index, textbox) in outer_textboxes(node, self.revision_view)
            .into_iter()
            .enumerate()
        {
            let prefix = format!(
                "{} 的文本框 {}",
                self.nodes[index].location,
                textbox_index + 1
            );
            self.container(
                textbox,
                root_order,
                "文本框",
                &prefix,
                &format!("文本框{}.", textbox_index + 1),
            );
        }
    }

    fn container(
        &mut self,
        parent: Node<'a, 'input>,
        root_order: usize,
        story: &'static str,
        prefix: &str,
        table_prefix: &str,
    ) {
        let mut paragraph_index = 0;
        for child in flow_children(parent, self.revision_view) {
            match local_name(child) {
                "p" => {
                    paragraph_index += 1;
                    self.paragraph(
                        child,
                        story,
                        format!("{prefix} 段落 {paragraph_index}"),
                        root_order,
                        false,
                    );
                }
                "tbl" => self.extract_table(child, root_order, table_prefix),
                _ => {}
            }
        }
    }

    fn extract_table(&mut self, table: Node<'a, 'input>, root_order: usize, prefix: &str) {
        self.counts.table += 1;
        let number = self.counts.table;
        let table_id = format!("{prefix}{number}");
        let begin = self.nodes.len();
        let mut columns = 0;
        let grid_count = |node: Node<'_, '_>, property: &str, name: &str| {
            direct_child(node, property)
                .and_then(|pr| direct_child(pr, name))
                .and_then(|n| attr(n, "val"))
                .and_then(|v| v.parse::<u16>().ok())
                .map_or(0, usize::from)
        };
        for (row_index, row) in table
            .children()
            .filter(|node| is_named(*node, "tr"))
            .enumerate()
        {
            if let Some(properties) = direct_child(row, "trPr") {
                let hidden = match self.revision_view {
                    RevisionView::Final => direct_child(properties, "del").is_some(),
                    RevisionView::Original => direct_child(properties, "ins").is_some(),
                    RevisionView::All => false,
                };
                if hidden {
                    continue;
                }
            }
            let mut col = grid_count(row, "trPr", "gridBefore");
            for (cell_index, cell) in row
                .children()
                .filter(|node| is_named(*node, "tc"))
                .enumerate()
            {
                let prefix = format!(
                    "表格 {table_id} 第 {} 行第 {} 列",
                    row_index + 1,
                    cell_index + 1
                );
                let span = grid_count(cell, "tcPr", "gridSpan").max(1);
                let first = self.nodes.len();
                self.container(cell, root_order, "表格", &prefix, &format!("{table_id}."));
                // 子表已分配自己的坐标。保持原定位文案中的物理单元格序号。
                for p in &mut self.nodes[first..] {
                    if p.story == "表格" && p.table_cell.is_none() {
                        p.table_cell = Some(TableCell {
                            table: number,
                            row: row_index + 1,
                            column: col + 1,
                            span,
                            columns: 0,
                        });
                    }
                }
                col += span;
            }
            columns = columns.max(col + grid_count(row, "trPr", "gridAfter"));
        }
        for p in &mut self.nodes[begin..] {
            if let Some(cell) = &mut p.table_cell {
                if cell.table == number {
                    cell.columns = columns;
                }
            }
        }
    }

    fn body(&mut self, children: &[Node<'a, 'input>], warnings: &mut Vec<String>) {
        for (order, &child) in children.iter().enumerate() {
            match local_name(child) {
                "p" => self.paragraph(
                    child,
                    "正文",
                    format!("正文段落 {}", order + 1),
                    order,
                    true,
                ),
                "tbl" => self.extract_table(child, order, ""),
                "altChunk" => warnings.push(format!(
                    "正文块 {} 含 altChunk，嵌入内容未能检查。",
                    order + 1
                )),
                _ => {}
            }
        }
    }
}

/// 每次只借用一个部件的 XML。即使该部件没有待高亮的引文，也要计入全局块序号。
pub(crate) fn visit_parts(
    archive: &mut ZipArchive<impl Read + Seek>,
    view: RevisionView,
    notes: Notes,
    visit: impl FnMut(Part, &Document<'_>, Vec<ParagraphNode<'_, '_>>),
) -> Result<Vec<String>> {
    visit_xml_parts(|name| read_archive_text(archive, name), view, notes, visit)
}

// 导出时从已经清除上轮标记的 XML 读取。块序号与核查共用同一套遍历。
pub(crate) fn visit_xml_parts(
    mut read: impl FnMut(&'static str) -> Result<Option<String>>,
    view: RevisionView,
    notes: Notes,
    mut visit: impl FnMut(Part, &Document<'_>, Vec<ParagraphNode<'_, '_>>),
) -> Result<Vec<String>> {
    let xml = read(BODY.name)?.context("DOCX 缺少 word/document.xml")?;
    let document = Document::parse(&xml).context("无法解析 word/document.xml")?;
    let body = direct_child(document.root_element(), "body")
        .context("word/document.xml 中缺少文档正文")?;
    let children = flow_children(body, view);
    let mut counts = Counts::default();
    let mut warnings = Vec::new();
    let mut walker = Walker {
        revision_view: view,
        counts: &mut counts,
        nodes: Vec::new(),
    };
    walker.body(&children, &mut warnings);
    visit(BODY, &document, walker.nodes);

    if notes == Notes::Exclude {
        return Ok(warnings);
    }
    for (name, note_type, label) in NOTE_PARTS {
        let part = Part {
            name,
            note_type: Some(note_type),
        };
        let mut anchors = BTreeMap::new();
        for (order, child) in children.iter().enumerate() {
            for id in visible_note_references(*child, note_type, view) {
                anchors.entry(id).or_insert(order);
            }
        }
        if anchors.is_empty() {
            continue;
        }
        let Some(xml) = read(part.name)? else {
            if notes == Notes::Required {
                bail!("正文引用了 {label}，但 DOCX 缺少 {}", part.name);
            }
            continue;
        };
        let document = Document::parse(&xml).with_context(|| format!("无法解析 {}", part.name))?;
        let mut walker = Walker {
            revision_view: view,
            counts: &mut counts,
            nodes: Vec::new(),
        };
        for note in document
            .descendants()
            .filter(|node| is_named(*node, note_type))
        {
            let Some(id) = attr(note, "id") else { continue };
            if !id.parse::<i32>().is_ok_and(|value| value > 0) {
                continue;
            }
            if let Some(order) = anchors.remove(id) {
                walker.container(
                    note,
                    order,
                    label,
                    &format!("{label} {id}"),
                    &format!("{note_type}{id}."),
                );
            }
        }
        if notes == Notes::Required && !anchors.is_empty() {
            bail!(
                "正文引用的 {label} ID 不存在于 {}：{}",
                part.name,
                anchors.into_keys().collect::<Vec<_>>().join("、")
            );
        }
        visit(part, &document, walker.nodes);
    }
    Ok(warnings)
}

pub(crate) fn collect_paragraph_nodes<'a, 'input>(
    body: Node<'a, 'input>,
    view: RevisionView,
) -> Vec<ParagraphNode<'a, 'input>> {
    let mut walker = Walker {
        revision_view: view,
        counts: &mut Counts::default(),
        nodes: Vec::new(),
    };
    walker.body(&flow_children(body, view), &mut Vec::new());
    walker.nodes
}
