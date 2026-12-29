//! 全文纠错与查漏标记共享操作顺序。只有纠错会启动新的只读核查。
use super::*;

pub(super) enum Undo {
    Decision(usize, Option<Decision>),
    Correction {
        before: Box<Corrections>,
        focus: Option<Site>,
        reference: Option<usize>,
        decisions: Vec<Option<Decision>>,
    },
}

#[derive(Default)]
pub(super) enum Panel {
    #[default]
    Read,
    Manage,
    Preview {
        source: Site,
        include: bool,
        items: Vec<(Site, bool)>,
    },
}

struct Related {
    source: Site,
    sites: Vec<Site>,
    automatic: usize,
}

#[derive(Default)]
pub(in crate::gui) struct Editor {
    related: Option<Related>,
    pub(in crate::gui) data: Corrections,
    pub(in crate::gui) request: Option<Corrections>,
    pub(in crate::gui) running: bool,
    pub(in crate::gui) error: Option<String>,
    pub(in crate::gui) undoing: bool,
    /// 文末非空原段的序位，在合并、拆分和撤销后重新定位。
    pub(in crate::gui) reference: Option<usize>,
    focus: Option<Site>,
    pub(super) panel: Panel,
}

impl Editor {
    pub(in crate::gui) fn queue(&mut self, next: Corrections, focus: Option<Site>) {
        self.request = Some(next);
        self.focus = focus;
        self.reference = None;
        self.error = None;
    }
    pub(in crate::gui) fn fail(&mut self, e: anyhow::Error) {
        self.running = false;
        self.undoing = false;
        self.error = Some(format!("未应用纠错。{e:#}"));
    }
    fn change(&mut self, res: &CheckResult, sites: &[Site], include: bool) {
        match self.data.change(res, sites, include) {
            Ok(next) => self.queue(next, sites.first().copied()),
            Err(e) => self.fail(e),
        }
    }
    fn remove(&mut self, index: usize) {
        let mut next = self.data.clone();
        next.edits.remove(index);
        self.queue(next, self.data.local(index));
    }
    fn disable(&mut self, rule: Rule) {
        let mut next = self.data.clone();
        next.rules.retain(|r| *r != rule);
        self.queue(next, None)
    }
}

impl Reader {
    pub(in crate::gui) fn dismiss(&mut self) -> bool {
        let closed = !matches!(self.editor.panel, Panel::Read) || self.selection.is_some();
        self.editor.panel = Panel::Read;
        self.editor.error = None;
        self.selection = None;
        closed
    }
    fn current_site(&self, res: &CheckResult) -> Option<Site> {
        self.selection.or_else(|| {
            self.selected.map(|(i, j)| Site {
                block: res.body[i].block_index,
                span: self.marks[i][j].span,
            })
        })
    }

