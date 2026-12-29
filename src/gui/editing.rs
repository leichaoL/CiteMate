//! 正文和文末共用替换预览、文档版本校验和撤销。普通核查不会进入写入流程。
mod batch;
mod files;
mod preview;
#[cfg(test)]
mod tests;
use super::*;
use anyhow::{ensure, Result};
use batch::Scope;
use citemate::{replace_docx, Replacement};
use preview::Request;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Item {
    Citation(usize),
    Reference(usize),
}

impl Item {
    fn edit(self, result: &CheckResult) -> Result<Replacement, String> {
        match self {
            Self::Citation(row) => Replacement::citation(result, &result.rows[row]),
            Self::Reference(id) => Replacement::reference(result, &result.bibliography[id - 1]),
        }
    }
}

#[derive(Default)]
pub(super) struct Choice(pub(super) Option<Item>);

impl Choice {
    pub(super) fn button(&mut self, ui: &mut egui::Ui, item: Item) {
        if ui
            .add_enabled(self.0.is_none(), widgets::button("替换此处"))
            .on_hover_text("查看改动和目标文件，确认后替换")
            .clicked()
        {
            self.0 = Some(item);
        }
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum TargetMode {
    #[default]
    Copy,
    Original,
}

impl TargetMode {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Copy => "修订副本",
            Self::Original => "直接修改原稿",
        }
    }

    fn confirm_button(self, ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
        if self == Self::Copy {
            return widgets::primary_action(ui, label, enabled);
        }
        let ink = ui.visuals().error_fg_color;
        let button = egui::Button::new(
            egui::RichText::new(label)
                .text_style(egui::TextStyle::Button)
                .color(ink),
        )
        .stroke(egui::Stroke::new(1.0_f32, ink))
        .min_size(egui::vec2(124., widgets::CONTROL_HEIGHT));
        ui.add_enabled(enabled, widgets::framed(button))
    }
}

struct Preview {
    target: PathBuf,
    mode: TargetMode,
    batch: bool,
    edits: Vec<Replacement>,
    selected: Vec<bool>,
    skipped: Vec<(Scope, String)>,
    scope: Scope,
}

struct Selection {
    edits: Vec<Replacement>,
    labels: Vec<String>,
    skipped: Vec<String>,
}

impl Preview {
    fn count(&self) -> usize {
        self.selected.iter().filter(|v| **v).count()
    }

    fn chosen(self) -> Selection {
        let mut skipped: Vec<_> = self.skipped.into_iter().map(|(_, reason)| reason).collect();
        let mut edits = Vec::new();
        let mut labels = Vec::new();
        // 预览里的序号在过滤前确定，同段同文也能逐处核对。
        for (i, (edit, selected)) in self.edits.into_iter().zip(self.selected).enumerate() {
            let mut label = format!("{}　{}　{}", edit.story, edit.paragraph_id, edit.original);
            if self.batch {
                label = format!("第 {} 处　{label}", i + 1);
            }
            if selected {
                edits.push(edit);
                labels.push(label);
            } else {
                skipped.push(format!("{label}　未勾选"));
            }
        }
        Selection {
            edits,
            labels,
            skipped,
        }
    }
}

struct Undo {
    path: PathBuf,
    before: Vec<u8>,
    after: Vec<u8>,
    mode: TargetMode,
}

#[derive(Default)]
struct Report {
    target: String,
    changed: Vec<String>,
    skipped: Vec<String>,
    failed: Vec<String>,
    backup: Option<PathBuf>,
}

impl Report {
    fn summary(&self) -> String {
        format!(
            "已替换 {} 处　跳过 {} 处　失败 {} 处",
            self.changed.len(),
            self.skipped.len(),
            self.failed.len()
        )
    }
}

struct Done {
    path: PathBuf,
    undo: Option<Undo>,
    restored: bool,
    report: Report,
}

#[derive(Default)]
pub(super) struct Session {
    original: Option<PathBuf>,
    copy: Option<PathBuf>,
    planned: Option<PathBuf>,
    undo: Option<Arc<Undo>>,
    preview: Option<Preview>,
    confirmation_frame: u64,
    preparing: Option<Receiver<Result<Preview>>>,
    notice: Option<String>,
    report: Option<Report>,
    show_report: bool,
    report_start: bool,
    confirm_undo: bool,
    task: Option<Receiver<Result<Done>>>,
}

