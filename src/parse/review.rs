//! 从未被引文覆盖的文字中筛选人工复核线索，和匹配输入分开保存。
use super::citation::valid_years_only;
use super::regexes::review_position_re;
use crate::model::{Citation, FieldCode, Paragraph, ReferenceEntry, ReviewHint};
use std::collections::HashMap;

pub(super) mod missing;

// 机构可能与同年的短名冲突。每轮只从文末提取一次可回看的全称。
fn organization_names(entries: &[ReferenceEntry]) -> Vec<&str> {
    entries
        .iter()
        .filter_map(super::printed_full_name)
        .collect()
}

// 同一处可以只在后一个年份找到条目。按文末顺序各取一次，页码不参与核对。
fn year_entries<'a>(
    raw: &str,
    references: &'a [ReferenceEntry],
) -> Option<Vec<&'a ReferenceEntry>> {
    let years = valid_years_only(raw);
    if years.is_empty() {
        return None;
    }
    Some(
        references
            .iter()
            .filter(|r| r.year.as_ref().is_some_and(|y| years.contains(y)))
            .collect(),
    )
}

pub(super) fn find_hints<'a>(
    body: impl Iterator<Item = &'a Paragraph>,
    citations: &[Citation],
    references: &[ReferenceEntry],
    fields: &HashMap<usize, Vec<FieldCode>>,
    edits: &super::corrections::Corrections,
) -> Vec<ReviewHint> {
    let mut hints = Vec::new();
    let organizations = organization_names(references);
    for p in body {
        for hit in review_position_re().captures_iter(&p.text) {
            let year = hit
                .name("report_year")
                .or_else(|| hit.name("pages_year"))
                .or_else(|| hit.name("bracket_year"))
                .unwrap();
            let Some(entries) = year_entries(year.as_str(), references) else {
                continue;
            };
            // 报告只收录指定形式。姓名范围与首位候选由全文查漏统一确定。
            let mut spans = citations
                .iter()
                .filter(|c| c.paragraph.block_index == p.block_index)
                .filter_map(|c| c.span);
            let hint = if hit.name("report").is_some() {
                missing::report(p.block_index, &hit, &entries)
            } else if let Some(hint) = missing::locate(
                p,
                year.range(),
                &entries,
                references,
                &organizations,
                spans.clone(),
                &[],
            ) {
                hint
            } else {
                continue;
            };
            let (start, end) = hint.span;
            let raw = &p.text[start..end];
            let reason = if hit.name("report").is_some() {
                "报告标题后附有年份，请确认是否需要列入参考文献。"
            } else if hint.candidate_ids.is_empty() || raw.starts_with('《') {
                continue;
            } else {
                "首位作者和年份与文末条目相符，含页码或方括号的写法尚未计入引文。请核对。"
            };
            let overlaps = |(a, b)| a < end && b > start;
            if edits.excluded(p.block_index, hint.span)
                || spans.any(overlaps)
                || fields
                    .get(&p.block_index)
                    .is_some_and(|v| v.iter().filter_map(|f| f.span).any(overlaps))
            {
                continue;
            }
            hints.push(ReviewHint {
                paragraph: p.clone(),
                text: raw.to_owned(),
                candidate_ids: hint.candidate_ids,
                reason,
            });
        }
    }
    hints
}
