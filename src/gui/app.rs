//! GUI 状态、文件操作和后台核查任务。

mod keyboard;

use super::widgets::*;
use super::*;
use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

// CPAL 第 14 条和附录 B 要求每次启动时展示署名。选稿页直接用按钮下的留白。
fn startup_notice(ui: &mut egui::Ui, deadline: &mut Option<f64>, results: bool) {
    let now = ui.input(|i| i.time);
    let remaining = *deadline.get_or_insert(now + 6.) - now;
    if remaining <= 0. {
        return;
    }
    ui.ctx()
        .request_repaint_after(Duration::from_secs_f64(remaining));
    let bounds = ui.available_rect_before_wrap();
    let line = bounds.with_min_y(bounds.bottom() - 28.);
    if results {
        ui.set_max_height(bounds.height() - line.height());
    }
    let mut footer = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("citeproc-credit")
            .max_rect(line)
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    const URL: &str = "https://citationstyles.org/";
    let credit = format!(
        "(c) Frank Bennett   ·   citeproc-js implements the Citation Style Language   ·   {URL}"
    );
    footer.hyperlink_to(egui::RichText::new(credit).size(14.), URL);
}

impl ReferenceCheckerApp {
    pub(super) fn paint_backdrop(&self, root: &mut egui::Ui) {
        let picture = self.display.background_image;
        if let Some(optics) = self
            .optics
            .as_ref()
            .filter(|_| picture || glass::enabled(root.ctx()))
        {
            let background = if !picture {
                glass::Background::Plain
            } else if self.session.screen == AppScreen::Setup
                && self.session.path.is_empty()
                && !self.app_settings
                && !self.settings_open
            {
                glass::Background::Home(self.display.background_palette)
            } else {
                glass::Background::Reading(self.display.background_palette)
            };
            optics.prepare(root, self.display.transparency, background);
        } else {
            glass::paint_window(root.ctx(), self.display.transparency);
        }
        glass::window_rim(root);
    }

    pub(super) fn poll_tasks(&mut self, context: &egui::Context) {
        self.poll_job();
        self.poll_edits();
        self.export.poll();
        if self.checking() || self.edits.busy() || self.export.running() {
            context.request_repaint_after(Duration::from_millis(80));
        }
    }

    pub(super) fn sync_display(&mut self, root: &mut egui::Ui, theme: egui::Theme) {
        let context = root.ctx();
        let changed = glass::set_effects(context, self.display.paint_opaque(), self.display.blur);
        if changed || theme != self.display.active_theme {
            self.display.active_theme = theme;
            apply_style(context, theme);
            root.set_style(context.global_style());
        }
    }

    pub(super) fn draw_page(&mut self, ui: &mut egui::Ui) -> Option<ResultViewMetrics> {
        if self.app_settings {
            self.draw_preferences(ui);
            self.submit_correction();
            return None;
        }
        if self.page_blocked() {
            ui.disable();
        }
        if self.session.screen == AppScreen::Setup || self.auto_started {
            startup_notice(
                ui,
                &mut self.startup_notice_until,
                self.session.screen == AppScreen::Results,
            );
        }
        match self.session.screen {
            AppScreen::Setup => {
                self.draw_setup_view(ui);
                None
            }
            AppScreen::Results => {
                if self.checking() {
                    ui.disable();
                }
                let metrics = self.draw_results_view(ui);
                self.submit_correction();
                metrics
            }
        }
    }

    pub(super) fn draw_dialogs(&mut self, context: &egui::Context) {
        self.draw_library(context);
        #[cfg(windows)]
        self.updates.show(context);
        if !self.app_settings && self.session.screen == AppScreen::Results {
            self.edit_dialog(context);
            self.export_dialog(context);
            if self.desk.correcting_reference() {
                let doc = &self.session.result.as_ref().unwrap().document;
                self.desk.draw_reference_dialog(context, &doc.result);
                self.submit_correction();
            }
        }

        // 帮助弹窗
        if self.show_help {
            draw_help_modal(context, &mut self.show_help, &mut self.icon_cache);
        }
        if self.about.as_mut().is_some_and(|about| about.show(context)) {
            self.about = None;
        }
    }

    pub(super) fn page_blocked(&self) -> bool {
        // 读屏操作可直接触发底层按钮，遮罩本身只挡住鼠标。
        self.show_help
            || self.about.is_some()
            || self.desk.correcting_reference()
            || self.style_picker.is_some()
            || self.edits.busy()
            || self.edits.modal()
            || self.export.is_open()
    }

    pub(super) fn checking(&self) -> bool {
        self.session.receiver.is_some()
    }

