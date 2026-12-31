//! GUI 设置页、核查结果和查看操作。

use super::widgets::*;
use super::*;

impl ReferenceCheckerApp {
    fn result_commands(&mut self, ui: &mut egui::Ui) {
        let busy = self.checking();
        command_bar(ui, |ui| {
            let back = self
                .icon_cache
                .image(ui, IconId::Back, 18., palette(ui).text);
            if ui
                .add_enabled(
                    !busy,
                    widgets::framed(egui::Button::image_and_text(
                        back,
                        egui::RichText::new("核查设置").text_style(egui::TextStyle::Button),
                    )),
                )
                .clicked()
            {
                self.return_to_setup();
                ui.disable();
            }
            bar_rule(ui);
            let item = self.session.result.as_ref().unwrap();
            let path = &item.document.input;
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let rank = item.document.result.csl_ranking.as_ref();
            let reserve = if rank.is_some() { 560. } else { 450. };
            let journal = &item.document.options.csl;
            let title = match journal {
                CslMode::Off | CslMode::Recommend => name.to_string(),
                other => format!("{name}　·　{}", other.label()),
            };
            let width = (ui.available_width() - reserve).max(96.);
            ui.allocate_ui_with_layout(
                egui::vec2(width, CONTROL_HEIGHT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_width(width);
                    ui.add(egui::Label::new(heading(&title, 15.)).truncate())
                        .on_hover_text(path.display().to_string());
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.tools_menu(ui);
                if self.session.result.is_none() {
                    return;
                }
                if self.app_settings || self.page_blocked() {
                    ui.disable();
                }
                if ui
                    .add_enabled(self.can_export(), widgets::button("导出…"))
                    .on_hover_text("导出高亮 Word 副本或 CSV 明细　Ctrl+S")
                    .on_disabled_hover_text("等待文稿处理完成")
                    .clicked()
                {
                    self.export.open();
                    ui.disable();
                }
                if let Some(rank) = self
                    .session
                    .result
                    .as_ref()
                    .unwrap()
                    .document
                    .result
                    .csl_ranking
                    .as_ref()
                {
                    if ui.add_enabled(!busy, widgets::button("查看推荐")).clicked() {
                        self.style_picker = Some(StylePicker::new(Some(rank), &self.recent_styles));
                        ui.disable();
                    }
                }
                let refresh = self
                    .icon_cache
                    .image(ui, IconId::Refresh, 16., palette(ui).text);
                if ui
                    .add_enabled(
                        !busy,
                        widgets::framed(egui::Button::image_and_text(
                            refresh,
                            egui::RichText::new("重新核查").text_style(egui::TextStyle::Button),
                        )),
                    )
                    .on_hover_text("F5")
                    .clicked()
                {
                    self.recheck();
                }
            });
        });
    }

    pub(super) fn show_audit(&mut self, filter: DetailFilter, query: String) {
        self.desk.remember_group();
        self.desk.full_text = false;
        self.desk.open = false;
        self.desk.filter = filter;
        self.desk.query = query;
        self.desk.category = None;
    }

    /// 核查明细：搜索、类别、状态及数据表。
    ///
    /// 结果数据和筛选状态作为独立借用传入，避免为了满足 Rust 借用规则而复制
    /// 整个 `CheckResult`。返回的计时只在 WRC_PERF=1 时被记录。
    fn draw_audit_section(
        ui: &mut egui::Ui,
        result: &CheckResult,
        cache: &mut ResultViewCache,
        icons: &mut IconCache,
        search_query: &str,
        status_filter: &mut DetailFilter,
        category_filter: Option<RowCategory>,
    ) -> ResultViewMetrics {
        let p = palette(ui);
        let needs_review = cache.stats.needs_review;
        let mut filter_ms = 0.0;
        let mut table_ms = 0.0;
        ui.scope(|ui| {
            ui.add_space(4.0);

            let filter_start = std::time::Instant::now();
            cache.sync_filters(
                result.rows.as_slice(),
                search_query,
                *status_filter,
                category_filter,
            );
            filter_ms = filter_start.elapsed().as_secs_f64() * 1000.0;

            let table_start = std::time::Instant::now();
            cache.drawn_rows = 0;
            let default_attention_view = cache.visible_indices.is_empty()
                && *status_filter == DetailFilter::NeedsAttention
                && search_query.trim().is_empty()
                && category_filter.is_none();
            if default_attention_view && needs_review == 0 {
                ui.add_space(8.0);
                ui.vertical_centered(|ui| {
                    let title = if cache.stats.total_citations == 0 {
                        "未检测到正文引文"
                    } else {
                        "未发现对应问题"
                    };
                    let color = if cache.stats.total_citations == 0 {
                        p.text_dim
                    } else {
                        p.status_ink(p.success)
                    };
                    ui.label(egui::RichText::new(title).size(15.0).strong().color(color));
                });
            } else {
                draw_audit_table(ui, result, cache, icons);
            }
            table_ms = table_start.elapsed().as_secs_f64() * 1000.0;
            if default_attention_view && ui.add(widgets::button("显示全部")).clicked() {
                *status_filter = DetailFilter::All;
            }
        });

        ResultViewMetrics {
            filter_ms,
            table_ms,
            total_rows: result.rows.len(),
            visible_rows: cache.drawn_rows,
            ..ResultViewMetrics::default()
        }
    }

