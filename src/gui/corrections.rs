//! 桌面端独有的本机记忆。只在纠错核查成功后提交新状态。
mod manager;
use super::*;
use crate::job::Job;
use anyhow::{ensure, Context, Result};
use citemate::corrections::{Corrections, Edit, ReferenceMemory, Rule};
use serde::{Deserialize, Serialize};

use std::collections::BTreeMap;

#[derive(Default, Serialize, Deserialize, PartialEq, Clone)]
struct Book {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    documents: BTreeMap<String, Vec<Edit>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    body: Vec<Edit>,
    #[serde(flatten)]
    references: ReferenceMemory,
    rules: Vec<Rule>,
    reminders: Vec<String>,
}

#[derive(Default)]
pub(super) struct Store {
    book: Book,
    pub(super) error: Option<String>,
    pub(super) confirm_clear: bool,
    manager: Option<manager::Manager>,
}

impl Book {
    fn read(path: &Path) -> Result<Self> {
        if !path.try_exists()? {
            return Ok(Self::default());
        }
        let mut book: Self = serde_json::from_slice(&std::fs::read(path)?)?;
        for edit in std::mem::take(&mut book.documents).into_values().flatten() {
            if !book
                .body
                .iter()
                .any(|existing| existing.include == edit.include && existing.same_anchor(&edit))
            {
                book.body.push(edit);
            }
        }
        Ok(book)
    }
}
impl Store {
    pub(super) fn load(&mut self, prefs: &Path) {
        match Book::read(&prefs.with_file_name("corrections.json")) {
            Ok(book) => self.book = book,
            Err(e) => self.error = Some(format!("无法读取个人纠错记录，已暂停保存。{e}")),
        }
    }
    pub(super) fn current(&self) -> Corrections {
        self.book.current()
    }
}

impl Book {
    fn current(&self) -> Corrections {
        let mut data = Corrections {
            edits: self.body.clone(),
            rules: self.rules.clone(),
            reminders: self.reminders.clone(),
            ..Default::default()
        };
        data.references.memory.clone_from(&self.references);
        data
    }
}

impl Store {
    pub(super) fn save(&mut self, prefs: Option<&Path>, data: &Corrections) -> Result<()> {
        if let Some(error) = &self.error {
            anyhow::bail!("{error}")
        }
        let book = Book {
            body: data.edits.clone(),
            references: data.references.memory.clone(),
            rules: data.rules.clone(),
            reminders: data.reminders.clone(),
            ..Default::default()
        };
        if book == self.book {
            return Ok(());
        }
        if let Some(prefs) = prefs {
            let path = prefs.with_file_name("corrections.json");
            let folder = path.parent().unwrap();
            std::fs::create_dir_all(folder)?;
            ensure!(
                Book::read(&path)? == self.book,
                "本机纠错记录已变更，请重启后核对。"
            );
            let file = tempfile::NamedTempFile::new_in(folder)
                .context("请检查 CitMateData 目录的写入权限")?;
            serde_json::to_writer_pretty(file.as_file(), &book)?;
            file.persist(&path)
                .context("无法保存 CitMateData/corrections.json，请检查写入权限")?;
        } else {
            ensure!(
                cfg!(test),
                "请检查程序旁的 CitMateData 目录和偏好设置，无法保存纠错。"
            );
        }
        self.book = book;
        if let Some(manager) = &mut self.manager {
            manager.invalidate();
        }
        Ok(())
    }
}

impl ReferenceCheckerApp {
    pub(super) fn submit_correction(&mut self) {
        if self.checking() {
            return;
        }
        let editor = &mut self.desk.reader.editor;
        let Some(data) = editor.request.take() else {
            return;
        };
        if let Some(page) = &self.session.result {
            let doc = &page.document;
            let job = Job {
                input: doc.input.clone(),
                options: doc.options.clone(),
            };
            match job.start_review(data, Some(doc.version)) {
                Ok(rx) => {
                    editor.running = true;
                    self.session.receiver = Some(rx);
                }
                Err(e) => editor.fail(e),
            }
        } else if let Err(error) = self
            .correction_store
            .save(self.preference_path.as_deref(), &data)
        {
            editor.fail(error)
        }
    }

    pub(super) fn correction_settings(&mut self, ui: &mut egui::Ui) {
        let busy = self.checking();
        if let Some(error) = &self.correction_store.error {
            ui.colored_label(palette(ui).status_ink(palette(ui).error), error);
        }
        let editor = &mut self.desk.reader.editor;
        if let Some(error) = &editor.error {
            ui.label(error);
        }
        ui.label("手动纠错在所有文稿中生效。正文需要原文和上下文一致，文末按条目和相邻原段识别。");
        let book = &self.correction_store.book;
        let mut data = if self.session.result.is_some() {
            editor.data.clone()
        } else {
            self.correction_store.current()
        };
        let count = data.references.memory.len();
        let clear = &mut self.correction_store.confirm_clear;
        if !data.edits.is_empty() || count > 0 {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!(
                    "全局记忆　正文 {} 条 · 文末 {count} 条",
                    data.edits.len()
                ));
                if *clear {
                    if ui.add(widgets::button("取消")).clicked() {
                        *clear = false;
                    }
                    if ui.add_enabled(!busy, widgets::button("确认清空")).clicked() {
                        data.edits.clear();
                        data.references.memory = Default::default();
                        editor.queue(data.clone(), None);
                        *clear = false;
                    }
                } else {
                    if ui
                        .add_enabled(!busy, widgets::button("管理纠错记忆"))
                        .clicked()
                    {
                        self.correction_store.manager = Some(manager::Manager::new(true));
                    }
                    if ui
                        .add_enabled(!busy, widgets::button("清空手动纠错记忆"))
                        .clicked()
                    {
                        *clear = true;
                    }
                }
            });
            if *clear {
                ui.label("清空后，所有文稿都将停止沿用手动纠错。保留个人识别规则和同文提醒。");
                return;
            }
        }
        let rules = &book.rules;
        if rules.is_empty() && book.reminders.is_empty() {
            ui.small("尚未启用其他识别规则。");
            return;
        }
        for text in &book.reminders {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("仅提示 · {text}"));
                if ui.add_enabled(!busy, widgets::button("停止提示")).clicked() {
                    data.reminders.retain(|s| s != text);
                    editor.queue(data.clone(), None);
                }
            });
        }
        for &rule in rules {
            ui.horizontal_wrapped(|ui| {
                ui.label(rule.label());
                if ui.add_enabled(!busy, widgets::button("停用")).clicked() {
                    data.rules.retain(|r| *r != rule);
                    editor.queue(data.clone(), None);
                }
            });
        }
        if ui
            .add_enabled(!busy, widgets::button("停用全部个人规则"))
            .clicked()
        {
            data.rules.clear();
            data.reminders.clear();
            editor.queue(data, None);
        }
        ui.small("停用个人规则后保留手动纠错记忆。");
    }
}
