//! 仅在确认后从当前核查结果导出，失败时保留已完成的项目。
use super::*;
use crate::job::{version, Destination};
use citemate::{default_highlight_path, default_report_path, write_report, HighlightPalette};
use std::sync::mpsc::{self, TryRecvError};

#[derive(Default)]
pub(super) struct Panel {
    open: bool,
    folder: Option<PathBuf>,
    word: bool,
    comments: bool,
    issues_only: bool,
    csv: bool,
    worker: Option<Receiver<Vec<Receipt>>>,
    saved: Vec<SavedFile>,
    errors: Vec<String>,
    reset_scroll: bool,
}

struct Receipt {
    word: bool,
    result: anyhow::Result<SavedFile>,
}

struct SavedFile {
    path: PathBuf,
    summary: String,
}

impl SavedFile {
    fn show(&self, ui: &mut egui::Ui) {
        let p = palette(ui);
        let path = self.path.display().to_string();
        ui.horizontal_top(|ui| {
            let width = ui.available_width() - ui.spacing().item_spacing.x - 88.;
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.add(egui::Label::new(&path).wrap());
                ui.colored_label(p.status_ink(p.success), &self.summary);
            });
            let id = ui.make_persistent_id(("copied_path", &self.path));
            let copied = ui
                .data(|d| d.get_temp::<std::time::Instant>(id))
                .and_then(|at| std::time::Duration::from_secs(2).checked_sub(at.elapsed()));
            let label = if let Some(left) = copied {
                ui.ctx().request_repaint_after(left);
                "已复制"
            } else {
                "复制路径"
            };
            if ui
                .add_sized([88., widgets::CONTROL_HEIGHT], widgets::button(label))
                .accessible_name(format!(
                    "{label} {}",
                    self.path.file_name().unwrap().to_string_lossy()
                ))
                .on_hover_text(&path)
                .clicked()
            {
                ui.ctx().copy_text(path);
                ui.data_mut(|d| d.insert_temp(id, std::time::Instant::now()));
            }
        });
    }
}

fn field(ui: &mut egui::Ui, width: f32, body: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, widgets::CONTROL_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(width);
            body(ui);
        },
    );
}

fn option_row(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        field(ui, 82., |ui| {
            ui.colored_label(palette(ui).text_dim, title);
        });
        body(ui);
    });
}

// 长路径优先保留最靠近输出文件的目录，完整地址仍可悬停查看。
fn folder_label(ui: &egui::Ui, folder: &Path, original: &Path) -> String {
    if folder == original {
        return "与原稿同一文件夹".into();
    }
    let path = folder.display().to_string();
    let font = egui::TextStyle::Body.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(path.clone(), font.clone(), palette(ui).text);
    if galley.size().x <= ui.available_width() {
        return path;
    }
    let cutoff = galley.size().x - ui.available_width() + font.size + 2.;
    let start = galley.rows[0].glyphs.partition_point(|g| g.pos.x < cutoff);
    format!("…{}", path.chars().skip(start).collect::<String>())
}

impl Panel {
    pub(super) fn open(&mut self) {
        *self = Self {
            open: true,
            word: true,
            ..Default::default()
        };
    }

    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    pub(super) fn running(&self) -> bool {
        self.worker.is_some()
    }

    fn start(&mut self, doc: Arc<CheckedDocument>, palette: HighlightPalette) {
        let base = self
            .folder
            .as_ref()
            .unwrap()
            .join(doc.input.file_name().unwrap());
        self.start_files(
            doc,
            palette,
            self.word.then(|| default_highlight_path(&base)),
            self.csv.then(|| default_report_path(&base)),
        );
    }

