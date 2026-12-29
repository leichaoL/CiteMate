//! 核查结果组装，负责格式与重复键诊断、行内容和显示顺序。
mod fields;
mod format;
mod summary;
pub use fields::FieldEvidence;
pub use summary::SummaryStats;

use crate::model::{
    format_labels, AuditKind, AuditRow, CheckResult, Citation, CitationFormat, CitationStyle,
    FormatRule, ParsedDocument, ReferenceEntry, ReferenceStatus, RowSeverity,
};
use crate::text::normalize_text;
use std::collections::HashMap;

pub(crate) fn assemble(
    parsed: ParsedDocument,
    requested: CitationStyle,
    plan: &crate::csl::Plan,
) -> CheckResult {
    let ParsedDocument {
        body,
        mut bibliography,
        reference_heading,
        references,
        review_hints,
        mut citations,
        recommendation_samples,
        citation_fields,
        warnings,
    } = parsed;
    let format::FormatAnalysis { style, mixed } = format::analyze(&mut citations, requested);
    let reference_index: HashMap<usize, &ReferenceEntry> = references
        .iter()
        .map(|reference| (reference.entry_id, reference))
        .collect();
    let mut rows: Vec<AuditRow> = citations
        .iter()
        .map(|citation| citation_row(citation, style, &reference_index))
        .collect();
    rows.extend(
        references
            .iter()
            .map(|reference| reference_row(reference, style)),
    );
    for group in duplicate_groups(&references) {
        let key = group[0].key();
        rows.push(AuditRow {
            citation_style: style.report_value().to_owned(),
            story: "参考文献区".to_owned(),
            location: group
                .iter()
                .map(|reference| reference.location.clone())
                .collect::<Vec<_>>()
                .join("；"),
            normalized_key: key,
            candidates: candidate_descriptions(&group),
            message: "多个参考文献条目具有相同的可比较键。".to_owned(),
            ..AuditRow::new(AuditKind::DuplicateKey)
                .with_references(group.iter().map(|r| r.entry_id).collect::<Vec<_>>())
        });
    }
    if !mixed.is_empty() {
        rows.extend(format_diagnostic_rows(
            &citations,
            &reference_index,
            style,
            &mixed,
        ));
    }
    for hint in review_hints {
        let p = hint.paragraph;
        let candidates: Vec<_> = hint
            .candidate_ids
            .iter()
            .map(|id| reference_index[id])
            .collect();
        rows.push(AuditRow {
            story: p.story,
            location: p.location,
            paragraph_id: p.paragraph_id,
            section: p.section,
            raw_text: hint.text,
            message: hint.reason.to_owned(),
            lookup_sources: hint
                .candidate_ids
                .into_iter()
                .map(crate::LookupSource::Reference)
                .collect(),
            candidates: candidate_descriptions(&candidates),
            citation_style: CitationStyle::AuthorYear.report_value().to_owned(),
            ..AuditRow::new(AuditKind::PossibleMiss)
        });
    }
    fields::review(
        &citation_fields,
        &mut citations,
        &references,
        &mut bibliography,
        style,
        &mut rows,
    );
    let csl_ranking = plan.review(
        &mut citations,
        &recommendation_samples,
        &bibliography,
        &reference_index,
        &mut rows,
        style,
    );
    if let Some(rules) = plan.target() {
        rules.check_bibliography(&bibliography, &references, &mut rows);
    }
    finalize_rows(&mut rows, &warnings, style);
    CheckResult {
        body,
        bibliography,
        csl_ranking,
        citation_style: style,
        reference_heading,
        references,
        citations,
        rows,
        warnings,
    }
}

