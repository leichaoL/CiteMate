//! 人工复核进度与核查结论分开保存，比较和导出使用原始核查结果。
#[cfg(test)]
mod behavior;
mod changes;
mod checklist;
mod comparison;
mod evidence;
mod groups;
mod identity;
mod navigation;
mod progress;
mod reader;
#[cfg(test)]
mod recheck;
mod references;
use super::*;
use changes::ChangeFilter;
use citemate::zotero::Report;
pub(super) use comparison::compare_edit;
use std::collections::HashMap;

/// 是否需要按新设置重新核查，与复核进度使用同一套判断。
pub(super) fn same_settings(previous: &CheckOptions, current: &CheckOptions) -> bool {
    identity::Settings::from(previous) == identity::Settings::from(current)
}

#[derive(Clone, Default)]
struct Issue {
    row_index: usize,
    story: String,
    context: Option<progress::ContextKeys>,
    evidence: identity::Evidence,
    status: String,
    raw: String,
    location: String,
    reason: String,
    related: String,
    section: String,
    checked: bool,
}

#[derive(Default)]
struct Snapshot {
    options: Option<identity::Settings>,
    issues: Vec<Issue>,
}

impl Snapshot {
    fn new(result: &CheckResult, options: &CheckOptions) -> Self {
        let options = Some(identity::Settings::from(options));
        let issues = result
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.needs_review())
            .map(|(row_index, r)| Issue {
                row_index,
                story: if r.citation_id.is_some() {
                    r.story.clone()
                } else {
                    String::new()
                },
                context: r
                    .citation_id
                    .map(|id| progress::context(&result.citations[id - 1])),
                evidence: identity::Evidence::new(result, r),
                status: r.status.clone(),
                raw: if r.engine_kind() == Some(AuditKind::CslCitation) {
                    let cite = &result.citations[r.citation_id.unwrap() - 1];
                    let (start, end) = cite.span.unwrap();
                    cite.paragraph.text[start..end].to_owned()
                } else {
                    r.raw_text.clone()
                },
                location: r.location.clone(),
                section: r.section.clone(),
                reason: r.message.clone(),
                related: if r.candidates.is_empty() {
                    r.reference_text.clone()
                } else {
                    r.candidates.replace(" | #", "\n#")
                },
                checked: false,
            })
            .collect();
        Self { options, issues }
    }
}

impl Issue {
    fn matches_query(&self, q: &str) -> bool {
        q.is_empty()
            || [
                &self.raw,
                &self.status,
                &self.location,
                &self.reason,
                &self.related,
            ]
            .iter()
            .any(|s| s.to_lowercase().contains(q))
    }

    fn uncited(&self) -> bool {
        self.evidence.kind == Some(AuditKind::Reference(ReferenceStatus::Uncited))
    }

    fn key(&self) -> (&identity::Evidence, &str, &str) {
        (&self.evidence, &self.raw, &self.section)
    }
}

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Tab {
    #[default]
    Issues,
    Links,
    Format,
    References,
    Changes,
}

impl Tab {
    fn includes(self, group: &groups::Group) -> bool {
        self == Self::Issues || group.format == (self == Self::Format)
    }

    fn grouped(self) -> bool {
        matches!(self, Self::Issues | Self::Links | Self::Format)
    }
}

#[derive(Default)]
pub(super) struct Desk {
    library_filter: zotero::Filter,
    source: PathBuf,
    journal: String,
    now: Snapshot,
    progress: Option<progress::Store>,
    pub(super) progress_error: Option<String>,
    groups: Vec<groups::Group>,
    previous: Option<Snapshot>,
    unchanged: Vec<bool>,
    resolved: Vec<usize>,
    pub(super) open: bool,
    pub(super) margin: bool,
    pub(super) full_text: bool,
    pub(super) reader: reader::Reader,
    reference_dialog: Option<references::Dialog>,
    version: Option<crate::job::DocumentVersion>,
    pub(super) reading: u8,
    pub(super) word: word::Bridge,
    tab: Tab,
    pub(super) query: String,
    pub(super) filter: DetailFilter,
    pub(super) category: Option<RowCategory>,
    pending: bool,
    selected: usize,
    point: usize,
    reveal: bool,
    undo: Vec<navigation::Change>,
    return_to: Option<navigation::Position>,
    change_filter: ChangeFilter,
    list_key: Option<(Tab, ChangeFilter, bool, String)>,
    visible: Vec<(usize, String)>,
}

impl Desk {
    pub(super) fn reset_library_filter(&mut self) {
        self.library_filter = zotero::Filter::All;
        self.invalidate_reference_list();
    }

    pub(super) fn library_bar(&mut self, ui: &mut egui::Ui, page: &mut ResultPage) {
        let viewing = self.open && self.tab == Tab::References;
        match page
            .zotero
            .bar(ui, &page.document, viewing.then_some(self.library_filter))
        {
            Some(zotero::Action::Show(filter)) => {
                if !viewing {
                    self.show_references(&page.document.result);
                }
                self.library_filter = filter;
                self.invalidate_reference_list();
                self.reveal = true;
            }
            Some(zotero::Action::Refresh) => self.reset_library_filter(),
            None => {}
        }
    }

    pub(super) fn invalidate_reference_list(&mut self) {
        self.list_key = None;
    }

    #[cfg(test)]
    pub(super) fn update(&mut self, doc: &CheckedDocument) {
        self.update_review(doc, doc.result.missing_citations(), None);
    }

