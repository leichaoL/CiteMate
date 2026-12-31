//! DOCX 部件读取与共享的 XML 遍历。

mod extractor;
pub(crate) mod flow;
mod numbering;
mod styles;
pub(crate) mod traversal;
pub(crate) mod xml;

use crate::model::RevisionView;
use anyhow::{Context, Result};
use std::fs::File;
use std::io::{Read, Seek};
use std::path::Path;
use zip::ZipArchive;

pub(crate) use extractor::extract_docx;

pub(crate) fn open_archive(path: &Path) -> Result<ZipArchive<File>> {
    let file = File::open(path).with_context(|| format!("无法打开输入文件：{}", path.display()))?;
    ZipArchive::new(file).context("输入文件不是可读取的 DOCX/ZIP 文档")
}

/// 从 ZIP 中按名字读取一个部件的 UTF-8 文本；部件不存在时返回 None。
pub(crate) fn read_archive_text(
    archive: &mut ZipArchive<impl Read + Seek>,
    name: &str,
) -> Result<Option<String>> {
    let Some(index) = archive.index_for_name(name) else {
        return Ok(None);
    };
    let mut file = archive
        .by_index(index)
        .with_context(|| format!("无法读取 DOCX 部件 {name}"))?;
    let mut text = String::new();
    file.read_to_string(&mut text)
        .with_context(|| format!("无法读取 DOCX 部件 {name} 的文字内容"))?;
    Ok(Some(text))
}

/// 预览正文开头最多 16 个非空段落、1,200 字，按所选修订视图读取，不含脚注与尾注。
pub fn preview_document(path: &Path, view: RevisionView) -> Result<Vec<String>> {
    let mut archive = open_archive(path)?;
    let mut lines = Vec::new();
    let mut remaining = 1200;
    flow::visit_parts(&mut archive, view, flow::Notes::Exclude, |_, _, nodes| {
        for paragraph in nodes {
            let (text, _) = traversal::visible_segments(paragraph.node, view);
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            if let Some((end, _)) = text.char_indices().nth(remaining) {
                lines.push(format!("{}…", &text[..end]));
                break;
            }
            remaining -= text.chars().count();
            lines.push(text.to_owned());
            if lines.len() == 16 || remaining == 0 {
                break;
            }
        }
    })?;
    Ok(lines)
}
