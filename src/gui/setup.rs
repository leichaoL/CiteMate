//! 核查前的文稿预览、期刊选择与核查设置。
use super::widgets::*;
use super::*;
use egui::{pos2, vec2, Align, Color32, Layout, Rect, Sense, Stroke, StrokeKind};
use std::sync::OnceLock;

pub(super) struct Preview {
    view: RevisionView,
    lines: Arc<OnceLock<anyhow::Result<Vec<String>>>>,
}

impl Preview {
    fn load(ctx: egui::Context, path: PathBuf, view: RevisionView) -> Self {
        // 每次选择持有独立结果，切换文稿后旧线程不会更新新预览。
        let lines = Arc::new(OnceLock::new());
        let result = Arc::clone(&lines);
        std::thread::spawn(move || {
            result.get_or_init(|| citemate::preview_document(&path, view));
            ctx.request_repaint();
        });
        Self { view, lines }
    }
}

fn dropped_document(path: &Path, count: usize) -> Result<&Path, &'static str> {
    if count != 1 {
        return Err("请一次拖入一份 Word 文稿。");
    }
    match path.extension() {
        Some(ext) if ext.eq_ignore_ascii_case("docx") => Ok(path),
        Some(ext) if ext.eq_ignore_ascii_case("doc") => {
            Err("请将 .doc 文稿另存为 .docx 后再拖入。")
        }
        _ => Err("只支持 .docx 格式的 Word 文稿。"),
    }
}

fn pane(ui: &mut egui::Ui, rect: Rect, id: impl egui::AsIdSalt) -> egui::Ui {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id)
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    // 悬停描边会向外扩展。横向留出绘制空间，纵向仍按滚动区和底栏分界裁切。
    let clip = rect.expand2(vec2(3.0, 0.));
    child.set_clip_rect(ui.clip_rect().intersect(clip));
    child
}

fn document_margin(width: f32) -> f32 {
    (width * 0.02).clamp(14., 24.)
}

fn check_summary(options: &CheckOptions) -> String {
    let style = match &options.csl {
        CslMode::Off => match options.citation_style {
            CitationStyle::Auto => "自动识别引文",
            style => style.label(),
        },
        CslMode::Recommend => "自动推荐期刊",
        _ => "按期刊样式核查",
    };
    let view = match options.revision_view {
        RevisionView::Final => "最终稿",
        view => view.label(),
    };
    let scope = if options.include_notes {
        "核查正文与脚注、尾注"
    } else {
        "仅核查正文"
    };
    if options.citation_style == CitationStyle::Numeric {
        format!(
            "{style} · {} · {view} · {scope}",
            options.numeric_delimiter.label()
        )
    } else {
        format!("{style} · {view} · {scope}")
    }
}

fn document_and_footer(bounds: Rect, floating: bool) -> (Rect, Rect) {
    let inset = document_margin(bounds.width());
    let mut body = bounds.shrink2(vec2(inset, 10.));
    let height = CONTROL_HEIGHT + 24.;
    let footer = Rect::from_center_size(
        pos2(body.center().x, body.bottom() - 18. - height * 0.5),
        vec2((body.width() - 44.).min(800.), height),
    );
    if !floating {
        body.max.y = footer.top() - 14.;
    }
    (body, footer)
}

// 只在正文的可见层绘制渐隐，保留玻璃采样的完整字形。
fn scroll_edge(ui: &egui::Ui, rect: Rect, top: bool, opacity: f32) {
    if opacity <= 0. {
        return;
    }
    let color = palette(ui).canvas;
    let opacity = if glass::frosted(ui.ctx()) {
        opacity * 0.42
    } else {
        opacity
    };
    let mut mesh = egui::Mesh::default();
    for (t, strength) in [(0., 1.), (0.33, 0.77), (0.67, 0.23), (1., 0.)] {
        let y = rect.top() + rect.height() * t;
        let strength = if top { strength } else { 1. - strength };
        let fill = color.gamma_multiply(strength * opacity);
        mesh.colored_vertex(pos2(rect.left(), y), fill);
        mesh.colored_vertex(pos2(rect.right(), y), fill);
    }
    for i in [0, 2, 4] {
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i + 1, i + 3, i + 2);
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}

