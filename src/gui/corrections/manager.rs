//! 管理全局手动记忆。只显示当前文稿可还原的文末原文，不把它写回记忆库。
use super::*;
use std::io::Write;

pub(super) struct Manager {
    from_settings: bool,
    query: String,
    rows: Option<Vec<String>>,
    deleting: Option<usize>,
    notice: Option<String>,
}

impl Manager {
    pub(super) fn new(from_settings: bool) -> Self {
        Self {
            from_settings,
            query: String::new(),
            rows: None,
            deleting: None,
            notice: None,
        }
    }

    pub(super) fn invalidate(&mut self) {
        self.rows = None;
        self.deleting = None;
    }

    fn contents(&mut self, ui: &mut egui::Ui) -> Option<usize> {
        let rows = self.rows.as_ref().unwrap();
        let changed = ui
            .add_sized(
                [ui.available_width(), widgets::CONTROL_HEIGHT],
                widgets::search_input(
                    &mut self.query,
                    "搜索原文、作者或操作",
                    egui::Id::unique("memory_search"),
                ),
            )
            .accessible_name("搜索纠错记忆")
            .changed();
        if changed {
            self.deleting = None;
            self.notice = None;
        }
        let query = self.query.trim().to_lowercase();
        let hits: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| query.is_empty() || row.to_lowercase().contains(&query))
            .collect();
        ui.horizontal(|ui| {
            ui.label(format!("显示 {} / {} 条", hits.len(), rows.len()));
            if ui
                .add_enabled(!hits.is_empty(), widgets::button("导出清单"))
                .on_hover_text("将当前搜索结果另存为文本，可能包含文稿原文")
                .clicked()
            {
                self.deleting = None;
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("文本清单", &["txt"])
                    .set_file_name("引文助手-纠错记忆.txt")
                    .save_file()
                {
                    self.notice = Some(match export(&path, &hits) {
                        Ok(()) => format!("已导出 {} 条记忆到 {}", hits.len(), path.display()),
                        Err(e) => format!("未导出清单。{e:#}"),
                    });
                }
            }
            ui.small("只导出筛选结果，清单可能含文稿原文。");
        });
        if let Some(notice) = &self.notice {
            ui.label(notice);
        }
        if hits.is_empty() {
            ui.label(if rows.is_empty() {
                "还没有手动纠错记忆"
            } else {
                "没有符合条件的记忆"
            });
            return None;
        }
        let mut remove = None;
        let mut scroll = egui::ScrollArea::vertical().id_salt("memory_rows");
        if changed {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        scroll.show(ui, |ui| {
            ui.set_width(ui.available_width());
            for (i, row) in hits {
                ui.push_id(i, |ui| {
                    ui.separator();
                    ui.horizontal_top(|ui| {
                        ui.add_sized(
                            [ui.available_width() - 92., 0.],
                            egui::Label::new(row).wrap().halign(egui::Align::Min),
                        );
                        if self.deleting != Some(i) && ui.add(widgets::button("删除")).clicked() {
                            self.deleting = Some(i);
                            self.notice = None;
                        }
                    });
                    if self.deleting == Some(i) {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("删除后，所有文稿都将停止沿用这条记忆。");
                            if ui.add(widgets::button("取消")).clicked() {
                                self.deleting = None;
                            }
                            if ui.add(widgets::button("确认删除")).clicked() {
                                self.deleting = None;
                                remove = Some(i);
                            }
                        });
                    }
                });
            }
        });
        remove
    }
}

fn export(path: &Path, rows: &[(usize, &String)]) -> Result<()> {
    ensure!(
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("txt")),
        "请使用 .txt 文件名。"
    );
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    writeln!(file, "引文助手 · 手动纠错记忆（{} 条）", rows.len())?;
    for (_, row) in rows {
        writeln!(file, "{row}")?;
    }
    file.persist_noclobber(path)
        .context("请选择新的文件名和可写目录，已有文件不会被覆盖。")?;
    Ok(())
}

