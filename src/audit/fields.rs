//! Word 域提供复核证据和文末可见字段的边界，双向引用关系仍由可见文字决定。
use super::candidate_descriptions;
use crate::model::{FieldCode, Paragraph};
use crate::parse::{base_year, normalize_surname};
use crate::text::normalize_text;
use crate::{
    AuditKind, AuditRow, BibliographicRecord, Citation, CitationStatus, CitationStyle,
    ReferenceEntry,
};
use serde_json::Value;
use std::collections::HashMap;

fn doi(text: &str) -> Option<String> {
    crate::parse::doi::printed(text).map(|id| id.to_ascii_lowercase())
}

struct Item<'a> {
    author: Option<&'a str>,
    authors: &'a Value,
    year: Option<String>,
    title: Option<&'a str>,
    container: Option<&'a str>,
    doi: Option<String>,
    suppress_author: bool,
}

fn family(name: &Value) -> Option<&str> {
    name["family"].as_str().or_else(|| name["literal"].as_str())
}

impl<'a> Item<'a> {
    fn read(value: &'a Value) -> Self {
        let data = &value["itemData"];
        let name = &data["author"][0];
        let year = match &data["issued"]["date-parts"][0][0] {
            Value::Number(n) => Some(n.to_string()),
            Value::String(s) => Some(s.clone()),
            _ => None,
        };
        Self {
            author: family(name),
            authors: &data["author"],
            year,
            title: data["title"].as_str(),
            container: data["container-title"].as_str(),
            doi: data["DOI"]
                .as_str()
                .and_then(crate::parse::doi::field)
                .map(|id| id.to_ascii_lowercase()),
            suppress_author: value["suppress-author"] == true,
        }
    }

    fn description(&self) -> String {
        let parts: Vec<_> = [
            self.author,
            self.year.as_deref(),
            self.title,
            self.doi.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect();
        if parts.is_empty() {
            "缺少条目信息".to_owned()
        } else {
            parts.join(" ")
        }
    }

    fn candidates<'b>(&self, refs: &'b [ReferenceEntry]) -> (Vec<&'b ReferenceEntry>, bool) {
        if let Some(id) = &self.doi {
            let matches: Vec<_> = refs
                .iter()
                .filter(|r| doi(&r.text).as_ref() == Some(id))
                .collect();
            if !matches.is_empty() {
                let unique = matches.len() == 1;
                return (matches, unique);
            }
        }
        let (Some(name), Some(year)) = (self.author, &self.year) else {
            return (Vec::new(), false);
        };
        let surname = normalize_surname(name);
        let mut matches: Vec<_> = refs
            .iter()
            .filter(|r| {
                r.authors.first() == Some(&surname)
                    && r.year.as_deref().is_some_and(|y| base_year(y) == *year)
            })
            .collect();
        // 排除 DOI 相斥的候选前就要判定作者年份是否唯一。
        let unique = matches.len() == 1;
        if self.doi.is_some() {
            matches.retain(|r| crate::parse::doi::start(&r.text).is_none());
        }
        (matches, unique)
    }
}

#[derive(Default)]
struct Supplement {
    title: Option<String>,
    container: Option<String>,
    doi: Option<String>,
    conflict: bool,
}

impl Supplement {
    fn observe(&mut self, record: &BibliographicRecord, item: Item<'_>) {
        if item.authors.as_array().is_some_and(|names| {
            names
                .iter()
                .zip(&record.authors)
                .any(|(name, author)| family(name).is_some_and(|s| normalize_surname(s) != *author))
        }) || item
            .year
            .as_ref()
            .zip(record.year.as_ref())
            .is_some_and(|(a, b)| *a != base_year(b))
        {
            self.conflict = true;
        }
        if let Some(id) = item.doi {
            self.conflict |= self.doi.as_ref().is_some_and(|prior| *prior != id);
            self.doi = Some(id);
        }
        let raw = crate::parse::doi::start(&record.raw)
            .map_or(record.raw.as_str(), |start| &record.raw[..start]);
        for (field, known, value) in [
            (&mut self.title, &record.title, item.title),
            (&mut self.container, &record.container, item.container),
        ] {
            let Some(value) = value.map(str::trim).filter(|s| !s.is_empty()) else {
                continue;
            };
            if let Some(previous) = known.as_ref().or(field.as_ref()) {
                self.conflict |= !previous.eq_ignore_ascii_case(value);
            } else {
                *field = visible_field(raw, value);
                self.conflict |= field.is_none();
            }
        }
    }

