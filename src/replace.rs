//! 在内存中的 DOCX 上应用已核对位置的 CSL 建议。所有范围都以本轮核查的原文为准。
mod integrity;
mod xml;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::io::{Cursor, Read, Seek, Write};
use std::ops::Range;
use std::path::Path;

use anyhow::{ensure, Context};
use roxmltree::Document;
use zip::{ZipArchive, ZipWriter};

use crate::docx::flow::{visit_parts, Notes, ParagraphNode};
use crate::docx::read_archive_text;
use crate::docx::traversal::visible_segments;
use crate::docx::xml::{active_children, is_named, word_attr, WORD};
use crate::parse::{bibliography_label, first_year};
use crate::text::normalize_text;
use crate::{
    AuditKind, AuditRow, BibliographicRecord, CheckResult, CitationStatus, FormattedReference,
    ReferenceKind, RevisionView,
};

const BIBLIOGRAPHY: &str = "参考文献区";

#[derive(Debug, Clone)]
pub struct Replacement {
    pub story: String,
    pub paragraph_id: String,
    /// 表格、文本框及脚注可能共用段落 ID，需按块号区分。
    pub block_index: Option<usize>,
    /// 段落可见文本中的 UTF-8 字节范围。文末独立条目取去除首尾空白后的整段。
    pub span: Option<(usize, usize)>,
    pub original: String,
    pub suggested: FormattedReference,
    /// 非空时须在预览中逐条确认，不能通过批量全选授权。
    pub review: Vec<String>,
}

#[derive(Debug)]
pub struct ReplacementResult {
    pub bytes: Vec<u8>,
    /// 与输入顺序一一对应。跳过的修改保留具体原因。
    pub outcomes: Vec<Result<(), String>>,
}

fn number(label: &str) -> Option<i32> {
    normalize_text(label)
        .chars()
        .filter(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .ok()
}

impl Replacement {
    pub fn citation(result: &CheckResult, row: &AuditRow) -> Result<Self, String> {
        let citation = result
            .citations
            .iter()
            .find(|c| Some(c.citation_id) == row.citation_id)
            .ok_or("未找到对应的正文引文。")?;
        let p = &citation.paragraph;
        if row.engine_kind() != Some(AuditKind::CslCitation)
            || row.story != p.story
            || row.paragraph_id != p.paragraph_id
            || row.raw_text != citation.raw
        {
            return Err("建议与核查位置不一致，请重新核查。".into());
        }
        let (start, end) = citation.span.ok_or("未能确定引文的原文位置。")?;
        // 合并编号和多年份引文共用一个位置，必须逐条确认匹配。
        if result.citations.iter().any(|c| {
            c.paragraph.block_index == p.block_index
                && c.span == citation.span
                && (c.status != CitationStatus::Matched || c.matched_reference_ids.len() != 1)
        }) {
            return Err("此处引文未唯一匹配，请先核对对应文献。".into());
        }
        let original = p.text.get(start..end).ok_or("引文位置超出原段落。")?;
        let edit = Self {
            story: p.story.clone(),
            paragraph_id: p.paragraph_id.clone(),
            block_index: Some(p.block_index),
            span: citation.span,
            original: original.into(),
            review: Vec::new(),
            suggested: FormattedReference {
                text: row
                    .citation_suggestion
                    .clone()
                    .ok_or("此处需要人工复核。")?,
                ..Default::default()
            },
        };
        edit.validate()?;
        integrity::citation(original, &edit.suggested.text, citation.number.is_some())?;
        Ok(edit)
    }

    pub fn reference(result: &CheckResult, record: &BibliographicRecord) -> Result<Self, String> {
        let entry = result
            .references
            .iter()
            .find(|entry| entry.entry_id == record.id)
            .ok_or("未找到对应的参考文献。")?;
        let [paragraph_id] = entry.paragraph_ids.as_slice() else {
            return Err("参考文献未能定位到独立的单个段落。".into());
        };
        if normalize_text(&record.raw) != entry.text {
            return Err("参考文献原文与核查条目不一致，请重新核查。".into());
        }
        let suggested = record
            .suggestion
            .as_ref()
            .ok_or("尚无文末建议写法。")?
            .clone()?;
        if result.citations.iter().any(|c| {
            c.status != CitationStatus::Matched
                && (c.candidate_reference_ids.contains(&record.id)
                    || c.matched_reference_ids.contains(&record.id))
        }) {
            return Err("此条文献涉及待确认的引文，请先核对对应关系。".into());
        }
        if entry.authors_more || record.year.is_none() || record.title.is_none() {
            return Err("请先核对完整署名、年份和题名。".into());
        }
        let suggested_year = first_year(&suggested.text).map(|year| year.as_str());
        if suggested_year != record.year.as_deref()
            || record.year_span().map(|range| &record.raw[range]) != suggested_year
            || entry
                .year
                .as_ref()
                .is_some_and(|year| Some(year) != record.year.as_ref())
        {
            return Err("年份或同年文献的消歧后缀有变化，请先核对。".into());
        }
        if record.kind == ReferenceKind::Journal
            && (record.container.is_none()
                || record.pages.is_none()
                || (record.volume.is_none() && record.issue.is_none()))
        {
            return Err("请先核对刊名、卷期和页码。".into());
        }
        let old_label = bibliography_label(&record.raw);
        let new_label = bibliography_label(&suggested.text);
        let numbering_changed = if record.automatic_number {
            old_label.is_some()
                || new_label.is_some()
                || suggested
                    .automatic_label
                    .as_deref()
                    .is_some_and(|label| entry.number.is_none() || number(label) != entry.number)
        } else {
            (entry.number.is_some() && old_label.is_none())
                || old_label.is_some() != new_label.is_some()
                || old_label.and_then(number) != new_label.and_then(number)
        };
        if numbering_changed {
            return Err("建议会改变文献编号，请先核对全文编号顺序。".into());
        }
        let edit = Self {
            story: BIBLIOGRAPHY.into(),
            paragraph_id: paragraph_id.clone(),
            block_index: None,
            span: None,
            original: record.raw.clone(),
            review: integrity::reference(record, entry, &suggested.text)?,
            suggested,
        };
        edit.validate()?;
        Ok(edit)
    }

    fn validate(&self) -> Result<(), String> {
        let new = &self.suggested;
        if self.original.trim().is_empty() || new.text.trim().is_empty() {
            return Err("原文或建议写法为空。".into());
        }
        if self.original == new.text {
            return Err("原文与建议写法相同。".into());
        }
        if new.text.chars().any(char::is_control) {
            return Err("建议写法含换行或控制字符，请手动调整。".into());
        }
        if new
            .italics
            .iter()
            .chain(&new.bold)
            .any(|r| new.text.get(r.clone()).is_none())
        {
            return Err("建议写法的粗斜体范围有误。".into());
        }
        Ok(())
    }

    fn matches(&self, p: &ParagraphNode<'_, '_>) -> bool {
        let story_matches = if self.story == BIBLIOGRAPHY {
            p.is_top_level && self.span.is_none()
        } else {
            self.story == p.story && self.span.is_some()
        };
        story_matches
            && self
                .block_index
                .map_or(p.is_top_level, |index| index == p.block_index)
    }

    fn range(&self, text: &str) -> Result<Range<usize>, String> {
        self.validate()?;
        let range = match self.span {
            Some((start, end)) => start..end,
            None => text.len() - text.trim_start().len()..text.trim_end().len(),
        };
        if text.get(range.clone()) != Some(self.original.as_str()) {
            return Err("指定位置的原文已变化，请重新核查。".into());
        }
        Ok(range)
    }
}

struct Edit<'a> {
    index: usize,
    request: &'a Replacement,
    range: Range<usize>,
}

