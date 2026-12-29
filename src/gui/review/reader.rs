//! 全文沿用核查时的段落和引文位置。查漏位置由核查任务提供，标记只用于本次复核。
use crate::gui::*;
use citemate::corrections::{Corrections, Origin, Rule, Site};
use citemate::{MissingCitation, SummaryStats};
use egui::{vec2, Align, Layout, Ui};
use std::collections::HashMap;
use std::sync::LazyLock;

mod correct;
mod paper;
use correct::{Editor, Panel, Undo};
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Matched,
    Pending,
    Missing,
    Suspect(usize),
    Year,
    Search,
    Excluded,
}

#[derive(Clone, Copy, Debug)]
struct Mark {
    span: (usize, usize),
    kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decision {
    Missed,
    Other,
}

type Position = (usize, usize);

#[derive(Default)]
pub(in crate::gui) struct Reader {
    pub(in crate::gui) editor: Editor,
    selection: Option<Site>,
    stats: Option<SummaryStats>,
    suspects: Vec<MissingCitation>,
    decisions: Vec<Option<Decision>>,
    pending: usize,
    missed: usize,
    history: Vec<Undo>,
    query: String,
    years: bool,
    applied: Option<(String, bool)>,
    marks: Vec<Vec<Mark>>,
    targets: Vec<Position>,
    hits: Vec<Position>,
    selected: Option<Position>,
    // 跳转以原文范围为准，撤销补录后原处可能已没有标记。
    reveal: Option<(usize, Mark)>,
}

fn year_spans(text: &str) -> impl Iterator<Item = Mark> + '_ {
    static YEAR: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"[12１２][0-9０-９]{3}").unwrap());
    let digit = |c: char| c.is_ascii_digit() || ('０'..='９').contains(&c);
    YEAR.find_iter(text)
        .filter(move |m| !text[..m.start()].ends_with(digit) && !text[m.end()..].starts_with(digit))
        .map(|m| Mark {
            span: (m.start(), m.end()),
            kind: Kind::Year,
        })
}

fn intersect(a: (usize, usize), b: (usize, usize)) -> bool {
    a.0 < b.1 && b.0 < a.1
}

impl Reader {
    pub(super) fn update(&mut self, suspects: Vec<MissingCitation>, same_document: bool) {
        if self.editor.running {
            self.refresh_correction(suspects);
            return;
        }
        if same_document && self.suspects == suspects {
            // 同一文稿重查也可能刷新样式诊断，重新打开时再生成标记。
            self.stats = None;
            self.applied = None;
            return;
        }
        *self = Self {
            pending: suspects.len(),
            decisions: vec![None; suspects.len()],
            suspects,
            ..Default::default()
        };
    }

    pub(super) fn notice(&self) -> Option<(&'static str, &'static str)> {
        if self.pending > 0 {
            Some(("还有疑似漏识别的引文", "点击上方疑点数，逐处核对原文。"))
        } else if self.missed > 0 {
            Some((
                "已记录漏识别的引文",
                "点击上方记录查看原文。标记不会改变匹配结果。",
            ))
        } else {
            None
        }
    }

    pub(super) fn shortcut(
        &mut self,
        ui: &mut Ui,
        res: &CheckResult,
        document: impl std::hash::Hash + std::fmt::Debug,
    ) -> bool {
        let label = match (self.pending, self.missed) {
            (0, 0) => return false,
            (0, n) => format!("已记漏识别 {n} 处"),
            (n, 0) => format!("疑似漏识别 {n} 处"),
            (n, m) => format!("疑似漏识别 {n} 处 · 已记 {m} 处"),
        };
        let p = palette(ui);
        let label = egui::RichText::new(label).color(p.status_ink(p.warning));
        let clicked = ui
            .push_id((document, self.pending, self.missed), |ui| {
                ui.add(widgets::button(label))
            })
            .inner
            .on_hover_text("在全文中核对。按原文位置计数，可能与清单中的提示重合，不计入匹配率。")
            .clicked();
        if clicked {
            if !self.query.is_empty() {
                self.find(String::new());
            }
            self.prepare(res);
            let next = if self.pending > 0 {
                None
            } else {
                Some(Decision::Missed)
            };
            let i = self.decisions.iter().position(|d| *d == next).unwrap();
            self.go(self.targets[i]);
        }
        clicked
    }