    pub(super) fn draw_results_view(&mut self, ui: &mut egui::Ui) -> Option<ResultViewMetrics> {
        let page = self.session.result.as_mut()?;
        if self.zotero_enabled && page.zotero.poll(ui.ctx(), &page.document) {
            self.desk.invalidate_reference_list();
        }
        self.result_commands(ui);
        // 读屏操作可在同一帧连续到达。离开结果或打开弹窗后，原页面不再接收操作。
        if self.session.screen != AppScreen::Results || self.app_settings {
            return None;
        }
        if self.page_blocked() {
            ui.disable();
        }
        egui::Frame::NONE
            .inner_margin(10.)
            .show(ui, |ui| {
                let frame = egui::Frame::NONE.inner_margin(egui::Margin::symmetric(16, 10));
                glass::reading_panel(ui, frame, |ui| {
                    ui.set_min_size(ui.available_size());
                    ui.push_id(egui::IdSalt::new(&self.session.path), |ui| {
                        self.result_body(ui)
                    })
                    .inner
                })
            })
            .inner
    }

    fn result_body(&mut self, ui: &mut egui::Ui) -> Option<ResultViewMetrics> {
        let view_start = std::time::Instant::now();
        let page = self.session.result.as_ref()?;
        if let Some(query) = self.desk.word.run(ui, &page.document) {
            if query.is_empty() {
                ui.memory_mut(|m| m.request_focus(egui::Id::unique("audit_search")));
            }
            if self.desk.full_text {
                self.desk.find_in_text(query);
            } else {
                self.show_audit(DetailFilter::All, query);
            }
        }
        self.edit_bar(ui);
        let page = self.session.result.as_mut()?;
        self.desk.buttons(
            ui,
            &mut self.icon_cache,
            &page.document.result,
            &mut page.cache,
        );
        if let Some(error) = self.session.error_message.clone() {
            error_card(ui, &mut self.icon_cache, "核查失败", &error);
        }
        if let Some(error) = &self.correction_store.error {
            error_card(ui, &mut self.icon_cache, "本次核查未沿用纠错记忆", error);
        }
        if let Some(error) = &self.desk.progress_error {
            error_card(ui, &mut self.icon_cache, "复核进度未保存", error);
        }

        page.cache.reading = self.reading as f32;
        if self.zotero_enabled && !self.desk.full_text {
            self.desk.library_bar(ui, page);
        }
        if self.desk.open {
            self.desk.reading = self.reading;
            if self.session.error_message.is_none() {
                self.desk
                    .overview(ui, page.cache.stats, &page.document.result);
            }
            if let Some(item) = self
                .desk
                .content(ui, &page.document.result, page.zotero.report())
            {
                self.edits
                    .preview_one(ui.ctx(), self.target_mode, &page.document, item);
            }
            return Some(ResultViewMetrics {
                result_view_ms: view_start.elapsed().as_secs_f64() * 1000.,
                total_rows: page.document.result.rows.len(),
                ..Default::default()
            });
        }
        let metrics = Self::draw_audit_section(
            ui,
            &page.document.result,
            &mut page.cache,
            &mut self.icon_cache,
            &self.desk.query,
            &mut self.desk.filter,
            self.desk.category,
        );

        Some(ResultViewMetrics {
            result_view_ms: view_start.elapsed().as_secs_f64() * 1000.0,
            ..metrics
        })
    }
}