/// 只读核对整批建议的位置、重叠和 Word 保护范围，按传入顺序返回各项结果。
pub fn preflight_replacements(
    path: &Path,
    view: RevisionView,
    edits: &[Replacement],
) -> anyhow::Result<Vec<Result<(), String>>> {
    let mut archive = crate::docx::open_archive(path)?;
    Ok(prepare(&mut archive, view, edits, false)?.outcomes)
}

struct Prepared {
    outcomes: Vec<Result<(), String>>,
    modified: HashMap<&'static str, String>,
}

// 设置关系相对于正文部件。只在当前 ZIP 中取目标，不能用同名的闲置部件代替。
fn document_settings(archive: &mut ZipArchive<impl Read + Seek>) -> anyhow::Result<Option<String>> {
    const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    if let Some(rels) = read_archive_text(archive, "word/_rels/document.xml.rels")? {
        let doc = Document::parse(&rels).context("无法读取 Word 设置关系")?;
        let mut links = doc.root_element().children().filter(|n| {
            n.has_tag_name((PACKAGE, "Relationship"))
                && matches!(n.attribute("Type"), Some(
                    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings"
                    | "http://purl.oclc.org/ooxml/officeDocument/relationships/settings"
                ))
        });
        if let Some(link) = links.next() {
            ensure!(links.next().is_none(), "Word 文稿含有多个设置关系。");
            ensure!(
                link.attribute("TargetMode") != Some("External"),
                "无法核对外部 Word 设置。"
            );
            let target = link.attribute("Target").context("Word 设置关系缺少目标")?;
            let part = url::Url::parse("file:///word/document.xml")?
                .join(target)
                .context("Word 设置路径无效")?;
            ensure!(
                part.scheme() == "file" && !part.has_host(),
                "Word 设置须位于当前文稿中。"
            );
            let name = part.path().trim_start_matches('/');
            let settings = read_archive_text(archive, name)?
                .with_context(|| format!("未找到 Word 设置部件 {name}"))?;
            return Ok(Some(settings));
        }
    }
    read_archive_text(archive, "word/settings.xml")
}