#[test]
fn memory_manager_export_writes_only_selected_rows_to_a_new_text_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("清单.txt");
    let rows = [
        "正文 1　排除引文　样例".to_owned(),
        "文末 1　拆分条目　原文".to_owned(),
    ];
    let selected: Vec<_> = rows.iter().enumerate().skip(1).collect();
    export(&path, &selected).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(&rows[1]) && !text.contains(&rows[0]));
    let doc = dir.path().join("样稿.docx");
    std::fs::write(&doc, b"original").unwrap();
    let linked = dir.path().join("link.txt");
    std::fs::hard_link(&doc, &linked).unwrap();
    for target in [&doc, &linked, &path] {
        assert!(export(target, &selected).is_err());
    }
    assert_eq!(std::fs::read(&doc).unwrap(), b"original");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

fn descriptions(data: &Corrections, doc: Option<&CheckResult>) -> Vec<String> {
    let mut rows = Vec::new();
    for (i, edit) in data.edits.iter().enumerate() {
        let action = if edit.include {
            "设为引文"
        } else {
            "排除引文"
        };
        let location = doc
            .and_then(|r| {
                data.local(i)
                    .map(|s| format!("　·　本稿 {}", s.paragraph(r).location))
            })
            .unwrap_or_default();
        rows.push(format!(
            "正文 {}　{action}　{}{}",
            i + 1,
            edit.text,
            location
        ));
    }
    for (i, line) in data
        .references
        .memory_descriptions()
        .into_iter()
        .enumerate()
    {
        rows.push(format!("文末 {}　{line}", i + 1));
    }
    rows
}

impl ReferenceCheckerApp {
    pub(in crate::gui) fn open_memory_manager(&mut self) {
        self.correction_store.manager = Some(Manager::new(false));
        self.app_settings = true;
    }

    pub(in crate::gui) fn leave_memory_manager(&mut self) -> bool {
        let busy = self.checking();
        let Some(manager) = &mut self.correction_store.manager else {
            return false;
        };
        if !busy && manager.deleting.take().is_none() {
            self.app_settings = manager.from_settings;
            self.correction_store.manager = None;
        }
        true
    }

    pub(in crate::gui) fn draw_memory_manager(&mut self, ui: &mut egui::Ui) -> bool {
        let busy = self.checking();
        let Some(manager) = &mut self.correction_store.manager else {
            return false;
        };
        let back = if manager.from_settings {
            "←  返回应用设置"
        } else if self.session.screen == AppScreen::Results {
            "←  返回核查结果"
        } else {
            "←  返回首页"
        };
        let mut close = false;
        widgets::command_bar(ui, |ui| {
            close = ui.add_enabled(!busy, widgets::button(back)).clicked();
            widgets::bar_rule(ui);
            ui.label(widgets::heading("纠错记忆", 17.));
            if busy {
                ui.label("正在重新核查…");
            }
        });
        if close {
            self.app_settings = manager.from_settings;
            self.correction_store.manager = None;
            return true;
        }
        if let Some(error) = &self.correction_store.error {
            ui.label(error);
            return true;
        }
        let editor = &mut self.desk.reader.editor;
        let doc = self
            .session
            .result
            .as_ref()
            .map(|page| &page.document.result);
        if manager.rows.is_none() {
            manager.rows = Some(if doc.is_some() {
                descriptions(&editor.data, doc)
            } else {
                descriptions(&self.correction_store.book.current(), None)
            });
        }
        let width = (ui.available_width() - 48.).min(860.);
        ui.add_space(16.);
        let mut remove = None;
        ui.vertical_centered(|ui| {
            let size = egui::vec2(width, ui.available_height() - 16.);
            let layout = egui::Layout::top_down(egui::Align::Min);
            ui.allocate_ui_with_layout(size, layout, |ui| {
                let frame = egui::Frame::NONE.inner_margin(egui::Margin::symmetric(20, 14));
                glass::reading_panel(ui, frame, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 9.;
                    ui.label(
                        "所有文稿共用这些手动纠错。要查看文末原文，请先核查含有该条目的文稿。",
                    );
                    if let Some(error) = &editor.error {
                        ui.label(error);
                    }
                    remove = ui.add_enabled_ui(!busy, |ui| manager.contents(ui)).inner;
                });
            });
        });
        if let Some(i) = remove {
            let mut next = if doc.is_some() {
                editor.data.clone()
            } else {
                self.correction_store.current()
            };
            if i < next.edits.len() {
                next.edits.remove(i);
            } else {
                next.references.memory.remove(i - next.edits.len());
            }
            editor.queue(next, None);
        }
        true
    }
}
