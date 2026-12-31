//! 清单只绘制可见的组，选中后在下方展开所有原文与证据。
use super::*;

fn issue_label(r: &Issue) -> &str {
    if r.evidence.year_differs() {
        "年份不同"
    } else if r.evidence.differing_author().is_some() {
        "作者不同"
    } else if r.evidence.author_count_differs() {
        "人数不同"
    } else {
        match r.evidence.initial_issue() {
            Some(identity::InitialIssue::Conflict(_)) => "首字母不同",
            Some(identity::InitialIssue::Unconfirmed) => "核对署名",
            None => &r.status,
        }
    }
}

pub(super) fn problem(res: &CheckResult, r: &Issue) -> String {
    if let (Some(AuditKind::Citation(status)), Some(id)) =
        (r.evidence.kind, res.rows[r.row_index].citation_id)
    {
        let cite = &res.citations[id - 1];
        if let Some(n) = cite.number {
            let label = match cite.format() {
                citemate::CitationFormat::NumericBracket => format!("[{n}]"),
                citemate::CitationFormat::NumericParen => format!("({n})"),
                _ => n.to_string(),
            };
            match status {
                CitationStatus::Missing => return format!("缺少编号 {label}"),
                CitationStatus::Ambiguous => return format!("编号 {label} 重复"),
                _ => {}
            }
        }
        if cite.candidate_reference_ids.len() > 1 {
            return r.status.clone();
        }
    }
    issue_label(r).to_owned()
}

fn reference_preview(res: &CheckResult, id: usize) -> String {
    let entry = &res.references[id - 1];
    let (None, Some(year)) = (entry.number, entry.year.as_deref()) else {
        return entry.text.clone();
    };
    let Some((before_year, after_year)) = entry.text.split_once(year) else {
        return entry.text.clone();
    };
    // 机构名里的编号也可能与出版年相同，不能按第一个年份截断署名。
    if after_year.contains(year) {
        return entry.text.clone();
    }
    // 题名可能排在年份前。保留稿件里的署名和首字母，避免长题名把年份挤出清单。
    let book = &res.bibliography[id - 1];
    let mut start = before_year;
    if let Some(title) = book.title.as_deref() {
        let Some((before_title, rest)) = entry.text.split_once(title) else {
            return entry.text.clone();
        };
        if rest.contains(title) || title.contains(year) {
            return entry.text.clone();
        }
        if before_title.len() < before_year.len() {
            start = before_title.trim_end_matches(['《', '“', '"']);
        }
    }
    let mut authors = start.trim_end_matches(['，', ',', ' ', '（', '(', '．', '：', ':']);
    if book.chinese {
        authors = authors.trim_end_matches('.');
    }
    if authors.is_empty() || authors.chars().count() > 28 || authors.contains(['《', '。']) {
        return entry.text.clone();
    }
    let mut preview = format!("{authors}（{year}）");
    if let Some(title) = &book.title {
        preview.push('　');
        preview.push_str(title);
    }
    preview
}

impl Desk {
    pub(super) fn first_visible(&self, group: &groups::Group, q: &str) -> Option<usize> {
        group
            .members
            .iter()
            .copied()
            .find(|&i| self.visible_issue(i, q))
    }

    // 只调整对照区的展示顺序，整组标记、撤销与逐条复核仍按原组处理。
    pub(super) fn sources(&self) -> Vec<usize> {
        let mut ids = self.current();
        if ids.len() > 1 {
            let query = self.query.trim().to_lowercase();
            let pos = ids
                .iter()
                .position(|&i| self.visible_issue(i, &query))
                .unwrap();
            ids[..=pos].rotate_right(1);
        }
        ids
    }

