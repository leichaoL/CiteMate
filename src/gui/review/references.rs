//! 在文献详情中核对识别输入。提交前只持有草稿，成功后按原段返回文末。
use super::*;
use citemate::corrections::{ReferenceChange, ReferenceEdits, ReferenceFields};
use citemate::CitationStyle;
use egui::Ui;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Fields,
    Split,
    Merge,
    Restore,
}

pub(super) struct Dialog {
    index: usize,
    mode: Mode,
    fields: ReferenceFields,
    split: usize,
    all: bool,
}

impl Desk {
    pub(in crate::gui) fn correcting_reference(&self) -> bool {
        self.reference_dialog.is_some()
    }

    pub(in crate::gui) fn focus_reference(&mut self, offset: usize, result: &CheckResult) {
        self.select_tab(Tab::References);
        let mut end = 0;
        self.selected = result
            .references
            .iter()
            .position(|r| {
                end += r.paragraph_ids.len();
                end > offset
            })
            .unwrap();
        self.reveal = true;
    }

    pub(super) fn reference_button(&mut self, ui: &mut Ui, result: &CheckResult, index: usize) {
        let editor = &mut self.reader.editor;
        let refs = &editor.data.references;
        if refs.style().is_some()
            && ui
                .add(widgets::button("文献纠错"))
                .on_hover_text("修正作者、年份或编号，拆分或合并文末条目")
                .clicked()
        {
            editor.error = None;
            self.reference_dialog = Some(Dialog {
                index,
                mode: Mode::Fields,
                fields: ReferenceFields::from(&result.references[index]),
                split: 1,
                all: !refs.has_fields(index),
            });
        }
    }

    pub(super) fn reference_notice(&self, ui: &mut Ui, i: usize) {
        let editor = &self.reader.editor;
        let refs = &editor.data.references;
        if refs.changed(i) {
            ui.label("已应用历史纠错");
        }
        if editor.reference.is_some() && self.reference_dialog.is_none() {
            if let Some(error) = &editor.error {
                ui.colored_label(palette(ui).status_ink(palette(ui).error), error);
            }
        }
    }

    pub(in crate::gui) fn draw_reference_dialog(
        &mut self,
        ctx: &egui::Context,
        result: &CheckResult,
    ) {
        let dialog = self.reference_dialog.as_mut().unwrap();
        let editor = &mut self.reader.editor;
        let mut close = false;
        let modal = widgets::dialog(ctx, "reference_correction", |ui| {
            ui.set_width(590.);
            if editor.running {
                ui.disable();
            }
            let i = dialog.index;
            let refs = &editor.data.references;
            widgets::dialog_title(ui, &format!("文献纠错　·　第 {} 条", i + 1));
            ui.label("纠错会在其他文稿中自动沿用。编号按当前文稿读取，Word 原稿保持不变。");
            ui.horizontal_wrapped(|ui| {
                for (mode, label) in [
                    (Mode::Fields, "修正识别"),
                    (Mode::Split, "拆分条目"),
                    (Mode::Merge, "合并下条"),
                    (Mode::Restore, "恢复自动识别"),
                ] {
                    if mode == Mode::Restore && refs.saved.is_none() {
                        continue;
                    }
                    if ui
                        .add(widgets::choice(label, dialog.mode == mode))
                        .clicked()
                    {
                        dialog.mode = mode;
                        editor.error = None;
                    }
                }
            });
            ui.separator();
            let action = widgets::dialog_scroll(ui, 370.)
                .id_salt(("reference_edit", i, dialog.mode as u8))
                .show(ui, |ui| {
                    if dialog.contents(ui, result, refs) {
                        editor.error = None;
                    }
                    dialog.action(result, refs)
                })
                .inner;
            ui.separator();
            if let Some(msg) = &editor.error {
                ui.colored_label(palette(ui).status_ink(palette(ui).error), msg);
            }
            widgets::dialog_footer(ui, |ui| {
                if editor.running {
                    ui.label("正在重新核查…");
                    return;
                }
                let label = match dialog.mode {
                    Mode::Fields => "应用并核查",
                    Mode::Split => "拆分并核查",
                    Mode::Merge => "合并并核查",
                    Mode::Restore => "恢复并核查",
                };
                if widgets::primary_action(ui, label, action.is_some()).clicked() {
                    let offset = result.references[..i]
                        .iter()
                        .map(|r| r.paragraph_ids.len())
                        .sum::<usize>()
                        + if dialog.mode == Mode::Split {
                            dialog.split
                        } else {
                            0
                        };
                    match editor.data.correct_reference(i, action.unwrap()) {
                        Ok(next) => {
                            editor.queue(next, None);
                            editor.reference = Some(offset);
                        }
                        Err(e) => editor.fail(e),
                    }
                }
                close = ui.add(widgets::button("取消")).clicked();
            });
        });
        if !editor.running && (close || modal.should_close()) {
            self.reference_dialog = None;
            editor.error = None;
        }
    }
}

