//! 样式目录按查询缓存结果。虚拟列表只绘制可见期刊，推荐页可直接按所选期刊核查。
use super::widgets::{checkbox, dialog, heading, primary_action, search_input, CONTROL_HEIGHT};
use super::*;
use citemate::{csl_catalog, CslRanking, StyleEntry};

fn other_styles(ui: &mut egui::Ui, current: &CslMode, action: &mut PickerAction) {
    ui.set_width(276.);
    ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
        for preset in CSL_PRESETS {
            let mode = CslMode::Builtin(*preset);
            if ui
                .add(widgets::menu_choice(preset.label, current == &mode))
                .clicked()
            {
                egui::Popup::close_all(ui.ctx());
                *action = PickerAction::Use(mode);
            }
        }
        ui.separator();
        if ui.add(widgets::button("导入 CSL…")).clicked() {
            egui::Popup::close_all(ui.ctx());
            *action = PickerAction::Import;
        }
    });
}

#[derive(Default)]
pub(super) struct StylePicker {
    query: String,
    recent: Vec<String>,
    source: Option<bool>,
    family: Option<&'static str>,
    ranked: bool,
    grouped: bool,
    favorites: std::collections::BTreeSet<String>,
    favorites_only: bool,
    favorite_error: Option<String>,
    subject: Option<&'static str>,
    available_only: bool,
    hits: Vec<&'static StyleEntry>,
    selected: Option<&'static StyleEntry>,
    focus: bool,
}

impl StylePicker {
    pub(super) fn new(ranking: Option<&CslRanking>, recent: &[String]) -> Self {
        let mut picker = Self {
            ranked: ranking.is_some(),
            recent: recent.to_owned(),
            grouped: ranking.is_some(),
            focus: true,
            ..Self::default()
        };
        match citemate::portable::data_dir()
            .and_then(|dir| read_favorites(&dir.join("favorites.txt")))
        {
            Ok(f) => picker.favorites = f,
            Err(e) => picker.favorite_error = Some(e.to_string()),
        }
        picker.filter(ranking);
        picker
    }

    fn filter(&mut self, rank: Option<&CslRanking>) {
        self.hits = csl_catalog().search(&self.query);
        self.hits.retain(|s| {
            (!self.favorites_only || self.favorites.contains(&s.key))
                && self.source.is_none_or(|zh| zh == s.is_chinese())
                && self.family.is_none_or(|f| s.family_label() == f)
                && (!self.available_only || s.available())
                && self.subject.is_none_or(|topic| {
                    let title = s.title.to_lowercase();
                    let keywords: &[&str] = match topic {
                        "金融" => &["金融", "银行", "证券", "财务", "financ", "banking"],
                        "经济" => &["经济", "财经", "贸易", "econom", "trade"],
                        "管理" => &["管理", "会计", "审计", "management", "accounting"],
                        _ => &[],
                    };
                    keywords.iter().any(|w| title.contains(w))
                })
        });
        if let Some(rank) = rank.filter(|_| self.ranked) {
            rank.sort(&mut self.hits);
            if self.grouped {
                let mut unique = std::collections::HashSet::new();
                self.hits.retain(|s| unique.insert((s.profile, s.bib)));
            }
        }
        if !self.ranked {
            let exact = if self.query.trim().is_empty() {
                None
            } else {
                csl_catalog().resolve(&self.query).ok()
            };
            self.hits.sort_by_cached_key(|s| {
                (
                    exact.is_none_or(|e| e.key != s.key),
                    !self.favorites.contains(&s.key),
                    self.recent
                        .iter()
                        .position(|k| k == &s.key)
                        .unwrap_or(usize::MAX),
                    s.journal_example().is_none(),
                )
            });
        }
        self.selected = self.hits.first().copied();
    }