    pub(super) fn refresh_correction(&mut self, suspects: Vec<MissingCitation>) {
        let decisions = if self.editor.undoing {
            let Some(Undo::Correction { decisions, .. }) = self.history.pop() else {
                unreachable!()
            };
            decisions
        } else {
            let decisions = suspects
                .iter()
                .map(|s| {
                    self.suspects
                        .iter()
                        .position(|old| s == old)
                        .and_then(|i| self.decisions[i])
                })
                .collect();
            self.history.push(Undo::Correction {
                before: Box::new(std::mem::take(&mut self.editor.data)),
                focus: self.editor.focus,
                reference: self.editor.reference,
                decisions: std::mem::take(&mut self.decisions),
            });
            decisions
        };
        self.suspects = suspects;
        self.pending = decisions.iter().filter(|d| d.is_none()).count();
        self.missed = decisions
            .iter()
            .filter(|d| **d == Some(Decision::Missed))
            .count();
        self.decisions = decisions;
        self.stats = None;
        self.applied = None;
    }
    pub(in crate::gui) fn finish(&mut self, data: Corrections, res: &CheckResult) {
        let focus = (self.editor.running && self.editor.reference.is_none())
            .then(|| self.editor.focus.or_else(|| self.current_site(res)))
            .flatten();
        self.editor = Editor {
            data,
            ..Default::default()
        };
        self.selection = None;
        self.applied = None;
        if let Some(site) = focus {
            self.prepare(res);
            self.jump(res, site);
        }
    }
    fn jump(&mut self, res: &CheckResult, site: Site) {
        self.dismiss();
        let row = res
            .body
            .iter()
            .position(|p| p.block_index == site.block)
            .unwrap();
        if let Some(j) = self.marks[row]
            .iter()
            .position(|m| intersect(m.span, site.span))
        {
            self.go((row, j));
        } else {
            self.selection = Some(site);
            self.reveal = Some((
                row,
                Mark {
                    span: site.span,
                    kind: Kind::Search,
                },
            ));
        }
    }
    pub(in crate::gui) fn correction_notice(&mut self, ui: &mut Ui) -> bool {
        let data = &self.editor.data;
        let n = data.pending.len();
        let auto = data
            .applied
            .iter()
            .filter(|(_, o)| matches!(o, Origin::Personal(_)))
            .count();
        let local = data.applied.len() - auto;
        let label = if data.paused {
            "正文纠错已暂停".into()
        } else if n > 0 {
            format!("纠错待核 {n}")
        } else if auto > 0 {
            if local == 0 {
                format!("自动识别 {auto} 处")
            } else {
                format!("历史纠错 {local} · 自动识别 {auto}")
            }
        } else if !data.applied.is_empty() {
            format!("历史纠错 {local} 处")
        } else {
            return false;
        };
        if ui.add(widgets::button(label)).clicked() {
            self.editor.panel = Panel::Manage;
            true
        } else {
            false
        }
    }
    pub(super) fn correction_actions(
        &mut self,
        ui: &mut Ui,
        res: &CheckResult,
        site: Site,
        kind: Kind,
    ) {
        if self.editor.data.paused || kind == Kind::Year {
            return;
        }
        let origin = self
            .editor
            .data
            .applied
            .iter()
            .find_map(|&(s, o)| (site == s).then_some(o));
        let include = kind != Kind::Excluded;
        // 核查可能在两次点击之间完成。确认和排除分列，成功后原位只显示状态。
        ui.horizontal_wrapped(|ui| {
            if matches!(kind, Kind::Suspect(_) | Kind::Search) {
                if widgets::primary_action(ui, "确认为引文", true)
                    .on_hover_text("重新核查并记住这处，其他文稿原文及上下文一致时自动沿用")
                    .clicked()
                {
                    self.editor.change(res, &[site], true);
                }
            } else if matches!(origin, Some(Origin::Local(_))) {
                widgets::primary_action(
                    ui,
                    if include {
                        "已确认为引文"
                    } else {
                        "本稿已排除"
                    },
                    false,
                );
            }
            if include
                && !matches!(kind, Kind::Search)
                && ui
                    .add(widgets::button("这不是引文"))
                    .on_hover_text("其他文稿出现相同原文及上下文时也会排除，合写编号按整组排除")
                    .clicked()
            {
                self.editor.change(res, &[site], false);
            }
        });
        match origin {
            Some(Origin::Personal(rule)) => {
                ui.small(format!("依据个人规则 · {}", rule.label()));
                if ui.add(widgets::button("停用此规则")).clicked() {
                    self.editor.disable(rule)
                }
            }
            Some(Origin::Local(i)) => {
                ui.horizontal_wrapped(|ui| {
                    ui.small("已应用历史纠错");
                    if ui
                        .add(widgets::button("删除这条记忆"))
                        .on_hover_text("从全局记忆中删除，其他稿件复查时同步生效")
                        .clicked()
                    {
                        self.editor.remove(i)
                    }
                });
                self.reuse(ui, res, site, include);
            }
            None => {}
        }
    }

    fn reuse(&mut self, ui: &mut Ui, res: &CheckResult, site: Site, include: bool) {
        let raw = site.text(res);
        let rule = Rule::from_text(raw);
        // 每次核查都会重建 Editor。同一位置只在首次查看时查找相似项。
        if self
            .editor
            .related
            .as_ref()
            .is_none_or(|r| r.source != site)
        {
            let sites = self.editor.data.similar(site, res, &self.suspects, include);
            let automatic = self
                .suspects
                .iter()
                .filter(|h| !h.candidate_ids.is_empty() && sites.contains(&Site::from(*h)))
                .count();
            self.editor.related = Some(Related {
                source: site,
                sites,
                automatic,
            });
        }
        let related = self.editor.related.as_ref().unwrap();
        let n = related.sites.len();
        let automatic = related.automatic;
        if n > 0
            && ui
                .add(widgets::button(format!("查看相似写法 {n} 处")))
                .clicked()
        {
            self.editor.panel = Panel::Preview {
                source: site,
                include,
                items: related.sites.iter().map(|&s| (s, false)).collect(),
            };
        }
        if !include {
            return;
        }
        ui.separator();
        let data = &self.editor.data;
        if let Some(rule) = rule {
            if data.rules.contains(&rule) {
                let count = data
                    .applied
                    .iter()
                    .filter(|(_, o)| *o == Origin::Personal(rule))
                    .count();
                ui.strong("已记住这种写法");
                ui.small(format!(
                    "{} · 本稿新增识别 {count} 处，以后文稿也会自动核查。",
                    rule.label()
                ));
            } else {
                ui.strong(format!("本稿预计新增识别 {automatic} 处"));
                ui.small(format!(
                    "例如 {}。本稿和以后文稿有文末依据时自动核查，明确的缺项线索会提示核对。",
                    rule.example()
                ));
                if ui.add(widgets::button("以后自动识别")).clicked() {
                    let mut next = data.clone();
                    next.rules.push(rule);
                    self.editor.queue(next, Some(site));
                }
            }
        } else if data.reminders.iter().any(|s| s == raw) {
            ui.strong("已开启同文提醒");
            ui.small("以后遇到相同原文会提示你确认。");
        } else {
            ui.small("以后遇到相同原文时，只提示你确认。");
            if ui.add(widgets::button("以后提示相同原文")).clicked() {
                let mut next = data.clone();
                next.reminders.push(raw.to_owned());
                self.editor.queue(next, Some(site));
            }
        }
    }

