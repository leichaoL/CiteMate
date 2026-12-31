//! 两个页面共用主题、帮助和本机偏好入口。
use super::widgets::{bar_rule, checkbox};
use super::*;

fn effect_switch(ui: &mut egui::Ui, value: &mut bool, label: &str) -> egui::Response {
    ui.allocate_ui_with_layout(
        egui::vec2(120., widgets::CONTROL_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(120.);
            checkbox(ui, value, label)
        },
    )
    .inner
}

fn finish_adjustment(slider: &egui::Response) -> bool {
    if slider.changed() {
        slider.ctx.request_repaint();
    }
    slider.drag_stopped() || (slider.changed() && !slider.dragged())
}

impl ReferenceCheckerApp {
    pub(super) fn transparency_choice(&mut self, ui: &mut egui::Ui) {
        let mut save = false;
        ui.horizontal(|ui| {
            let mut translucent = !self.display.opaque;
            if effect_switch(ui, &mut translucent, "透明效果").changed() {
                self.display.opaque = !translucent;
                save = true;
            }
            if translucent {
                save |= finish_adjustment(&widgets::transparency_slider(
                    ui,
                    &mut self.display.transparency,
                ));
                let range = preferences::TRANSPARENCY_RANGE;
                let (low, high) = (*range.start(), *range.end());
                let normal = preferences::initial_transparency();
                save |= widgets::segmented(
                    ui,
                    "transparency_presets",
                    &mut self.display.transparency,
                    &[
                        (low, &format!("低 {low}%")),
                        (normal, &format!("默认 {normal}%")),
                        (high, &format!("高 {high}%")),
                    ],
                    318.,
                );
            }
        });
        if !self.display.opaque {
            ui.horizontal(|ui| {
                save |= effect_switch(ui, &mut self.display.blur, "实时背景模糊")
                    .on_hover_text("关闭后可直接透视，重新开启会恢复上次的模糊程度。")
                    .changed();
                #[cfg(windows)]
                if let Some(reason) = self
                    .window_blur
                    .as_ref()
                    .and_then(backdrop::Window::fixed_reason)
                {
                    ui.label("此设备使用系统固定模糊，仅支持开关。")
                        .on_hover_text(reason);
                    return;
                }
                let mut amount = self.display.effective_blur();
                let slider = widgets::blur_slider(ui, &mut amount);
                if slider.changed() {
                    self.display.adjust_blur(amount);
                }
                save |= finish_adjustment(&slider);
                ui.label(
                    egui::RichText::new("0 关闭，数值越大，窗后越模糊").color(palette(ui).text_dim),
                );
            });
            if let Some(error) = &self.display.blur_error {
                ui.colored_label(ui.visuals().warn_fg_color, "背景效果不可用，已使用实色底。")
                    .on_hover_text(error);
            }
        }
        if save {
            ui.ctx().request_repaint();
            self.save_preferences();
        }
    }

    pub(super) fn theme_button(&mut self, ui: &mut egui::Ui) {
        let p = palette(ui);
        let dark = resolved_theme(ui.ctx()) == egui::Theme::Dark;
        let icon = if dark { IconId::Sun } else { IconId::Moon };
        let color = ui.visuals().override_text_color.unwrap_or(p.icon);
        let image = self
            .icon_cache
            .image(ui, icon, 18., color)
            .alt_text("切换主题");
        if widgets::square(ui, widgets::framed(egui::Button::image(image)))
            .on_hover_text("切换主题")
            .clicked()
        {
            self.display.active_theme = if dark {
                egui::Theme::Light
            } else {
                egui::Theme::Dark
            };
            self.display.theme_choice = match self.display.active_theme {
                egui::Theme::Dark => settings::Appearance::Dark,
                egui::Theme::Light => settings::Appearance::Light,
            };
            self.display.theme_choice.apply(ui.ctx());
            self.save_preferences();
            apply_style(ui.ctx(), self.display.active_theme);
        }
    }

    pub(super) fn help_button(&mut self, ui: &mut egui::Ui) {
        let p = palette(ui);
        let icon = self.icon_cache.image(
            ui,
            IconId::HelpCircle,
            16.,
            ui.visuals().override_text_color.unwrap_or(p.icon),
        );
        if ui
            .add(widgets::framed(egui::Button::image_and_text(
                icon,
                egui::RichText::new("帮助与快捷键").text_style(egui::TextStyle::Button),
            )))
            .on_hover_text("F1 打开帮助")
            .clicked()
        {
            self.show_help = true;
        }
    }

    pub(super) fn tools_menu(&mut self, ui: &mut egui::Ui) {
        self.theme_button(ui);
        bar_rule(ui);
        self.help_button(ui);
        widgets::menu(ui, "更多", |ui| {
            if self.show_help {
                ui.close();
                return;
            }
            if self.session.screen == AppScreen::Results {
                let busy = self.checking();
                if ui
                    .add_enabled(!busy, widgets::button("更换文稿…    Ctrl+O"))
                    .clicked()
                {
                    ui.close();
                    self.reselect_document();
                }
                widgets::submenu(ui, "核查统计", |ui| {
                    let page = self.session.result.as_ref().unwrap();
                    let stats = page.cache.stats;
                    let doc = &page.document;
                    ui.label(format!(
                        "引文 {} 处　文献 {} 条",
                        stats.total_citations, stats.total_references
                    ));
                    ui.label(format!("匹配 {}", match_rate_text(stats)));
                    ui.label(format!(
                        "缺失 {}　未引用 {}　提示 {}",
                        stats.missing, stats.uncited, stats.tips
                    ));
                    ui.separator();
                    ui.label(doc.result.citation_style.label());
                    ui.label(if doc.options.include_notes {
                        "正文、脚注和尾注"
                    } else {
                        "仅正文"
                    });
                    ui.label(doc.options.revision_view.label());
                    ui.label(format!(
                        "参考文献标题　{}",
                        doc.result.reference_heading.text
                    ));
                    if let Some(end) = &doc.options.reference_end_heading {
                        ui.label(format!("结束标题　{end}"));
                    }
                    if let Some(summary) = &page.cache.csl_summary {
                        ui.label(summary);
                    }
                });
                self.desk.word.selection(ui);
                if !busy {
                    self.desk.reset_progress_menu(ui);
                }
                ui.separator();
            } else if self.session.path.is_empty() && !self.checking() {
                if ui.add(widgets::button("期刊格式…")).clicked() {
                    self.choose_journal();
                    ui.close();
                    return;
                }
                if ui.add(widgets::button("核查选项")).clicked() {
                    self.settings_open = true;
                    ui.close();
                    return;
                }
                ui.separator();
            }
            if ui
                .add_enabled(!self.checking(), widgets::button("纠错记忆"))
                .clicked()
            {
                self.open_memory_manager();
                ui.close();
            }
            if ui.add(widgets::button("应用设置")).clicked() {
                self.app_settings = true;
                ui.close();
            }
            if ui.add(widgets::button("关于引文助手")).clicked() {
                self.about = Some(Default::default());
                ui.close();
            }
        });
    }
}