    fn columns(&self, res: &CheckResult, id: usize, q: &str) -> [String; 3] {
        let group = &self.groups[id];
        let members = &group.members;
        let issues = &self.now.issues;
        let first = if group.format && id == self.selected {
            members[self.point]
        } else {
            self.first_visible(group, q).unwrap()
        };
        let r = &issues[first];
        let row = &res.rows[r.row_index];
        let problem = problem(res, r);
        let mut raw = r.raw.clone();
        let mut reference;
        if group.format {
            reference = row.format_description();
        } else if row.kind() == Some(AuditKind::Reference(ReferenceStatus::Uncited)) {
            reference = reference_preview(res, row.single_reference_id().unwrap());
            raw.clear();
            if let Some(other) = members.iter().map(|&i| &issues[i]).find(|x| !x.uncited()) {
                raw = other.raw.clone();
                reference = format!("候选　{reference}");
            }
        } else if let Some(id) = row.citation_id {
            let candidates = &res.citations[id - 1].candidate_reference_ids;
            match candidates.as_slice() {
                [only] => reference = format!("候选　{}", reference_preview(res, *only)),
                [] => reference = r.related.clone(),
                many => reference = format!("{} 条候选文献", many.len()),
            }
        } else {
            reference = r.related.clone();
        }
        let show = |value: String| {
            if value.is_empty() {
                "—".into()
            } else {
                value
            }
        };
        [problem, show(raw), show(reference)]
    }

    pub(super) fn checklist(
        &mut self,
        ui: &mut egui::Ui,
        res: &CheckResult,
        list: &[(usize, String)],
        height: f32,
        choice: &mut editing::Choice,
        library: Option<&Report>,
    ) {
        let p = palette(ui);
        let divider = glass::row_divider(ui);
        let row_h = self.reading.max(14) as f32 + 27.;
        let list_h = (height * 0.49).min(row_h * list.len() as f32).max(row_h);
        let w = ui.available_width() - ui.spacing().scroll.allocated_width();
        let q = self.query.trim().to_lowercase();
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(("checklist", self.tab as usize))
            .max_height(list_h)
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.reveal) {
            let pos = list.iter().position(|e| e.0 == self.selected).unwrap();
            scroll = scroll.vertical_scroll_offset((pos as f32 * row_h - list_h * 0.4).max(0.));
        }
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            let (header, _) = ui.allocate_exact_size(egui::vec2(w, 32.), egui::Sense::hover());
            ui.painter().rect_filled(header, 9., glass::detail_fill(ui));
            let titles = ["问题", "正文引文", "文末文献或格式要求"];
            draw_cells(ui, header, titles, 13., Marker::Header, None);
            scroll.show_rows(ui, row_h, list.len(), |ui, range| {
                let current = self.selected;
                for index in range {
                    let (id, description) = &list[index];
                    let selected = current == *id;
                    let (rect, response) =
                        widgets::selectable_row(ui, egui::vec2(w, row_h), selected, description);
                    if !selected && list.get(index + 1).is_some_and(|next| next.0 != current) {
                        ui.painter().hline(
                            rect.x_range().shrink(12.),
                            rect.bottom(),
                            egui::Stroke::new(1.0_f32, divider),
                        );
                    }
                    let cells = self.columns(res, *id, &q);
                    let group = &self.groups[*id];
                    let done = group.reviewed(&self.now.issues);
                    let total = group.members.len();
                    let marker = if done == total {
                        Marker::Reviewed
                    } else {
                        let index = self.first_visible(group, &q).unwrap();
                        Marker::Issue(widgets::status_color(
                            p,
                            &res.rows[self.now.issues[index].row_index],
                        ))
                    };
                    let badge = (total > 1).then(|| {
                        if group.format {
                            format!("{done}/{total} 处")
                        } else if done > 0 && done < total {
                            format!("已复核 {done}/{total}")
                        } else {
                            format!("{total} 条")
                        }
                    });
                    draw_cells(
                        ui,
                        rect,
                        cells.each_ref().map(String::as_str),
                        self.reading.max(14) as f32,
                        marker,
                        badge.as_deref(),
                    );
                    if response.clicked() {
                        if !selected {
                            self.enter_group(*id, true, &q);
                        }
                        ui.ctx().request_repaint();
                    }
                    if response.hovered() {
                        // 把下方原句对照区排除在提示框的可放置位置之外。
                        let mut hint = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                        hint.rect.max.y = ui.ctx().content_rect().bottom();
                        hint.on_hover_text(description);
                    }
                }
            });
        });
        ui.add_space(4.);
        let remaining = ui.available_height();
        let ids = self.sources();
        let primary = ids[0];
        egui::Frame::new()
            .fill(glass::detail_fill(ui))
            .corner_radius(14.)
            .inner_margin(egui::Margin::symmetric(18, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .id_salt(("sources", primary))
                    .max_height(remaining - 28.)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        self.reading_style(ui);
                        let paired = ids.len() > 1;
                        for &i in &ids {
                            let source = if !paired {
                                evidence::Source::Single
                            } else if i == primary {
                                evidence::Source::Primary
                            } else {
                                evidence::Source::Related
                            };
                            evidence::excerpt(ui, res, &self.now.issues[i], source);
                        }

                        ui.add_space(4.);
                        if !paired {
                            let issue = &self.now.issues[primary];
                            if let Some(b) = comparison::for_issue(res, issue) {
                                comparison::suggestion(ui, b, &self.journal, choice);
                            } else {
                                evidence::summary(ui, res, issue, choice);
                            }
                        }
                        if let Some(report) = library {
                            self.library_evidence(ui, res, &ids, report);
                        }
                        lookup::row(ui, res, &res.rows[self.now.issues[primary].row_index]);
                        ui.horizontal_wrapped(|ui| {
                            self.source_actions(ui, res, primary);
                            if paired {
                                let reference_first = self.now.issues[primary].uncited();
                                let other = ids
                                    .iter()
                                    .copied()
                                    .find(|&i| self.now.issues[i].uncited() != reference_first)
                                    .unwrap();
                                let label = if reference_first {
                                    "定位引文"
                                } else {
                                    "定位文献"
                                };
                                self.word
                                    .locate_as(ui, self.source_target(res, other), label);
                                widgets::menu(ui, "逐条复核", |ui| {
                                    ui.set_max_width(480.);
                                    for i in self.current() {
                                        ui.push_id(i, |ui| {
                                            let item = &self.now.issues[i];
                                            ui.label(format!("{}　{}", item.status, item.raw));
                                            let mut flag = item.checked;
                                            self.source_actions(ui, res, i);
                                            if widgets::checkbox(ui, &mut flag, "已复核").changed()
                                            {
                                                self.toggle(&[i]);
                                            }
                                        });
                                    }
                                });
                            }
                        });
                        ui.collapsing("依据与上下文", |ui| {
                            for &i in &ids {
                                ui.push_id(i, |ui| {
                                    evidence::detail(ui, res, &self.now.issues[i], paired)
                                });
                            }
                        });
                    });
            });
    }

    pub(super) fn library_evidence(
        &self,
        ui: &mut egui::Ui,
        res: &CheckResult,
        ids: &[usize],
        report: &Report,
    ) {
        zotero::issues(
            ui,
            report,
            ids.iter().map(|&i| &res.rows[self.now.issues[i].row_index]),
        );
    }

    pub(super) fn source_actions(&mut self, ui: &mut egui::Ui, res: &CheckResult, i: usize) {
        self.word.locate(ui, self.source_target(res, i));
    }

    fn source_target(&self, res: &CheckResult, i: usize) -> word::Target {
        let r = &self.now.issues[i];
        let row = &res.rows[r.row_index];
        if let Some(id) = row.citation_id {
            word::Target::citation(&res.citations[id - 1])
        } else {
            word::Target::text(&r.raw)
        }
    }
}

