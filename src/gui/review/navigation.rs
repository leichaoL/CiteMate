use super::*;

pub(super) struct Position {
    tab: Tab,
    change_filter: ChangeFilter,
    group: usize,
    point: usize,
    query: String,
    pending: bool,
}

pub(super) struct Change {
    position: Position,
    rows: Vec<(usize, bool)>,
}

impl Desk {
    // 格式组逐处移动。候选对照组只占一行，任一可见成员都能定位到本组。
    fn visible_points(&self) -> Vec<(usize, usize, usize)> {
        let q = self.query.trim().to_lowercase();
        let mut points = vec![];
        for (group, g) in self.groups.iter().enumerate() {
            if !self.tab.includes(g) {
                continue;
            }
            for (point, &id) in g.members.iter().enumerate() {
                if self.visible_issue(id, &q) {
                    points.push((group, if g.format { point } else { 0 }, id));
                }
            }
        }
        points
    }

    pub(super) fn review_order(&self) -> Vec<usize> {
        let points = self.visible_points();
        let pivot = points
            .iter()
            .position(|&(g, p, _)| (g, p) == (self.selected, self.point))
            .unwrap_or(0);
        points[pivot..]
            .iter()
            .chain(points[..pivot].iter().rev())
            .map(|p| p.2)
            .collect()
    }

    pub(super) fn resume_review(&mut self, order: &[usize], matches: &[Option<usize>]) {
        let points = self.visible_points();
        let mut by_old = HashMap::new();
        for &(group, point, i) in &points {
            if let Some(old) = matches[i] {
                by_old.insert(old, (group, point));
            }
        }
        let focus = order.iter().find_map(|id| by_old.get(id).copied());
        if let Some((group, point)) = focus.or_else(|| points.first().map(|&(g, p, _)| (g, p))) {
            self.selected = group;
            self.point = point;
        }
    }

    pub(super) fn select_tab(&mut self, tab: Tab) {
        if self.open && self.tab == tab {
            return;
        }
        if self.return_to.as_ref().is_some_and(|pos| pos.tab == tab) {
            self.return_to_group();
            return;
        }
        if !tab.grouped() {
            self.remember_group();
        }
        let query = if self.open && self.tab.grouped() && tab.grouped() {
            std::mem::take(&mut self.query)
        } else {
            String::new()
        };
        self.go_to(Position {
            tab,
            change_filter: ChangeFilter::All,
            group: 0,
            point: 0,
            query,
            pending: false,
        });
    }

    fn position(&self) -> Position {
        Position {
            tab: self.tab,
            change_filter: self.change_filter,
            group: self.selected,
            point: self.point,
            query: self.query.clone(),
            pending: self.pending,
        }
    }

    fn go_to(&mut self, position: Position) {
        self.open = true;
        self.full_text = false;
        self.tab = position.tab;
        self.change_filter = position.change_filter;
        self.reset_library_filter();
        self.selected = position.group;
        self.point = position.point;
        self.query = position.query;
        self.pending = position.pending;
        self.category = None;
        self.list_key = None;
        self.reveal = true;
        if self.tab.grouped() {
            self.return_to = None;
        }
    }

    // 文献、明细和修改对比之间的跳转只保留最近一次离开的问题组。
    pub(in crate::gui) fn remember_group(&mut self) {
        if self.open && self.tab.grouped() {
            self.return_to = Some(self.position());
        }
    }

    pub(in crate::gui) fn return_to_group(&mut self) -> bool {
        let Some(position) = self.return_to.take() else {
            return false;
        };
        self.go_to(position);
        true
    }
}

fn arrow(ui: &mut egui::Ui, glyph: &str, label: &str, available: bool) -> bool {
    ui.add_enabled(available, |ui: &mut egui::Ui| {
        widgets::square(ui, widgets::button(glyph))
    })
    .accessible_name(label)
    .on_hover_text(label)
    .clicked()
}

impl Desk {
    pub(super) fn visible_issue(&self, i: usize, q: &str) -> bool {
        let r = &self.now.issues[i];
        (!self.pending || !r.checked) && r.matches_query(q)
    }

    pub(super) fn enter_group(&mut self, id: usize, forward: bool, q: &str) {
        self.selected = id;
        self.point = 0;
        if self.tab.grouped() && self.groups[self.selected].format {
            let mut items = self.groups[id].members.iter();
            let visible = |&i: &usize| self.visible_issue(i, q);
            self.point = if forward {
                items.position(visible)
            } else {
                items.rposition(visible)
            }
            .expect("列表中的格式组有可见项");
        }
    }