    pub(super) fn preview(&mut self, ui: &mut Ui, res: &CheckResult) {
        let Panel::Preview {
            source,
            include,
            items,
        } = &mut self.editor.panel
        else {
            unreachable!()
        };
        let all = items.iter().all(|(_, checked)| *checked);
        ui.horizontal(|ui| {
            ui.label(widgets::heading(
                &format!("相似写法 {} 处", items.len()),
                17.,
            ));
            if ui
                .add(widgets::button(if all { "取消全选" } else { "全选" }))
                .clicked()
            {
                for (_, checked) in items.iter_mut() {
                    *checked = !all;
                }
            }
        });
        let count = items.iter().filter(|(_, checked)| *checked).count();
        let label = if *include {
            "核查所选"
        } else {
            "排除所选"
        };
        let (submit, back) = ui
            .horizontal(|ui| {
                (
                    widgets::primary_action(ui, &format!("{label} {count} 处"), count > 0)
                        .clicked(),
                    ui.add(widgets::button("返回原文")).clicked(),
                )
            })
            .inner;
        if back {
            self.dismiss();
            return;
        }
        if submit {
            let selected: Vec<_> = items
                .iter()
                .filter_map(|&(site, checked)| checked.then_some(site))
                .collect();
            let include = *include;
            self.editor.change(res, &selected, include);
            return;
        }
        if let Some(msg) = &self.editor.error {
            ui.colored_label(palette(ui).status_ink(palette(ui).error), msg);
        }
        ui.small("仅处理本稿勾选的位置，不改变个人规则。");
        egui::ScrollArea::vertical()
            .id_salt(("similar", source.block, source.span))
            .show(ui, |ui| {
                ui.set_width(ui.available_width() - 5.);
                for (site, checked) in items.iter_mut() {
                    let p = site.paragraph(res);
                    let (a, b) = site.span;
                    let left = p.text[..a]
                        .char_indices()
                        .rev()
                        .nth(11)
                        .map_or(0, |(i, _)| i);
                    let right = b + p.text[b..]
                        .char_indices()
                        .nth(12)
                        .map_or(p.text.len() - b, |(i, _)| i);
                    ui.separator();
                    widgets::checkbox(ui, checked, &p.location);
                    let mut job = egui::text::LayoutJob::default();
                    let font = egui::FontId::proportional(15.);
                    let colors = palette(ui);
                    for (fragment, highlight) in [
                        (&p.text[left..a], false),
                        (&p.text[a..b], true),
                        (&p.text[b..right], false),
                    ] {
                        job.append(
                            fragment,
                            0.,
                            egui::TextFormat {
                                font_id: font.clone(),
                                color: colors.text,
                                background: if highlight {
                                    colors.mark
                                } else {
                                    egui::Color32::TRANSPARENT
                                },
                                ..Default::default()
                            },
                        );
                    }
                    ui.label(job);
                    if *include {
                        if let Some(hint) = self.suspects.iter().find(|h| Site::from(*h) == *site) {
                            if let [id] = hint.candidate_ids.as_slice() {
                                ui.small(format!("候选 · {}", res.references[*id - 1].location));
                            } else if hint.candidate_ids.is_empty() {
                                ui.small("暂无候选，核查后可能提示缺失");
                            } else {
                                ui.small(format!("有 {} 条候选，需核对", hint.candidate_ids.len()));
                            }
                        }
                    }
                }
            });
    }

