//! 持久偏好使用独立页面，保留进入前的文稿、筛选和复核位置。
use super::*;
use serde::{Deserialize, Serialize};
use widgets::{checkbox, command_bar, heading};

pub(super) fn doi_key(style: &CslMode) -> Option<String> {
    match style {
        CslMode::Builtin(s) => Some(s.key.into()),
        CslMode::Library(s) => Some(s.key.clone()),
        CslMode::File(path) => Some(format!("file:{}", path.display())),
        CslMode::Off | CslMode::Recommend => None,
    }
}

#[derive(Default)]
pub(super) struct DoiSummary {
    pub required: usize,
    pub missing: usize,
    pub optional: usize,
}

impl DoiSummary {
    pub fn new(doc: &CheckedDocument) -> Self {
        let mut summary = Self::default();
        for b in &doc.result.bibliography {
            match b.doi_required {
                Some(true) => {
                    summary.required += 1;
                    summary.missing += usize::from(b.doi.is_none());
                }
                Some(false) => summary.optional += 1,
                None => (),
            }
        }
        summary
    }

    pub fn label(&self, append: bool) -> String {
        let option = if append {
            "补上原稿 DOI"
        } else {
            "按期刊样式"
        };
        let mut parts = Vec::new();
        if self.required > 0 {
            parts.push(format!("期刊要求 {} 条", self.required));
            if self.missing > 0 {
                parts.push(format!("待补 {} 条", self.missing));
            }
        }
        if self.optional > 0 {
            parts.push(if self.required > 0 {
                format!("其余{option}")
            } else {
                option.to_owned()
            });
        }
        parts.join("，")
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(super) enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub(super) fn apply(self, ctx: &egui::Context) {
        ctx.set_theme(match self {
            Self::System => egui::ThemePreference::System,
            Self::Light => egui::ThemePreference::Light,
            Self::Dark => egui::ThemePreference::Dark,
        });
        ctx.request_repaint();
    }
}

fn group(ui: &mut egui::Ui, title: &str, percent: u8, content: impl FnOnce(&mut egui::Ui)) {
    glass::heading(ui, title, 16., percent);
    let frame = egui::Frame::NONE
        .stroke(egui::Stroke::new(1., glass::row_divider(ui)))
        .inner_margin(egui::Margin::symmetric(20, 14));
    glass::reading_panel(ui, frame, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing = egui::vec2(10., 8.);
        content(ui)
    });
    ui.add_space(8.);
}