    fn apply(self, record: &mut BibliographicRecord) {
        if self.conflict {
            return;
        }
        if let (Some(title), Some(journal)) = (
            record.title.as_ref().or(self.title.as_ref()),
            record.container.as_ref().or(self.container.as_ref()),
        ) {
            // 同一片文字不能同时充当题名和刊名，刊名须在题名之后。
            if !record
                .raw
                .split_once(title)
                .is_some_and(|(_, rest)| rest.contains(journal))
            {
                return;
            }
        }
        if record.title.is_none() {
            record.title = self.title;
        }
        if record.container.is_none() && self.container.is_some() {
            record.container = self.container;
            record.infer_journal_kind();
        }
    }
}

// 按原文切片保留大小写。整段短语才可用，排除单词、题名内部或 DOI 中的片段。
fn visible_field(raw: &str, value: &str) -> Option<String> {
    let source = raw.to_ascii_lowercase();
    let needle = value.to_ascii_lowercase();
    let mut spans = source.match_indices(&needle).filter(|(i, _)| {
        let left = raw[..*i].trim_end().chars().next_back();
        let right = raw[*i + value.len()..].trim_start().chars().next();
        left.is_some_and(|c| !c.is_alphanumeric()) && !right.is_some_and(char::is_alphanumeric)
    });
    let (start, _) = spans.next()?;
    spans
        .next()
        .is_none()
        .then(|| raw[start..start + value.len()].to_owned())
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize)]
struct FieldItem {
    authors: Vec<Option<String>>,
    year: Option<String>,
    title: Option<String>,
    doi: Option<String>,
    suppress_author: bool,
    candidates: Vec<String>,
}

/// 跨次复查只比较核查实际读取的内容，不保留原始域代码、库路径或记录号。
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize)]
pub struct FieldEvidence {
    zotero: Option<bool>,
    invalid_json: Option<(usize, usize)>,
    saved: Option<String>,
    items: Vec<FieldItem>,
    visible_matches: Vec<Option<String>>,
}

#[derive(Default)]
struct FieldReport {
    row: AuditRow,
    evidence: FieldEvidence,
}

enum Comparison {
    Consistent,
    Conflict,
}