    pub(super) fn update_review(
        &mut self,
        doc: &CheckedDocument,
        suspects: Vec<citemate::MissingCitation>,
        prefs: Option<&Path>,
    ) {
        self.word = Default::default();
        self.reference_dialog = None;
        self.reset_library_filter();
        let new = Snapshot::new(&doc.result, &doc.options);
        let same = self.source == doc.input && self.now.options == new.options;
        let resume = (same && self.open && self.tab.grouped() && !self.full_text)
            .then(|| self.review_order());
        self.groups = groups::collect(&doc.result);
        self.full_text = false;
        self.reader
            .update(suspects, same && self.version == Some(doc.version));
        self.version = Some(doc.version);
        let old = std::mem::replace(&mut self.now, new);
        self.source = doc.input.clone();
        self.journal = if doc
            .result
            .bibliography
            .iter()
            .any(|b| b.suggestion.is_some())
        {
            doc.options.csl.label().to_owned()
        } else {
            String::new()
        };
        self.open = true;
        if !same {
            self.margin = false;
        }
        if resume.is_none() {
            self.tab = Tab::Issues;
            self.pending = false;
            self.query.clear();
        }
        self.reveal = true;
        self.selected = 0;
        self.category = None;
        let matches = self.compare(same.then_some(old));
        self.load_progress(prefs, same);
        if let Some(order) = resume {
            self.resume_review(&order, &matches);
        }
    }

    fn compare(&mut self, old: Option<Snapshot>) -> Vec<Option<usize>> {
        self.undo.clear();
        self.return_to = None;
        self.list_key = None;
        self.point = 0;
        self.change_filter = ChangeFilter::All;
        self.previous = old;
        self.unchanged = vec![false; self.now.issues.len()];
        self.resolved.clear();
        let Some(prev) = &self.previous else {
            return vec![];
        };
        let matches = progress::corresponding(&prev.issues, &self.now.issues);
        let mut seen = vec![false; prev.issues.len()];
        for (i, prior) in matches.iter().enumerate() {
            if let Some(j) = *prior {
                seen[j] = true;
                self.unchanged[i] = true;
                self.now.issues[i].checked = prev.issues[j].checked;
            }
        }
        // 无法定位具体一处时，仅按问题数量对比，不转移标记和焦点。
        let mut by_key = HashMap::new();
        for (i, r) in prev.issues.iter().enumerate().rev() {
            if !seen[i] {
                by_key.entry(r.key()).or_insert_with(Vec::new).push(i);
            }
        }
        for (i, row) in self.now.issues.iter().enumerate() {
            if self.unchanged[i] {
                continue;
            }
            if let Some(j) = by_key.get_mut(&row.key()).and_then(Vec::pop) {
                seen[j] = true;
                self.unchanged[i] = true;
            }
        }
        self.resolved.extend((0..seen.len()).filter(|&i| !seen[i]));
        matches
    }