impl ReferenceCheckerApp {
    pub(super) fn choose_journal(&mut self) {
        self.style_picker = Some(StylePicker::new(None, &self.recent_styles));
    }

    fn setup_enabled(&self) -> bool {
        !self.checking() && !self.app_settings && !self.settings_open && !self.page_blocked()
    }

    pub(super) fn draw_setup_view(&mut self, ui: &mut egui::Ui) {
        let mut hovering = None;
        if self.setup_enabled() {
            let dropped = ui.input(|i| {
                let files = &i.raw.dropped_files;
                files
                    .first()
                    .map(|file| dropped_document(file.path(), files.len()).map(Path::to_path_buf))
            });
            if let Some(file) = dropped {
                egui::Popup::close_all(ui.ctx());
                match file {
                    Ok(path) => self.set_document_path(path),
                    Err(message) => self.session.drop_notice = Some(message),
                }
                // 同名文稿与无效文件沿用旧路径。只隔离这一帧控件的 ID，避免旧点击落在新内容上。
                ui.push_id("file-drop", |ui| {
                    self.setup_contents(ui, false, self.session.drop_notice)
                });
                ui.ctx().request_repaint();
                return;
            }
            hovering = ui.input(|i| {
                let files = &i.raw.hovered_files;
                let path = files.first()?.path.as_deref()?;
                Some(dropped_document(path, files.len()).map(|_| ()))
            });
        }
        self.setup_contents(
            ui,
            hovering.is_some(),
            hovering.map_or(self.session.drop_notice, Result::err),
        );
    }

