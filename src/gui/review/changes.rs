//! 修改对比只筛选两个快照的差异，旧稿行不参与本次复核。
use super::*;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ChangeFilter {
    #[default]
    All,
    Added,
    Kept,
    Gone,
}

impl ChangeFilter {
    fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Added => "新增",
            Self::Kept => "仍有",
            Self::Gone => "不再出现",
        }
    }
}

impl Desk {
    fn change_counts(&self) -> [usize; 3] {
        let gone = self.resolved.len();
        let kept = self.previous.as_ref().unwrap().issues.len() - gone;
        [self.now.issues.len() - kept, kept, gone]
    }

    pub(super) fn change_summary(&self) -> Option<String> {
        self.previous.as_ref()?;
        let [added, kept, gone] = self.change_counts();
        Some(format!("新增 {added}　仍有 {kept}　不再出现 {gone}"))
    }

    pub(super) fn change_controls(&mut self, ui: &mut egui::Ui) {
        use ChangeFilter::*;
        let [new, kept, gone] = self.change_counts();
        let total = new + kept + gone;
        if total == 0 {
            return;
        }
        let entries = [(All, total), (Added, new), (Kept, kept), (Gone, gone)];
        let labels = entries.map(|(kind, n)| format!("{} {n}", kind.label()));
        let choices = std::array::from_fn::<_, 4, _>(|i| (entries[i].0, labels[i].as_str()));
        let width = (460. + total.ilog10() as f32 * 36.).min(ui.available_width());
        ui.horizontal(|ui| {
            if widgets::segmented(
                ui,
                "change_filter",
                &mut self.change_filter,
                &choices,
                width,
            ) {
                self.selected = 0;
                self.reveal = true;
            }
            if self.pending || !self.query.trim().is_empty() {
                ui.colored_label(palette(ui).text_dim, "数量按全稿统计");
            }
        });
    }

    fn change_kind(&self, i: usize) -> ChangeFilter {
        if i >= self.now.issues.len() {
            ChangeFilter::Gone
        } else if self.unchanged[i] {
            ChangeFilter::Kept
        } else {
            ChangeFilter::Added
        }
    }

    pub(super) fn change_rows<'a>(
        &'a self,
        q: &'a str,
        pending: bool,
    ) -> impl Iterator<Item = (usize, String)> + 'a {
        let previous = self.previous.as_ref().unwrap();
        let old = self.resolved.iter().map(|&i| &previous.issues[i]);
        self.now
            .issues
            .iter()
            .chain(old)
            .enumerate()
            .filter_map(move |(i, row)| {
                let kind = self.change_kind(i);
                if (pending && (row.checked || kind == ChangeFilter::Gone))
                    || (self.change_filter != ChangeFilter::All && self.change_filter != kind)
                {
                    return None;
                }
                let label =
                    |mark: &str| format!("{}　{mark}{}　{}", kind.label(), row.status, row.raw);
                // 仍可用旧的勾号检索，状态说明不参与正文匹配。
                let matched = row.matches_query(q)
                    || label(if row.checked { "✓ " } else { "" })
                        .to_lowercase()
                        .contains(q);
                matched.then(|| (i, label(if row.checked { "已复核 · " } else { "" })))
            })
    }

    pub(super) fn change_badge(&self, ui: &egui::Ui, rect: egui::Rect, i: usize) {
        let p = palette(ui);
        let kind = self.change_kind(i);
        let (ink, fill) = match kind {
            ChangeFilter::Added => (p.status_ink(p.accent), p.info_soft),
            ChangeFilter::Kept => (p.status_ink(p.warning), p.warning_soft),
            ChangeFilter::Gone => (p.text_dim, p.divider),
            ChangeFilter::All => unreachable!(),
        };
        let chip = egui::Rect::from_center_size(
            rect.left_center() + egui::vec2(45., 0.),
            egui::vec2(68., 22.),
        );
        ui.painter().rect_filled(chip, 6., fill);
        ui.painter().text(
            chip.center(),
            egui::Align2::CENTER_CENTER,
            kind.label(),
            egui::FontId::proportional(13.),
            ink,
        );
    }
}