    fn filter_panel(&mut self, ui: &mut egui::Ui, filtered: bool) -> bool {
        fn choices<T: Copy + Eq>(
            ui: &mut egui::Ui,
            title: &str,
            current: &mut T,
            options: &[(T, &str)],
        ) -> bool {
            let p = palette(ui);
            ui.horizontal(|ui| {
                ui.add_sized(
                    [64., CONTROL_HEIGHT],
                    egui::Label::new(egui::RichText::new(title).color(p.text_dim)),
                );
                widgets::segmented(ui, title, current, options, ui.available_width())
            })
            .inner
        }
        egui::Frame::NONE
            .inner_margin(8.)
            .show(ui, |ui| {
                ui.set_width(372.);
                widgets::apply_control_spacing(ui.spacing_mut());
                let mut changed = choices(
                    ui,
                    "来源",
                    &mut self.source,
                    &[
                        (None, "全部"),
                        (Some(true), "中文社区"),
                        (Some(false), "国际 CSL"),
                    ],
                );
                changed |= choices(
                    ui,
                    "制式",
                    &mut self.family,
                    &[
                        (None, "全部"),
                        (Some("著者年份"), "著者年份"),
                        (Some("数字编号"), "数字编号"),
                    ],
                );
                changed |= choices(
                    ui,
                    "刊名筛选",
                    &mut self.subject,
                    &[
                        (None, "不限"),
                        (Some("经济"), "经济"),
                        (Some("金融"), "金融"),
                        (Some("管理"), "管理"),
                    ],
                );
                ui.separator();
                ui.horizontal(|ui| {
                    changed |= checkbox(ui, &mut self.available_only, "仅可核查").changed();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(filtered, widgets::button("清除筛选"))
                            .clicked()
                        {
                            self.source = None;
                            self.family = None;
                            self.subject = None;
                            self.available_only = false;
                            changed = true;
                        }
                    });
                });
                changed
            })
            .inner
    }

    fn content(
        &mut self,
        ui: &mut egui::Ui,
        rank: Option<&CslRanking>,
        current: &CslMode,
    ) -> PickerAction {
        let p = palette(ui);
        let mut action = PickerAction::Keep;
        let width = (ui.ctx().content_rect().width() - 96.0).min(800.);
        ui.set_width(width);
        widgets::apply_control_spacing(ui.spacing_mut());
        ui.horizontal(|ui| {
            widgets::dialog_title(
                ui,
                if rank.is_some() {
                    "期刊推荐"
                } else {
                    "离线样式库"
                },
            );
            widgets::dialog_actions(ui, |ui| {
                if ui.add(widgets::button("关闭")).clicked() {
                    action = PickerAction::Close;
                }
                if rank.is_none() {
                    let other = matches!(current, CslMode::Builtin(_) | CslMode::File(_));
                    widgets::popup_button(ui, "其他样式", other, egui::PopupKind::Menu, |ui| {
                        other_styles(ui, current, &mut action)
                    });
                    for (label, mode) in [
                        ("自动推荐", CslMode::Recommend),
                        ("不限定期刊", CslMode::Off),
                    ] {
                        if ui.add(widgets::choice(label, current == &mode)).clicked() {
                            action = PickerAction::Use(mode);
                        }
                    }
                }
            });
        });
        let search = ui
            .add_sized(
                [width, CONTROL_HEIGHT],
                search_input(
                    &mut self.query,
                    "搜索期刊名称、简称或 ISSN",
                    egui::Id::unique("library_search"),
                ),
            )
            .accessible_name("搜索期刊名称、简称或 ISSN")
            .on_hover_text("例如 金融研究、Nature、QJE");
        if self.focus {
            search.request_focus();
            self.focus = false;
        }
        let submit_search = ui
            .memory(|m| m.had_focus_last_frame(search.id) && m.focused().is_none())
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let mut changed = search.changed();
        ui.horizontal_wrapped(|ui| {
            let filtered = self.source.is_some()
                || self.family.is_some()
                || self.subject.is_some()
                || self.available_only;
            widgets::popup_button(ui, "筛选", filtered, egui::PopupKind::Popup, |ui| {
                changed |= self.filter_panel(ui, filtered);
            });
            changed |= checkbox(ui, &mut self.favorites_only, "仅收藏").changed();
            if rank.is_some() {
                changed |= checkbox(ui, &mut self.ranked, "按本文得分").changed();
            }
            if rank.is_some() && self.ranked {
                changed |= checkbox(ui, &mut self.grouped, "合并相同规则").changed();
            }
        });
        if changed {
            self.filter(rank);
        }
        const SOURCE_X: f32 = 280.;
        const FAMILY_X: f32 = 190.;
        const VALUE_X: f32 = 100.;
        let scoring = rank.filter(|_| self.ranked);
        let (header, _) = ui.allocate_exact_size(egui::vec2(width, 30.), egui::Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(header, 8., glass::sheet(ui));
        let title = format!("期刊与样式　{}", self.hits.len());
        for (x, label) in [
            (header.left() + 10., title.as_str()),
            (header.right() - SOURCE_X, "来源"),
            (header.right() - FAMILY_X, "引文制式"),
            (
                header.right() - VALUE_X,
                if scoring.is_some() { "得分" } else { "ISSN" },
            ),
        ] {
            painter.text(
                egui::pos2(x, header.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(13.),
                p.text_dim,
            );
        }
        const ROW_HEIGHT: f32 = 36.;
        const GAP: f32 = 2.;
        let pitch = ROW_HEIGHT + GAP;
        let rows = ((ui.ctx().content_rect().height() - 456.) / pitch)
            .floor()
            .clamp(4., 10.);
        let height = rows * pitch - GAP;
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("csl_catalog_rows")
            .max_height(height)
            .auto_shrink([false, false]);
        if changed {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = GAP;
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            scroll.show_rows(ui, ROW_HEIGHT, self.hits.len(), |ui, visible| {
                if self.hits.is_empty() {
                    widgets::empty_notice(ui, height, "未找到样式", "请更换关键词或放宽筛选。");
                }
                for i in visible {
                    let s = self.hits[i];
                    let active = self.selected.is_some_and(|current| current.key == s.key);
                    let w = ui.available_width();
                    let (rect, r) =
                        widgets::selectable_row(ui, egui::vec2(w, ROW_HEIGHT), active, &s.title);
                    let right = if let Some(rank) = scoring {
                        format!("{:.1}%", rank.percent(s).unwrap())
                    } else {
                        s.issn.first().cloned().unwrap_or_default()
                    };
                    let color = if active && !glass::enabled(ui.ctx()) {
                        ui.visuals().selection.stroke.color
                    } else if s.available() {
                        p.text
                    } else {
                        p.text_dim
                    };
                    let painter = ui.painter();
                    let galley = painter.layout_no_wrap(
                        format!(
                            "{}{}",
                            if self.favorites.contains(&s.key) {
                                "★ "
                            } else if self.recent.contains(&s.key) {
                                "最近 · "
                            } else {
                                ""
                            },
                            s.title
                        ),
                        egui::FontId::proportional(14.),
                        color,
                    );
                    let left = rect.left_center() + egui::vec2(10., -galley.size().y / 2.);
                    let clip = egui::Rect::from_min_max(
                        rect.min,
                        egui::pos2(rect.right() - SOURCE_X - 12., rect.bottom()),
                    );
                    let clipped = left.x + galley.size().x > clip.right();
                    painter.with_clip_rect(clip).galley(left, galley, color);
                    for (x, value) in [
                        (
                            SOURCE_X,
                            if s.journal_example().is_some() {
                                "中文专项"
                            } else {
                                s.source()
                            },
                        ),
                        (FAMILY_X, s.family_label()),
                        (VALUE_X, &right),
                    ] {
                        painter.text(
                            egui::pos2(rect.right() - x, rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            value,
                            egui::FontId::proportional(13.),
                            color,
                        );
                    }
                    if r.clicked() {
                        self.selected = Some(s);
                    }
                    if r.double_clicked() && s.available() {
                        action = PickerAction::Use(CslMode::Library(s));
                    }
                    if clipped {
                        r.on_hover_text(&s.title);
                    }
                }
            });
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("csl_preview")
            .max_height(124.)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if let Some(s) = self.selected {
                    ui.label(heading(&s.title, 16.));
                    if let Some(example) = s.journal_example() {
                        ui.label(egui::RichText::new(format!("期刊文章示例　{example}")).size(13.));
                    }
                    if !s.available() {
                        ui.label(egui::RichText::new(&s.reason).color(p.status_ink(p.warning)));
                    } else if let Some(rank) = scoring {
                        ui.label(
                            egui::RichText::new(rank.details(s))
                                .size(12.)
                                .color(p.accent),
                        );
                        let detail = rank
                            .example(s)
                            .unwrap_or("已核对的位置均符合可比较规则。外观相同的期刊会并列。");
                        ui.label(egui::RichText::new(detail).size(12.).color(p.text));
                    }
                }
            });
        ui.horizontal(|ui| {
            let saved = self
                .selected
                .is_some_and(|s| self.favorites.contains(&s.key));
            let favorite = ui.add_enabled(
                self.selected.is_some(),
                widgets::choice(
                    if saved {
                        "取消收藏"
                    } else {
                        "收藏期刊"
                    },
                    saved,
                ),
            );
            if let Some(s) = self.selected.filter(|_| favorite.clicked()) {
                match citemate::portable::data_dir()
                    .and_then(|dir| record_favorite(&dir.join("favorites.txt"), &s.key, !saved))
                {
                    Ok(()) => {
                        if saved {
                            self.favorites.remove(&s.key);
                        } else {
                            self.favorites.insert(s.key.clone());
                        }
                        self.favorite_error = None;
                        self.filter(rank);
                    }
                    Err(e) => {
                        self.favorite_error =
                            Some(format!("请检查 CitMateData/favorites.txt 的写入权限。{e}"))
                    }
                }
            }
            let copy = ui.add_enabled(self.selected.is_some(), widgets::button("复制来源与署名"));
            if let Some(s) = self.selected {
                if copy
                    .on_hover_text(format!("{}\n{}\n{}", s.key, s.authors, s.source_url()))
                    .clicked()
                {
                    let license = "CC BY-SA 3.0 https://creativecommons.org/licenses/by-sa/3.0/";
                    ui.ctx().copy_text(format!(
                        "{} · {} · {}\n{}\n核查规则摘编，{license}",
                        s.title,
                        s.authors,
                        s.source(),
                        s.source_url()
                    ));
                }
            }
            ui.label(
                egui::RichText::new("CC BY-SA 3.0")
                    .color(p.text_dim)
                    .size(11.),
            );
            #[cfg(windows)]
            if let Some(style) = self.selected {
                if ui
                    .add(widgets::button("检查此样式更新"))
                    .on_hover_text(format!("联网检查 {}，文稿留在本机", style.key))
                    .clicked()
                {
                    action = PickerAction::Update;
                }
            } else if ui.add(widgets::button("按样式键检查…")).clicked() {
                action = PickerAction::Update;
            }
            widgets::dialog_actions(ui, |ui| {
                let label = if rank.is_some() {
                    "按此期刊核查"
                } else {
                    "选用样式"
                };
                let choice = self.selected.filter(|s| s.available());
                if primary_action(ui, label, choice.is_some()).clicked() || submit_search {
                    if let Some(style) = choice {
                        action = PickerAction::Use(CslMode::Library(style));
                    } else {
                        search.request_focus();
                    }
                }
            });
        });
        if let Some(e) = &self.favorite_error {
            ui.colored_label(p.status_ink(p.error), format!("收藏操作失败　{e}"));
        }
        action
    }
}

fn read_favorites(path: &Path) -> std::io::Result<std::collections::BTreeSet<String>> {
    let mut keys = std::collections::BTreeSet::new();
    if path.try_exists()? {
        for line in std::fs::read_to_string(path)?.lines() {
            if let Some(key) = line.strip_prefix('+') {
                keys.insert(key.to_owned());
            } else if let Some(key) = line.strip_prefix('-') {
                keys.remove(key);
            }
        }
    }
    Ok(keys)
}
fn record_favorite(path: &Path, key: &str, add: bool) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(path.parent().unwrap())?;
    if path.is_symlink() {
        return Err(std::io::Error::other("收藏文件不能是链接"));
    }
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .create(true)
        .append(true)
        .open(path)?;
    #[cfg(windows)]
    if winapi_util::file::information(&file)?.number_of_links() != 1 {
        return Err(std::io::Error::other("收藏文件存在硬链接"));
    }
    writeln!(file, "{}{key}", if add { '+' } else { '-' })
}