fn document_protected(archive: &mut ZipArchive<impl Read + Seek>) -> anyhow::Result<bool> {
    let Some(settings) = document_settings(archive)? else {
        return Ok(false);
    };
    let doc = Document::parse(&settings).context("无法读取 Word 文稿设置")?;
    let root = doc.root_element();
    ensure!(
        root.has_tag_name((WORD, "settings"))
            || root.has_tag_name((
                "http://purl.oclc.org/ooxml/wordprocessingml/main",
                "settings"
            )),
        "Word 设置部件的根元素无效，无法确认编辑限制。"
    );
    let enabled = |v: Option<&str>| matches!(v, Some("1" | "true" | "on"));
    Ok(active_children(root).into_iter().any(|node| {
        is_named(node, "documentProtection")
            && enabled(word_attr(node, "enforcement"))
            && (enabled(word_attr(node, "formatting"))
                || matches!(
                    word_attr(node, "edit"),
                    Some("readOnly" | "comments" | "forms" | "trackedChanges")
                ))
    }))
}

fn prepare(
    archive: &mut ZipArchive<impl Read + Seek>,
    view: RevisionView,
    edits: &[Replacement],
    render: bool,
) -> anyhow::Result<Prepared> {
    if !edits.is_empty() && document_protected(archive)? {
        let reason = "Word 已启用限制编辑，请在 Word 中核对允许的修改。";
        return Ok(Prepared {
            outcomes: vec![Err(reason.into()); edits.len()],
            modified: HashMap::new(),
        });
    }
    let mut outcomes =
        vec![Err("未找到唯一的原文位置，请重新核查。".into()); edits.len()];
    let mut groups: HashMap<&str, Vec<usize>> = HashMap::new();
    for (index, edit) in edits.iter().enumerate() {
        groups.entry(&edit.paragraph_id).or_default().push(index);
    }
    let notes = if edits
        .iter()
        .all(|e| matches!(e.story.as_str(), "正文" | BIBLIOGRAPHY))
    {
        Notes::Exclude
    } else {
        Notes::Available
    };
    let mut modified = Vec::new();
    visit_parts(archive, view, notes, |part, doc, nodes| {
        let protected = xml::protected_ranges(doc);
        let mut patches = Vec::new();
        let mut expected = HashMap::new();
        for p in nodes {
            let id = p.paragraph_id();
            let Some(indices) = groups.get(id.as_str()) else {
                continue;
            };
            let (text, segments) = visible_segments(p.node, view);
            let mut pending = Vec::new();
            for &index in indices {
                let request = &edits[index];
                if !request.matches(&p) {
                    continue;
                }
                match request.range(&text) {
                    Ok(range) => pending.push(Edit {
                        index,
                        request,
                        range,
                    }),
                    Err(reason) => outcomes[index] = Err(reason),
                }
            }
            pending.sort_by_key(|e| e.range.start);
            let mut last_end = 0;
            for (i, edit) in pending.iter().enumerate() {
                let overlaps = edit.range.start < last_end
                    || pending
                        .get(i + 1)
                        .is_some_and(|e| e.range.start < edit.range.end);
                last_end = last_end.max(edit.range.end);
                outcomes[edit.index] = if overlaps {
                    Err("与其他修改范围重叠，请逐处复核。".into())
                } else {
                    xml::check_range(&segments, &edit.range, &protected)
                };
            }
            if !render {
                continue;
            }
            pending.retain(|e| outcomes[e.index].is_ok());
            if !pending.is_empty() {
                patches.extend(xml::render(doc.input_text(), &text, &segments, &pending));
                let mut revised = text;
                for edit in pending.iter().rev() {
                    revised.replace_range(edit.range.clone(), &edit.request.suggested.text);
                }
                expected.insert(p.node.id(), revised);
            }
        }
        if !patches.is_empty() {
            let changed = xml::apply(doc, patches, view, expected)
                .with_context(|| format!("{} 替换结果校验失败", part.name));
            modified.push(changed.map(|xml| (part.name, xml)));
        }
    })?;
    Ok(Prepared {
        outcomes,
        modified: modified.into_iter().collect::<anyhow::Result<_>>()?,
    })
}

/// 以同一份原文校验整批修改。未通过校验的范围保持原状，无可执行项时原样返回输入。
pub fn replace_docx(
    source: &[u8],
    view: RevisionView,
    edits: &[Replacement],
) -> anyhow::Result<ReplacementResult> {
    let mut archive = ZipArchive::new(Cursor::new(source)).context("无法读取待修改的 DOCX")?;
    let Prepared { outcomes, modified } = prepare(&mut archive, view, edits, true)?;
    if modified.is_empty() {
        return Ok(ReplacementResult {
            bytes: source.to_vec(),
            outcomes,
        });
    }
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        let name = entry.name()?;
        if let Some(xml) = modified.get(name.as_ref()) {
            writer.start_file(name, entry.options())?;
            writer.write_all(xml.as_bytes())?;
        } else {
            writer.raw_copy_file(entry)?;
        }
    }
    Ok(ReplacementResult {
        bytes: writer.finish()?.into_inner(),
        outcomes,
    })
}