    fn start_files(
        &mut self,
        doc: Arc<CheckedDocument>,
        palette: HighlightPalette,
        word: Option<PathBuf>,
        csv: Option<PathBuf>,
    ) {
        let (tx, rx) = mpsc::channel();
        let review = citemate::ReviewOptions {
            issues_only: self.issues_only,
            ..self.comments.into()
        };
        self.errors.clear();
        self.worker = Some(rx);
        std::thread::spawn(move || {
            let mut results = Vec::new();
            if let Some(path) = word {
                let dest = Destination {
                    path,
                    overwrite: false,
                };
                let result = doc.highlight(&dest, palette, review).map(|s| {
                    let mut summary = format!("已高亮 {} 处，跳过 {} 处", s.highlighted, s.skipped);
                    if review.comments != citemate::CommentScope::Off {
                        summary.push_str(&format!(
                            "　新增批注 {} 处，批注跳过 {} 处",
                            s.comments, s.comments_skipped
                        ));
                    }
                    SavedFile {
                        path: s.output_path,
                        summary,
                    }
                });
                results.push(Receipt { word: true, result });
            }
            if let Some(path) = csv {
                let result = version(&doc.input).and_then(|stamp| {
                    anyhow::ensure!(
                        stamp == doc.version,
                        "文稿自核查后已变化，请重新核查后导出 CSV。"
                    );
                    write_report(&doc.result.rows, &path, &doc.input, false)?;
                    Ok(SavedFile {
                        path,
                        summary: format!("CSV 明细　共 {} 行", doc.result.rows.len()),
                    })
                });
                results.push(Receipt {
                    word: false,
                    result,
                });
            }
            drop(doc);
            let _ = tx.send(results);
        });
    }

    pub(super) fn poll(&mut self) {
        let Some(worker) = &self.worker else { return };
        match worker.try_recv() {
            Ok(items) => {
                for receipt in items {
                    match receipt.result {
                        Ok(message) => {
                            self.saved.push(message);
                            if receipt.word {
                                self.word = false
                            } else {
                                self.csv = false
                            }
                        }
                        Err(error) => self.errors.push(format!("{error:#}")),
                    }
                }
            }
            Err(TryRecvError::Disconnected) => self
                .errors
                .push("导出任务意外结束，请检查输出目录。".into()),
            Err(TryRecvError::Empty) => return,
        }
        self.worker = None;
        self.reset_scroll = true;
    }
}

impl ReferenceCheckerApp {
    pub(super) fn can_export(&self) -> bool {
        self.session.screen == AppScreen::Results
            && self.session.result.is_some()
            && !self.checking()
            && !self.edits.busy()
            && !self.edits.modal()
            && !self.export.is_open()
    }