    // 格式组在列表中只占一行。按钮状态和跳转共用同一套组内可见性规则。
    fn adjacent_occurrence(&self, forward: bool) -> Option<usize> {
        if !self.tab.grouped() || !self.groups[self.selected].format {
            return None;
        }
        let members = &self.groups[self.selected].members;
        let q = self.query.trim().to_lowercase();
        let visible = |&i: &usize| self.visible_issue(members[i], &q);
        if forward {
            (self.point + 1..members.len()).find(visible)
        } else {
            (0..self.point).rfind(visible)
        }
    }

    pub(super) fn move_by(&mut self, list: &[(usize, String)], forward: bool) {
        let Some(index) = list.iter().position(|p| p.0 == self.selected) else {
            return;
        };
        if let Some(point) = self.adjacent_occurrence(forward) {
            self.point = point;
            return;
        }
        let adjacent = if forward {
            list.get(index + 1)
        } else {
            list[..index].last()
        };
        if let Some((id, _)) = adjacent {
            self.enter_group(*id, forward, &self.query.trim().to_lowercase());
            self.reveal = true;
        }
    }

    pub(super) fn toggle(&mut self, ids: &[usize]) {
        let value = ids.iter().any(|&i| !self.now.issues[i].checked);
        let rows = ids
            .iter()
            .map(|&i| (i, std::mem::replace(&mut self.now.issues[i].checked, value)))
            .collect();
        self.list_key = None;
        self.undo.push(Change {
            position: self.position(),
            rows,
        });
        self.save_progress();
    }

    pub(super) fn restore(&mut self) {
        if let Some(old) = self.undo.pop() {
            for (i, checked) in old.rows {
                self.now.issues[i].checked = checked;
            }
            if !old.position.tab.grouped() {
                self.remember_group();
            }
            self.go_to(old.position);
            self.save_progress();
        }
    }

    pub(super) fn show_progress(&self) -> bool {
        self.tab.grouped() && !self.now.issues.is_empty()
    }

    fn review_progress(&self, ui: &mut egui::Ui) {
        let total = self.now.issues.len();
        let checked = self.now.issues.iter().filter(|issue| issue.checked).count();
        let p = palette(ui);
        let label = format!("全稿已复核 {checked} / {total} 条");
        let text = ui
            .painter()
            .layout_no_wrap(label, egui::FontId::proportional(14.), p.text_dim);
        if ui.available_width() < text.size().x {
            return;
        }
        ui.label(text)
            .on_hover_text("按问题条数统计。一组可以有多条问题，筛选不会改变进度。");
        let width = ui.available_width().min(104.);
        if width >= 48. {
            let (rail, _) = ui.allocate_exact_size(egui::vec2(width, 5.), egui::Sense::hover());
            ui.painter().rect_filled(rail, 3., p.divider);
            if checked > 0 {
                let mut filled = rail;
                filled.set_width(width * checked as f32 / total as f32);
                ui.painter().rect_filled(
                    filled,
                    3.,
                    if checked == total {
                        p.success
                    } else {
                        p.accent
                    },
                );
            }
        }
    }