fn examine(
    code: &str,
    visible: &str,
    group: &[Citation],
    references: &[ReferenceEntry],
    bibliography: &[BibliographicRecord],
    supplements: &mut HashMap<usize, Supplement>,
    report: &mut FieldReport,
) -> Result<Comparison, String> {
    let FieldReport { row, evidence } = report;
    let (prefix, payload) = code
        .split_once("CSL_CITATION")
        .expect("已筛选 CSL 引文字段");
    let zotero = prefix.contains("ZOTERO_ITEM");
    evidence.zotero = Some(zotero);
    let source = if zotero { "Zotero" } else { "Mendeley 兼容" };
    let value: Value = serde_json::from_str(payload.trim()).map_err(|err| {
        evidence.invalid_json = Some((err.line(), err.column()));
        format!(
            "{source} 域的 JSON 无法解析（第 {} 行第 {} 列），已单独核对可见文字。",
            err.line(),
            err.column()
        )
    })?;
    let items = value["citationItems"]
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("{source} 域缺少有效的 citationItems，需核对原域。"))?;
    evidence.visible_matches = group
        .iter()
        .map(|c| {
            c.matched_reference_ids
                .first()
                .map(|&id| references[id - 1].text.clone())
        })
        .collect();
    let mut conflicts = Vec::new();
    let mut pending = Vec::new();
    if let Some(saved) = value["properties"]["plainCitation"].as_str() {
        let normalized = normalize_text(saved);
        if normalized != normalize_text(visible) {
            conflicts.push(format!("域保存的文字「{saved}」与当前显示不一致"));
        }
        evidence.saved = Some(normalized);
    }
    if group.is_empty() {
        pending.push("可见文字未识别为引文");
    } else if group.len() != items.len() {
        pending.push("显示的引文数与域中条目数不同");
    }

    // CSL 处理器可能重排同组引文。按条目逐个消费可见证据，避免依赖域内顺序。
    let mut remaining = group.iter().collect::<Vec<_>>();
    let mut verified = Vec::new();
    let mut candidates = Vec::new();
    let mut descriptions = Vec::new();
    for data in items {
        let item = Item::read(data);
        if item.title.is_some() || item.doi.is_some() {
            row.lookup_sources.push(crate::LookupSource::Field {
                title: item.title.map(str::to_owned),
                doi: item.doi.clone(),
            });
        }
        let label = item.description();
        let (possible, unique) = item.candidates(references);
        evidence.items.push(FieldItem {
            authors: item
                .authors
                .as_array()
                .into_iter()
                .flatten()
                .map(|name| family(name).map(str::to_owned))
                .collect(),
            year: item.year.clone(),
            title: item.title.map(str::to_owned),
            doi: item.doi.clone(),
            suppress_author: item.suppress_author,
            candidates: possible.iter().map(|r| r.text.clone()).collect(),
        });
        let exact_doi =
            item.doi.is_some() && possible.len() == 1 && doi(&possible[0].text) == item.doi;
        let name = item.author.map(normalize_surname);
        if let ([citation], Some(id)) = (group, &item.doi) {
            if let [matched] = citation.matched_reference_ids.as_slice() {
                if let Some(actual) = references
                    .iter()
                    .find(|r| r.entry_id == *matched)
                    .and_then(|r| doi(&r.text))
                {
                    if actual != *id {
                        conflicts.push(format!(
                            "域内 DOI {id} 与可见引文对应条目的 {actual} 不一致"
                        ));
                    }
                }
            }
        }
        let comparable =
            exact_doi || item.year.is_some() || (name.is_some() && !item.suppress_author);
        if group.iter().any(|c| c.number.is_some()) && possible.is_empty() && conflicts.is_empty() {
            pending.push("编号对应的条目缺少可比的域证据");
        }
        if !comparable {
            pending.push("域内缺少可比较的作者、年份或 DOI");
        } else if !group.is_empty() && group.len() == items.len() {
            let compatible = remaining.iter().position(|c| {
                if exact_doi
                    && !c.matched_reference_ids.is_empty()
                    && !c.matched_reference_ids.contains(&possible[0].entry_id)
                {
                    return false;
                }
                if c.number.is_some() {
                    return possible.is_empty()
                        || c.matched_reference_ids.is_empty()
                        || possible
                            .iter()
                            .any(|r| c.matched_reference_ids.contains(&r.entry_id));
                }
                let year_matches = item
                    .year
                    .as_ref()
                    .is_none_or(|y| c.year.as_deref().is_some_and(|v| base_year(v) == *y));
                let name_matches =
                    item.suppress_author || name.is_none() || c.authors.first() == name.as_ref();
                year_matches && name_matches
            });
            if let Some(i) = compatible {
                let citation = remaining.remove(i);
                if unique
                    && citation.status == CitationStatus::Matched
                    && possible
                        .first()
                        .is_some_and(|r| citation.matched_reference_ids == [r.entry_id])
                {
                    verified.push((possible[0].entry_id, item));
                }
            } else if exact_doi
                || (group.len() == 1
                    && item.year.is_some()
                    && group[0].year.is_some()
                    && item.year != group[0].year.as_deref().map(base_year))
            {
                conflicts.push(format!("域内条目「{label}」与可见引文指向不同"));
            } else {
                pending.push("域内作者或年份与可见引文无法逐一对应");
            }
        }
        descriptions.push(label);
        candidates.extend(possible);
    }
    if !conflicts.is_empty() || !pending.is_empty() {
        candidates.sort_by_key(|r| r.entry_id);
        candidates.dedup_by_key(|r| r.entry_id);
        row.candidates = candidate_descriptions(&candidates);
    }
    let summary = format!(
        "{source} 域共 {} 项，{}。",
        items.len(),
        descriptions.join("、")
    );
    if !conflicts.is_empty() {
        row.message = format!("{}。{summary}", conflicts.join("。"));
        return Ok(Comparison::Conflict);
    }
    if !pending.is_empty() {
        pending.sort_unstable();
        pending.dedup();
        return Err(format!("{}，请核对。{summary}", pending.join("，")));
    }
    for (id, item) in verified {
        supplements
            .entry(id)
            .or_default()
            .observe(&bibliography[id - 1], item);
    }
    row.message = summary;
    Ok(Comparison::Consistent)
}