impl Dialog {
    fn contents(&mut self, ui: &mut Ui, result: &CheckResult, refs: &ReferenceEdits) -> bool {
        let i = self.index;
        let mut changed = false;
        let lines = refs.paragraphs(i);
        if self.mode != Mode::Split {
            ui.strong("文末原文");
            for line in lines {
                ui.label(line);
            }
        }
        ui.add_space(6.);
        match self.mode {
            Mode::Fields => {
                let style = refs.style().unwrap();
                if style != CitationStyle::Numeric {
                    ui.label("作者按原文顺序填写，中文用全名，英文用姓，多个作者用顿号分隔。");
                    changed |= field(
                        ui,
                        "作者",
                        &mut self.fields.authors,
                        "如 林远、周宁 或 Smith、Brown",
                    );
                    changed |= widgets::checkbox(
                        ui,
                        &mut self.fields.more,
                        "原文用“等”或 et al. 省略了其他作者",
                    )
                    .changed();
                    changed |= field(
                        ui,
                        "年份",
                        &mut self.fields.year,
                        "出版年份，保留后缀，如 2021a",
                    );
                }
                if style != CitationStyle::AuthorYear {
                    changed |= field(
                        ui,
                        "编号",
                        &mut self.fields.number,
                        "条目开头或 Word 自动编号，只填数字",
                    );
                }
                ui.small("留空表示不使用该项。匹配和引用次数由核查结果决定。");
            }
            Mode::Split => {
                if lines.len() == 1 {
                    ui.label("本条只有一个 Word 段落。如有多条文献，请先在 Word 中按 Enter 分段，保存后按 F5 复查。");
                } else {
                    ui.label("选择新条目的起始段。拆分后两条都会重新识别，原有手填字段将清除。");
                }
                for (j, line) in lines.iter().enumerate() {
                    if j > 0
                        && ui
                            .add(widgets::choice(
                                format!("从第 {} 段拆分", j + 1),
                                self.split == j,
                            ))
                            .clicked()
                    {
                        self.split = j;
                        changed = true;
                    }
                    ui.label(line);
                }
            }
            Mode::Merge => {
                if let Some(next) = result.bibliography.get(i + 1) {
                    ui.strong(format!("原稿下一条　·　第 {} 条", i + 2));
                    ui.label(&next.raw);
                    ui.label("合并后将按一条文献重新识别，清除这两条的手填字段。");
                } else {
                    ui.label("这是最后一条。要和上一条合并，请从上一条打开文献纠错。");
                }
            }
            Mode::Restore => {
                if refs.has_fields(i) {
                    changed |=
                        widgets::checkbox(ui, &mut self.all, "同时撤回本稿全部文末纠错").changed();
                }
                ui.label(if self.all {
                    "从全局记忆中删除本稿用到的全部文末纠错。其他文稿复查时同步生效。"
                } else {
                    "从全局记忆中删除本条的手填字段。保留分段和其他条目的纠错。"
                });
            }
        }
        changed
    }

    fn action(&self, result: &CheckResult, refs: &ReferenceEdits) -> Option<ReferenceChange> {
        use ReferenceChange::*;
        let i = self.index;
        match self.mode {
            Mode::Fields => (self.fields != ReferenceFields::from(&result.references[i]))
                .then(|| Fields(self.fields.clone())),
            Mode::Split => (self.split < refs.paragraphs(i).len()).then_some(Split(self.split)),
            Mode::Merge => (i + 1 < result.references.len()).then_some(MergeNext),
            Mode::Restore => Some(if self.all { Reset } else { RestoreFields }),
        }
    }
}

fn field(ui: &mut Ui, label: &str, text: &mut String, hint: &str) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add_sized(
            [ui.available_width(), widgets::CONTROL_HEIGHT],
            widgets::text_input(text, hint, ui.scope_id().with(label)),
        )
        .accessible_name(label)
        .changed()
    })
    .inner
}