    pub(super) fn export_dialog(&mut self, ctx: &egui::Context) {
        let panel = &mut self.export;
        if !panel.open {
            return;
        }
        let doc = &self.session.result.as_ref().unwrap().document;
        let p = palette_ctx(ctx);
        let running = panel.running();
        let done = !running && !panel.saved.is_empty() && panel.errors.is_empty();
        let mut submit = false;
        let mut close = false;
        let modal = widgets::dialog(ctx, "export", |ui| {
            ui.set_width(530.);
            widgets::dialog_title(
                ui,
                if done {
                    "导出完成"
                } else {
                    "导出核查结果"
                },
            );
            ui.add(egui::Label::new(doc.input.file_name().unwrap().to_string_lossy()).truncate())
                .on_hover_text(doc.input.display().to_string());
            ui.separator();
            if !done {
                ui.add_enabled_ui(!running, |ui| {
                    option_row(ui, "导出内容", |ui| {
                        field(ui, 172., |ui| {
                            widgets::checkbox(ui, &mut panel.word, "高亮 Word 副本");
                        });
                        widgets::checkbox(ui, &mut panel.csv, "CSV 明细");
                    });
                    ui.add_enabled_ui(panel.word, |ui| {
                        option_row(ui, "Word 选项", |ui| {
                            field(ui, 172., |ui| {
                                widgets::checkbox(ui, &mut panel.comments, "添加问题批注")
                                    .on_hover_text(
                                        "给正文引文和文末条目的问题添加批注。脚注和尾注只高亮。",
                                    );
                            });
                            widgets::checkbox(ui, &mut panel.issues_only, "仅高亮问题引文")
                                .on_hover_text(
                                    "略过已匹配且格式正确的引文。文末未引用条目仍标红。",
                                );
                        });
                    });
                    let original = doc.input.parent().unwrap();
                    let folder = panel.folder.get_or_insert_with(|| original.to_owned());
                    option_row(ui, "保存到", |ui| {
                        let width = ui.available_width() - ui.spacing().item_spacing.x - 104.;
                        field(ui, width, |ui| {
                            ui.add(egui::Label::new(folder_label(ui, folder, original)).truncate())
                                .on_hover_text(folder.display().to_string());
                        });
                        if ui
                            .add_sized(
                                [104., widgets::CONTROL_HEIGHT],
                                widgets::button("更换目录…"),
                            )
                            .clicked()
                        {
                            if let Some(path) =
                                rfd::FileDialog::new().set_directory(&*folder).pick_folder()
                            {
                                *folder = path;
                            }
                        }
                    });
                    ui.colored_label(p.text_dim, "仅新建文件。清单筛选和复核标记不影响导出范围。");
                });
            }
            let mut scroll = widgets::dialog_scroll(ui, 150.);
            if panel.reset_scroll {
                scroll = scroll.vertical_scroll_offset(0.);
                panel.reset_scroll = widgets::residual_scroll(ui);
            }
            scroll.show(ui, |ui| {
                for file in &panel.saved {
                    file.show(ui);
                }
                for error in &panel.errors {
                    ui.colored_label(p.status_ink(p.error), error);
                }
            });
            ui.separator();
            if running {
                ui.horizontal(|ui| {
                    widgets::progress_mark(ui, p.accent);
                    ui.label("正在写入新文件…");
                });
                return;
            }
            // 只接受导出框显示后新按下的回车，保留控件自身的键盘操作。
            let enter = ui
                .memory(|m| m.top_modal_layer() == Some(ui.layer_id()) && m.focused().is_none())
                && ui.input_mut(|i| {
                    let pressed = i.events.iter().any(|event| {
                        matches!(
                            event,
                            egui::Event::Key {
                                key: egui::Key::Enter,
                                pressed: true,
                                repeat: false,
                                modifiers: egui::Modifiers::NONE,
                                ..
                            }
                        )
                    });
                    pressed && i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                });
            widgets::dialog_footer(ui, |ui| {
                if done {
                    close = widgets::primary_action(ui, "完成", true).clicked() || enter;
                } else {
                    let enabled = panel.word || panel.csv;
                    let label = if panel.errors.is_empty() {
                        "导出"
                    } else {
                        "重试导出"
                    };
                    submit = widgets::primary_action(ui, label, enabled)
                        .on_disabled_hover_text("请至少选择一种文件格式")
                        .clicked()
                        || (enter && enabled);
                    close = ui.add(widgets::button("取消")).clicked();
                    if !enabled {
                        ui.label("请至少选择一种文件格式");
                    }
                }
            });
        });
        if !running && (close || modal.should_close()) {
            panel.open = false;
        } else if submit {
            let rgb = |c: egui::Color32| [c.r(), c.g(), c.b()];
            panel.start(
                Arc::clone(doc),
                HighlightPalette::new(rgb(p.success), rgb(p.warning), rgb(p.error)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abbreviated_destination_keeps_the_last_directory_visible() {
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::configure_fonts(&ctx));
        let _ = test_frame::ui(ctx, Default::default(), |ui| {
            ui.set_width(300.);
            let original = Path::new(r"C:\文稿");
            let other = Path::new(r"D:\第二版");
            assert_eq!(folder_label(ui, other, original), other.to_str().unwrap());
            let path = other.join("资料".repeat(48)).join("给合作者");
            let label = folder_label(ui, &path, original);
            assert!(label.starts_with('…') && label.ends_with(r"\给合作者"));
            assert!(ui.label(label).rect.width() <= 300.);
        });
    }

    impl Panel {
        // 固定两项输出路径以复现重名，避开自动命名时的时钟差异。
        pub(in crate::gui) fn run_test_pair(
            &mut self,
            doc: &Arc<CheckedDocument>,
            word: &Path,
            csv: &Path,
        ) {
            assert!(self.open && self.word && self.csv && !self.running());
            self.start_files(
                doc.clone(),
                HighlightPalette::default(),
                Some(word.to_owned()),
                Some(csv.to_owned()),
            );
            // 回执到达前不推进界面帧，使测试中的滚轮余量与磁盘速度无关。
            finish(self);
        }
    }

    fn run(panel: &mut Panel, doc: &Arc<CheckedDocument>) {
        panel.start(doc.clone(), HighlightPalette::default());
        finish(panel);
    }

    fn finish(panel: &mut Panel) {
        while panel.running() {
            std::thread::sleep(std::time::Duration::from_millis(5));
            panel.poll();
        }
    }

    fn example() -> Arc<CheckedDocument> {
        let input = test_frame::manuscript("<w:p><w:r><w:t>示例[1]</w:t></w:r></w:p><w:p><w:r><w:t>参考文献</w:t></w:r></w:p><w:p><w:r><w:t>[1] 示例. 2020.</w:t></w:r></w:p>");
        let options = CheckOptions::default();
        Arc::new(CheckedDocument {
            version: version(&input).unwrap(),
            result: citemate::check_document(&input, &options).unwrap(),
            input,
            options,
        })
    }

    #[test]
    fn when_one_name_is_taken_only_that_export_is_retried() {
        use std::fs;
        for word_taken in [true, false] {
            let doc = example();
            let original = fs::read(&doc.input).unwrap();
            let word = doc.input.with_extension("marked.docx");
            let csv = doc.input.with_extension("csv");
            let (busy, saved) = if word_taken {
                (&word, &csv)
            } else {
                (&csv, &word)
            };
            fs::write(busy, b"existing").unwrap();
            let mut panel = Panel::default();
            panel.open();
            panel.csv = true;
            panel.start_files(
                doc.clone(),
                HighlightPalette::default(),
                Some(word.clone()),
                Some(csv.clone()),
            );
            finish(&mut panel);
            assert_eq!((panel.word, panel.csv), (word_taken, !word_taken));
            assert_eq!((panel.saved.len(), panel.errors.len()), (1, 1));
            assert_eq!(&panel.saved[0].path, saved);
            assert!(panel.errors[0].contains(&busy.display().to_string()));
            let bytes = fs::read(saved).unwrap();
            let stamp = version(saved).unwrap();

            let retry = doc.input.parent().unwrap().join("只重试失败项");
            panel.folder = Some(retry.clone());
            run(&mut panel, &doc);
            assert!(!panel.word && !panel.csv && panel.errors.is_empty());
            assert_eq!(panel.saved.len(), 2);
            let files = fs::read_dir(retry)
                .unwrap()
                .map(|item| item.unwrap().path())
                .collect::<Vec<_>>();
            assert_eq!(files.len(), 1);
            assert_eq!(files[0].extension(), busy.extension());
            assert_eq!(panel.saved[1].path, files[0]);
            assert_eq!(fs::read(busy).unwrap(), b"existing");
            assert_eq!(fs::read(saved).unwrap(), bytes);
            assert_eq!(version(saved).unwrap(), stamp);
            assert_eq!(fs::read(&doc.input).unwrap(), original);
            assert_eq!(version(&doc.input).unwrap(), doc.version);
        }
    }

    #[test]
    fn export_retries_against_checked_snapshot_and_rejects_stale_sources() {
        let mut doc = example();
        let input = doc.input.clone();
        let original = std::fs::read(&input).unwrap();
        let mut panel = Panel::default();
        panel.open();
        panel.csv = true;
        panel.folder = Some(input.clone());
        run(&mut panel, &doc);
        assert_eq!(panel.errors.len(), 2);
        assert!(panel.saved.is_empty() && panel.word && panel.csv);
        panel.folder = Some(input.parent().unwrap().to_path_buf());
        run(&mut panel, &doc);
        assert!(panel.errors.is_empty() && !panel.word && !panel.csv);
        assert_eq!(panel.saved.len(), 2);
        assert_eq!(
            std::fs::read_dir(input.parent().unwrap()).unwrap().count(),
            3
        );
        panel.open();
        panel.csv = true;
        panel.folder = Some(input.parent().unwrap().join("未写出"));
        Arc::get_mut(&mut doc).unwrap().version.len += 1;
        run(&mut panel, &doc);
        assert_eq!(panel.errors.len(), 2);
        assert!(panel.errors.iter().all(|e| e.contains("重新核查")));
        assert!(!panel.folder.unwrap().exists());
        assert_eq!(std::fs::read(input).unwrap(), original);
    }

    #[test]
    fn changing_document_clears_filters_and_pending_actions() {
        let mut app = ReferenceCheckerApp::default();
        app.set_document_path("示例甲.docx".into());
        app.desk.query = "旧稿".into();
        app.form.reference_heading = "甲的标题".into();
        app.form.reference_end_heading = "甲的结束标题".into();
        app.desk.category = Some(RowCategory::Reference);
        app.export.open();
        app.set_document_path("示例乙.docx".into());
        assert!(app.desk.query.is_empty() && app.desk.category.is_none());
        assert!(app.form.reference_heading.is_empty() && app.form.reference_end_heading.is_empty());
        assert!(!app.export.is_open() && !app.can_export());
    }
}