    fn setup_contents(&mut self, ui: &mut egui::Ui, hovering: bool, notice: Option<&str>) {
        let p = palette(ui);
        let enabled = self.setup_enabled();
        let dragging = hovering && notice.is_none();
        ui.spacing_mut().item_spacing.y = 0.;
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), CONTROL_HEIGHT + 20.),
            Layout::left_to_right(Align::Center),
            |ui| {
                if self.history.as_ref().is_some_and(|v| !v.is_empty()) {
                    glass::toolbar(ui, |ui| {
                        ui.add_enabled_ui(enabled, |ui| self.recent_documents(ui));
                    });
                }
                if let Some(message) = notice {
                    glass::toolbar(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add(self.icon_cache.image(
                                ui,
                                IconId::AlertTriangle,
                                16.,
                                p.status_ink(p.warning),
                            ));
                            ui.label(message);
                            if !hovering
                                && icon_button(
                                    ui,
                                    &mut self.icon_cache,
                                    IconId::Close,
                                    "关闭拖放提示",
                                    p,
                                )
                                .clicked()
                            {
                                self.session.drop_notice = None;
                            }
                        });
                    });
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    glass::toolbar(ui, |ui| {
                        ui.add_enabled_ui(!self.settings_open, |ui| self.tools_menu(ui));
                    });
                });
            },
        );
        ui.spacing_mut().item_spacing.y = 8.;
        if let Some(error) = self.session.error_message.as_deref() {
            let margin = document_margin(ui.available_width()).round() as i8;
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(margin, 0))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(98.).show(ui, |ui| {
                        error_card(ui, &mut self.icon_cache, "无法开始核查", error);
                    });
                });
        }
        if let Some(error) = &self.preference_error {
            ui.colored_label(p.status_ink(p.warning), error);
        }
        let bounds = ui.available_rect_before_wrap();
        let has_document = !self.session.path.is_empty();
        let empty = !has_document || dragging;
        let floating = !empty && !self.checking() && glass::active(ui.ctx());
        let (mut body, footer) = document_and_footer(bounds, floating);
        if !has_document {
            body.max.y = bounds.bottom() - 10.;
        }
        if !empty {
            glass::paper(ui, body);
        }
        // 预览和底栏按文稿区分，换稿时不响应旧按钮的操作。
        let id = egui::IdSalt::new(("document", &self.session.path));
        let mut doc = pane(ui, body, id);
        if !self.setup_enabled() {
            doc.disable();
        }
        if empty {
            let (icon, button) = self.empty_document(&mut doc, dragging);
            if icon.clicked() || button.clicked() {
                self.select_document();
            }
        } else {
            self.document_preview(&mut doc, floating.then_some(footer));
        }
        if has_document && !self.session.path.is_empty() {
            glass::settings(ui, footer, floating);
            self.check_actions(ui, footer);
        }
        ui.advance_cursor_after_rect(bounds);
        if self.settings_open {
            self.check_settings(ui.ctx());
        }
    }

    fn check_actions(&mut self, ui: &mut egui::Ui, footer: Rect) {
        let changed = self.session.result.as_ref().is_some_and(|page| {
            !review::same_settings(&page.document.options, &self.check_options())
        });
        let id = egui::IdSalt::new(("actions", &self.session.path));
        let mut actions = pane(ui, footer.shrink2(vec2(16., 9.)), id);
        widgets::bar_style(&mut actions);
        actions.spacing_mut().interact_size.y = CONTROL_HEIGHT;
        actions.horizontal_centered(|ui| {
            ui.add_enabled_ui(self.setup_enabled(), |ui| {
                if self.form.csl == CslMode::Off {
                    if ui
                        .add(widgets::button("期刊格式（可选）"))
                        .on_hover_text("按期刊检查格式或自动推荐期刊。默认只核对引文和参考文献。")
                        .clicked()
                    {
                        self.choose_journal();
                        ui.disable();
                    }
                } else {
                    ui.label("期刊格式");
                    let reserve = if changed {
                        394.
                    } else if self.session.result.is_some() {
                        352.
                    } else {
                        268.
                    };
                    let w = (ui.available_width() - reserve).clamp(210., 420.);
                    ui.allocate_ui_with_layout(
                        vec2(w, CONTROL_HEIGHT),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(w);
                            self.draw_mode(ui);
                        },
                    );
                }
                if ui
                    .add_enabled(self.setup_enabled(), widgets::button("核查选项"))
                    .clicked()
                {
                    self.settings_open = true;
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let enabled = self.setup_enabled();
                let label = if self.checking() {
                    "核查中…"
                } else if self.session.error_message.is_some() {
                    "重试核查"
                } else if changed {
                    "按新设置核查"
                } else {
                    "开始核查"
                };
                if primary_action(ui, label, enabled)
                    .on_hover_text("Ctrl+Enter")
                    .on_disabled_hover_text("正在核查或调整核查设置")
                    .clicked()
                {
                    self.start_check();
                }
                if self.session.result.is_some() {
                    let (back, hint) = if changed {
                        (
                            "返回上次结果",
                            "查看上次的结果和复核进度。回到结果页按 F5 会沿用上次的设置。",
                        )
                    } else {
                        ("返回结果", "继续上次的复核")
                    };
                    if ui
                        .add_enabled(self.setup_enabled(), widgets::button(back))
                        .on_hover_text(hint)
                        .clicked()
                    {
                        self.return_to_results();
                    }
                }
            });
        });
    }

    fn empty_document(
        &mut self,
        ui: &mut egui::Ui,
        dragging: bool,
    ) -> (egui::Response, egui::Response) {
        let p = palette(ui);
        let area = ui.max_rect();
        if dragging && !glass::active(ui.ctx()) {
            ui.painter().rect(
                area.shrink(14.),
                10.,
                p.selected_fill(glass::enabled(ui.ctx())),
                Stroke::new(2.0_f32, p.accent),
                StrokeKind::Inside,
            );
        }
        let size = (area.height() * 0.265).clamp(152., 221.);
        let top = ((area.height() - size - 184.) / 2.).max(12.);
        let panel = Rect::from_center_size(
            pos2(area.center().x, area.top() + top + size * 0.5 + 79.),
            vec2((size + 286.).min(area.width() - 36.), size + 236.),
        );
        glass::landing(ui, panel, dragging, self.display.background_image);
        ui.vertical_centered(|ui| {
            ui.add_space(top);
            let hint = "打开 .docx 文稿    Ctrl+O";
            let icon = ui
                .add(
                    self.icon_cache
                        .image(ui, IconId::Manuscript, size, Color32::WHITE)
                        .alt_text("选择文稿")
                        .sense(Sense::click()),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(hint);
            ui.add_space(24.);
            glass::heading(
                ui,
                if dragging {
                    "松开鼠标，载入文稿"
                } else {
                    "拖入 Word 文稿（.docx）"
                },
                24.,
                self.display.transparency,
            );
            ui.add_space(4.);
            glass::heading(
                ui,
                "在本机核对引文和参考文献，原稿保持不变",
                15.,
                self.display.transparency,
            );
            ui.add_space(18.);
            ui.spacing_mut().interact_size = vec2(142., CONTROL_HEIGHT);
            let button = primary_action(ui, "选择文稿", true).on_hover_text(hint);
            (icon, button)
        })
        .inner
    }

    fn document_preview(&mut self, ui: &mut egui::Ui, footer: Option<Rect>) {
        let p = palette(ui);
        let area = ui.max_rect();
        let inner = area.shrink2(vec2(32., 0.));
        let file = Rect::from_min_size(inner.min + vec2(0., 12.), vec2(inner.width(), 54.));
        let mut info = pane(ui, file, "file");
        let (remove, change) = info
            .with_layout(Layout::right_to_left(Align::Center), |ui| {
                let remove =
                    icon_button(ui, &mut self.icon_cache, IconId::Close, "移除文稿", p).clicked();
                let change = ui
                    .add(widgets::button("更换文稿…"))
                    .on_hover_text("Ctrl+O")
                    .clicked();
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let path = Path::new(&self.session.path);
                    ui.add(self.icon_cache.image(ui, IconId::Docx, 32., p.icon))
                        .on_hover_text("预览文稿开头的文字，核查时读取完整文稿。");
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 4.;
                        ui.add(egui::Label::new(heading(&name, 16.)).truncate())
                            .on_hover_ui(|ui| {
                                ui.label(&self.session.path);
                                ui.label(file_size_label(&self.session.path));
                            });
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("正文开头预览")
                                    .size(13.)
                                    .color(p.accent),
                            )
                            .on_hover_text(
                                "预览只显示正文开头的文字。核查时会读取所选范围内的全部内容。",
                            );
                            widgets::bar_rule(ui);
                            let summary = check_summary(&self.check_options());
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&summary).size(13.).color(p.text_dim),
                                )
                                .truncate(),
                            )
                            .on_hover_text(summary);
                        });
                    });
                });
                (remove, change)
            })
            .inner;
        if remove {
            self.set_document_path(PathBuf::new());
            return;
        }
        if change {
            self.select_document();
        }
        ui.painter().hline(
            file.x_range(),
            file.bottom() + 6.,
            Stroke::new(1.0_f32, p.divider),
        );
        let mut bottom = inner.bottom() - if footer.is_some() { 18. } else { 26. };
        if self.checking() {
            bottom -= 54.;
            let progress = Rect::from_min_max(pos2(inner.left(), bottom + 12.), inner.max);
            pane(ui, progress, "progress").horizontal(|ui| {
                progress_mark(ui, p.accent);
                ui.label("正在核对正文引文与参考文献…");
            });
        }
        let paper = Rect::from_min_max(
            pos2(inner.left() + 22., file.bottom() + 38.),
            pos2(inner.right() - 22., bottom),
        );
        let mut preview = pane(ui, paper, "preview");
        if self
            .session
            .preview
            .as_ref()
            .is_none_or(|f| f.view != self.form.revision_view)
        {
            self.session.preview = Some(Preview::load(
                ui.ctx().clone(),
                PathBuf::from(&self.session.path),
                self.form.revision_view,
            ));
        }
        let lines = self.session.preview.as_ref().unwrap().lines.get();
        let visible = ui.ctx();
        let draw = |preview: &mut egui::Ui| {
            let scroll = egui::ScrollArea::vertical().id_salt((
                "opening",
                &self.session.path,
                self.form.revision_view.label(),
            ));
            #[cfg(debug_assertions)]
            let scroll = if std::env::var_os("WRC_SNAPSHOT")
                .is_some_and(|path| Path::new(&path).ends_with("scrolled.png"))
            {
                scroll.vertical_scroll_offset(166.)
            } else {
                scroll
            };
            let output = scroll.show(preview, |ui| {
                // 只裁切可见文字。离屏玻璃仍采样整段正文，弹窗禁用底层时不会漏出字形。
                if let Some(footer) = footer.filter(|_| ui.ctx() == visible) {
                    ui.shrink_clip_rect(ui.clip_rect().with_max_y(footer.top()));
                }
                ui.spacing_mut().item_spacing.y = 12.;
                ui.add_space(2.);
                match lines {
                    None => {
                        progress_mark(ui, p.accent);
                    }
                    Some(Err(error)) => {
                        ui.colored_label(p.status_ink(p.error), format!("无法预览文稿。{error:#}"));
                    }
                    Some(Ok(lines)) if lines.is_empty() => {
                        ui.label("正文中没有可预览的文字。");
                    }
                    Some(Ok(lines)) => {
                        for (i, text) in lines.iter().enumerate() {
                            if i == 0 && text.chars().count() < 65 {
                                ui.label(heading(text, 18.));
                                ui.add_space(8.);
                            } else {
                                let mut job = egui::text::LayoutJob::default();
                                job.append(
                                    text,
                                    0.,
                                    egui::TextFormat {
                                        font_id: egui::FontId::proportional(15.),
                                        line_height: Some(25.),
                                        color: p.text,
                                        ..Default::default()
                                    },
                                );
                                ui.label(job);
                            }
                        }
                    }
                }
                if let Some(footer) = footer {
                    ui.add_space(paper.bottom() - footer.top() + 22.);
                }
            });
            if preview.ctx() == visible {
                let view = output.inner_rect;
                let offset = output.state.clamped_offset().y;
                let remaining = output.content_size.y - view.height() - offset;
                scroll_edge(
                    preview,
                    view.with_max_y(view.top() + 20.),
                    true,
                    (offset / 20.).min(1.),
                );
                let end = footer.map_or(view.bottom(), |r| r.top());
                let opacity = (remaining / 22.).clamp(0., 1.);
                scroll_edge(
                    preview,
                    view.with_min_y(end - 22.).with_max_y(end),
                    false,
                    opacity,
                );
            }
        };
        if let Some(optics) = self
            .optics
            .as_ref()
            .filter(|_| footer.is_some() && matches!(lines, Some(Ok(text)) if !text.is_empty()))
        {
            optics.preview(&mut preview, draw);
        } else {
            draw(&mut preview);
        }
    }

    fn recent_documents(&mut self, ui: &mut egui::Ui) {
        let mut picked = None;
        widgets::menu(ui, "最近文稿", |ui| {
            for path in self.history.iter().flatten() {
                if ui
                    .add(widgets::button(path.display().to_string()))
                    .clicked()
                {
                    picked = Some(path.clone());
                    ui.close();
                }
            }
        });
        if let Some(path) = picked {
            self.set_document_path(path);
        }
    }

    fn draw_mode(&mut self, ui: &mut egui::Ui) {
        let label = match &self.form.csl {
            CslMode::Off => "不限定期刊",
            CslMode::Recommend => "自动推荐",
            mode => mode.label(),
        };
        let p = palette(ui);
        let search = self.icon_cache.image(ui, IconId::Search, 16., p.icon);
        // 宽选择器用轻底色标出整片可点击区域，不在底栏上再叠玻璃。
        let field = &mut ui.visuals_mut().widgets;
        field.inactive.weak_bg_fill = p.text.gamma_multiply(0.055);
        field.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent);
        let response = ui
            .add_sized(
                [ui.available_width(), CONTROL_HEIGHT],
                widgets::framed(
                    egui::Button::image_and_text(
                        search,
                        egui::RichText::new(label).text_style(egui::TextStyle::Button),
                    )
                    .truncate(),
                ),
            )
            .on_hover_text(format!("{label}\n搜索期刊或自动推荐"));
        if response.clicked() {
            self.choose_journal();
        }
    }

    fn check_settings(&mut self, ctx: &egui::Context) {
        let initial = egui::Id::unique("check_settings_initial");
        let mut opening = false;
        ctx.data_mut(|d| {
            d.get_temp_mut_or_insert_with(initial, || {
                opening = true;
                self.form.clone()
            });
        });
        let enter_confirms =
            !opening && (!ctx.egui_wants_keyboard_input() || ctx.text_edit_focused());
        let mut cancel = false;
        let modal = dialog(ctx, "check_settings", |ui| {
            ui.set_width(448.);
            dialog_title(ui, "核查选项");
            ui.separator();
            let body = egui::ScrollArea::vertical()
                .max_height(ctx.content_rect().height() - 172.)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width() - 6.);
                    ui.spacing_mut().interact_size.y = CONTROL_HEIGHT;
                    let width = ui.available_width();
                    field_label(ui, "检查范围");
                    #[cfg(debug_assertions)]
                    if std::env::var_os("WRC_SNAPSHOT")
                        .map(PathBuf::from)
                        .as_deref()
                        .and_then(|path| path.file_stem())
                        .is_some_and(|s| s == "scope")
                    {
                        egui::Popup::open_id(
                            ui.ctx(),
                            ui.make_persistent_id(egui::IdSalt::new("scope"))
                                .with("popup"),
                        );
                    }
                    widgets::combo("scope", "检查范围")
                        .width(width)
                        .selected_text(if self.form.include_notes {
                            "正文与脚注、尾注"
                        } else {
                            "仅正文"
                        })
                        .show_ui(ui, |ui| {
                            widgets::select_value(
                                ui,
                                &mut self.form.include_notes,
                                true,
                                "正文与脚注、尾注",
                            );
                            widgets::select_value(
                                ui,
                                &mut self.form.include_notes,
                                false,
                                "仅正文",
                            );
                        });
                    field_label(ui, "修订文字");
                    widgets::combo("revision", "修订文字")
                        .width(width)
                        .selected_text(self.form.revision_view.label())
                        .show_ui(ui, |ui| {
                            for v in [
                                RevisionView::Final,
                                RevisionView::Original,
                                RevisionView::All,
                            ] {
                                widgets::select_value(
                                    ui,
                                    &mut self.form.revision_view,
                                    v,
                                    v.label(),
                                );
                            }
                        });
                    let half = (width - ui.spacing().item_spacing.x) / 2.;
                    if self.form.csl == CslMode::Off {
                        // 一帧内使用同一行宽，选择数字制后下一帧并排显示两种选项。
                        let numeric = self.form.citation_style == CitationStyle::Numeric;
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width(if numeric { half } else { width });
                                field_label(ui, "引文格式");
                                widgets::combo("citation", "引文格式")
                                    .width(ui.available_width())
                                    .selected_text(self.form.citation_style.label())
                                    .show_ui(ui, |ui| {
                                        for style in [
                                            CitationStyle::Auto,
                                            CitationStyle::AuthorYear,
                                            CitationStyle::Numeric,
                                        ] {
                                            widgets::select_value(
                                                ui,
                                                &mut self.form.citation_style,
                                                style,
                                                style.label(),
                                            );
                                        }
                                    });
                            });
                            if numeric {
                                ui.vertical(|ui| {
                                    ui.set_width(half);
                                    field_label(ui, "数字引文形式");
                                    widgets::combo("numeric", "数字引文形式")
                                        .width(ui.available_width())
                                        .selected_text(self.form.numeric_delimiter.label())
                                        .show_ui(ui, |ui| {
                                            for delimiter in [
                                                NumericDelimiter::Bracket,
                                                NumericDelimiter::Paren,
                                                NumericDelimiter::Superscript,
                                                NumericDelimiter::Both,
                                            ] {
                                                widgets::select_value(
                                                    ui,
                                                    &mut self.form.numeric_delimiter,
                                                    delimiter,
                                                    delimiter.label(),
                                                );
                                            }
                                        });
                                });
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        for (name, value) in [
                            ("参考文献标题", &mut self.form.reference_heading),
                            ("结束标题", &mut self.form.reference_end_heading),
                        ] {
                            ui.vertical(|ui| {
                                ui.set_width(half);
                                field_label(ui, name);
                                ui.add_sized(
                                    [half, CONTROL_HEIGHT],
                                    text_input(value, "自动识别", egui::Id::unique(name)),
                                )
                                .accessible_name(name);
                            });
                        }
                    });
                });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.add(widgets::button("重置核查选项")).clicked() {
                    self.reset_settings();
                }
                if body.content_size.y > body.inner_rect.height() + 1. {
                    ui.small("滚动查看更多");
                }
                dialog_actions(ui, |ui| {
                    if primary_action(ui, "完成", true).clicked() {
                        self.settings_open = false;
                    }
                    cancel = ui
                        .add(widgets::button("取消"))
                        .on_hover_text("Esc")
                        .clicked();
                });
            });
        });
        if modal.is_top_modal && !modal.any_popup_open {
            cancel |= ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            if enter_confirms
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
            {
                self.settings_open = false;
            }
        }
        if cancel || modal.should_close() {
            self.settings_open = false;
        }
        if !self.settings_open {
            let original = ctx.data_mut(|d| d.remove_temp::<CheckForm>(initial).unwrap());
            if cancel {
                self.form = original;
            } else {
                self.save_preferences();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_settings_labels_name_each_edit_and_selector() {
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::configure_fonts(&ctx));
        ctx.enable_accesskit();
        apply_style(&ctx, egui::Theme::Light);
        let mut app = ReferenceCheckerApp {
            settings_open: true,
            form: CheckForm {
                citation_style: CitationStyle::Numeric,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut draw = || {
            crate::gui::test_frame::ui(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(920., 700.))),
                    ..Default::default()
                },
                |root| app.check_settings(root.ctx()),
            )
        };
        draw();
        let tree = draw().platform_output.accesskit_update.unwrap();
        for (name, role) in [
            ("参考文献标题", egui::Role::TextInput),
            ("结束标题", egui::Role::TextInput),
            ("检查范围", egui::Role::ComboBox),
            ("修订文字", egui::Role::ComboBox),
            ("引文格式", egui::Role::ComboBox),
            ("数字引文形式", egui::Role::ComboBox),
        ] {
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, n)| n.label() == Some(name) && n.role() == role),
                "控件缺少读屏名称 {name}"
            );
        }
    }

    #[test]
    fn footer_clears_paper_edges_without_moving_the_actions() {
        for size in [
            vec2(920., 700.),
            vec2(1080., 840.),
            vec2(1366., 768.),
            vec2(1920., 1080.),
        ] {
            let bounds = Rect::from_min_size(pos2(0., 54.), size - vec2(0., 54.));
            let (paper, footer) = document_and_footer(bounds, true);
            let (short, fixed) = document_and_footer(bounds, false);
            assert_eq!(footer, fixed);
            assert!(paper.contains_rect(footer.expand(16.)));
            assert!(short.bottom() < fixed.top());
            assert_eq!(footer.center().x, bounds.center().x);
            assert_eq!(footer.height(), CONTROL_HEIGHT + 24.);
        }
    }

    #[test]
    fn only_the_manuscript_icon_and_choose_button_activate_the_picker() {
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::configure_fonts(&ctx));
        let mut app = ReferenceCheckerApp::default();
        for width in [540., 1120.] {
            let area = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 648.));
            let mut frame = |events| {
                let input = egui::RawInput {
                    screen_rect: Some(area),
                    events,
                    ..Default::default()
                };
                let mut targets = None;
                let out = crate::gui::test_frame::ui(ctx.clone(), input, |root| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(root, |ui| {
                            targets = Some(app.empty_document(ui, false));
                        });
                });
                (targets.unwrap(), out.platform_output.cursor_icon)
            };
            let (icon, button) = frame(vec![]).0;
            let rect = button.rect;
            assert_eq!(rect.size(), vec2(142., CONTROL_HEIGHT));
            for (pos, choose) in [
                (pos2(40., 70.), false),
                (icon.rect.center(), true),
                (icon.rect.right_center() + vec2(12., 0.), false),
                (icon.rect.center_bottom() + vec2(0., 12.), false),
                (rect.center_top() - vec2(0., 40.), false),
                (rect.right_center() + vec2(12., 0.), false),
                (rect.center(), true),
            ] {
                let (_, cursor) = frame(vec![egui::Event::PointerMoved(pos)]);
                assert_eq!(cursor == egui::CursorIcon::PointingHand, choose);
                for pressed in [true, false] {
                    let ((icon, button), _) = frame(vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    }]);
                    assert_eq!(icon.clicked() || button.clicked(), choose && !pressed);
                }
            }
        }
    }
}