fn copy_path(input: &Path) -> PathBuf {
    let stem = input.file_stem().unwrap().to_string_lossy();
    let mut path = input.with_file_name(format!("{stem}-修订副本.docx"));
    let mut n = 2;
    while path.exists() {
        path = input.with_file_name(format!("{stem}-修订副本 ({n}).docx"));
        n += 1;
    }
    path
}

fn apply(doc: &CheckedDocument, preview: Preview) -> Result<Done> {
    apply_with_check(doc, preview, word::before_save)
}

fn apply_with_check(
    doc: &CheckedDocument,
    preview: Preview,
    check_word: impl FnOnce(&CheckedDocument, &Path) -> Result<()>,
) -> Result<Done> {
    ensure!(preview.hidden_count() == 0, "请返回全部项目核对已选内容。");
    let mode = preview.mode;
    let target = preview.target.clone();
    let Selection {
        edits,
        labels,
        skipped,
    } = preview.chosen();
    let mut report = Report {
        skipped,
        ..Report::default()
    };
    let mut undo = None;
    let attempt = || -> Result<()> {
        ensure!(!edits.is_empty(), "请先勾选要替换的项目。");
        let before = files::checked_bytes(doc)?;
        let replacement = replace_docx(&before, doc.options.revision_view, &edits)?;
        for ((e, label), outcome) in edits.iter().zip(&labels).zip(replacement.outcomes) {
            match outcome {
                Ok(()) => report
                    .changed
                    .push(format!("{label} → {}", e.suggested.text)),
                Err(reason) => report.skipped.push(format!("{label}　{reason}")),
            }
        }
        if report.changed.is_empty() {
            return Ok(());
        }
        let after = replacement.bytes;
        check_word(doc, &target)?;
        report.backup = files::save(doc, &target, &before, &after, mode == TargetMode::Original)?;
        undo = Some(Undo {
            path: target.clone(),
            before,
            after,
            mode,
        });
        Ok(())
    };
    if let Err(error) = attempt() {
        let failed = if report.changed.is_empty() {
            labels
        } else {
            std::mem::take(&mut report.changed)
        };
        report.failed = failed
            .into_iter()
            .map(|name| format!("{name}　{error:#}"))
            .collect();
    }
    Ok(Done {
        path: target,
        undo,
        restored: false,
        report,
    })
}

fn restore(doc: &CheckedDocument, undo: &Undo) -> Result<Done> {
    restore_with_check(doc, undo, word::before_save)
}

fn restore_with_check(
    doc: &CheckedDocument,
    undo: &Undo,
    check_word: impl FnOnce(&CheckedDocument, &Path) -> Result<()>,
) -> Result<Done> {
    ensure!(undo.path == doc.input, "请选择上次修改的文稿。");
    check_word(doc, &doc.input)?;
    let backup = files::save(
        doc,
        &doc.input,
        &undo.after,
        &undo.before,
        undo.mode == TargetMode::Original,
    )?;
    Ok(Done {
        path: doc.input.clone(),
        undo: None,
        restored: true,
        report: Report {
            backup,
            ..Report::default()
        },
    })
}

impl Session {
    pub(super) fn preview_one(
        &mut self,
        ctx: &egui::Context,
        mode: TargetMode,
        doc: &Arc<CheckedDocument>,
        item: Item,
    ) {
        self.start_preview(ctx, mode, doc, Request::Single(item));
        ctx.request_repaint();
    }

    pub(super) fn busy(&self) -> bool {
        self.task.is_some()
    }
    pub(super) fn modal(&self) -> bool {
        self.preparing.is_some() || self.preview.is_some() || self.show_report || self.confirm_undo
    }

    fn can_undo(&self, file: &Path, mode: TargetMode) -> bool {
        self.undo
            .as_ref()
            .is_some_and(|u| u.path == file && u.mode == mode)
    }