    pub(super) fn navigation(&mut self, ui: &mut egui::Ui, list: &[(usize, String)]) {
        use egui::{Key, Modifiers};
        let ctx = ui.ctx().clone();
        let enabled = ui.is_enabled()
            && !ctx.egui_wants_keyboard_input()
            && !egui::Popup::is_any_open(&ctx)
            && ctx.memory(|m| m.top_modal_layer().is_none());
        let pressed = |mods, key| enabled && ctx.input_mut(|i| i.consume_key(mods, key));
        let mut undo = pressed(Modifiers::CTRL, Key::Z);
        let reference_undo =
            self.tab == Tab::References && self.undo.is_empty() && self.reader.can_undo_reference();
        let mut advance = false;
        ui.separator();
        ui.horizontal(|ui| {
            if let Some(n) = list.iter().position(|(id, _)| *id == self.selected) {
                let can_back = n > 0 || self.adjacent_occurrence(false).is_some();
                let can_forward = n + 1 < list.len() || self.adjacent_occurrence(true).is_some();
                let previous = arrow(ui, "↑", "上一项", can_back)
                    || (can_back && pressed(Modifiers::NONE, Key::ArrowUp));
                ui.label(format!("{} / {}", n + 1, list.len()));
                let next = arrow(ui, "↓", "下一项", can_forward)
                    || (can_forward && pressed(Modifiers::NONE, Key::ArrowDown));
                if self.tab.grouped() {
                    let g = &self.groups[self.selected];
                    if g.format && g.members.len() > 1 {
                        ui.small(format!(
                            "组内第 {} / {} 处",
                            self.point + 1,
                            g.members.len()
                        ));
                    }
                }
                if previous || next {
                    self.move_by(list, next);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !list.is_empty() {
                    let ids = self.current();
                    if !ids.is_empty() {
                        let done = ids.iter().all(|&i| self.now.issues[i].checked);
                        let label = if done {
                            "取消复核标记"
                        } else if ids.len() > 1 {
                            "整组标为已复核"
                        } else {
                            "标为已复核"
                        };
                        advance = super::super::widgets::primary_action(ui, label, true)
                            .on_hover_text("空格键　只记录人工复核进度，保留核查判定")
                            .clicked()
                            || pressed(Modifiers::NONE, Key::Space);
                    }
                }
                if reference_undo {
                    undo |= ui
                        .add(widgets::button("撤销文献纠错"))
                        .on_hover_text("Ctrl+Z")
                        .clicked();
                } else if !self.undo.is_empty() {
                    undo |= ui
                        .add(widgets::button("撤销"))
                        .on_hover_text("Ctrl+Z")
                        .clicked();
                }
                if self.show_progress() {
                    ui.add_space(6.);
                    self.review_progress(ui);
                }
            });
        });
        if undo && reference_undo {
            self.reader.undo();
        } else if undo {
            self.restore();
        } else if advance {
            let ids = self.current();
            let todo: Vec<_> = ids
                .iter()
                .copied()
                .filter(|&i| !self.now.issues[i].checked)
                .collect();
            if todo.is_empty() {
                self.toggle(&ids);
            } else {
                self.toggle(&todo);
                self.move_by(list, true);
            }
        }
    }