impl ReferenceCheckerApp {
    fn doi_preferences(&mut self, ui: &mut egui::Ui) {
        let p = palette(ui);
        let page = self.session.result.as_ref().filter(|page| {
            self.session.screen == AppScreen::Results || page.document.options.csl == self.form.csl
        });
        let style = page.map_or(&self.form.csl, |r| &r.document.options.csl);
        let summary = page.map(|r| &r.doi);
        let key = doi_key(style);
        let locked = summary.is_some_and(|s| s.required > 0 && s.optional == 0);
        let mut append = key
            .as_ref()
            .is_some_and(|k| self.append_doi_for.contains(k));
        let changed = ui
            .horizontal(|ui| {
                ui.label("文末 DOI");
                if key.is_none() {
                    ui.label("指定期刊后可设置");
                    return false;
                }
                let changed = if locked {
                    ui.strong("期刊要求，必须保留");
                    false
                } else {
                    checkbox(ui, &mut append, "期刊未要求时，补上原稿 DOI").changed()
                };
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = egui::RichText::new(format!("当前样式　{}", style.label()))
                        .color(p.text_dim);
                    ui.add(egui::Label::new(label).truncate())
                        .on_hover_text(style.label());
                });
                changed
            })
            .inner;
        let note = if let Some(s) = summary.filter(|s| s.missing > 0) {
            format!(
                "本次有 {} 条文献需要 DOI，其中 {} 条待补。补齐前无法复制或替换这部分条目。",
                s.required, s.missing
            )
        } else if locked {
            "本次要求 DOI 的条目均已识别到编号。可用的建议按期刊样式保留 DOI。".to_owned()
        } else if matches!(style, CslMode::File(_)) {
            "本地样式的选择仅本次生效。期刊要求的 DOI 必须保留。".to_owned()
        } else {
            "按期刊分别记住。期刊要求的 DOI 必须保留，原稿缺少时请先核实并补充。".to_owned()
        };
        ui.label(egui::RichText::new(note).color(p.text_dim));
        if changed {
            let key = key.unwrap();
            if append {
                self.append_doi_for.insert(key);
            } else {
                self.append_doi_for.remove(&key);
            }
            self.save_preferences();
        }
    }

    pub(super) fn draw_preferences(&mut self, ui: &mut egui::Ui) {
        let p = palette(ui);
        command_bar(ui, |ui| {
            let back = if self.session.screen == AppScreen::Results {
                "返回核查结果"
            } else {
                "返回首页"
            };
            if ui.add(widgets::button(format!("←  {back}"))).clicked() {
                self.close_preferences();
            }
            widgets::bar_rule(ui);
            ui.label(heading("应用设置", 17.));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(error) = &self.preference_error {
                    ui.colored_label(p.status_ink(p.error), error);
                } else {
                    ui.small("设置、收藏和纠错记录保存在程序旁的 CitMateData 文件夹");
                }
            });
        });
        let width = (ui.available_width() - 56.).min(820.);
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(18.);
            ui.vertical_centered(|ui| {
                ui.set_width(width);
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 0.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(width);
                        group(ui, "文稿修改", self.display.transparency, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("修改目标");
                                use editing::TargetMode::{Copy, Original};
                                if widgets::segmented(
                                    ui,
                                    "target_mode",
                                    &mut self.target_mode,
                                    &[(Copy, Copy.label()), (Original, Original.label())],
                                    318.,
                                ) {
                                    self.save_preferences();
                                }
                            });
                            ui.label(
                                egui::RichText::new(match self.target_mode {
                                    editing::TargetMode::Copy => {
                                        "首次替换时在原稿旁新建修订副本。继续修改会沿用这份副本。"
                                    }
                                    editing::TargetMode::Original => {
                                        "每次写入前需确认原稿路径。程序会在原稿旁保留修改前的备份。"
                                    }
                                })
                                .color(p.text_dim),
                            );
                            ui.separator();
                            self.doi_preferences(ui);
                        });
                        group(ui, "显示与阅读", self.display.transparency, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("界面主题");
                                if widgets::segmented(
                                    ui,
                                    "appearance",
                                    &mut self.display.theme_choice,
                                    &[
                                        (Appearance::System, "跟随系统"),
                                        (Appearance::Light, "浅色"),
                                        (Appearance::Dark, "深色"),
                                    ],
                                    318.,
                                ) {
                                    self.display.theme_choice.apply(ui.ctx());
                                    self.save_preferences();
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("背景配色");
                                let changed = ui
                                    .add_enabled_ui(self.display.background_image, |ui| {
                                        widgets::segmented(
                                            ui,
                                            "background_palette",
                                            &mut self.display.background_palette,
                                            &glass::BackgroundPalette::OPTIONS,
                                            318.,
                                        )
                                    })
                                    .inner;
                                let toggled =
                                    checkbox(ui, &mut self.display.background_image, "显示背景图")
                                        .on_hover_text("显示光带，关闭后使用主题纯色。")
                                        .changed();
                                if changed || toggled {
                                    ui.ctx().request_repaint();
                                    self.save_preferences();
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("阅读字号");
                                if widgets::segmented(
                                    ui,
                                    "reading",
                                    &mut self.reading,
                                    &[(14, "14 px"), (16, "16 px"), (18, "18 px")],
                                    318.,
                                ) {
                                    self.save_preferences();
                                }
                                ui.label(
                                    egui::RichText::new("正文引文与文献")
                                        .size(self.reading as f32)
                                        .color(p.text_dim),
                                );
                            });
                            ui.separator();
                            self.transparency_choice(ui);
                        });
                        group(ui, "文献库核验", self.display.transparency, |ui| {
                            let changed = ui.horizontal(|ui| {
                                let changed = checkbox(ui, &mut self.zotero_enabled, "连接本机 Zotero").changed();
                                if self.zotero_enabled {
                                    ui.colored_label(p.accent, "请确认已在 Zotero 中开启本地 API");
                                }
                                changed
                            }).inner;
                            if self.zotero_enabled {
                                let steps = ui.label("在 Zotero 的「设置 → 高级」中勾选「允许此计算机上的其他应用程序与 Zotero 通讯」。");
                                if changed {
                                    steps.scroll_to_me(None);
                                }
                            }
                            if changed {
                                if !self.zotero_enabled {
                                    if let Some(page) = &mut self.session.result {
                                        page.zotero = Default::default();
                                    }
                                    self.desk.reset_library_filter();
                                }
                                self.save_preferences();
                            }
                            ui.colored_label(p.text_dim, "建议使用 Zotero 7 或更高版本，核验时请保持 Zotero 运行。引文助手只读访问个人库。");
                        });
                        group(ui, "个人识别规则", self.display.transparency, |ui| {
                            self.correction_settings(ui)
                        });
                        group(ui, "最近文稿", self.display.transparency, |ui| {
                            let mut keep = self.history.is_some();
                            if checkbox(ui, &mut keep, "保留最近 5 份文稿的路径").changed()
                            {
                                self.history = keep.then(Vec::new);
                                self.save_preferences();
                            }
                            ui.label(
                                egui::RichText::new("默认关闭。关闭时会同时清除已记录的文稿路径。")
                                    .color(p.text_dim),
                            );
                        });
                        #[cfg(windows)]
                        group(ui, "CSL 样式库", self.display.transparency, |ui| {
                            self.updates.settings(ui)
                        });
                    },
                );
            });
        });
    }
}