    pub(super) fn find(&mut self, query: String) {
        self.dismiss();
        self.query = query;
        self.applied = None;
    }

    fn prepare(&mut self, res: &CheckResult) {
        self.stats.get_or_insert_with(|| res.stats());
        if self
            .applied
            .as_ref()
            .is_some_and(|(q, years)| q == &self.query && *years == self.years)
        {
            return;
        }
        let previous = self.selected.map(|(i, j)| (i, self.marks[i][j].span));
        self.applied = Some((self.query.clone(), self.years));
        self.hits.clear();
        self.marks = vec![Vec::new(); res.body.len()];
        self.targets = vec![(0, 0); self.suspects.len()];
        let rows: HashMap<_, _> = res
            .body
            .iter()
            .enumerate()
            .map(|(i, p)| (p.block_index, i))
            .collect();
        for c in &res.citations {
            let Some(span) = c.span else { continue };
            let kind = match citemate::citation_color(c) {
                "green" => Kind::Matched,
                "yellow" => Kind::Pending,
                "red" => Kind::Missing,
                _ => unreachable!(),
            };
            self.marks[rows[&c.paragraph.block_index]].push(Mark { span, kind });
        }
        for (n, s) in self.suspects.iter().enumerate() {
            self.marks[rows[&s.block_index]].push(Mark {
                span: s.span,
                kind: Kind::Suspect(n),
            });
        }
        for &(site, origin) in &self.editor.data.applied {
            if matches!(origin,Origin::Local(i) if !self.editor.data.edits[i].include) {
                self.marks[rows[&site.block]].push(Mark {
                    span: site.span,
                    kind: Kind::Excluded,
                });
            }
        }
        let q = self.query.trim().to_ascii_lowercase();
        for (i, (p, marks)) in res.body.iter().zip(&mut self.marks).enumerate() {
            // 同一数字范围可指向多篇文献，只画一次，沿用较严重的颜色。
            marks.sort_by_key(|m| (m.span, std::cmp::Reverse(m.kind)));
            marks.dedup_by_key(|m| m.span);
            // ASCII 大小写转换保持原文字节位置，中文和标点按字面匹配。
            let found: Vec<_> = if q.is_empty() {
                Vec::new()
            } else {
                p.text
                    .to_ascii_lowercase()
                    .match_indices(&q)
                    .map(|(start, _)| (start, start + q.len()))
                    .collect()
            };
            for &span in &found {
                if !marks.iter().any(|m| intersect(span, m.span)) {
                    marks.push(Mark {
                        span,
                        kind: Kind::Search,
                    });
                }
            }
            if self.years {
                for year in year_spans(&p.text) {
                    if !marks.iter().any(|m| intersect(year.span, m.span)) {
                        marks.push(year);
                    }
                }
            }
            marks.sort_by_key(|m| m.span);
            for (j, m) in marks.iter().enumerate() {
                if let Kind::Suspect(id) = m.kind {
                    self.targets[id] = (i, j);
                }
                if found.iter().any(|&s| intersect(s, m.span)) {
                    self.hits.push((i, j));
                }
            }
        }
        let kept = previous.and_then(|(i, span)| {
            self.marks[i]
                .iter()
                .position(|m| m.span == span)
                .map(|j| (i, j))
        });
        self.selected = if !q.is_empty() {
            self.hits.first().copied()
        } else {
            kept.or_else(|| self.targets.first().copied()).or_else(|| {
                self.marks
                    .iter()
                    .position(|m| !m.is_empty())
                    .map(|i| (i, 0))
            })
        };
        // 通读时默认收起表格，主动检索或跳转疑点才展开。
        self.reveal = self
            .selected
            .filter(|&(i, _)| {
                !q.is_empty() || (self.selected != kept && res.body[i].table_cell.is_none())
            })
            .map(|(i, j)| (i, self.marks[i][j]));
    }

    fn go(&mut self, pos: Position) {
        self.dismiss();
        self.selected = Some(pos);
        self.reveal = Some((pos.0, self.marks[pos.0][pos.1]));
    }