    pub(super) fn set_document_path(&mut self, path: PathBuf) {
        if Path::new(&self.session.path) != path {
            self.edits = Default::default();
            self.desk = Default::default();
            if !self.session.path.is_empty() {
                self.form.reference_heading.clear();
                self.form.reference_end_heading.clear();
            }
            self.export = Default::default();
        }
        self.session.select(&path);
    }

    pub(super) fn select_document(&mut self) {
        let mut dialog = rfd::FileDialog::new().add_filter("Word 文稿", &["docx"]);
        if let Some(parent) = Path::new(&self.session.path)
            .parent()
            .filter(|path| path.is_dir())
        {
            dialog = dialog.set_directory(parent);
        }
        if let Some(path) = dialog.pick_file() {
            self.set_document_path(path);
        }
    }

    pub(super) fn check_options(&self) -> CheckOptions {
        self.form.options(&self.append_doi_for)
    }

    pub(super) fn start_check(&mut self) {
        let edits = self.correction_store.current();
        self.session.start(self.check_options(), edits);
    }

    pub(super) fn refresh_reference_suggestions(&mut self) {
        let Some(page) = &mut self.session.result else {
            return;
        };
        let Some(key) = settings::doi_key(&page.document.options.csl) else {
            return;
        };
        let append = self.append_doi_for.contains(&key);
        if page.document.options.append_optional_doi != append {
            let doc = Arc::make_mut(&mut page.document);
            doc.options.append_optional_doi = append;
            doc.result.set_optional_doi(append);
            self.desk.invalidate_reference_list();
        }
    }

    pub(super) fn poll_job(&mut self) {
        while let Some(receiver) = self.session.receiver.as_ref() {
            let message = match receiver.try_recv() {
                Ok(message) => message,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    JobMessage::Failed(anyhow::anyhow!("核查任务意外结束。"))
                }
            };
            match message {
                JobMessage::Checked(document, review) => {
                    let editing = self.desk.reader.editor.running;
                    if editing {
                        let editor = &mut self.desk.reader.editor;
                        if !editor.undoing
                            && !review.corrections.paused
                            && review.corrections.edits.iter().enumerate().any(|(i, e)| {
                                !editor.data.edits.contains(e)
                                    && review.corrections.local(i).is_none()
                            })
                        {
                            editor.fail(anyhow::anyhow!(
                                "选区与当前核查条件冲突，请确认引文范围，或改用自动识别后重试。"
                            ));
                            continue;
                        }
                        if let Err(error) = self
                            .correction_store
                            .save(self.preference_path.as_deref(), &review.corrections)
                        {
                            self.desk.reader.editor.fail(error);
                            continue;
                        }
                    }
                    self.remember_document(&document.input);
                    let full_text = self.desk.full_text;
                    let reference = self.desk.reader.editor.reference;
                    let screen = self.session.screen;
                    self.desk.update_review(&document, review.suspects);
                    self.desk
                        .reader
                        .finish(review.corrections, &document.result);
                    if editing {
                        self.desk.full_text = full_text;
                        if let Some(offset) = reference {
                            self.desk.focus_reference(offset, &document.result);
                        }
                    }
                    self.session.checked(document);
                    if editing {
                        self.session.screen = screen;
                    }
                }
                JobMessage::Highlighted(_) | JobMessage::Reported(_) => {
                    unreachable!("桌面核查无导出任务")
                }
                JobMessage::Completed(timing) => {
                    self.session.receiver = None;
                    self.perf.record_engine(timing);
                    if !self.app_settings {
                        self.refresh_reference_suggestions();
                    }
                }
                JobMessage::Failed(error) => {
                    if self.desk.reader.editor.running {
                        self.session.receiver = None;
                        self.desk.reader.editor.fail(error);
                    } else {
                        self.session.failed(error);
                    }
                }
            }
        }
    }

    /// 返回设置页：保留当前文稿、核查设置和结果，支持之后切回结果页。
    pub(super) fn return_to_setup(&mut self) {
        self.session.return_to_setup();
    }

    /// 从设置页切回当前核查结果。
    pub(super) fn return_to_results(&mut self) {
        if self.session.result.is_some() {
            self.session.screen = AppScreen::Results;
            self.refresh_reference_suggestions();
        }
    }

    /// 返回输入态并弹出文件对话框重选文稿。
    /// 结果页“重新选择文档”使用此入口。
    pub(super) fn reselect_document(&mut self) {
        self.select_document();
    }

    /// 按本次核查使用的选项重新读取稿件。
    pub(super) fn recheck(&mut self) {
        if let Some(page) = &self.session.result {
            self.apply_check_options(page.document.options.clone());
            self.return_to_setup();
            self.start_check();
        }
    }

    pub(super) fn apply_check_options(&mut self, options: CheckOptions) {
        self.form = options.into();
    }

    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        #[cfg(windows)]
        if self.updates.is_open() {
            return;
        }
        if self.show_help
            || self.about.is_some()
            || self.desk.correcting_reference()
            || self.settings_open
            || self.style_picker.is_some()
            || self.export.is_open()
            || egui::Popup::is_any_open(ctx)
            || ctx.text_edit_focused()
        {
            return;
        }
        let key = |mods, key| ctx.input_mut(|i| i.consume_key(mods, key));
        if self.app_settings {
            if key(Modifiers::NONE, Key::Escape) {
                self.close_preferences();
            }
            return;
        }
        if self.edits.busy() || self.edits.modal() {
            return;
        }
        if key(Modifiers::NONE, Key::F1) {
            self.show_help = true;
            return;
        }
        if self.checking() || self.export.running() {
            return;
        }
        if self.can_export() && key(Modifiers::CTRL, Key::S) {
            self.export.open();
            return;
        }
        if key(Modifiers::CTRL, Key::O) {
            self.select_document();
            return;
        }
        if self.session.screen == AppScreen::Setup {
            if key(Modifiers::CTRL, Key::Enter) && !self.session.path.trim().is_empty() {
                self.start_check();
            }
            return;
        }
        if key(Modifiers::NONE, Key::F5) || key(Modifiers::CTRL, Key::Enter) {
            self.recheck();
            return;
        }
        if key(Modifiers::CTRL, Key::F) {
            if self.desk.empty_checklist() {
                self.show_audit(DetailFilter::All, String::new());
            }
            ctx.memory_mut(|m| m.request_focus(egui::Id::unique("audit_search")));
        } else if !ctx.egui_wants_keyboard_input() && key(Modifiers::NONE, Key::Escape) {
            if self.desk.full_text && self.desk.reader.dismiss() {
                return;
            }
            if self.desk.full_text {
                self.desk.full_text = false;
            } else if self.desk.open {
                if !self.desk.return_to_group() {
                    self.show_audit(DetailFilter::NeedsAttention, String::new());
                }
            } else {
                self.return_to_setup();
            }
        }
    }

    pub(super) fn reset_settings(&mut self) {
        self.form = CheckForm::default();
    }
}