enum Marker {
    Header,
    Issue(egui::Color32),
    Reviewed,
}

fn draw_cells(
    ui: &egui::Ui,
    rect: egui::Rect,
    cells: [&str; 3],
    size: f32,
    marker: Marker,
    badge: Option<&str>,
) {
    let p = palette(ui);
    let header = matches!(marker, Marker::Header);
    let center = rect.left_center() + egui::vec2(16., 0.);
    match marker {
        Marker::Header => {}
        Marker::Issue(color) => {
            ui.painter().circle_filled(center, 4., color);
        }
        Marker::Reviewed => widgets::checkmark(ui, center, p.status_ink(p.success)),
    }
    let problem = (rect.width() * 0.20).clamp(218., 270.);
    let citation = (rect.width() * 0.26).clamp(212., 380.);
    let edges = [0., problem, problem + citation, rect.width()];
    let badge_ink = p.status_ink(p.accent);
    let badge = badge.map(|text| {
        ui.painter()
            .layout_no_wrap(text.into(), egui::FontId::proportional(13.), badge_ink)
    });
    for (i, text) in cells.iter().enumerate() {
        let inset = if i == 0 { 28. } else { 12. };
        let left = rect.left() + edges[i] + inset;
        let mut width = edges[i + 1] - edges[i] - inset - 10.;
        if let (0, Some(g)) = (i, &badge) {
            width -= g.size().x + 22.;
        }
        let color = if header { p.text_dim } else { p.text };
        let mut job = egui::text::LayoutJob::simple_singleline(
            text.replace(['\n', '\r'], " "),
            egui::FontId::proportional(size),
            color,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(width);
        let galley = ui.painter().layout_job(job);
        let start = egui::pos2(left, rect.center().y - galley.size().y / 2.);
        if let (0, Some(g)) = (i, &badge) {
            let chip = egui::Rect::from_min_size(
                egui::pos2(left + galley.size().x + 8., rect.center().y - 11.),
                egui::vec2(g.size().x + 14., 22.),
            );
            ui.painter().rect_filled(chip, 6., p.info_soft);
            ui.painter()
                .galley(chip.center() - g.size() / 2., g.clone(), badge_ink);
        }
        ui.painter().galley(start, galley, color);
    }
}

#[cfg(test)]
#[test]
fn list_preview_keeps_the_printed_byline_and_ambiguous_entries_intact() {
    let mut doc = super::behavior::check(
        &[
            "See Smith (2019).",
            "References",
            "Smith, J. (2020). Alpha. Journal of Reading, 2(1), 1-8.",
        ],
        CslMode::Off,
    );
    let res = &mut doc.result;
    assert_eq!(reference_preview(res, 1), "Smith, J.（2020）　Alpha");
    for (text, title) in [
        ("林远. 2020 年度回顾[J]. 学报, 2020.", "2020 年度回顾"),
        ("林远. 读书[J]. 读书, 2020.", "读书"),
        ("林远，2020，《春山》。", "题名已修正"),
    ] {
        res.references[0].text = text.into();
        res.bibliography[0].title = Some(title.into());
        assert_eq!(reference_preview(res, 1), text);
    }
    let numbered = super::behavior::check(
        &["参见[2]。", "参考文献", "[1] 林远，2020，《春山》。"],
        CslMode::Off,
    );
    let res = &numbered.result;
    assert_eq!(reference_preview(res, 1), res.references[0].text);
}

#[cfg(test)]
#[test]
fn organization_number_equal_to_publication_year_keeps_the_entire_candidate() {
    let entry = "Census 2000 Consortium. (2000). Maps.";
    let doc = super::behavior::check(
        &["(Census 2000 Consortium, 2001).", "References", entry],
        CslMode::Off,
    );
    let r = &doc.result;
    assert_eq!(r.references[0].year.as_deref(), Some("2000"));
    assert_eq!(r.citations[0].candidate_reference_ids, [1]);
    assert!(r.references[0].used_by.is_empty());
    let mut desk = Desk::default();
    desk.update(&doc);
    assert_eq!(desk.columns(r, 0, "")[2], format!("候选　{entry}"));
    let stats = r.stats();
    assert_eq!((stats.matched, stats.missing, stats.uncited), (0, 1, 1));
    assert_eq!(doc.version, crate::job::version(&doc.input).unwrap());
}

#[cfg(test)]
#[test]
fn group_description_and_excerpt_follow_the_filtered_member() {
    let doc = super::behavior::check(
        &[
            "第一种说法（林远，2019）。",
            "林远（2019）另有说明。",
            "参考文献",
            "林远，2020，《海岸》。",
        ],
        CslMode::Off,
    );
    let mut desk = Desk::default();
    desk.update(&doc);
    assert_eq!(desk.current(), [0, 1, 2]);
    let r = &doc.result;
    for (q, n) in [("段落 2", 1), ("段落 4", 2), ("", 0)] {
        desk.query = q.into();
        assert_eq!(desk.sources()[0], n);
        assert_eq!(desk.current(), [0, 1, 2]);
        let list = desk.filtered_list(r, q, false);
        assert_eq!(list.len(), 1);
        let hit = &desk.now.issues[n];
        assert!(!list[0].1.contains("正文段落"));
        assert!(list[0].1.contains(&hit.raw));
        assert!(desk.columns(r, 0, q).iter().any(|s| s.contains("林远")));
    }
    desk.pending = true;
    desk.toggle(&[0]);
    assert_eq!(desk.sources(), [1, 0, 2]);
    desk.restore();
    assert_eq!(desk.sources(), [0, 1, 2]);
    desk.now.issues[1].location = "脚注 4 段落 1".into();
    desk.now.issues[1].raw = desk.now.issues[0].raw.clone();
    desk.query = "脚注 4".into();
    assert_eq!(desk.sources()[0], 1);
    assert!(desk.filtered_list(r, &desk.query, false)[0]
        .1
        .contains("脚注 4"));
}

#[cfg(test)]
#[test]
fn numeric_rows_distinguish_two_problems_inside_one_citation() {
    let doc = super::behavior::check(
        &[
            "见[42, 43, 44]。",
            "参考文献",
            "[42] 甲。",
            "[43] 乙。",
            "[43] 丙。",
        ],
        CslMode::Off,
    );
    let mut desk = Desk::default();
    desk.update(&doc);
    let r = &doc.result;
    assert_eq!(r.stats().matched, 1);
    for (index, expected) in [(0, "编号 [43] 重复"), (1, "缺少编号 [44]")] {
        let cols = desk.columns(r, index, "");
        assert_eq!(cols[0], expected);
        assert_eq!(cols[1], "[42, 43, 44]");
        assert!(desk.filtered_list(r, "", false)[index].1.contains(expected));
        let hint = evidence::guidance(r, &desk.now.issues[index], false).unwrap();
        assert!(hint.contains(["编号 43 重复", "没有编号 44"][index]));
    }
}

#[cfg(test)]
#[test]
fn year_difference_summarizes_a_candidate_without_changing_the_missing_state() {
    let mut row = Issue {
        status: "缺失条目".into(),
        ..Default::default()
    };
    assert_eq!(issue_label(&row), "缺失条目");
    use citemate::{
        CandidateDifference::Different, CandidateEvidence, CandidateHint, ComparedField,
    };
    row.reason = "用另一种措辞解释".into();
    row.evidence.candidates = Some(CandidateEvidence::Compared(vec![(
        "Smith".into(),
        vec![Different(
            ComparedField::SecondAuthor,
            "lee".into(),
            "west".into(),
        )],
    )]));
    assert_eq!(issue_label(&row), "作者不同");
    use citemate::CandidateDifference::{
        AdditionalAuthors, DifferentInitials, EtAlCount, UnconfirmedInitials,
    };
    let fourth = Different(ComparedField::LaterAuthor(4), "west".into(), "lee".into());
    let year = Different(ComparedField::Year, "2019".into(), "2020".into());
    let initial = DifferentInitials(1, "J.".into(), "a".into());
    for (reasons, label) in [
        (vec![initial.clone()], "首字母不同"),
        (vec![UnconfirmedInitials(1)], "核对署名"),
        (vec![initial.clone(), year.clone()], "年份不同"),
        (vec![fourth.clone()], "作者不同"),
        (vec![EtAlCount(2)], "人数不同"),
        (vec![AdditionalAuthors(2)], "人数不同"),
        (vec![fourth.clone(), EtAlCount(3)], "作者不同"),
        (vec![fourth, year], "年份不同"),
    ] {
        row.evidence.candidates = Some(CandidateEvidence::Compared(vec![("条目".into(), reasons)]));
        assert_eq!(issue_label(&row), label);
        assert_eq!(row.status, "缺失条目");
    }
    row.evidence.candidates = Some(CandidateEvidence::Compared(vec![
        ("甲".into(), vec![initial]),
        ("乙".into(), vec![UnconfirmedInitials(1)]),
    ]));
    assert_eq!(issue_label(&row), "核对署名");
    for cause in [
        CandidateEvidence::Compared(vec![(
            "Smith".into(),
            vec![Different(ComparedField::Year, "2020".into(), "2022".into())],
        )]),
        CandidateEvidence::Hints(vec![(
            "Smith".into(),
            CandidateHint::AdjacentYear(2020, 2021),
        )]),
    ] {
        row.evidence.candidates = Some(cause);
        assert_eq!(issue_label(&row), "年份不同");
        assert_eq!(row.status, "缺失条目");
    }
}