    fn launch(
        &mut self,
        ctx: &egui::Context,
        operation: impl FnOnce() -> Result<Done> + Send + 'static,
    ) {
        let ctx = ctx.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.task = Some(rx);
        self.notice = None;
        self.report = None;
        std::thread::spawn(move || {
            let _ = tx.send(operation());
            ctx.request_repaint();
        });
    }

    fn target(&mut self, input: &Path, mode: TargetMode) -> PathBuf {
        if mode == TargetMode::Original || self.copy.as_deref() == Some(input) {
            input.to_owned()
        } else {
            self.planned.get_or_insert_with(|| copy_path(input)).clone()
        }
    }

    fn show_preview(&mut self, ctx: &egui::Context, doc: &Arc<CheckedDocument>) {
        if self.preparing.is_some() {
            self.poll_preview(ctx);
            return;
        }
        let Some(p) = &mut self.preview else { return };
        let mut cancel = false;
        let mut confirm = false;
        let modal = widgets::dialog(ctx, "edit_preview", |ui| {
            ui.set_width((ui.ctx().content_rect().width() - 128.).min(760.));
            ui.horizontal_wrapped(|ui| {
                widgets::dialog_title(
                    ui,
                    if p.batch {
                        "批量替换"
                    } else {
                        "确认替换"
                    },
                );
                if p.batch || p.edits[0].span.is_none() {
                    let label =
                        settings::DoiSummary::new(doc).label(doc.options.append_optional_doi);
                    if !label.is_empty() {
                        ui.small(format!("文末 DOI · {label}"))
                            .on_hover_text("在「应用设置 → 文稿修改」中调整");
                    }
                }
            });
            ui.label(format!("{}　{}", p.mode.label(), p.target.display()));
            if p.mode == TargetMode::Original {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    "确认后将更新这份原稿，并在同一目录保留修改前的备份。",
                );
            }
            let colors = palette(ui);
            if p.batch {
                p.batch_controls(ui);
            } else if p.edits[0].review.is_empty() {
                ui.colored_label(colors.status_ink(colors.success), "纯格式调整");
            }
            ui.separator();
            let limit = ctx.content_rect().height() * if p.batch { 0.40 } else { 0.46 };
            widgets::dialog_scroll(ui, limit)
                .id_salt(("edit_items", &p.target, p.batch, p.scope))
                .auto_shrink([false, !p.batch])
                .show(ui, |ui| {
                    for (i, (edit, checked)) in p.edits.iter().zip(&mut p.selected).enumerate() {
                        if !p.scope.includes(Scope::of(edit)) {
                            continue;
                        }
                        ui.push_id(i, |ui| {
                            if p.batch && edit.review.is_empty() {
                                widgets::checkbox(
                                    ui,
                                    checked,
                                    &format!("第 {} 处 · 纯格式调整", i + 1),
                                );
                            }
                            review::compare_edit(ui, edit);
                            if !edit.review.is_empty() {
                                ui.colored_label(
                                    colors.status_ink(colors.warning),
                                    format!("需逐条确认　{}", edit.review.join("。")),
                                );
                                let label = if p.batch {
                                    format!("已核对上述变化，允许替换第 {} 处", i + 1)
                                } else {
                                    "已核对上述变化，允许替换此处".into()
                                };
                                widgets::checkbox(ui, checked, &label);
                            }
                            if p.batch {
                                ui.separator();
                            }
                        });
                    }
                    if !p.edits.iter().any(|e| p.scope.includes(Scope::of(e))) {
                        ui.label("当前范围没有可替换的建议。");
                    }
                    if p.skipped.iter().any(|(kind, _)| p.scope.includes(*kind)) {
                        let heading = egui::RichText::new("不可替换 · 查看原因")
                            .color(colors.status_ink(colors.error));
                        ui.collapsing(heading, |ui| {
                            for (kind, item) in &p.skipped {
                                if p.scope.includes(*kind) {
                                    ui.label(item);
                                }
                            }
                        });
                    }
                });
            ui.separator();
            widgets::dialog_footer(ui, |ui| {
                let action = if p.mode == TargetMode::Original {
                    "确认修改原稿"
                } else {
                    "确认替换"
                };
                let count = p.count();
                let hidden = p.hidden_count();
                // 只接收本次预览、当前范围和这组勾选上的确认。等量换项也要重新核对。
                ui.push_id((self.confirmation_frame, p.scope, &p.selected), |ui| {
                    confirm = p
                        .mode
                        .confirm_button(
                            ui,
                            &format!("{action} {count} 处"),
                            count > 0 && hidden == 0,
                        )
                        .clicked();
                });
                cancel = ui.add(widgets::button("取消")).clicked();
                if p.batch {
                    p.selection_summary(ui, count, hidden);
                }
            });
        });
        if cancel || modal.should_close() {
            self.preview = None;
        } else if confirm {
            let p = self.preview.take().unwrap();
            let doc = Arc::clone(doc);
            self.launch(ctx, move || apply(&doc, p));
        }
    }

    fn show_details(&mut self, ctx: &egui::Context) {
        if !self.show_report {
            return;
        }
        let report = self.report.as_ref().unwrap();
        let modal = widgets::dialog(ctx, "edit_report", |ui| {
            ui.set_width((ui.ctx().content_rect().width() - 128.).min(740.));
            let close = widgets::read_only_title(ui, "修改明细");
            ui.label(self.notice.as_deref().unwrap());
            let mut scroll =
                egui::ScrollArea::vertical().max_height(ui.ctx().content_rect().height() * 0.5);
            if std::mem::take(&mut self.report_start) {
                scroll = scroll.vertical_scroll_offset(0.);
            }
            scroll.show(ui, |ui| {
                ui.label(&report.target);
                if let Some(path) = &report.backup {
                    ui.label(format!("修改前备份　{}", path.display()));
                }
                for (label, items) in [
                    ("失败", &report.failed),
                    ("跳过", &report.skipped),
                    ("已替换", &report.changed),
                ] {
                    if !items.is_empty() {
                        ui.separator();
                        ui.label(widgets::heading(label, 16.));
                        for item in items {
                            ui.label(item);
                        }
                    }
                }
            });
            close
        });
        if modal.should_close() || modal.inner {
            self.show_report = false;
        }
    }

    fn show_undo(&mut self, ctx: &egui::Context, doc: &Arc<CheckedDocument>) {
        if !self.confirm_undo {
            return;
        }
        let undo = self.undo.as_ref().unwrap();
        let mut confirm = false;
        let response = widgets::dialog(ctx, "confirm_restore", |ui| {
            ui.set_width(530.);
            widgets::dialog_title(ui, "撤销上次替换");
            ui.label(format!("将恢复上次替换前的内容。\n{}", undo.path.display()));
            if undo.mode == TargetMode::Original {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    "将修改原稿，并保留撤销前的备份。",
                );
            }
            widgets::dialog_actions(ui, |ui| {
                ui.push_id(self.confirmation_frame, |ui| {
                    confirm = undo.mode.confirm_button(ui, "确认撤销", true).clicked();
                });
                ui.add(widgets::button("取消")).clicked()
            })
        });
        if response.should_close() || response.inner {
            self.confirm_undo = false;
        } else if confirm {
            self.confirm_undo = false;
            let doc = Arc::clone(doc);
            let undo = Arc::clone(undo);
            self.launch(ctx, move || restore(&doc, &undo));
        }
    }
}

