//! 跨次复查仅比较核查设置和问题证据。位置与当前文稿中的内部编号可以改变。
use super::*;
use citemate::{
    CandidateDifference, CandidateEvidence, CandidateHint, ComparedField, FieldEvidence,
    FormatRule, LookupSource,
};

#[derive(Debug, PartialEq, Eq, Hash, serde::Serialize)]
enum Style {
    Off,
    Recommend,
    Builtin(&'static str),
    Library(String),
    File(PathBuf),
}

#[derive(Debug, PartialEq, Eq, Hash, serde::Serialize)]
pub(super) struct Settings {
    style: Style,
    citation: CitationStyle,
    revisions: RevisionView,
    delimiter: NumericDelimiter,
    notes: bool,
    start: Option<String>,
    end: Option<String>,
}

impl From<&CheckOptions> for Settings {
    fn from(options: &CheckOptions) -> Self {
        let style = match &options.csl {
            CslMode::Off => Style::Off,
            CslMode::Recommend => Style::Recommend,
            CslMode::Builtin(s) => Style::Builtin(s.key),
            CslMode::Library(s) => Style::Library(s.key.clone()),
            CslMode::File(p) => Style::File(p.clone()),
        };
        Self {
            style,
            citation: options.citation_style,
            revisions: options.revision_view,
            delimiter: options.numeric_delimiter,
            notes: options.include_notes,
            start: options.reference_heading.clone(),
            end: options.reference_end_heading.clone(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, serde::Serialize)]
struct CitationLink {
    status: CitationStatus,
    number: Option<i32>,
    entries: Vec<String>,
}

#[derive(Default, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub(super) struct Evidence {
    pub(super) kind: Option<AuditKind>,
    pub(super) rules: Vec<FormatRule>,
    pub(super) candidates: Option<CandidateEvidence<String>>,
    field: Option<Box<FieldEvidence>>,
    number: Option<i32>,
    year: Option<String>,
    format_links: Vec<CitationLink>,
    entries: Vec<String>,
}

pub(super) enum InitialIssue<'a> {
    Conflict(&'a str),
    Unconfirmed,
}

impl Evidence {
    pub(super) fn year_differs(&self) -> bool {
        match &self.candidates {
            Some(CandidateEvidence::Hints(hints)) => hints
                .iter()
                .any(|(_, hint)| matches!(hint, CandidateHint::AdjacentYear(..))),
            Some(CandidateEvidence::Compared(items)) => items.iter().any(|(_, differences)| {
                differences
                    .iter()
                    .any(|d| matches!(d, CandidateDifference::Different(ComparedField::Year, ..)))
            }),
            _ => false,
        }
    }

    fn differences(&self) -> impl Iterator<Item = &CandidateDifference> {
        let items = match &self.candidates {
            Some(CandidateEvidence::Compared(items)) => items.as_slice(),
            _ => &[],
        };
        items.iter().flat_map(|(_, differences)| differences)
    }

    pub(super) fn differing_author(&self) -> Option<&str> {
        self.differences().find_map(|difference| match difference {
            CandidateDifference::Different(field, name, _)
            | CandidateDifference::OnlyInCitation(field, name)
                if *field != ComparedField::Year =>
            {
                Some(name.as_str())
            }
            _ => None,
        })
    }

    pub(super) fn author_count_differs(&self) -> bool {
        self.differences().any(|difference| {
            matches!(
                difference,
                CandidateDifference::EtAlCount(_) | CandidateDifference::AdditionalAuthors(_)
            )
        })
    }

    /// 多条候选须一致指向同一位作者，才可标出具体缩写。
    pub(super) fn initial_issue(&self) -> Option<InitialIssue<'_>> {
        let mut conflict = None;
        let mut uncertain = false;
        for difference in self.differences() {
            match difference {
                CandidateDifference::DifferentInitials(i, token, _) => {
                    let key = (*i, token.as_str());
                    uncertain |= conflict.is_some_and(|other| other != key);
                    conflict = Some(key);
                }
                CandidateDifference::UnconfirmedInitials(_)
                | CandidateDifference::UnclearByline => {
                    uncertain = true;
                }
                _ => return None,
            }
        }
        if uncertain {
            Some(InitialIssue::Unconfirmed)
        } else {
            conflict.map(|(_, token)| InitialIssue::Conflict(token))
        }
    }

    pub(super) fn new(result: &CheckResult, row: &AuditRow) -> Self {
        let kind = row.kind();
        let text = |id: usize| result.references[id - 1].text.clone();
        let mut entries: Vec<_> = row.reference_ids().iter().copied().map(text).collect();
        for lookup in &row.lookup_sources {
            if let LookupSource::Reference(id) = lookup {
                entries.push(text(*id));
            }
        }
        let mut number = None;
        let mut year = None;
        let mut format_links = Vec::new();
        if let Some(id) = row.citation_id {
            let first = &result.citations[id - 1];
            if kind == Some(AuditKind::CslCitation) {
                // 同一范围内可能有多条数字引文，逐个核对对应证据。
                for c in result.citations[id - 1..].iter().take_while(|c| {
                    c.paragraph.block_index == first.paragraph.block_index && c.span == first.span
                }) {
                    format_links.push(CitationLink {
                        status: c.status,
                        number: c.number,
                        entries: c
                            .matched_reference_ids
                            .iter()
                            .chain(&c.candidate_reference_ids)
                            .copied()
                            .map(text)
                            .collect(),
                    });
                }
            } else {
                // 同一段原文可展开成多项，复核标记跟随实际编号或年份。
                if matches!(kind, Some(AuditKind::Citation(_))) {
                    number = first.number;
                    year = first.year.clone();
                }
                entries.extend(first.candidate_reference_ids.iter().copied().map(text));
            }
        }
        Self {
            kind,
            rules: row.format_rules().to_vec(),
            candidates: row.candidate_evidence().map(|e| e.map_references(text)),
            field: row.field_evidence().cloned().map(Box::new),
            number,
            year,
            format_links,
            entries,
        }
    }
}