    fn step_hit(&mut self, forward: bool) {
        let n = self.hits.len();
        if n == 0 {
            return;
        }
        let i = match self.hits.iter().position(|&p| Some(p) == self.selected) {
            Some(i) if forward => (i + 1) % n,
            Some(i) => (i + n - 1) % n,
            None if forward => 0,
            None => n - 1,
        };
        self.go(self.hits[i]);
    }

    fn next_suspect(&mut self) {
        let start = self.targets.partition_point(|p| Some(*p) <= self.selected);
        let order = (start..self.targets.len()).chain(0..start);
        if let Some(i) = order
            .clone()
            .find(|&i| self.decisions[i].is_none())
            .or_else(|| order.into_iter().next())
        {
            self.go(self.targets[i]);
        }
    }

    fn set_decision(&mut self, id: usize, value: Option<Decision>) {
        let old = std::mem::replace(&mut self.decisions[id], value);
        self.pending = self.pending - usize::from(old.is_none()) + usize::from(value.is_none());
        self.missed = self.missed - usize::from(old == Some(Decision::Missed))
            + usize::from(value == Some(Decision::Missed));
    }

    fn decide(&mut self, id: usize, value: Decision) {
        let previous = self.decisions[id];
        self.history.push(Undo::Decision(id, previous));
        self.set_decision(id, (previous != Some(value)).then_some(value));
    }

    pub(super) fn can_undo_reference(&self) -> bool {
        matches!(
            self.history.last(),
            Some(Undo::Correction {
                reference: Some(_),
                ..
            })
        )
    }

    pub(super) fn undo(&mut self) {
        match self.history.last() {
            Some(Undo::Decision(i, previous)) => {
                let (i, previous) = (*i, *previous);
                self.history.pop();
                self.set_decision(i, previous);
                self.go(self.targets[i]);
            }
            Some(Undo::Correction {
                before,
                focus,
                reference,
                ..
            }) => {
                self.editor.queue((**before).clone(), *focus);
                self.editor.reference = *reference;
                self.editor.undoing = true;
            }
            None => {}
        }
    }