impl ReferenceCheckerApp {
    pub(super) fn poll_edits(&mut self) {
        let Some(rx) = &self.edits.task else { return };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Err(anyhow::anyhow!("替换线程已结束，请核对文稿。"))
            }
        };
        self.edits.task = None;
        match result {
            Err(error) => self.edits.notice = Some(format!("未能修改　{error:#}")),
            Ok(mut done) => {
                let changed = done.undo.is_some() || done.restored;
                self.edits.notice = Some(if done.restored {
                    "已撤销上次替换。".into()
                } else {
                    done.report.summary()
                });
                let state = if changed { "已写入" } else { "未写入" };
                done.report.target = format!("目标文件（{state}）　{}", done.path.display());
                self.edits.report = Some(done.report);
                self.edits.report_start = true;
                if !changed {
                    return;
                }
                self.edits.undo = done.undo.map(Arc::new);
                if self.target_mode == TargetMode::Copy {
                    self.edits
                        .original
                        .get_or_insert_with(|| PathBuf::from(&self.session.path));
                    self.edits.copy = Some(done.path.clone());
                }
                self.session.path = done.path.display().to_string();
                self.recheck();
            }
        }
    }

    pub(super) fn close_preferences(&mut self) {
        self.correction_store.confirm_clear = false;
        self.app_settings = false;
        let target = match self.target_mode {
            TargetMode::Copy => &self.edits.copy,
            TargetMode::Original => &self.edits.original,
        };
        if let Some(path) = target
            .as_ref()
            .filter(|p| **p != Path::new(&self.session.path))
        {
            self.session.path = path.display().to_string();
            self.edits.notice = None;
            self.edits.report = None;
            if self.session.screen == AppScreen::Results {
                self.recheck();
            } else {
                self.session.result = None;
                self.session.preview = None;
            }
        }
        self.refresh_reference_suggestions();
    }

    pub(super) fn edit_bar(&mut self, ui: &mut egui::Ui) {
        let Some(page) = &self.session.result else {
            return;
        };
        let doc = &page.document;
        if !doc.options.format_references
            || matches!(doc.options.csl, CslMode::Off | CslMode::Recommend)
        {
            return;
        }
        let session = &mut self.edits;
        let file = &doc.input;
        let path = session.target(file, self.target_mode);
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let target_path = path.display().to_string();
        ui.horizontal(|ui| {
            if ui
                .add(widgets::button(self.target_mode.label()))
                .on_hover_text("更改文稿修改目标或文末 DOI 设置")
                .clicked()
            {
                self.app_settings = true;
                ui.disable();
            }
            let width = ui
                .painter()
                .layout_no_wrap(
                    name.clone(),
                    egui::TextStyle::Body.resolve(ui.style()),
                    palette(ui).text,
                )
                .size()
                .x;
            let max_width = if page.doi.missing > 0 { 210. } else { 315. };
            ui.add_sized(
                [width.ceil().min(max_width), widgets::CONTROL_HEIGHT],
                egui::Label::new(name).truncate(),
            )
            .on_hover_text(target_path);
            if ui.add(widgets::button("批量替换")).clicked() {
                session.start_preview(ui.ctx(), self.target_mode, doc, Request::Batch);
                ui.disable();
            }
            if page.doi.missing > 0
                && ui
                    .add(widgets::button(format!("待补 DOI · {}", page.doi.missing)))
                    .on_hover_text("查看期刊要求 DOI 但原文未识别到完整编号的文献")
                    .clicked()
            {
                self.desk.show_missing_doi();
            }
            if session.can_undo(file, self.target_mode)
                && ui.add(widgets::button("撤销上次替换")).clicked()
            {
                session.confirmation_frame = ui.ctx().cumulative_frame_nr();
                session.confirm_undo = true;
            }
            if session.busy() {
                widgets::progress_mark(ui, palette(ui).accent);
                ui.label("正在处理文稿…");
            }
        });
        // 同帧可能有多个读屏操作。切换目标或打开确认框后，后续建议留待下次选择。
        if self.app_settings || session.modal() {
            ui.disable();
        }
        if let Some(message) = &session.notice {
            if ui
                .horizontal_wrapped(|ui| {
                    ui.label(message);
                    if session.report.is_some() && ui.add(widgets::button("查看明细")).clicked()
                    {
                        session.show_report = true;
                        return false;
                    }
                    ui.add(widgets::button("关闭")).clicked()
                })
                .inner
            {
                session.notice = None;
            }
            if session.show_report {
                ui.disable();
            }
        }
    }

    #[cfg(debug_assertions)]
    pub(super) fn preview_batch(&mut self) {
        let doc = &self.session.result.as_ref().unwrap().document;
        let target = self.edits.target(&doc.input, self.target_mode);
        self.edits.preview = Some(Preview::batch(target, self.target_mode, doc).unwrap());
    }

    pub(super) fn edit_dialog(&mut self, ctx: &egui::Context) {
        let Some(page) = &self.session.result else {
            return;
        };
        let doc = &page.document;
        let session = &mut self.edits;
        session.show_preview(ctx, doc);
        session.show_details(ctx);
        session.show_undo(ctx, doc);
    }
}
