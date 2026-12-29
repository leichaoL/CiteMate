//! 检查可直接从文末观察的规则，记录具体依据，保留原来的引文对应关系。
use super::{definition::BibStyle, Rules};
use crate::{AuditKind, AuditRow, BibliographicRecord as Record, FormatRule, ReferenceEntry};

#[derive(Debug, Clone, Copy, Default)]
pub struct Evidence {
    pub passed: usize,
    pub checked: usize,
}

#[derive(Default)]
pub(super) struct Evaluation {
    pub dimensions: [Evidence; 5],
    pub issues: Vec<FormatRule>,
    explain: bool,
}

impl Evaluation {
    pub fn test(&mut self, dim: usize, ok: bool, reason: impl FnOnce() -> FormatRule) {
        let counter = &mut self.dimensions[dim];
        counter.checked += 1;
        if ok {
            counter.passed += 1;
        } else if self.explain {
            self.issues.push(reason());
        }
    }
}

pub(super) fn evaluate(
    style: &BibStyle,
    rec: &Record,
    previous: Option<&Record>,
    explain: bool,
) -> Evaluation {
    let layout = if rec.chinese {
        style.chinese.as_ref().unwrap_or(&style.latin)
    } else {
        &style.latin
    };
    let mut e = Evaluation {
        explain,
        ..Default::default()
    };
    if style.hanging {
        if let Some(hanging) = rec.hanging {
            e.test(4, hanging, || FormatRule::HangingIndent);
        }
    }
    if layout.italic_journal && !rec.chinese && rec.kind == crate::ReferenceKind::Journal {
        if let Some(italic) = rec.italic {
            e.test(4, italic, || FormatRule::ItalicJournal);
        }
    }
    if let (Some(prefix), Some(doi)) = (&layout.doi_prefix, &rec.doi) {
        e.test(
            0,
            crate::parse::doi::start(&rec.raw)
                .is_some_and(|start| rec.raw[..start].ends_with(prefix)),
            || FormatRule::Doi {
                prefix: prefix.clone(),
                doi: doi.clone(),
            },
        );
    }
    if let Some(number) = &layout.numbering {
        if !rec.automatic_number {
            let expected = number.replace('#', &rec.id.to_string());
            e.test(3, rec.raw.starts_with(&expected), || {
                FormatRule::EntryLabel {
                    id: rec.id,
                    label: expected,
                }
            });
        }
    }
    if let Some(end) = layout.end {
        if rec.doi.is_none() && !rec.raw.contains("://") {
            e.test(0, rec.raw.ends_with(end), || {
                FormatRule::FinalPunctuation(end)
            });
        }
    }
    if let Some((min, keep)) = style.et_al {
        if rec.authors.len() >= min && !rec.raw.contains("等") && !rec.raw.contains("et al.") {
            e.test(2, false, || FormatRule::AbbreviateByline {
                minimum: min,
                keep,
            });
        }
    }
    if style.author_year_sort && !rec.authors.is_empty() {
        if let Some(prev) = previous.filter(|p| p.authors == rec.authors) {
            if let (Some(a), Some(b)) = (&prev.year, &rec.year) {
                e.test(3, a <= b, || FormatRule::YearOrder {
                    previous: a.clone(),
                    current: b.clone(),
                });
            }
        }
    }
    if rec.chinese {
        if let Some(sample) = &style.example {
            super::journal::compare(&mut e, sample, rec);
        }
    }
    e
}

impl Rules {
    pub(crate) fn check_bibliography(
        &self,
        records: &[Record],
        refs: &[ReferenceEntry],
        rows: &mut Vec<AuditRow>,
    ) {
        let Some(style) = &self.bib else { return };
        let mut checked = 0;
        let mut flagged = 0;
        let mut previous = None;
        for (rec, entry) in records.iter().zip(refs) {
            let ev = evaluate(style, rec, previous, true);
            previous = Some(rec);
            if ev.dimensions.iter().any(|d| d.checked > 0) {
                checked += 1;
            }
            if ev.issues.is_empty() {
                continue;
            }
            flagged += 1;
            rows.push(AuditRow {
                candidates: style
                    .example
                    .as_ref()
                    .filter(|_| rec.chinese)
                    .map(|s| format!("期刊文章示例 {s}"))
                    .unwrap_or_default(),
                story: "参考文献区".into(),
                location: entry.location.clone(),
                paragraph_id: entry.paragraph_ids[0].clone(),
                raw_text: rec.raw.clone(),
                citation_style: self.family.report_value().into(),
                ..AuditRow::new(AuditKind::CslBibliography)
                    .with_references([entry.entry_id])
                    .with_rules(Some(&self.title), ev.issues)
            });
        }
        let summary = rows
            .iter_mut()
            .find(|row| row.engine_kind() == Some(AuditKind::CslSummary))
            .unwrap();
        summary.message.push_str(&format!(
            " 文末可核对 {checked}/{} 条，{flagged} 条待核对。",
            records.len()
        ));
    }
}
