//! 按文稿和核查选项保存复核标记。磁盘只保留摘要，不保存路径、报告或原文。
use super::{Desk, Issue, Snapshot};
use anyhow::{ensure, Context, Result};
use eframe::egui;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
pub(super) struct ContextKeys {
    sentence: [u8; 32],
    paragraph: [u8; 32],
}

// 同段其他句子可能被删除。同一句话又可能出现在不同段落，因而分别核对两种范围。
pub(super) fn context(c: &citemate::Citation) -> ContextKeys {
    let text = &c.paragraph.text;
    let (start, end) = c.span.unwrap_or((0, text.len()));
    let (left, right) = (&text[..start], &text[end..]);
    let from = left.char_indices().rev().nth(23).map_or(0, |(i, _)| i);
    let to = right.char_indices().nth(24).map_or(right.len(), |(i, _)| i);
    let (left, right) = (&left[from..], &right[..to]);
    let boundary = ['。', '？', '！', '；', ';', '!', '?'];
    let hash = |a: &str, b: &str| {
        Sha256::new()
            .chain_update(a)
            .chain_update([0])
            .chain_update(b)
            .finalize()
            .into()
    };
    ContextKeys {
        sentence: hash(
            left.rsplit(boundary).next().unwrap(),
            right.split(boundary).next().unwrap(),
        ),
        paragraph: hash(left, right),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
enum Anchor {
    Ordinal(usize),
    Single,
    Sentence([u8; 32]),
    Paragraph([u8; 32]),
    Sequence([u8; 32], usize),
}

// 唯一出现的引文允许改动上下文。增删重复项时只认能唯一定位的那处。
// 连上下文也完全相同的多处，只有整组上下文序列未变时才沿用组内顺序。
fn anchors(rows: &[Issue]) -> Vec<Vec<Anchor>> {
    let mut groups = HashMap::new();
    for (i, row) in rows.iter().enumerate() {
        groups
            .entry((row.key(), &row.story))
            .or_insert_with(Vec::new)
            .push(i);
    }
    let mut result = vec![vec![]; rows.len()];
    for ids in groups.values() {
        let mut sentences = HashMap::new();
        let mut paragraphs = HashMap::new();
        let mut sequence = Sha256::new();
        for &i in ids {
            if let Some(context) = rows[i].context {
                *sentences.entry(context.sentence).or_insert(0) += 1;
                *paragraphs.entry(context.paragraph).or_insert(0) += 1;
                sequence.update(context.paragraph);
            }
        }
        let sequence = sequence.finalize().into();
        for (pos, &i) in ids.iter().enumerate() {
            let Some(context) = rows[i].context else {
                result[i].push(Anchor::Ordinal(pos));
                continue;
            };
            if ids.len() == 1 {
                result[i].push(Anchor::Single);
            }
            if sentences[&context.sentence] == 1 {
                result[i].push(Anchor::Sentence(context.sentence));
            }
            result[i].push(if paragraphs[&context.paragraph] == 1 {
                Anchor::Paragraph(context.paragraph)
            } else {
                Anchor::Sequence(sequence, pos)
            });
        }
    }
    result
}

pub(super) fn corresponding(old: &[Issue], new: &[Issue]) -> Vec<Option<usize>> {
    let mut prior = HashMap::new();
    for (i, keys) in anchors(old).into_iter().enumerate() {
        for key in keys {
            prior.insert((old[i].key(), &old[i].story, key), i);
        }
    }
    new.iter()
        .zip(anchors(new))
        .map(|(row, keys)| {
            keys.into_iter()
                .find_map(|key| prior.get(&(row.key(), &row.story, key)).copied())
        })
        .collect()
}

type Marks = BTreeSet<String>;
type Book = BTreeMap<String, Marks>;

#[test]
fn review_progress_legacy_citations_lack_context_but_reference_marks_stay() {
    use citemate::CslMode;
    let folder = tempfile::tempdir().unwrap();
    let prefs = folder.path().join("preferences.json");
    let doc = super::behavior::check(
        &["研究（陈禾，2018）。", "参考文献", "陈禾，2019，《甲》。"],
        CslMode::Off,
    );
    let now = Snapshot::new(&doc.result, &doc.options);
    let store = Store::open(&prefs, &doc.input, &now).unwrap();
    let old: Marks = now
        .issues
        .iter()
        .map(|r| digest((&store.document, r.key(), 0usize)).unwrap())
        .collect();
    let book = Book::from([(store.document, old)]);
    std::fs::write(&store.path, serde_json::to_vec(&book).unwrap()).unwrap();
    let mut desk = Desk::default();
    desk.update_review(&doc, vec![], Some(&prefs));
    assert!(!desk.now.issues[0].checked && desk.now.issues[1].checked);
}

pub(super) struct Store {
    path: PathBuf,
    document: String,
    keys: Vec<Vec<String>>,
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
        self.keys.clear();
        for (row, anchors) in rows.iter().zip(anchors(rows)) {
            let mut keys = Vec::new();
            for anchor in anchors {
                keys.push(match anchor {
                    Anchor::Ordinal(i) => digest((&self.document, row.key(), i))?,
                    _ => digest((&self.document, row.key(), &row.story, anchor))?,
                });
            }
            self.keys.push(keys);
        }
        if restore {
            for (row, keys) in rows.iter_mut().zip(&self.keys) {
                row.checked = keys.iter().any(|k| self.saved.contains(k));
            }
        }
        self.save(rows)
    }

    fn save(&mut self, rows: &[Issue]) -> Result<()> {
        let marks: Marks = rows
            .iter()
            .zip(&self.keys)
            .filter(|(row, _)| row.checked)
            .flat_map(|(_, keys)| keys.iter().cloned())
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