fn candidate_descriptions(references: &[&ReferenceEntry]) -> String {
    references
        .iter()
        .map(|reference| {
            format!(
                "#{}: {}",
                reference.entry_id,
                normalize_text(&reference.text)
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn citation_row(
    citation: &Citation,
    style: CitationStyle,
    references: &HashMap<usize, &ReferenceEntry>,
) -> AuditRow {
    let candidates: Vec<&ReferenceEntry> = citation
        .candidate_reference_ids
        .iter()
        .filter_map(|id| references.get(id).copied())
        .collect();
    let reference = citation
        .matched_reference_ids
        .first()
        .and_then(|id| references.get(id).copied());
    AuditRow {
        citation_style: style.report_value().to_owned(),
        story: citation.paragraph.story.clone(),
        location: citation.paragraph.location.clone(),
        paragraph_id: citation.paragraph.paragraph_id.clone(),
        section: citation.paragraph.section.clone(),
        raw_text: citation.raw.clone(),
        normalized_key: citation.key(),
        reference_text: reference.map(|item| item.text.clone()).unwrap_or_default(),
        candidates: candidate_descriptions(&candidates),
        message: citation.message.clone(),
        evidence: citation
            .candidate_evidence()
            .map_or_else(Vec::new, crate::CandidateEvidence::hint_lines),
        ..AuditRow::for_citation(citation)
    }
}

fn reference_row(reference: &ReferenceEntry, style: CitationStyle) -> AuditRow {
    let status = reference.status();
    let message = match status {
        ReferenceStatus::Unparseable => {
            "无法从该条目提取作者—年份键或数字编号，因此无法与正文引文建立严格对应。"
        }
        ReferenceStatus::Uncited => {
            "正文中没有找到与该条目严格对应的引文（作者—年份或编号均未对应）。"
        }
        ReferenceStatus::Cited => "",
    };
    AuditRow {
        citation_style: style.report_value().to_owned(),
        story: "参考文献区".to_owned(),
        location: reference.location.clone(),
        paragraph_id: reference
            .paragraph_ids
            .iter()
            .filter(|value| !value.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(";"),
        raw_text: reference.text.clone(),
        normalized_key: reference.key(),
        reference_text: reference.text.clone(),
        message: message.to_owned(),
        ..AuditRow::new(AuditKind::Reference(status)).with_references([reference.entry_id])
    }
}

fn duplicate_groups(references: &[ReferenceEntry]) -> Vec<Vec<&ReferenceEntry>> {
    #[derive(PartialEq, Eq, Hash)]
    enum Key<'a> {
        Number(i32),
        Authors(&'a [String], &'a str, bool),
    }
    let mut groups: HashMap<Key<'_>, Vec<&ReferenceEntry>> = HashMap::new();
    for reference in references {
        let key = match (reference.number, reference.year.as_deref()) {
            (Some(number), _) => Key::Number(number),
            (None, Some(year)) if !reference.authors.is_empty() => {
                Key::Authors(&reference.authors, year, reference.authors_more)
            }
            _ => continue,
        };
        groups.entry(key).or_default().push(reference);
    }
    let mut duplicates: Vec<_> = groups
        .into_values()
        .filter(|group| group.len() > 1)
        .collect();
    duplicates.sort_by_key(|group| group[0].entry_id);
    duplicates
}

/// 同一位置展开的数字引文共享一条诊断，解析阶段已按段落与 span 排序。
fn format_diagnostic_rows(
    citations: &[Citation],
    reference_index: &HashMap<usize, &ReferenceEntry>,
    style: CitationStyle,
    formats: &[CitationFormat],
) -> Vec<AuditRow> {
    let names = format_labels(formats);
    let mut rows = vec![AuditRow {
        citation_style: style.report_value().to_owned(),
        story: "全文".to_owned(),
        location: "全文".to_owned(),
        raw_text: names,
        ..AuditRow::new(AuditKind::MixedFormat).with_rules(
            None,
            vec![FormatRule::Mixed {
                primary: style,
                formats: formats.to_vec(),
            }],
        )
    }];

    for group in citations
        .chunk_by(|a, b| a.paragraph.block_index == b.paragraph.block_index && a.span == b.span)
    {
        if !group.iter().any(|citation| citation.format_issue) {
            continue;
        }
        let first = &group[0];
        let mut actual_formats = Vec::new();
        let mut reference_ids = Vec::new();
        for citation in group {
            if !actual_formats.contains(&citation.format()) {
                actual_formats.push(citation.format());
            }
            for &id in citation
                .matched_reference_ids
                .iter()
                .chain(&citation.candidate_reference_ids)
            {
                if !reference_ids.contains(&id) {
                    reference_ids.push(id);
                }
            }
        }
        let kind = if style == CitationStyle::Auto {
            AuditKind::StyleUncertain
        } else {
            AuditKind::StyleDeviation
        };
        let reference_text = reference_ids
            .iter()
            .filter_map(|id| reference_index.get(id).copied())
            .map(|reference| reference.text.clone())
            .collect::<Vec<_>>()
            .join(" | ");
        rows.push(AuditRow {
            citation_style: style.report_value().to_owned(),
            story: first.paragraph.story.clone(),
            location: first.paragraph.location.clone(),
            paragraph_id: first.paragraph.paragraph_id.clone(),
            section: first.paragraph.section.clone(),
            raw_text: first.raw.clone(),
            normalized_key: first.key(),
            reference_text,
            ..AuditRow::new(kind)
                .with_diagnostic_citations(group)
                .with_references(reference_ids)
                .with_rules(
                    None,
                    vec![FormatRule::OtherStyle {
                        primary: style,
                        formats: actual_formats,
                    }],
                )
        });
    }
    rows
}

/// 把警告文本追加为“诊断|检查提示”行，并按严重性稳定排序（错误 > 警告 > 信息）。
fn finalize_rows(rows: &mut Vec<AuditRow>, warnings: &[String], style: CitationStyle) {
    for warning in warnings {
        rows.push(AuditRow {
            citation_style: style.report_value().to_owned(),
            message: warning.clone(),
            ..AuditRow::new(AuditKind::CheckNotice)
        });
    }
    rows.sort_by_key(|row| match row.engine_kind().unwrap().severity() {
        RowSeverity::Error => 0,
        RowSeverity::Warning => 1,
        RowSeverity::Info => 2,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidate_descriptions_keep_full_reference_text() {
        let long_text = "长条目".repeat(120);
        let reference = ReferenceEntry {
            entry_id: 7,
            text: long_text.clone(),
            location: String::new(),
            paragraph_ids: Vec::new(),
            number: None,
            authors: vec!["author".to_owned()],
            year: Some("2024".to_owned()),
            authors_more: false,
            used_by: Vec::new(),
        };
        let references = [&reference];
        let description = candidate_descriptions(&references);
        assert!(description.contains(&long_text));
    }
}