pub(super) fn review(
    fields: &[(Paragraph, Vec<FieldCode>)],
    citations: &mut [Citation],
    references: &[ReferenceEntry],
    bibliography: &mut [BibliographicRecord],
    style: CitationStyle,
    rows: &mut Vec<AuditRow>,
) {
    let mut supplements = HashMap::new();
    for (p, codes) in fields {
        let first = citations.partition_point(|c| c.paragraph.block_index < p.block_index);
        let last = citations.partition_point(|c| c.paragraph.block_index <= p.block_index);
        let paragraph_citations = &mut citations[first..last];
        for field in codes {
            let mut report = FieldReport {
                row: AuditRow {
                    story: p.story.clone(),
                    location: p.location.clone(),
                    paragraph_id: p.paragraph_id.clone(),
                    section: p.section.clone(),
                    citation_style: style.report_value().to_owned(),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut conflict_group = None;
            let result = if let Some((start, end)) = field.span.filter(|(a, b)| a < b) {
                let visible = &p.text[start..end];
                report.row.raw_text = visible.to_owned();
                let left = paragraph_citations
                    .partition_point(|c| c.span.is_some_and(|(_, b)| b <= start));
                let count = paragraph_citations[left..]
                    .iter()
                    .take_while(|c| c.span.is_some_and(|(a, _)| a < end))
                    .count();
                let group = &mut paragraph_citations[left..left + count];
                let result = examine(
                    &field.instruction,
                    visible,
                    group,
                    references,
                    bibliography,
                    &mut supplements,
                    &mut report,
                );
                if matches!(result, Ok(Comparison::Conflict)) {
                    for c in group.iter_mut() {
                        c.format_issue = true;
                        for id in &c.matched_reference_ids {
                            supplements.entry(*id).or_default().conflict = true;
                        }
                    }
                    conflict_group = Some(group);
                }
                result
            } else {
                Err("CSL 引文字段缺少完整的结果边界，请在 Word 中核对。".into())
            };
            let kind = match result {
                Ok(Comparison::Consistent) => AuditKind::FieldConsistent,
                Ok(Comparison::Conflict) => AuditKind::FieldConflict,
                Err(reason) => {
                    report.row.message = reason;
                    AuditKind::FieldPending
                }
            };
            let mut row = report.row.classified(kind);
            if let Some(group) = conflict_group {
                row = row.with_diagnostic_citations(group);
            }
            if kind != AuditKind::FieldConsistent {
                row = row.with_field_evidence(report.evidence);
            }
            rows.push(row);
        }
    }
    // 同一条文献可被多个域引用，等全部核对后再补，避免取决于域的先后顺序。
    for (id, supplement) in supplements {
        supplement.apply(&mut bibliography[id - 1]);
    }
}
