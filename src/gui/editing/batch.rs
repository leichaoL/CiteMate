//! 批量预览先检查原文位置。范围切换只改变显示，快捷勾选限定在纯格式项。
use super::*;
use std::ops::Range;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(super) enum Scope {
    All,
    Citations,
    References,
}

impl Scope {
    pub(super) fn of(edit: &Replacement) -> Self {
        if edit.span.is_some() {
            Self::Citations
        } else {
            Self::References
        }
    }

    pub(super) fn includes(self, kind: Self) -> bool {
        self == Self::All || self == kind
    }

    fn plain(self, edits: &[Replacement]) -> Range<usize> {
        let end = edits.partition_point(|e| e.review.is_empty());
        let split = edits[..end].partition_point(|e| e.span.is_some());
        match self {
            Self::All => 0..end,
            Self::Citations => 0..split,
            Self::References => split..end,
        }
    }
}

impl Preview {
    pub(super) fn batch(target: PathBuf, mode: TargetMode, doc: &CheckedDocument) -> Result<Self> {
        let result = &doc.result;
        let mut edits = Vec::new();
        let mut sources = Vec::new();
        let mut skipped = Vec::new();
        let mut offer = |item, candidate| match candidate {
            Ok(edit) => {
                sources.push(item);
                edits.push(edit);
            }
            Err(reason) => skipped.push((item, reason)),
        };
        for (index, row) in result.rows.iter().enumerate() {
            if row.engine_kind() == Some(AuditKind::CslCitation) && row.citation_id.is_some() {
                offer(Item::Citation(index), Replacement::citation(result, row));
            }
        }
        for record in &result.bibliography {
            if record
                .suggestion
                .as_ref()
                .is_some_and(|r| r.as_ref().is_ok_and(|s| s.text == record.raw))
            {
                continue;
            }
            let used = result
                .references
                .iter()
                .any(|entry| entry.entry_id == record.id && !entry.used_by.is_empty());
            let candidate = if record.missing_required_doi() {
                Err("期刊样式要求 DOI，请核实并补充后重新核查。".into())
            } else if used {
                Replacement::reference(result, record)
            } else {
                Err("没有确定对应的正文引文，请先复核。".into())
            };
            offer(Item::Reference(record.id), candidate);
        }
        let checks = Self::preflight(doc, &edits)?;
        edits = edits
            .into_iter()
            .zip(sources.into_iter().zip(checks))
            .filter_map(|(edit, (item, check))| match check {
                Ok(()) => Some(edit),
                Err(reason) => {
                    skipped.push((item, reason));
                    None
                }
            })
            .collect();
        skipped.sort_by_key(|(item, _)| *item);
        let skipped = skipped
            .into_iter()
            .map(|(item, reason)| match item {
                Item::Citation(index) => {
                    let row = &result.rows[index];
                    (
                        Scope::Citations,
                        format!("{}　{}　{reason}", row.location, row.raw_text),
                    )
                }
                Item::Reference(id) => (Scope::References, format!("文末第 {id} 条　{reason}")),
            })
            .collect();
        // 正文和文末的纯格式项各自连续，逐条确认项排在两组之后。
        edits.sort_by_key(|e| (!e.review.is_empty(), e.span.is_none()));
        Ok(Self {
            target,
            mode,
            batch: true,
            selected: edits.iter().map(|e| e.review.is_empty()).collect(),
            edits,
            skipped,
            scope: Scope::All,
        })
    }

    pub(super) fn hidden_count(&self) -> usize {
        self.edits
            .iter()
            .zip(&self.selected)
            .filter(|(e, checked)| **checked && !self.scope.includes(Scope::of(e)))
            .count()
    }

    pub(super) fn invert_plain(&mut self) {
        for choice in &mut self.selected[self.scope.plain(&self.edits)] {
            *choice = !*choice;
        }
    }

    pub(super) fn batch_controls(&mut self, ui: &mut egui::Ui) {
        let colors = palette(ui);
        ui.horizontal_wrapped(|ui| {
            widgets::segmented(
                ui,
                "edit_scope",
                &mut self.scope,
                &[
                    (Scope::All, "全部项目"),
                    (Scope::Citations, "正文引文"),
                    (Scope::References, "文末文献"),
                ],
                282.,
            );
            let visible = self
                .edits
                .iter()
                .filter(|e| self.scope.includes(Scope::of(e)))
                .count();
            let plain = self.scope.plain(&self.edits).len();
            let blocked = self
                .skipped
                .iter()
                .filter(|(k, _)| self.scope.includes(*k))
                .count();
            for (label, count, ink) in [
                ("纯格式", plain, colors.success),
                ("需逐条确认", visible - plain, colors.warning),
                ("不可替换", blocked, colors.error),
            ] {
                ui.colored_label(colors.status_ink(ink), format!("{label} {count} 处"));
            }
        });
        ui.horizontal_wrapped(|ui| {
            let range = self.scope.plain(&self.edits);
            let empty = range.is_empty();
            ui.push_id(self.scope, |ui| {
                widgets::select_all(ui, &mut self.selected[range], "全选纯格式项")
                    .on_hover_text("仅调整当前范围的纯格式项，保留逐条确认的选择");
            });
            if self.scope == Scope::All {
                for (kind, label) in [
                    (Scope::Citations, "正文纯格式"),
                    (Scope::References, "文末纯格式"),
                ] {
                    let items = &mut self.selected[kind.plain(&self.edits)];
                    widgets::select_all(ui, items, &format!("{label} {}", items.len()))
                        .on_hover_text("勾选或取消这一类的全部纯格式项，其他选择不变");
                }
            }
            if ui
                .add_enabled(!empty, widgets::button("反选纯格式项"))
                .on_hover_text("反选当前范围内的纯格式项，包括滚动区外的条目")
                .clicked()
            {
                self.invert_plain();
            }
            if ui
                .add_enabled(self.count() > 0, widgets::button("取消全部选择"))
                .on_hover_text("取消正文和文末的所有勾选，包括已逐条同意的项目")
                .clicked()
            {
                self.selected.fill(false);
            }
        });
    }

    pub(super) fn selection_summary(&mut self, ui: &mut egui::Ui, count: usize, hidden: usize) {
        if hidden > 0 {
            if ui.add(widgets::button("返回全部核对")).clicked() {
                self.scope = Scope::All;
            }
            let colors = palette(ui);
            ui.colored_label(
                colors.status_ink(colors.warning),
                format!("其中 {hidden} 处不在当前范围"),
            );
        } else {
            let plain = Scope::All.plain(&self.edits);
            let approved = self.selected[plain.end..].iter().filter(|&&v| v).count();
            if approved > 0 {
                ui.label(format!("其中 {approved} 处已逐条同意"));
            }
        }
        ui.label(format!("已选 {count} 处"));
    }
}