enum PickerAction {
    Keep,
    Close,
    Use(CslMode),
    Import,
    #[cfg(windows)]
    Update,
}

impl ReferenceCheckerApp {
    pub(super) fn draw_library(&mut self, ctx: &egui::Context) {
        #[cfg(windows)]
        if self.updates.is_open() {
            return;
        }
        let Some(picker) = &mut self.style_picker else {
            return;
        };
        let rank = self
            .session
            .result
            .as_ref()
            .and_then(|page| page.document.result.csl_ranking.as_ref())
            .filter(|_| self.session.screen == AppScreen::Results);
        let response = dialog(ctx, "offline_styles", |ui| {
            picker.content(ui, rank, &self.form.csl)
        });
        #[cfg(windows)]
        if matches!(response.inner, PickerAction::Update) {
            self.updates
                .check_style(picker.selected.map(|s| s.key.as_str()), &picker.query);
            return;
        }
        if response.should_close() || matches!(response.inner, PickerAction::Close) {
            self.style_picker = None;
        } else if matches!(response.inner, PickerAction::Import) {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("CSL 样式", &["csl"])
                .pick_file()
            {
                self.form.csl = CslMode::File(path);
                self.style_picker = None;
            }
        } else if let PickerAction::Use(mode) = response.inner {
            self.style_picker = None;
            self.form.csl = mode;
            if self.session.screen == AppScreen::Results {
                self.return_to_setup();
                self.start_check();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targeted_chinese_styles_and_history_never_hide_exact_hits() {
        let mut p = StylePicker::new(None, &["zh:管理世界".into()]);
        p.favorites = std::collections::BTreeSet::from(["zh:会计研究".into()]);
        p.filter(None);
        assert_eq!(p.hits[0].title, "会计研究");
        assert_eq!(p.hits[1].title, "管理世界");
        assert!(p.hits[2].journal_example().is_some());
        assert_eq!(
            p.hits
                .iter()
                .filter(|s| s.journal_example().is_some())
                .count(),
            24
        );
        p.query = "1002-7264".into();
        p.filter(None);
        assert_eq!(p.hits[0].title, "金融研究");
    }

    #[test]
    #[cfg(windows)]
    fn portable_favorites_never_append_to_a_linked_document() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let doc = dir.path().join("虚构稿.docx");
        let path = dir.path().join("favorites.txt");
        std::fs::write(&doc, b"original")?;
        std::fs::hard_link(&doc, &path)?;
        assert!(record_favorite(&path, "zh:金融研究", true).is_err());
        assert_eq!(std::fs::read(doc)?, b"original");
        Ok(())
    }

    #[test]
    fn favorites_roundtrip() {
        let path = std::env::temp_dir().join(format!(
            "favorites-{}-{}.txt",
            std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        record_favorite(&path, "zh:金融研究", true).unwrap();
        assert!(read_favorites(&path).unwrap().contains("zh:金融研究"));
        record_favorite(&path, "zh:金融研究", false).unwrap();
        assert!(read_favorites(&path).unwrap().is_empty());
    }

    #[test]
    fn filter_distinguishes_sources_and_unavailable_entries() {
        let mut picker = StylePicker::new(None, &[]);
        assert_eq!(picker.hits.len(), 11246);
        picker.source = Some(true);
        picker.filter(None);
        assert_eq!(picker.hits.len(), 365);
        picker.available_only = true;
        picker.filter(None);
        assert_eq!(picker.hits.len(), 309);
        picker.subject = Some("金融");
        picker.filter(None);
        assert!(picker.hits.iter().any(|s| s.title == "金融研究"));
        assert!(!picker.hits.iter().any(|s| s.title == "经济研究"));
        picker.subject = None;
        picker.query = "经济研究".into();
        picker.filter(None);
        assert_eq!(picker.selected.unwrap().title, "经济研究");
        picker.source = Some(false);
        picker.query = "0022-1082".into();
        picker.filter(None);
        assert_eq!(picker.selected.unwrap().key, "intl:journal-of-finance");
        picker.query = "不存在的刊名ZYXW".into();
        picker.filter(None);
        assert!(picker.selected.is_none());
    }

    fn button_center(out: &egui::FullOutput, name: &str) -> egui::Pos2 {
        let pos = out
            .shapes
            .iter()
            .rev()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t)
                    if t.galley.job.text == name
                        && s.clip_rect
                            .expand(1.)
                            .contains_rect(t.visual_bounding_rect()) =>
                {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("未完整显示 {name}"));
        if name != "仅可核查" {
            assert!(
                out.shapes
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Rect(rect)
                if rect.rect.contains(pos)
                    && rect.corner_radius.nw == widgets::CONTROL_RADIUS as u8
                    && (rect.rect.height() - CONTROL_HEIGHT).abs() < 1.)),
                "「{name}」应采用统一高度和圆角"
            );
        }
        pos
    }

    fn click_controls(theme: egui::Theme, size: egui::Vec2, names: &[&str]) -> ReferenceCheckerApp {
        let ctx = egui::Context::default();
        ctx.set_theme(theme);
        ctx.set_fonts(theme::configure_fonts(&ctx));
        apply_style(&ctx, theme);
        let mut app = ReferenceCheckerApp {
            style_picker: Some(StylePicker::new(None, &[])),
            ..Default::default()
        };
        let mut frame = |events| {
            crate::gui::test_frame::pass(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    events,
                    ..Default::default()
                },
                |ctx| app.draw_library(ctx),
            )
        };
        let _ = frame(vec![]);
        let _ = frame(vec![]);
        for name in names {
            let out = frame(vec![]);
            let pos = button_center(&out, name);
            for pressed in [true, false] {
                let _ = frame(vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]);
            }
            let _ = frame(vec![]);
        }
        app
    }

    #[test]
    fn presets_use_the_same_popup_controls_and_apply_the_selection() {
        for (theme, size) in [
            (egui::Theme::Light, egui::vec2(1080., 840.)),
            (egui::Theme::Dark, egui::vec2(1366., 768.)),
        ] {
            let app = click_controls(theme, size, &["其他样式", "APA 第 7 版"]);
            assert_eq!(app.form.csl, CslMode::parse("apa").unwrap());
            assert!(app.style_picker.is_none());
        }
    }

    #[cfg(windows)]
    #[test]
    fn missing_style_opens_manual_check_and_escape_returns_to_the_same_query() {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            ctx.set_theme(theme);
            ctx.set_fonts(theme::configure_fonts(&ctx));
            apply_style(&ctx, theme);
            let query = "zh:虚构期刊";
            let mut app = ReferenceCheckerApp {
                style_picker: Some(StylePicker {
                    query: query.to_owned(),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let frame = |app: &mut ReferenceCheckerApp, events| {
                test_frame::pass(
                    ctx.clone(),
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(920., 700.),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        app.shortcuts(ctx);
                        app.draw_library(ctx);
                        app.updates.show(ctx);
                    },
                )
            };
            let _ = frame(&mut app, vec![]);
            let _ = frame(&mut app, vec![]);
            let pos = button_center(&frame(&mut app, vec![]), "按样式键检查…");
            for pressed in [true, false] {
                let _ = frame(
                    &mut app,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
            let _ = frame(&mut app, vec![]);
            let out = frame(&mut app, vec![]);
            assert!(app.updates.is_open());
            button_center(&out, "取消");
            for label in [query, "检查此样式更新"] {
                assert!(out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t)
                    if t.galley.job.text == label && s.clip_rect.expand(1.).contains_rect(t.visual_bounding_rect()))),
                    "{theme:?} 下「{label}」应完整可见");
            }
            let _ = frame(
                &mut app,
                vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            assert!(!app.updates.is_open());
            assert_eq!(app.style_picker.unwrap().query, query);
        }
    }

    #[test]
    fn filter_popup_keeps_selections_and_clears_only_its_own_filters() {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let app = click_controls(
                theme,
                egui::vec2(920., 700.),
                &[
                    "筛选",
                    "中文社区",
                    "著者年份",
                    "金融",
                    "仅可核查",
                    "清除筛选",
                ],
            );
            let picker = app.style_picker.as_ref().unwrap();
            assert!(picker.source.is_none() && picker.family.is_none() && picker.subject.is_none());
            assert!(!picker.available_only);
            assert_eq!(picker.hits.len(), csl_catalog().entries().len());
        }
    }

    #[test]
    fn offline_search_accepts_text_then_selects_journal_at_minimum_size() {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            ctx.set_theme(theme);
            ctx.set_fonts(theme::configure_fonts(&ctx));
            apply_style(&ctx, theme);
            let mut app = ReferenceCheckerApp {
                style_picker: Some(StylePicker::new(None, &[])),
                ..Default::default()
            };
            let mut frame = |events| {
                crate::gui::test_frame::pass(
                    ctx.clone(),
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(920., 700.),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ctx| app.draw_library(ctx),
                )
            };
            let _ = frame(vec![]);
            let _ = frame(vec![]);
            let _ = frame(vec![egui::Event::Text("金融研究".into())]);
            let output = frame(vec![]);
            for name in [
                "不限定期刊",
                "自动推荐",
                "其他样式",
                "关闭",
                "筛选",
                "复制来源与署名",
                #[cfg(windows)]
                "检查此样式更新",
            ] {
                button_center(&output, name);
            }
            for label in [
                "离线样式库",
                "不限定期刊",
                "自动推荐",
                "筛选",
                "来源",
                "引文制式",
                "ISSN",
                "金融研究",
                "复制来源与署名",
                "选用样式",
            ] {
                assert!(output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t)
                    if t.galley.job.text == label && s.clip_rect.expand(1.).contains_rect(t.visual_bounding_rect()))),
                    "{theme:?} 下「{label}」应完整可见");
            }
            for hidden in ["刊名筛选", "全部制式", "仅可核查", "导入 CSL…"] {
                assert!(!output
                    .shapes
                    .iter()
                    .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.job.text==hidden)));
            }
            let pos = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::epaint::Shape::Text(txt) if txt.galley.job.text == "选用样式" => {
                        Some(txt.pos + txt.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .expect("选用按钮可见");
            assert!(pos.x > 0. && pos.x < 920. && pos.y > 0. && pos.y < 700.);
            for pressed in [true, false] {
                let _ = frame(vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]);
            }
            assert_eq!(app.form.csl.label(), "金融研究");
            assert!(app.style_picker.is_none());
        }
    }
}
