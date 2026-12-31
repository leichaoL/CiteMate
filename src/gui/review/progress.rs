//! 按文稿和核查选项保存复核标记。磁盘只保留摘要，不保存路径、报告或原文。
use super::{Desk, Issue, Snapshot};
use anyhow::{ensure, Context, Result};
use eframe::egui;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

type Marks = BTreeSet<String>;
type Book = BTreeMap<String, Marks>;

pub(super) struct Store {
    path: PathBuf,
    document: String,
    keys: Vec<String>,
    saved: Marks,
}

fn digest(value: impl serde::Serialize) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(&value)?)))
}

fn read(path: &Path) -> Result<Book> {
    if !path.try_exists()? {
        return Ok(Book::new());
    }
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}

impl Store {
    fn open(prefs: &Path, source: &Path, snapshot: &Snapshot) -> Result<Self> {
        let path = prefs.with_file_name("review-progress.json");
        let document = digest((std::path::absolute(source)?, &snapshot.options))?;
        let saved = read(&path)?.remove(&document).unwrap_or_default();
        Ok(Self {
            path,
            document,
            keys: vec![],
            saved,
        })
    }

    fn bind(&mut self, rows: &mut [Issue], restore: bool) -> Result<()> {
        // 与 F5 的 compare 一致，同一章节同一问题按出现次序逐条对应。
        let mut occurrences = HashMap::new();
        self.keys.clear();
        for row in rows.iter() {
            let ordinal = occurrences.entry(row.key()).or_insert(0usize);
            self.keys
                .push(digest((&self.document, row.key(), *ordinal))?);
            *ordinal += 1;
        }
        if restore {
            for (row, key) in rows.iter_mut().zip(&self.keys) {
                row.checked = self.saved.contains(key);
            }
        }
        self.save(rows)
    }

    fn save(&mut self, rows: &[Issue]) -> Result<()> {
        let marks: Marks = rows
            .iter()
            .zip(&self.keys)
            .filter(|(row, _)| row.checked)
            .map(|(_, key)| key.clone())
            .collect();
        if marks == self.saved {
            return Ok(());
        }
        // 写入会替换 JSON 文件，单独锁定整个读改写过程。
        let lock = std::fs::File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.path.with_extension("lock"))?;
        lock.try_lock().context("复核进度正在写入，请稍后重试。")?;
        let mut book = read(&self.path)?;
        ensure!(
            book.remove(&self.document).unwrap_or_default() == self.saved,
            "另一窗口已修改这份文稿的复核进度，请重启引文助手后重新核查。"
        );
        if !marks.is_empty() {
            book.insert(self.document.clone(), marks.clone());
        }
        let file = tempfile::NamedTempFile::new_in(self.path.parent().unwrap())?;
        serde_json::to_writer(file.as_file(), &book)?;
        file.persist(&self.path)?;
        self.saved = marks;
        Ok(())
    }
}

impl Desk {
    pub(in crate::gui) fn reset_progress_menu(&mut self, ui: &mut egui::Ui) {
        use crate::gui::widgets;
        let checked: Vec<_> = self
            .now
            .issues
            .iter()
            .enumerate()
            .filter_map(|(i, row)| row.checked.then_some(i))
            .collect();
        if checked.is_empty() {
            return;
        }
        widgets::submenu(ui, "重置复核进度", |ui| {
            ui.label(format!(
                "将本稿当前核查选项下的 {} 条已复核问题全部改为待复核，包括筛选隐藏的条目。",
                checked.len()
            ));
            ui.small("保留纠错记忆和其他文稿的进度。");
            ui.horizontal(|ui| {
                if ui.add(widgets::button("取消")).clicked() {
                    ui.close();
                }
                if ui.add(widgets::button("确认重置")).clicked() {
                    self.toggle(&checked);
                    ui.close();
                }
            });
        });
    }

    pub(super) fn load_progress(&mut self, prefs: Option<&Path>, same: bool) {
        if !same {
            self.progress = None;
            self.progress_error = None;
            let Some(prefs) = prefs else { return };
            match Store::open(prefs, &self.source, &self.now) {
                Ok(store) => self.progress = Some(store),
                Err(e) => {
                    self.progress_error =
                        Some(format!("无法读取复核进度，本次标记只在当前窗口保留。{e}"));
                    return;
                }
            }
        }
        if let Some(store) = &mut self.progress {
            self.progress_error = store
                .bind(&mut self.now.issues, !same)
                .err()
                .map(|e| format!("无法保存复核进度。{e}"));
        }
    }

    pub(super) fn save_progress(&mut self) {
        if let Some(store) = &mut self.progress {
            self.progress_error = store
                .save(&self.now.issues)
                .err()
                .map(|e| format!("无法保存复核进度。{e}"));
        }
    }
}