    pub(super) fn correct_panel(
        &mut self,
        ui: &mut Ui,
        res: &CheckResult,
        bridge: &mut word::Bridge,
        reading: u8,
    ) -> bool {
        if let Some(msg) = &self.editor.error {
            ui.colored_label(palette(ui).status_ink(palette(ui).error), msg);
        }
        if self.editor.running {
            ui.label("正在重新核查…");
        }
        if self.editor.data.paused {
            ui.label("正文纠错已暂停，文末识别保持不变。");
            if ui.add(widgets::button("恢复纠错")).clicked() {
                let mut next = self.editor.data.clone();
                next.paused = false;
                self.editor.queue(next, None)
            }
        }
        if matches!(self.editor.panel, Panel::Manage) {
            self.management(ui, res);
            return true;
        }
        let Some(site) = self.selection else {
            return false;
        };
        let p = site.paragraph(res);
        site_header(ui, "选中的原文", p, site.span, bridge, reading);
        let overlap = res.citations.iter().any(|c| {
            c.paragraph.block_index == site.block && c.span.is_some_and(|s| intersect(s, site.span))
        });
        let action = if overlap {
            "修正识别范围"
        } else {
            "设为引文"
        };
        if widgets::primary_action(ui, action, !self.editor.data.paused).clicked() {
            self.editor.change(res, &[site], true)
        }
        ui.horizontal_wrapped(|ui| {
            if ui.add(widgets::button("复制原文")).clicked() {
                ui.ctx().copy_text(site.text(res).to_owned());
            }
            if ui.add(widgets::button("取消选择")).clicked() {
                self.dismiss();
            }
        });
        true
    }

    fn management(&mut self, ui: &mut Ui, res: &CheckResult) {
        ui.label(widgets::heading("引文纠错", 17.));
        if ui.add(widgets::button("返回原文")).clicked() {
            self.dismiss();
            return;
        }
        ui.label("手动纠错在所有文稿中自动沿用。删除记忆后，其他文稿复查时也会生效。");
        if self.editor.data.paused {
            return;
        }
        if (!self.editor.data.applied.is_empty()
            || !self.editor.data.rules.is_empty()
            || !self.editor.data.reminders.is_empty())
            && ui.add(widgets::button("暂停正文纠错")).clicked()
        {
            let mut next = self.editor.data.clone();
            next.paused = true;
            self.editor.queue(next, None)
        }
        ui.separator();
        let data = &self.editor.data;
        let mut visible: Vec<_> = data
            .applied
            .iter()
            .filter_map(|(_, origin)| match origin {
                Origin::Local(i) => Some(*i),
                Origin::Personal(_) => None,
            })
            .collect();
        ui.strong(format!("已应用历史纠错 {} 处", visible.len()));
        if data.references.saved.is_some() {
            ui.small("本稿还沿用了文末纠错，可在文献列表中查找“历史纠错”。");
        }
        visible.extend(&data.pending);
        for i in visible {
            let edit = &self.editor.data.edits[i];
            ui.label(format!(
                "{} · {}",
                if edit.include { "引文" } else { "排除" },
                edit.text
            ));
            if let Some(site) = self.editor.data.local(i) {
                if ui
                    .add(widgets::button(&site.paragraph(res).location))
                    .clicked()
                {
                    self.jump(res, site);
                    return;
                }
            } else {
                ui.label("待核对 · 位置或核查条件已变化，请重新选取。");
            }
            if ui.add(widgets::button("删除这条记忆")).clicked() {
                self.editor.remove(i)
            }
            ui.separator();
        }
        let auto = self
            .editor
            .data
            .applied
            .iter()
            .filter(|(_, o)| matches!(o, Origin::Personal(_)))
            .count();
        ui.strong(format!("个人规则自动识别 {auto} 处"));
        if self.editor.data.rules.is_empty() && self.editor.data.reminders.is_empty() {
            ui.label("确认引文后，可直接开启自动识别或同文提醒。");
        }
        for (i, text) in self.editor.data.reminders.iter().enumerate() {
            ui.label(format!("仅提示 · {text}"));
            if ui.add(widgets::button("停止提示")).clicked() {
                let mut next = self.editor.data.clone();
                next.reminders.remove(i);
                self.editor.queue(next, None);
                return;
            }
        }
        for rule in self.editor.data.rules.clone() {
            ui.label(rule.label());
            if ui.add(widgets::button("停用此规则")).clicked() {
                self.editor.disable(rule)
            }
            for &(site, origin) in &self.editor.data.applied {
                if origin == Origin::Personal(rule)
                    && ui
                        .add(widgets::button(format!(
                            "{} · {}",
                            site.paragraph(res).location,
                            site.text(res)
                        )))
                        .clicked()
                {
                    self.jump(res, site);
                    return;
                }
            }
        }
    }
}