    pub(super) fn overview(
        &mut self,
        ui: &mut egui::Ui,
        stats: citemate::SummaryStats,
        res: &CheckResult,
    ) {
        if !self.tab.grouped() || self.full_text {
            return;
        }
        let p = palette(ui);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.;
            ui.colored_label(p.text_dim, "全稿");
            for (name, state, count, total) in [
                ("引文", "已匹配", stats.matched, stats.total_citations),
                ("文献", "已引用", stats.cited, stats.total_references),
            ] {
                if total == 0 {
                    ui.colored_label(p.status_ink(p.warning), format!("未识别到{name}"));
                } else {
                    ui.strong(format!("{name}{state} {count} / {total}"));
                }
            }
            if self.reader.shortcut(ui, res, (self.version, &self.now.options)) {
                self.full_text = true;
            }
            if self.reader.correction_notice(ui) {
                self.full_text = true;
            }
            let data=&self.reader.editor.data;
            if data.references.saved.is_some() && data.applied.is_empty() && data.pending.is_empty() && !data.paused
                && ui.add(widgets::button("文末历史纠错")).on_hover_text("查看本稿自动沿用的文献纠错").clicked() {
                let first=(0..res.references.len()).find(|&i|data.references.changed(i)).unwrap();
                self.show_references(res);
                self.selected=first;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(summary) = self.change_summary() {
                    let show = ui.add(widgets::button("查看变化")).clicked();
                    if self.now.issues.is_empty() && self.resolved.is_empty() {
                        ui.label("两次问题清单均为空");
                    } else {
                        ui.add(egui::Label::new(summary).wrap())
                            .on_hover_text("按复核记录逐条对比。同一组可含多条记录，改写或删除也会让记录不再出现。");
                        let caption = ui.painter().layout_no_wrap(
                            "复核记录".into(),
                            egui::TextStyle::Body.resolve(ui.style()),
                            p.text_dim,
                        );
                        if caption.size().x <= ui.available_width() {
                            ui.label(caption);
                        }
                    }
                    if show {
                        self.select_tab(Tab::Changes);
                    }
                } else {
                    ui.colored_label(p.text_dim, "在 Word 保存修改后，按 F5 复查");
                }
            });
        });
    }

    pub(super) fn empty_checklist(&self) -> bool {
        self.open && !self.full_text && self.tab == Tab::Issues && self.groups.is_empty()
    }

    pub(super) fn find_in_text(&mut self, query: String) {
        self.reader.find(query);
    }

    pub(super) fn show_missing_doi(&mut self) {
        self.reset_library_filter();
        self.select_tab(Tab::References);
        self.query = "待补 DOI".into();
    }

    pub(super) fn show_references(&mut self, result: &CheckResult) {
        self.reset_library_filter();
        let mut selected = 0;
        if self.open && self.tab.grouped() && self.selected < self.groups.len() {
            let ids = self.current();
            let rows = ids
                .iter()
                .map(|&i| &result.rows[self.now.issues[i].row_index]);
            if let Some(id) = rows
                .filter_map(|r| {
                    r.single_reference_id().or_else(|| {
                        result
                            .citations
                            .get(r.citation_id? - 1)?
                            .candidate_reference_ids
                            .first()
                            .copied()
                    })
                })
                .next()
            {
                selected = id - 1;
            }
        }
        self.select_tab(Tab::References);
        self.query.clear();
        self.selected = selected;
    }

    pub(super) fn buttons(
        &mut self,
        ui: &mut egui::Ui,
        icons: &mut IconCache,
        result: &CheckResult,
        cache: &mut ResultViewCache,
    ) {
        let filters = [
            ("全部明细", DetailFilter::All),
            ("需关注", DetailFilter::NeedsAttention),
            ("已匹配", DetailFilter::Matched),
            ("待确认", DetailFilter::Pending),
            ("缺失条目", DetailFilter::Missing),
            ("未引用", DetailFilter::Uncited),
            ("提示", DetailFilter::Tips),
        ];
        let p = palette(ui);
        let links = self.groups.iter().filter(|g| !g.format).count();
        let types = [
            (Tab::Issues, format!("全部问题　{} 组", self.groups.len())),
            (Tab::Links, format!("对应问题　{links} 组")),
            (
                Tab::Format,
                format!("格式问题　{} 组", self.groups.len() - links),
            ),
            (
                Tab::References,
                if self.journal.is_empty() {
                    "文献与引用"
                } else {
                    "文献写法与引用"
                }
                .into(),
            ),
            (Tab::Changes, "修改对比".into()),
        ];
        let current = if self.open {
            types
                .iter()
                .find(|(tab, _)| *tab == self.tab)
                .unwrap()
                .1
                .as_str()
        } else {
            filters.iter().find(|(_, f)| *f == self.filter).unwrap().0
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.;
            ui.spacing_mut().interact_size.y = widgets::CONTROL_HEIGHT;
            if self.open && self.tab.grouped() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.;
                    let surface = ui.painter().add(egui::Shape::Noop);
                    let mut tabs = [egui::Rect::NOTHING; 3];
                    let mut selected = if self.full_text {
                        2
                    } else {
                        usize::from(self.margin)
                    };
                    for (index, (label, icon)) in [
                        ("问题清单", IconId::List),
                        ("原文旁注", IconId::Panel),
                        ("全文查漏", IconId::Search),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let active = selected == index;
                        let color = if active { p.accent } else { p.icon };
                        let image = icons.image(ui, icon, 18., color);
                        let tab = glass::segment(ui, image, label, active);
                        tabs[index] = tab.rect;
                        if tab.clicked() && !active {
                            selected = index;
                            self.full_text = index == 2;
                            if !self.full_text {
                                self.margin = index == 1;
                                self.reveal = true;
                            }
                        }
                    }
                    ui.painter()
                        .set(surface, glass::indicator(ui, tabs, selected));
                });
            }
            if self.full_text {
                self.reader.controls(ui, result);
                return;
            }
            if self.return_to.is_some() && ui.add(widgets::button("返回问题")).clicked() {
                self.return_to_group();
                return;
            }
            widgets::combo("review_scope", "复核视图与筛选")
                .height(
                    (ui.ctx().content_rect().bottom() - ui.cursor().top() - 66.).clamp(120., 464.),
                )
                .selected_text(current)
                .width(154.)
                .show_ui(ui, |ui| {
                    for (tab, label) in &types {
                        if *tab == Tab::Changes && self.previous.is_none() {
                            continue;
                        }
                        if ui
                            .add(widgets::menu_choice(label, self.open && self.tab == *tab))
                            .clicked()
                        {
                            self.select_tab(*tab);
                            ui.close();
                        }
                    }

                    ui.separator();
                    for (label, filter) in filters {
                        let n =
                            cache.filter_count(&result.rows, filter, &self.query, self.category);
                        if ui
                            .add(widgets::menu_choice(
                                format!("{label}　{n}"),
                                !self.open && self.filter == filter,
                            ))
                            .clicked()
                        {
                            self.remember_group();
                            self.open = false;
                            self.filter = filter;
                            ui.close();
                        }
                    }
                });
            if !self.journal.is_empty()
                && (!self.open || self.tab != Tab::References)
                && ui
                    .add(widgets::button("文献写法"))
                    .on_hover_text("逐条对照期刊写法与原文")
                    .clicked()
            {
                self.show_references(result);
            }
            if self.empty_checklist() {
                if !ui.add(widgets::button("查看全部明细")).clicked() {
                    return;
                }
                self.open = false;
                self.filter = DetailFilter::All;
                self.category = None;
                self.query.clear();
            }
            if !self.open {
                widgets::combo("category_filter", "核查类别")
                    .width(120.)
                    .selected_text(self.category.map_or("全部类别", RowCategory::label))
                    .show_ui(ui, |ui| {
                        widgets::select_value(ui, &mut self.category, None, "全部类别");
                        for category in [
                            RowCategory::Citation,
                            RowCategory::Reference,
                            RowCategory::Diagnostic,
                        ] {
                            widgets::select_value(
                                ui,
                                &mut self.category,
                                Some(category),
                                category.label(),
                            );
                        }
                    });
            } else if self.tab != Tab::References {
                widgets::checkbox(ui, &mut self.pending, "只看待复核");
            }
            let width = ui.available_width().min(310.);
            ui.add_space(ui.available_width() - width);
            ui.add_sized(
                [width, widgets::CONTROL_HEIGHT],
                widgets::search_input(
                    &mut self.query,
                    "查找作者、年份或题名",
                    egui::Id::unique("audit_search"),
                ),
            )
            .accessible_name("查找作者、年份或题名");
        });
    }

    fn issue(&mut self, ui: &mut egui::Ui, res: &CheckResult, i: usize) {
        let current = i < self.now.issues.len();
        let row = if current {
            &self.now.issues[i]
        } else {
            &self.previous.as_ref().unwrap().issues[self.resolved[i - self.now.issues.len()]]
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(widgets::heading(&row.status, 18.));
            let source = if current {
                "本次核查"
            } else {
                "上次核查 · 只读"
            };
            ui.colored_label(palette(ui).text_dim, source);
        });
        if !row.section.is_empty() {
            ui.label(&row.section);
        }
        ui.separator();
        ui.label(if current { "原文" } else { "上次原文" });
        ui.label(&row.raw);
        ui.add_space(8.);
        ui.label("核查依据");
        ui.label(&row.reason);
        if !row.related.is_empty() {
            ui.separator();
            ui.label(&row.related);
        }
        if current {
            lookup::row(ui, res, &res.rows[row.row_index]);
        }
    }
    fn reference(
        &mut self,
        ui: &mut egui::Ui,
        res: &CheckResult,
        i: usize,
        choice: &mut editing::Choice,
        library: Option<&Report>,
    ) {
        let r = &res.references[i];
        let b = &res.bibliography[i];
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("第 {} 条　{} 次引用", b.id, r.used_by.len()));
            let refs = &self.reader.editor.data.references;
            let target = if r.paragraph_ids.len() > 1 && refs.style().is_some() {
                &refs.paragraphs(i)[0]
            } else {
                &b.raw
            };
            self.word.locate(ui, word::Target::text(target));
            self.reference_button(ui, res, i);
        });
        self.reference_notice(ui, i);
        comparison::original(ui, b);
        if let Some(report) = library {
            zotero::reference(ui, &report.references[i]);
        }
        comparison::suggestion(ui, b, &self.journal, choice);
        ui.add_space(5.);
        lookup::reference(ui, b);
        ui.separator();
        for (label, value) in [
            ("年份", &b.year),
            ("篇名", &b.title),
            ("刊名", &b.container),
            ("卷", &b.volume),
            ("期", &b.issue),
            ("页码", &b.pages),
            ("DOI", &b.doi),
        ] {
            if let Some(v) = value {
                ui.label(format!("{label}　{v}"));
            }
        }
        if !r.used_by.is_empty() {
            ui.separator();
        }
        for &id in &r.used_by {
            let c = &res.citations[id - 1];
            ui.label(&c.raw);
            ui.label(&c.paragraph.text);
            ui.horizontal(|ui| self.word.locate(ui, word::Target::citation(c)));
            ui.add_space(5.);
        }
    }

    fn reference_list(
        &self,
        res: &CheckResult,
        q: &str,
        library: Option<&Report>,
    ) -> Vec<(usize, String)> {
        let mut list = Vec::new();
        for (i, r) in res.references.iter().enumerate() {
            let row = library.map(|report| &report.references[i]);
            if row.is_some_and(|row| !self.library_filter.accepts(row)) {
                continue;
            }
            let b = &res.bibliography[i];
            let state = match &b.suggestion {
                _ if self.reader.editor.data.references.changed(i) => "历史纠错",
                Some(Err(_)) if b.missing_required_doi() => "待补 DOI",
                Some(Err(_)) => "待补充",
                Some(Ok(s)) if s.text == b.raw => "文字一致",
                Some(Ok(_)) => "有差异",
                None => "",
            };
            if q.is_empty()
                || state.to_lowercase().contains(q)
                || r.text.to_lowercase().contains(q)
                || r.location.contains(q)
                || row.is_some_and(|row| zotero::matches(row, q))
            {
                let hint = row.map(zotero::hint).unwrap_or_default();
                let prefix = if hint.is_empty() {
                    String::new()
                } else {
                    format!("{hint}　")
                };
                list.push((
                    i,
                    format!("{prefix}{} 次　{state}　{}", r.used_by.len(), r.text),
                ));
            }
        }
        list
    }

    fn filtered_list(&self, res: &CheckResult, q: &str, changes: bool) -> Vec<(usize, String)> {
        let mut list = Vec::new();
        if self.tab.grouped() {
            for (i, g) in self.groups.iter().enumerate() {
                if !self.tab.includes(g) {
                    continue;
                }
                let Some(first) = self.first_visible(g, q) else {
                    continue;
                };
                let r = &self.now.issues[first];
                let label = if g.format {
                    let count = g
                        .members
                        .iter()
                        .filter(|&&k| self.now.issues[k].checked)
                        .count();
                    let rule = res.rows[r.row_index].format_description();
                    format!("{} · {count}/{}　{rule}", r.status, g.members.len())
                } else {
                    let mut text = format!("{}　{}", checklist::problem(res, r), r.raw);
                    if let Some(context) = widgets::source_context(&r.section, &r.location) {
                        text.push_str(&format!("　{context}"));
                    }
                    if g.members.len() > 1 {
                        format!(
                            "候选对照 · {} 处正文与 1 条文献　{text}",
                            g.members.len() - 1
                        )
                    } else {
                        text
                    }
                };
                let mark = if g.members.iter().all(|&k| self.now.issues[k].checked) {
                    "已复核 · "
                } else {
                    ""
                };
                list.push((i, format!("{mark}{label}")));
            }
        } else if changes {
            list.extend(self.change_rows(q, self.pending));
        }

        list
    }

    fn empty_results(&mut self, ui: &mut egui::Ui, res: &CheckResult, q: &str, height: f32) {
        if self.empty_checklist() {
            let (title, detail) = if res.citations.is_empty() {
                let detail = if self.reader.notice().is_some() {
                    "可先核对上方查漏提示，再检查核查范围和引文格式。"
                } else {
                    "请检查核查范围和引文格式。"
                };
                ("未检测到正文引文", detail)
            } else {
                self.reader.notice().unwrap_or((
                    "未发现需核对的问题",
                    "可用“全文查漏”检查是否还有未识别的引文。",
                ))
            };
            widgets::empty_notice(ui, height, title, detail);
            return;
        }
        let has_changes = self.tab == Tab::Changes;
        if has_changes && self.now.issues.is_empty() && self.resolved.is_empty() {
            widgets::empty_notice(
                ui,
                height,
                "两次问题清单均为空",
                "可返回问题清单查看全稿统计。",
            );
            return;
        }
        // 有搜索词时，先区分零命中和“只看待复核”隐藏的命中。
        let hidden = if !self.pending {
            None
        } else if has_changes {
            self.change_rows(q, false).next().map(|(i, _)| i)
        } else {
            self.groups
                .iter()
                .filter(|g| self.tab.includes(g))
                .flat_map(|g| g.members.iter().copied())
                .find(|&i| self.now.issues[i].matches_query(q))
        };
        if let Some(first) = hidden {
            let title = if first >= self.now.issues.len() {
                "上次的记录已被隐藏"
            } else if !q.is_empty() {
                "符合搜索条件的问题已复核"
            } else {
                "当前范围已全部复核"
            };
            let detail = if has_changes {
                "“只看待复核”仅显示本次还需要复核的问题。"
            } else {
                "复核标记只记录进度，核查结果保持不变。"
            };
            widgets::empty_notice(ui, height, title, detail);
            if ui
                .vertical_centered(|ui| ui.add(widgets::button("取消待复核筛选")).clicked())
                .inner
            {
                self.pending = false;
            }
        } else if !q.is_empty() {
            widgets::empty_notice(
                ui,
                height,
                "没有符合条件的记录",
                "试试其他作者、年份或题名。",
            );
            if ui
                .vertical_centered(|ui| ui.add(widgets::button("清除搜索")).clicked())
                .inner
            {
                self.query.clear();
            }
        } else if has_changes {
            let title = match self.change_filter {
                ChangeFilter::Added => "本次没有新增问题",
                ChangeFilter::Kept => "两次核查没有相同的问题",
                ChangeFilter::Gone if self.previous.as_ref().unwrap().issues.is_empty() => {
                    "上次核查未发现问题"
                }
                ChangeFilter::Gone => "上次发现的问题仍然存在",
                ChangeFilter::All => unreachable!(),
            };
            widgets::empty_notice(ui, height, title, "选择“全部”查看两次核查的记录。");
        } else if self.tab == Tab::References {
            widgets::empty_notice(
                ui,
                height,
                "没有符合条件的记录",
                "请检查文献筛选条件或参考文献范围。",
            );
        } else {
            let title = if self.tab == Tab::Format {
                "没有格式问题"
            } else {
                "没有对应问题"
            };
            widgets::empty_notice(ui, height, title, "可切换到“全部问题”查看其他类别。");
        }
    }

    pub(super) fn content(
        &mut self,
        ui: &mut egui::Ui,
        res: &CheckResult,
        library: Option<&Report>,
    ) -> Option<editing::Item> {
        if self.full_text {
            ui.push_id((self.version, &self.now.options), |ui| {
                self.reader.show(ui, res, &mut self.word, self.reading)
            });
            return None;
        }
        let mut choice = editing::Choice::default();
        let changes = self.tab == Tab::Changes;
        if changes {
            self.change_controls(ui);
        }
        let q = self.query.trim().to_lowercase();

        let key = (self.tab, self.change_filter, self.pending, q.clone());
        if self.list_key.as_ref() != Some(&key) {
            self.visible = if self.tab == Tab::References {
                self.reference_list(res, &q, library)
            } else {
                self.filtered_list(res, &q, changes)
            };
            self.list_key = Some(key);
        }
        let list = std::mem::take(&mut self.visible);
        if !list.iter().any(|(id, _)| *id == self.selected) {
            self.selected = list.first().map_or(0, |p| p.0);
            self.point = 0;
            self.reveal = true;
        }
        if !list.is_empty() && self.tab.grouped() && self.groups[self.selected].format {
            let ids = &self.groups[self.selected].members;
            let hit = |&id: &usize| self.visible_issue(id, &q);
            if !ids.get(self.point).is_some_and(hit) {
                self.point = ids.iter().position(hit).unwrap();
            }
        }
        let height = (ui.available_height() - 58.).max(60.);
        ui.allocate_ui(egui::vec2(ui.available_width(), height), |ui| {
            ui.set_min_height(height);
            if list.is_empty() {
                self.empty_results(ui, res, &q, height);
            } else if self.tab.grouped() {
                if self.margin {
                    self.margin_view(ui, res, height, &mut choice, library);
                } else {
                    self.checklist(ui, res, &list, height, &mut choice, library);
                }
            } else {
                self.secondary_view(ui, res, &list, height, &mut choice, library);
            }
        });
        if choice.0.is_some() {
            ui.disable();
        }
        if !list.is_empty() || !self.undo.is_empty() || self.show_progress() {
            self.navigation(ui, &list);
        }
        self.visible = list;
        choice.0
    }

    fn secondary_view(
        &mut self,
        ui: &mut egui::Ui,
        res: &CheckResult,
        list: &[(usize, String)],
        height: f32,
        choice: &mut editing::Choice,
        library: Option<&Report>,
    ) {
        let sheet = glass::detail_fill(ui);
        ui.columns(2, |cols| {
            cols[0].spacing_mut().item_spacing.y = 2.;
            cols[0].style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            let mut scroll = egui::ScrollArea::vertical()
                .id_salt(("review_rows", self.tab as usize))
                .max_height(height);
            if std::mem::take(&mut self.reveal) {
                let index = list.iter().position(|(i, _)| *i == self.selected).unwrap();
                scroll = scroll.vertical_scroll_offset(
                    ((32. + cols[0].spacing().item_spacing.y) * index as f32 - height * 0.4)
                        .max(0.),
                );
            }
            scroll.show_rows(&mut cols[0], 32., list.len(), |ui, range| {
                let size = egui::vec2(ui.available_width(), 32.);
                let color = palette(ui).text;
                let current = self.selected;
                for (id, label) in &list[range] {
                    let (rect, response) = widgets::selectable_row(ui, size, *id == current, label);
                    let (left, content) = if self.tab == Tab::Changes {
                        self.change_badge(ui, rect, *id);
                        (88., label.split_once('　').unwrap().1)
                    } else {
                        (12., label.as_str())
                    };
                    let text = egui::WidgetText::from(
                        egui::RichText::new(content).family(egui::FontFamily::Proportional),
                    );
                    let galley = text.into_galley(
                        ui,
                        Some(egui::TextWrapMode::Truncate),
                        rect.width() - left - 12.,
                        egui::TextStyle::Button,
                    );
                    let pos = rect.left_center() + egui::vec2(left, -galley.size().y / 2.);
                    ui.painter().galley(pos, galley, color);
                    if response.on_hover_text(label).clicked() {
                        self.selected = *id;
                    }
                }
            });
            egui::Frame::new()
                .fill(sheet)
                .corner_radius(12.)
                .inner_margin(16.)
                .show(&mut cols[1], |ui| {
                    ui.set_width(ui.available_width());
                    let inside = height - 32.;
                    ui.set_height(inside);
                    self.reading_style(ui);
                    egui::ScrollArea::vertical()
                        .id_salt(("review_item", self.tab as usize, self.selected))
                        .max_height(inside)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if self.tab == Tab::References {
                                self.reference(ui, res, self.selected, choice, library);
                            } else {
                                self.issue(ui, res, self.selected);
                            }
                        });
                });
        });
    }
    fn reading_style(&self, ui: &mut egui::Ui) {
        if self.reading > 0 {
            ui.style_mut().text_styles.insert(
                egui::TextStyle::Body,
                egui::FontId::proportional(self.reading as f32),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn review_document(citations: &str, entry: &str, journal: &str) -> CheckedDocument {
        use std::{fs::File, io::Write};
        let path = std::env::temp_dir().join(format!(
            "desk-{}.docx",
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        let mut zip = zip::ZipWriter::new(File::create_new(&path).unwrap());
        zip.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        write!(zip, r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>{citations}</w:t></w:r></w:p><w:p><w:r><w:t>参考文献</w:t></w:r></w:p><w:p><w:r><w:t>{entry}</w:t></w:r></w:p></w:body></w:document>"#).unwrap();
        zip.finish().unwrap();
        let options = CheckOptions {
            csl: CslMode::parse(journal).unwrap(),
            format_references: true,
            ..Default::default()
        };
        let result = citemate::check_document(&path, &options).unwrap();
        CheckedDocument {
            options,
            input: path,
            result,
            version: crate::job::DocumentVersion::FIXTURE,
        }
    }

    #[test]
    fn both_views_mark_and_copy_only_the_selected_citation() {
        let doc = review_document(
            "如（林远和周宁, 2024；林远与周宁，2024；林远、周宁, 2024；林远等, 2024）。",
            "林远、周宁，2024：《甲》，《期刊》第2期。",
            "管理世界",
        );
        let result = &doc.result;
        let expected = "林远、周宁，2024";
        for mode in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            ctx.set_theme(mode);
            ctx.set_fonts(theme::configure_fonts(&ctx));
            apply_style(&ctx, mode);
            let mut d = Desk::default();
            d.update(&doc);
            d.select_tab(Tab::Format);
            for margin in [false, true] {
                d.margin = margin;
                for (original, before, after) in [
                    ("林远和周宁, 2024", "和, ", "、，"),
                    ("林远与周宁，2024", "与", "、"),
                    ("林远、周宁, 2024", ", ", "，"),
                ] {
                    d.query = original.split([',', '，']).next().unwrap().to_owned();
                    let out = click_text(&mut d, &ctx, result, "复制建议写法");
                    for (text, marks) in [(original, before), (expected, after)] {
                        assert!(
                            out.shapes.iter().any(|s| {
                                let egui::Shape::Text(t) = &s.shape else {
                                    return false;
                                };
                                let job = &t.galley.job;
                                job.text == text
                                    && job
                                        .sections
                                        .iter()
                                        .filter(|sec| !sec.format.underline.is_empty())
                                        .map(|sec| {
                                            &job.text[sec.byte_range.start.0..sec.byte_range.end.0]
                                        })
                                        .collect::<String>()
                                        == marks
                            }),
                            "{text} / {marks}"
                        );
                    }
                    assert!(out.platform_output.commands.iter().any(
                        |cmd| matches!(cmd, egui::OutputCommand::CopyText(s) if s == expected)
                    ));
                }
                d.query = "林远等".into();
                let out = render(&mut d, &ctx, result, vec![]);
                assert!(out.shapes.iter().any(|s|
                    matches!(&s.shape, egui::Shape::Text(t) if t.galley.job.text.contains("需人工复核") && t.galley.job.text.contains("省略作者"))));
                assert!(!out.shapes.iter().any(|s|
                    matches!(&s.shape, egui::Shape::Text(t) if t.galley.job.text == "复制建议写法")));
            }
        }
    }

    #[test]
    fn desk_shows_references_and_reuses_review_only_for_same_document() {
        let mut doc = review_document(
            "（张三，2021；李四，2020）",
            "张三，2021：《甲》，《期刊》第2期。",
            "金融研究",
        );
        let mut d = Desk::default();
        d.update(&doc);
        assert_eq!(doc.result.references[0].used_by.len(), 1);
        d.now.issues[0].checked = true;
        d.update(&doc);
        assert!(d.now.issues[0].checked && d.resolved.is_empty());
        assert!(d.open && d.tab == Tab::Issues);
        let all = d.filtered_list(&doc.result, "", false);
        assert_eq!(all.len(), d.groups.len());
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::configure_fonts(&ctx));
        apply_style(&ctx, egui::Theme::Light);
        let res = &doc.result;
        click_text(&mut d, &ctx, res, "文献写法");
        assert!(d.tab == Tab::References);
        let entry = res.bibliography[0]
            .suggestion
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap();
        // 带格式的复制会调用系统剪贴板。点击测试只检查内存中的纯文本命令。
        assert!(entry.italics.is_empty() && entry.bold.is_empty());
        let expected = &entry.text;
        assert_ne!(expected, &res.bibliography[0].raw);
        let copied = click_text(&mut d, &ctx, res, "复制建议写法");
        assert!(copied
            .platform_output
            .commands
            .iter()
            .any(|cmd| matches!(cmd,
            egui::OutputCommand::CopyText(s) if s == expected)));
        for (label, suffix) in [
            ("知网", "korder=TI&kw=%E7%94%B2"),
            ("谷歌学术", "q=%22%E7%94%B2%22"),
        ] {
            let clicked = click_text(&mut d, &ctx, res, label);
            assert!(
                clicked
                    .platform_output
                    .commands
                    .iter()
                    .any(|cmd| matches!(cmd,
                egui::OutputCommand::OpenUrl(u) if u.url.ends_with(suffix))),
                "{label}"
            );
        }
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let ctx = egui::Context::default();
            ctx.set_theme(theme);
            apply_style(&ctx, theme);
            ctx.set_fonts(theme::configure_fonts(&ctx));
            for tab in [
                Tab::References,
                Tab::Changes,
                Tab::Format,
                Tab::Links,
                Tab::Issues,
            ] {
                d.tab = tab;
                d.open = true;
                for (w, h) in [(920., 700.), (1080., 840.), (1366., 768.), (1920., 1080.)] {
                    for reading in [14, 16, 18] {
                        d.reading = reading;
                        let out = crate::gui::test_frame::ui(
                            ctx.clone(),
                            egui::RawInput {
                                screen_rect: Some(egui::Rect::from_min_size(
                                    egui::Pos2::ZERO,
                                    egui::vec2(w, h),
                                )),
                                ..Default::default()
                            },
                            |root| {
                                egui::CentralPanel::default().show(root, |ui| {
                                    let bounds = ui.max_rect();
                                    d.buttons(
                                        ui,
                                        &mut IconCache::default(),
                                        res,
                                        &mut ResultViewCache::from_result(res),
                                    );
                                    let controls = ui.min_rect();
                                    d.content(ui, &doc.result, None);
                                    assert!(
                                        bounds.expand(1.).contains_rect(ui.min_rect()),
                                        "{theme:?} tab {} reading {reading} controls {controls:?} content {:?} bounds {bounds:?}",
                                        tab as usize,
                                        ui.min_rect()
                                    );
                                });
                            },
                        );
                        assert!(!out.shapes.is_empty());
                    }
                }
            }
        }
        assert!(d.list_key.is_some());
        d.toggle(&[0]);
        assert!(d.list_key.is_none());
        d.restore();
        doc.input = PathBuf::from("新稿.docx");
        d.update(&doc);
        assert!(!d.now.issues[0].checked && d.previous.is_none());
    }
    fn render(
        d: &mut Desk,
        ctx: &egui::Context,
        res: &CheckResult,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        crate::gui::test_frame::ui(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(872., 520.),
                )),
                events,
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let bounds = ui.max_rect();
                    d.buttons(
                        ui,
                        &mut IconCache::default(),
                        res,
                        &mut ResultViewCache::from_result(res),
                    );
                    d.content(ui, res, None);
                    assert!(
                        bounds.expand(1.).contains_rect(ui.min_rect()),
                        "{bounds:?} {:?}",
                        ui.min_rect()
                    );
                });
            },
        )
    }

    fn label_center(out: &egui::FullOutput, label: &str) -> egui::Pos2 {
        out.shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("找不到 {label}"))
    }

    fn click_text(
        d: &mut Desk,
        ctx: &egui::Context,
        res: &CheckResult,
        label: &str,
    ) -> egui::FullOutput {
        let mut out = render(d, ctx, res, vec![]);
        let pos = label_center(&out, label);
        for pressed in [true, false] {
            out = render(
                d,
                ctx,
                res,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
        out
    }

    #[test]
    fn review_segments_hold_their_positions_when_switching() {
        let result = crate::gui::tests::test_result_with_rows(vec![]);
        let centers =
            |out: &egui::FullOutput| ["问题清单", "原文旁注"].map(|label| label_center(out, label));
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            ctx.set_theme(theme);
            apply_style(&ctx, theme);
            ctx.set_fonts(theme::configure_fonts(&ctx));
            let mut desk = Desk {
                open: true,
                ..Default::default()
            };
            let before = centers(&render(&mut desk, &ctx, &result, vec![]));
            for (label, margin) in [("原文旁注", true), ("问题清单", false)] {
                click_text(&mut desk, &ctx, &result, label);
                assert_eq!(desk.margin, margin);
                assert_eq!(centers(&render(&mut desk, &ctx, &result, vec![])), before);
            }
        }
    }

    #[test]
    fn switching_review_layout_keeps_selection_search_progress_and_undo() {
        let path = crate::gui::test_frame::journal_example().into_os_string();
        let options = CheckOptions {
            csl: CslMode::parse("金融研究").unwrap(),
            ..Default::default()
        };
        let result = citemate::check_document(Path::new(&path), &options).unwrap();
        let doc = CheckedDocument {
            input: path.into(),
            options,
            result,
            version: crate::job::DocumentVersion::FIXTURE,
        };
        let res = &doc.result;
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let mut d = Desk::default();
            d.update(&doc);
            let ctx = egui::Context::default();
            ctx.set_theme(theme);
            apply_style(&ctx, theme);
            ctx.set_fonts(theme::configure_fonts(&ctx));
            assert!(!d.margin && d.open);
            for size in [14, 16, 18] {
                d.reading = size;
                d.query = "年份不一致".into();
                d.pending = true;
                let frame = render(&mut d, &ctx, res, vec![]);
                let labels: Vec<_> = frame
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Text(t) => Some(t.galley.job.text.as_str()),
                        _ => None,
                    })
                    .collect();
                for title in ["问题", "正文引文", "文末文献或格式要求"] {
                    assert!(labels.contains(&title));
                }
                assert!(!labels
                    .iter()
                    .any(|t| *t == "位置" || t.contains("正文段落")));
                let before = d.current();
                assert!(!d.visible.is_empty());
                click_text(&mut d, &ctx, res, "原文旁注");
                assert!(d.margin && d.pending);
                assert_eq!(d.query, "年份不一致");
                assert_eq!(d.current(), before);
                let cid = before
                    .iter()
                    .find_map(|&id| res.rows[d.now.issues[id].row_index].citation_id)
                    .unwrap();
                let out = render(&mut d, &ctx, res, vec![]);
                let c = &res.citations[cid - 1];
                assert!(out.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.job.text==c.paragraph.text && t.galley.job.sections.iter().any(|sec| Some((sec.byte_range.start.0,sec.byte_range.end.0))==c.span && !sec.format.underline.is_empty()))));
                click_text(
                    &mut d,
                    &ctx,
                    res,
                    if before.len() > 1 {
                        "整组标为已复核"
                    } else {
                        "标为已复核"
                    },
                );
                assert!(before.iter().all(|&i| d.now.issues[i].checked));
                click_text(&mut d, &ctx, res, "问题清单");
                assert!(!d.margin);
                click_text(&mut d, &ctx, res, "撤销");
                assert_eq!(before, d.current());
                assert!(before.iter().all(|&i| !d.now.issues[i].checked));
                assert_eq!(res.stats().matched, 77);
            }
        }
    }

    fn row(s: &str, done: bool) -> Issue {
        Issue {
            raw: s.into(),
            checked: done,
            ..Default::default()
        }
    }
    #[test]
    fn rechecking_preserves_distinct_marks_on_repeated_issues() {
        let old = Snapshot {
            options: Some(identity::Settings::from(&CheckOptions::default())),
            issues: vec![row("重复", true), row("重复", false), row("已消失", false)],
        };
        let mut d = Desk {
            now: Snapshot {
                options: Some(identity::Settings::from(&CheckOptions::default())),
                issues: vec![row("重复", false), row("新增", false), row("重复", false)],
            },
            ..Default::default()
        };
        d.compare(Some(old));
        assert_eq!(d.unchanged, vec![true, false, true]);
        assert!(d.now.issues[0].checked && !d.now.issues[2].checked);
        assert_eq!(d.resolved, vec![2]);
        assert_eq!(d.change_summary().unwrap(), "新增 1　仍有 2　不再出现 1");
    }
}