    pub(super) fn current(&self) -> Vec<usize> {
        match self.tab {
            Tab::Issues | Tab::Links | Tab::Format => {
                let g = &self.groups[self.selected];
                if g.format {
                    vec![g.members[self.point]]
                } else {
                    g.members.clone()
                }
            }
            Tab::Changes if self.selected < self.now.issues.len() => vec![self.selected],
            _ => vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secondary_tabs_remember_the_chosen_occurrence_until_the_next_check() {
        let doc = super::super::behavior::check(
            &[
                "研究[1, 2, 3]。另见[2, 3, 4]。还有[2]。",
                "参考文献",
                "[1] 甲",
                "[2] 乙",
                "[3] 丙",
                "[4] 丁",
            ],
            CslMode::parse("gb-numeric").unwrap(),
        );
        let mut d = Desk::default();
        d.update(&doc);
        d.update(&doc);
        d.select_tab(Tab::Format);
        assert!(d.groups[0].format);
        assert_eq!(d.groups[0].members, [0, 1]);
        d.point = 1;
        d.query = "2".into();
        d.pending = true;
        let marked = d.current();
        assert_eq!(marked, [1]);
        d.show_references(&doc.result);
        d.query = "题名".into();
        d.select_tab(Tab::Changes);
        assert!(d.query.is_empty());
        d.select_tab(Tab::Format);
        assert_eq!(d.current(), marked);
        assert!(d.pending && d.tab == Tab::Format && d.query == "2");
        d.toggle(&marked);
        d.show_missing_doi();
        d.restore();
        assert_eq!(d.current(), marked);
        assert!(!d.now.issues[marked[0]].checked);
        assert!(d.pending && d.query == "2");
        d.show_references(&doc.result);
        d.update(&doc);
        assert!(!d.return_to_group());
        assert!(d.tab == Tab::Issues && !d.pending && d.query.is_empty());
        d.show_missing_doi();
        let other = super::super::behavior::check(
            &["另见（陈禾，2021）。", "参考文献", "陈禾，2021，《甲》。"],
            CslMode::Off,
        );
        d.update(&other);
        assert!(!d.return_to_group());
        assert!(d.previous.is_none() && d.undo.is_empty() && d.query.is_empty());
    }

    fn enabled_arrows(desk: &mut Desk, list: &[(usize, String)]) -> [bool; 2] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let out = crate::gui::test_frame::ui(ctx, Default::default(), |ui| {
            desk.navigation(ui, list);
        });
        let tree = out.platform_output.accesskit_update.unwrap();
        ["上一项", "下一项"].map(|label| {
            let (_, node) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label))
                .unwrap_or_else(|| panic!("缺少导航按钮 {label}"));
            assert_eq!(node.role(), egui::Role::Button);
            !node.is_disabled()
        })
    }

    #[test]
    fn navigation_buttons_follow_filtered_occurrences_in_a_single_group() {
        let mut d = Desk {
            tab: Tab::Format,
            query: " AbC ".into(),
            pending: true,
            groups: vec![groups::Group {
                format: true,
                members: vec![0, 1, 2, 3, 4],
            }],
            ..Default::default()
        };
        d.now.issues = vec![Issue::default(); 5];
        for i in [1, 2, 3, 4] {
            d.now.issues[i].raw = "abc".into();
        }
        d.now.issues[2].checked = true;
        d.now.issues[4].checked = true;
        let list = [(0, String::new())];
        d.enter_group(0, true, "abc");
        assert_eq!(d.current(), [1]);
        assert_eq!(enabled_arrows(&mut d, &list), [false, true]);
        d.move_by(&list, true);
        assert_eq!(d.current(), [3]);
        assert_eq!(enabled_arrows(&mut d, &list), [true, false]);
        d.now.issues[1].checked = true;
        assert_eq!(enabled_arrows(&mut d, &list), [false, false]);
    }

    #[test]
    fn reference_navigation_disables_only_the_unavailable_direction() {
        let mut d = Desk {
            tab: Tab::References,
            selected: 2,
            ..Default::default()
        };
        let list = [(2, String::new()), (6, String::new()), (8, String::new())];
        assert_eq!(enabled_arrows(&mut d, &list), [false, true]);
        d.move_by(&list, true);
        assert_eq!(enabled_arrows(&mut d, &list), [true, true]);
        d.move_by(&list, true);
        assert_eq!(enabled_arrows(&mut d, &list), [true, false]);
    }

    #[test]
    fn combined_checklist_visits_each_format_occurrence_then_the_paired_group() {
        let mut d = Desk::default();
        d.now.issues = vec![Issue::default(); 6];
        d.groups = vec![
            groups::Group {
                format: false,
                members: vec![0],
            },
            groups::Group {
                format: true,
                members: vec![1, 2, 3],
            },
            groups::Group {
                format: false,
                members: vec![4, 5],
            },
        ];
        let list = [(0, String::new()), (1, String::new()), (2, String::new())];
        assert_eq!(d.current(), [0]);
        for i in 1..=3 {
            d.move_by(&list, true);
            assert_eq!(d.current(), [i]);
        }
        d.move_by(&list, true);
        assert_eq!(d.current(), [4, 5]);
        d.move_by(&list, false);
        assert_eq!(d.current(), [3]);
    }

    #[test]
    fn search_and_pending_apply_to_the_same_format_instance() {
        let mut d = Desk::default();
        d.now.issues = vec![Issue::default(); 6];
        for i in [0, 1, 3, 5] {
            d.now.issues[i].raw = "金融研究 ABC".into();
        }
        d.now.issues[1].checked = true;
        d.query = " Abc ".into();
        d.tab = Tab::Format;
        d.pending = true;
        for members in [vec![0, 1, 2, 3], vec![4, 5]] {
            d.groups.push(groups::Group {
                format: true,
                members,
            });
        }
        let list = [(0, String::new()), (1, String::new())];
        for (forward, expected) in [(true, 3), (true, 5), (false, 3), (false, 0)] {
            d.move_by(&list, forward);
            assert_eq!(d.current(), [expected]);
        }
    }
    #[test]
    fn undo_restores_partial_review_and_format_advances_one_at_a_time() {
        let mut d = Desk::default();
        d.now.issues = vec![Issue::default(); 5];
        d.now.issues[1].checked = true;
        d.groups = vec![
            groups::Group {
                format: false,
                members: vec![0, 1],
            },
            groups::Group {
                format: true,
                members: vec![2, 3, 4],
            },
        ];
        d.toggle(&d.current());
        assert!(d.now.issues[0].checked);
        d.tab = Tab::Format;
        d.selected = 1;
        d.toggle(&d.current());
        d.move_by(&[(1, "格式".into())], true);
        assert_eq!(d.current(), [3]);
        assert!(!d.now.issues[3].checked);
        d.restore();
        d.restore();
        assert_eq!(d.current(), [0, 1]);
        assert!(!d.now.issues[0].checked && d.now.issues[1].checked && !d.now.issues[2].checked);
    }
}