impl eframe::App for ReferenceCheckerApp {
    fn raw_input_hook(&mut self, context: &egui::Context, input: &mut egui::RawInput) {
        keyboard::editor_keys(context, input);
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.; 4]
    }

    fn logic(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_tasks(context);
    }

    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let context = &root.ctx().clone();
        let frame_start = self.perf.enabled().then(Instant::now);
        self.shortcuts(context);
        // 仅覆盖 Windows 的任务栏大图标。自绘标题栏独立使用首页文稿图标。
        #[cfg(windows)]
        if !self.taskbar_icon_set {
            self.taskbar_icon_set = super::set_taskbar_icon();
        }
        #[cfg(windows)]
        if let Some(window) = &mut self.window_blur {
            let amount = self.display.effective_blur();
            self.display.blur_error = window.update(amount).err().map(|e| e.to_string());
        }
        self.sync_display(root, resolved_theme(context));
        // WRC_AUTO_START：环境变量触发自动开始核查（便于批处理与无障碍测试）。
        if !self.auto_started
            && std::env::var("WRC_AUTO_START").ok().as_deref() == Some("1")
            && !self.checking()
            && self.session.result.is_none()
            && !self.session.path.trim().is_empty()
        {
            self.auto_started = true;
            self.start_check();
            context.request_repaint();
        }
        // 最小化时 Windows 会临时缩小客户区。继续接收任务结果，恢复后再布局。
        if context.input(|i| i.viewport().minimized == Some(true)) {
            return;
        }
        #[cfg(debug_assertions)]
        self.capture_preview(context);

        self.paint_backdrop(root);
        #[cfg(windows)]
        if let Some(caption) = &mut self.caption {
            caption.show(root, self.display.transparency);
        }
        let result_view_metrics = egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(root, |ui| self.draw_page(ui))
            .inner;
        self.draw_dialogs(context);

        if let Some(frame_start) = frame_start {
            let screen = match self.session.screen {
                AppScreen::Setup => "setup",
                AppScreen::Results => "results",
            };
            self.perf
                .record_frame(screen, frame_start, result_view_metrics);
        }
    }
}