    pub(super) fn controls(&mut self, ui: &mut Ui, res: &CheckResult) {
        widgets::checkbox(ui, &mut self.years, "显示所有年份");
        if ui
            .add(widgets::button("引文纠错"))
            .on_hover_text("查看当前文稿沿用的纠错记忆和个人识别规则")
            .clicked()
        {
            self.editor.panel = Panel::Manage;
        }
        let width = (ui.available_width() - 135.).min(310.);
        ui.add_space((ui.available_width() - width - 135.).max(0.));
        let id = egui::Id::unique("audit_search");
        // 单行编辑框会在回车时交出焦点。只接管查找框中的回车和 Shift+回车。
        let mut direction = None;
        if ui.is_enabled() && ui.memory(|m| m.has_focus(id)) {
            ui.input_mut(|i| {
                i.events.retain(|event| match event {
                    egui::Event::Key {
                        key: egui::Key::Enter,
                        pressed: true,
                        modifiers,
                        ..
                    } if *modifiers == egui::Modifiers::NONE
                        || *modifiers == egui::Modifiers::SHIFT =>
                    {
                        direction = Some(!modifiers.shift);
                        false
                    }
                    _ => true,
                })
            });
        }
        ui.add_sized(
            [width, widgets::CONTROL_HEIGHT],
            widgets::search_input(&mut self.query, "查找作者、年份或原文", id),
        )
        .accessible_name("查找作者、年份或原文");
        if self.applied.as_ref().is_some_and(|(q, _)| q != &self.query) {
            self.dismiss();
        }
        self.prepare(res);
        if let Some(forward) = direction {
            self.step_hit(forward);
        }
        if self.query.trim().is_empty() {
            ui.small("拖选补录 · Ctrl+F 查找")
                .on_hover_text("拖选完整的作者和年份或编号，即可补录引文或修正识别范围");
            return;
        }
        let current = self
            .hits
            .iter()
            .position(|&p| Some(p) == self.selected)
            .map_or(0, |i| i + 1);
        ui.small(format!("{current}/{}", self.hits.len()));
        for (forward, arrow, title) in [
            (false, "↑", "上一条搜索结果"),
            (true, "↓", "下一条搜索结果"),
        ] {
            let jump = ui
                .add_enabled(!self.hits.is_empty(), |ui: &mut Ui| {
                    widgets::square(ui, widgets::button(arrow))
                })
                .accessible_name(title)
                .on_hover_text(title)
                .on_disabled_hover_text("输入作者、年份或正文片段查找");
            if jump.clicked() {
                self.step_hit(forward);
            }
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        res: &CheckResult,
        bridge: &mut word::Bridge,
        reading: u8,
    ) {
        self.prepare(res);
        let stats = self.stats.unwrap();
        let count = self.suspects.len();
        let done = count - self.pending;
        let missed = self.missed;
        let summary = format!(
            "引文匹配 {} / {}　　文献已引用 {} / {}　　查漏已核对 {done} / {count}　　漏识别 {missed}",
            stats.matched, stats.total_citations, stats.cited, stats.total_references
        );
        ui.horizontal(|ui| {
            ui.label(summary);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(count > 0, widgets::button("下一处疑点"))
                    .on_disabled_hover_text("没有待查疑点，可显示所有年份进一步核对")
                    .on_hover_text("优先跳至下一处尚未核对的疑点")
                    .clicked()
                {
                    self.next_suspect();
                }
                let undo = ui
                    .add_enabled(!self.history.is_empty(), widgets::button("撤销"))
                    .on_hover_text("撤销纠错或查漏标记　Ctrl+Z")
                    .on_disabled_hover_text("还没有可撤销的操作");
                if undo.clicked()
                    || ui.is_enabled()
                        && !ui.ctx().egui_wants_keyboard_input()
                        && !egui::Popup::is_any_open(ui.ctx())
                        && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Z))
                {
                    self.undo();
                }
            });
        });
        // 同帧的指针松开或读屏点击不能在已请求的撤销之后再追加标记。
        if self.editor.undoing {
            ui.disable();
        }
        ui.separator();
        let width = ui.available_width();
        let side = (width * 0.31).clamp(282., 390.);
        let height = ui.available_height().max(60.);
        ui.horizontal_top(|ui| {
            let body_width = width - side - ui.spacing().item_spacing.x;
            ui.allocate_ui_with_layout(
                vec2(body_width, height),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(body_width);
                    let old_selection = self.selection;
                    if let Some(hit) = paper::draw(
                        ui,
                        &res.body,
                        &self.marks,
                        self.selected,
                        self.reveal.take(),
                        reading,
                        &mut self.selection,
                    ) {
                        self.dismiss();
                        self.selected = Some(hit);
                    } else if self.selection != old_selection {
                        self.editor.panel = Panel::Read;
                        self.editor.error = None;
                    }
                },
            );
            ui.allocate_ui_with_layout(vec2(side, height), Layout::top_down(Align::Min), |ui| {
                ui.set_width(side);
                egui::Frame::new()
                    .fill(glass::detail_fill(ui))
                    .corner_radius(18.)
                    .inner_margin(14.)
                    .show(ui, |ui| {
                        ui.set_min_height((height - 28.).max(0.));
                        if matches!(self.editor.panel, Panel::Preview { .. }) {
                            self.preview(ui, res);
                            return;
                        }
                        let scroll = egui::ScrollArea::vertical()
                            .id_salt((
                                "reading_detail",
                                self.selected,
                                self.selection.map(|s| s.span),
                                std::mem::discriminant(&self.editor.panel),
                            ))
                            .max_height((height - 28.).max(0.));
                        scroll.show(ui, |ui| {
                            ui.set_width(ui.available_width() - 5.);
                            self.detail(ui, res, bridge, reading);
                        });
                    });
            });
        });
    }

    fn detail(&mut self, ui: &mut Ui, res: &CheckResult, bridge: &mut word::Bridge, reading: u8) {
        if self.correct_panel(ui, res, bridge, reading) {
            return;
        }
        let Some((i, j)) = self.selected else {
            ui.label(widgets::heading(
                if self.query.trim().is_empty() {
                    "全文查漏"
                } else {
                    "未找到相符文字"
                },
                16.,
            ));
            ui.label(if self.query.trim().is_empty() {
                "拖选同一段中的文字即可设为引文。也可显示所有年份，或搜索作者和原文。"
            } else {
                "请更换关键词，或清空搜索框。"
            });
            legend(ui);
            return;
        };
        let para = &res.body[i];
        let Mark { span: (a, b), kind } = self.marks[i][j];
        let label = match kind {
            Kind::Matched => "已匹配",
            Kind::Pending => "待确认",
            Kind::Missing => "缺失或格式问题",
            Kind::Suspect(_) => "疑似漏识别",
            Kind::Year => "年份",
            Kind::Search => "搜索命中",
            Kind::Excluded => "已排除 · 本稿",
        };
        let site = Site {
            block: para.block_index,
            span: (a, b),
        };
        site_header(ui, label, para, site.span, bridge, reading);
        self.correction_actions(ui, res, site, kind);
        let mut ids = Vec::new();
        match kind {
            Kind::Suspect(id) => {
                let clue = &self.suspects[id];
                ui.label(clue.reason);
                ids.extend_from_slice(&clue.candidate_ids);
                let decision = self.decisions[id];
                widgets::menu(ui, "仅做标记", |ui| {
                    ui.small("仅供本次复核，不改变核查结果");
                    for (value, label) in [
                        (Decision::Missed, "记为漏识别"),
                        (Decision::Other, "非引文"),
                    ] {
                        if ui
                            .add(widgets::menu_choice(label, decision == Some(value)))
                            .clicked()
                        {
                            self.decide(id, value);
                            ui.close();
                        }
                    }
                });
                match decision {
                    Some(Decision::Missed) => {
                        ui.small("已标为漏识别，尚未计入引文。");
                    }
                    Some(Decision::Other) => {
                        ui.small("已标为非引文，仅本次有效。");
                    }
                    None => {}
                }
            }
            Kind::Matched | Kind::Missing | Kind::Pending => {
                for c in res.citations.iter().filter(|c| {
                    c.paragraph.block_index == para.block_index && c.span == Some((a, b))
                }) {
                    ui.label(&c.message);
                    ids.extend_from_slice(&c.matched_reference_ids);
                    ids.extend_from_slice(&c.candidate_reference_ids);
                }
            }
            Kind::Year => {
                ui.label("请拖选完整的作者和年份，再点「设为引文」。");
            }
            Kind::Search => {
                ui.label("这段原文未计入引文或疑点。");
            }
            Kind::Excluded => {
                ui.label("复查时跳过这一处，原稿保持不变。");
            }
        }
        if !ids.is_empty() {
            ui.separator();
            ui.label(widgets::heading(
                if kind == Kind::Matched {
                    "对应文献"
                } else {
                    "相关文献 · 请核对"
                },
                15.,
            ));
            ids.sort_unstable();
            ids.dedup();
            for id in ids {
                let r = &res.references[id - 1];
                ui.label(egui::RichText::new(&r.text).size(reading as f32));
                ui.small(format!("{}　已引用 {} 次", r.location, r.used_by.len()));
            }
        }
        ui.small("拖选原文可补录引文或修正范围。");
        legend(ui);
    }
}

// 拖选和已有标记沿用同一排版，避免确认或开启记忆后其他操作移到鼠标下。
fn site_header(
    ui: &mut Ui,
    label: &str,
    para: &citemate::Paragraph,
    span: (usize, usize),
    bridge: &mut word::Bridge,
    reading: u8,
) {
    ui.label(widgets::heading(label, 17.));
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(palette(ui).text_dim, &para.location);
        bridge.locate(ui, word::Target::paragraph_span(para, span));
    });
    ui.label(
        egui::RichText::new(&para.text[span.0..span.1])
            .size(reading as f32)
            .strong(),
    );
}

fn legend(ui: &mut Ui) {
    let p = palette(ui);
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        for (color, s) in [
            (p.success, "已匹配"),
            (p.warning, "待确认"),
            (p.error, "缺失或格式问题"),
        ] {
            ui.colored_label(p.status_ink(color), s);
        }
    });
    ui.small("橙色虚线标出待核对的疑点。点击标记可查看详情。");
}
