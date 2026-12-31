//! GUI 通用控件、布局辅助和结果表格。

use super::theme;
use super::*;
use citemate::RowSeverity;
use eframe::egui;

mod controls;
pub(super) use controls::*;

pub(super) fn selectable_row(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    selected: bool,
    label: &str,
) -> (egui::Rect, egui::Response) {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, label)
    });
    glass::row(ui, rect, selected, response.hovered());
    if response.has_focus() && response.enabled() {
        glass::focus_ring(ui, rect.shrink(3.5), 6.);
    }
    (rect, response)
}

/// 按父内容列的可用宽度绘制 Frame。
///
/// `egui::Frame` 的背景矩形取自内容的最小矩形；即使内容 ui 设置了最大宽度，
/// 个别固定尺寸控件仍可能扩大该矩形。这里先注册一个绘制占位，再在内容完成后以
/// 调用前捕获的宽度回填背景，保证所有卡片的外框固定在同一左右边界。
fn fixed_width_frame<R>(
    ui: &mut egui::Ui,
    fill: egui::Color32,
    stroke: egui::Stroke,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let outer_left = ui.cursor().min.x;
    let outer_width = ui.available_width();
    let background = ui.painter().add(egui::Shape::Noop);
    let response = egui::Frame::new()
        // 背景和边框由下方的占位 Shape 统一回填；Frame 仅负责内边距与内容布局。
        .fill(egui::Color32::TRANSPARENT)
        .stroke(egui::Stroke::NONE)
        .inner_margin(egui::Margin::symmetric(20, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui)
        });
    let frame_rect = egui::Rect::from_min_max(
        response.response.rect.min,
        egui::pos2(outer_left + outer_width, response.response.rect.max.y),
    );
    ui.painter().set(
        background,
        egui::Shape::Rect(egui::epaint::RectShape::new(
            frame_rect,
            CONTROL_RADIUS,
            fill,
            stroke,
            egui::StrokeKind::Inside,
        )),
    );
    response
}

/// 仅在任务运行期间更新，避免连续重绘占用核查和导出的资源。
pub(super) fn progress_mark(ui: &mut egui::Ui, color: egui::Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(16., 16.), egui::Sense::hover());
    let angle = ui.input(|i| (i.time * 5.) as f32);
    for i in 0..8 {
        let dir = egui::Vec2::angled(angle - i as f32 * std::f32::consts::FRAC_PI_4);
        ui.painter().circle_filled(
            r.center() + dir * 5.6,
            1.45,
            color.gamma_multiply(1. - 0.11 * i as f32),
        );
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(80));
}

pub(super) fn empty_notice(ui: &mut egui::Ui, height: f32, title: &str, detail: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(((height - 60.) * 0.45).max(0.));
        ui.label(heading(title, 17.));
        ui.label(
            egui::RichText::new(detail)
                .size(14.)
                .color(palette(ui).text_dim),
        );
    });
}

pub(super) fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(13.)
            .color(palette(ui).text_dim),
    );
    ui.add_space(5.);
}

pub(super) fn heading(text: &str, size: f32) -> egui::RichText {
    egui::RichText::new(text)
        .size(size)
        .family(egui::FontFamily::Proportional)
}

pub(super) fn command_bar(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    glass::toolbar(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.x = 6.;
        ui.horizontal(content);
    });
}

pub(super) fn bar_rule(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(9., 20.), egui::Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        egui::Stroke::new(1.0_f32, palette(ui).border),
    );
}

/// 格式化文件大小；文件不存在或获取失败时返回空字符串。
pub(super) fn file_size_label(path: &str) -> String {
    let meta = std::fs::metadata(path);
    match meta {
        Ok(meta) => {
            let bytes = meta.len();
            if bytes < 1024 {
                format!("{bytes} B")
            } else if bytes < 1024 * 1024 {
                format!("{:.1} KB", bytes as f64 / 1024.0)
            } else {
                format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
            }
        }
        Err(_) => String::new(),
    }
}

/// 错误卡片：错误色低透明底 + 错误色边框（仅真正的失败使用红色）。
pub(super) fn error_card(ui: &mut egui::Ui, icons: &mut IconCache, title: &str, message: &str) {
    let p = palette(ui);
    let fill = p.error_soft;
    fixed_width_frame(ui, fill, egui::Stroke::new(1.0_f32, p.error), |ui| {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
            icons.paint(ui, rect.shrink(2.0), IconId::AlertTriangle, p.error);
            ui.label(
                egui::RichText::new(title)
                    .size(15.0)
                    .strong()
                    .color(p.status_ink(p.error)),
            );
        });
        ui.label(egui::RichText::new(message).size(13.0).color(p.text));
    });
}

fn shortcut_group(ui: &mut egui::Ui, title: &str, rows: &[(&str, &str)]) {
    ui.label(heading(title, 16.));
    egui::Grid::new(title)
        .num_columns(2)
        .min_col_width(116.)
        .min_row_height(20.)
        .spacing(egui::vec2(12., 5.))
        .show(ui, |ui| {
            for &(key, action) in rows {
                let slot = ui.painter().add(egui::Shape::Noop);
                let key = ui.add_sized(
                    [97., 24.],
                    egui::Label::new(egui::RichText::new(key).size(13.)),
                );
                let rect = egui::Rect::from_center_size(key.rect.center(), egui::vec2(96., 23.));
                ui.painter().set(
                    slot,
                    egui::Shape::Rect(egui::epaint::RectShape::new(
                        rect,
                        7.,
                        glass::sheet(ui),
                        egui::Stroke::new(1.0_f32, palette(ui).border),
                        egui::StrokeKind::Inside,
                    )),
                );
                ui.label(action);
                ui.end_row();
            }
        });
}

pub(super) fn dialog_title(ui: &mut egui::Ui, title: &str) {
    ui.label(heading(title, 20.));
}

/// 按标题、路径和选项实际占用的高度为底部分隔线及操作按钮留位。
pub(super) fn dialog_scroll(ui: &egui::Ui, limit: f32) -> egui::ScrollArea {
    let used = ui.cursor().top() - ui.min_rect().top();
    let actions = CONTROL_HEIGHT + 3. * ui.spacing().item_spacing.y;
    let height = (ui.ctx().content_rect().height() - 64. - used - actions)
        .min(limit)
        .max(CONTROL_HEIGHT);
    egui::ScrollArea::vertical()
        .min_scrolled_height(height)
        .max_height(height)
}

pub(super) fn dialog_actions<T>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> T) -> T {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), content)
        .inner
}

/// 从滚动区下面开始排一行按钮，避免缩窗后操作区仍占用旧窗口的剩余高度。
pub(super) fn dialog_footer<T>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> T) -> T {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), CONTROL_HEIGHT),
        egui::Layout::right_to_left(egui::Align::Center),
        content,
    )
    .inner
}

pub(super) fn read_only_title(ui: &mut egui::Ui, title: &str) -> bool {
    ui.horizontal(|ui| {
        dialog_title(ui, title);
        dialog_actions(ui, |ui| ui.add(button("关闭")).clicked())
    })
    .inner
}

pub(super) fn dialog<T>(
    context: &egui::Context,
    id: &str,
    content: impl FnOnce(&mut egui::Ui) -> T,
) -> egui::ModalResponse<T> {
    let dark = resolved_theme(context) == egui::Theme::Dark;
    let shade = theme::SHADE.gamma_multiply(if dark { 0.52 } else { 0.32 });
    let id = egui::Id::unique(id);
    let area = egui::Modal::default_area(id)
        .default_height(context.content_rect().height() - 64.)
        .order(egui::Order::Middle)
        .constrain_to(context.content_rect());
    egui::Modal::new(id)
        .area(area)
        .frame(egui::Frame::NONE)
        .backdrop_color(shade)
        .show(context, |ui| glass::dialog(ui, content))
}

pub(super) fn draw_help_modal(context: &egui::Context, open: &mut bool, icons: &mut IconCache) {
    let p = palette_ctx(context);
    let modal = dialog(context, "help_shortcuts", |ui| {
        ui.set_width(516.);
        ui.set_max_height(context.content_rect().height() - 90.);
        if read_only_title(ui, "帮助与快捷键") {
            *open = false;
        }
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            shortcut_group(
                ui,
                "文稿与核查",
                &[
                    ("Ctrl+O", "打开或更换 Word 文稿"),
                    ("Ctrl+Enter", "在选稿页按当前设置核查，在结果页按上次设置复查"),
                    ("F5", "保存 Word 文稿后复查，点「查看变化」对比"),
                    ("Ctrl+S", "打开导出窗口，选择 Word 副本或 CSV 明细"),
                    ("F1", "打开帮助与快捷键"),
                    ("Esc", "关闭帮助，或从复核区返回明细，再返回设置"),
                ],
            );
            ui.separator();
            shortcut_group(
                ui,
                "查找与复核",
                &[
                    ("Ctrl+F", "搜索当前列表，清单为空时搜索全部明细"),
                    ("↑  /  ↓", "查看上一项或下一项，同类格式问题逐处查看"),
                    ("空格", "标为已复核并继续，匹配结果不变"),
                    ("Ctrl+Z", "撤销上一次复核标记或手动纠错"),
                ],
            );
            ui.label(
                egui::RichText::new("输入文字时，方向键、空格和 Ctrl+Z 用于编辑。点回清单后再按 F5。")
                    .size(13.)
                    .color(p.text_dim),
            );
            ui.separator();
            ui.label(heading("核对原文", 16.));
            ui.label("选中一条问题，对照原句和文末候选。要改稿，先在 Word 中打开原稿，再点「定位到 Word」。未打开的文件会以只读方式打开。右键点定位按钮可复制原文。");
            ui.label("展开「逐条复核」可单独标记引文或文献。「已复核 1/2」表示这组还有一条待复核。底栏显示全稿进度。用相同路径和核查选项重开文稿，未变化的问题会保留标记。");
            ui.label("保存改稿后按 F5，点「查看变化」。切换「新增」「仍有」「不再出现」查看各类记录。「不再出现」显示上次的原文，只供对照。");
            ui.separator();
            ui.label(heading("程序读错了怎么办", 16.));
            ui.label("正文漏读时，在「全文查漏」里点疑点，选「确认为引文」，或拖选同段原文，点「设为引文」。误识别可选「这不是引文」。");
            ui.label("文末条目读错时，在「文献与引用」选中条目，点「文献纠错」修正字段、拆分或合并条目。");
            ui.label("纠错会重新核查，保留 Word 原文。其他文稿中相同的内容也可能沿用纠错，可在「更多 → 纠错记忆」查看或删除。「仅做标记」只供本次复核。");
            ui.separator();
            ui.label(heading("导出与替换", 16.));
            ui.label("要在 Word 中查看问题原因，选「高亮 Word 副本」，勾选「添加问题批注」。导出覆盖全稿，完成后可复制文件路径。");
            ui.label("选定期刊后，在「文献写法」对照原文和建议。替换默认写入修订副本。直接修改原稿前请核对文件和勾选项，确认后程序会先备份。");
            ui.label("点击知网、谷歌学术等站点会将检索框中的文字发送给该站点。「打开原文」只使用 DOI。");
            ui.horizontal(|ui| {
                ui.add(icons.image(ui, IconId::Shield, 16., p.icon));
                ui.small(format!(
                    "核查只读。修改目标和显示偏好见「更多 → 应用设置」。    v{}",
                    env!("CARGO_PKG_VERSION")
                ));
            });
        });
    });
    if modal.should_close() {
        *open = false;
    }
}

/// 状态 → 语义色：绿=通过，黄=待定，红=缺失或问题，蓝=诊断提示。
///
/// “缺失条目”带候选时仍需人工确认，属于待定；没有候选的缺失才标红。
pub(super) fn status_color(p: &theme::ThemeColors, row: &AuditRow) -> egui::Color32 {
    match row.kind() {
        Some(
            AuditKind::Citation(CitationStatus::Matched)
            | AuditKind::Reference(ReferenceStatus::Cited),
        ) => p.success,
        _ if row.pending_confirmation() => p.warning,
        Some(AuditKind::CheckNotice) => p.accent,
        _ => match row.level() {
            Some(RowSeverity::Error) => p.error,
            Some(RowSeverity::Warning) => p.warning,
            _ => p.text_dim,
        },
    }
}

fn result_table_status_label(row: &AuditRow) -> &str {
    use AuditKind::*;
    match row.kind() {
        Some(Citation(CitationStatus::Matched) | Reference(ReferenceStatus::Cited)) => "已匹配",
        _ if row.pending_confirmation() => "待确认",
        Some(Citation(CitationStatus::Missing)) => "缺失",
        Some(Reference(ReferenceStatus::Uncited)) => "未引用",
        Some(CheckNotice | DuplicateKey) => "提示",
        Some(MixedFormat) => "混用",
        Some(CslCitation) => "格式",
        Some(CslBibliography) => "文末格式",
        Some(CslSummary) => "规范",
        Some(CslRecommendation) => "推荐",
        Some(PossibleMiss) => "疑似漏引",
        Some(FieldConsistent) => "字段",
        Some(FieldConflict) => "域冲突",
        Some(FieldPending) => "核对域",
        Some(StyleDeviation) => "偏离",
        Some(StyleUncertain) => "不确定",
        Some(Citation(CitationStatus::Unparseable) | Reference(ReferenceStatus::Unparseable)) => {
            "需要处理"
        }
        _ if row.category() == Some(RowCategory::Diagnostic) => "提示",
        _ => &row.status,
    }
}

fn category_label(row: &AuditRow) -> &str {
    match row.category() {
        Some(RowCategory::Citation) => "引文",
        Some(RowCategory::Reference) => "文献",
        _ => &row.category,
    }
}

/// 类别单元格颜色：诊断行沿用自身状态的语义色，避免“诊断”被显示为蓝色强调色。
pub(super) fn category_color(p: &theme::ThemeColors, row: &AuditRow) -> egui::Color32 {
    if row.category() == Some(RowCategory::Diagnostic) {
        status_color(p, row)
    } else {
        p.text
    }
}

/// 明细用窄色条和文字表达状态。
pub(super) fn status_cell(ui: &mut egui::Ui, width: f32, row: &AuditRow) {
    let p = palette(ui);
    let color = status_color(p, row);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 22.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let galley = painter.layout_no_wrap(
        result_table_status_label(row).to_owned(),
        egui::FontId::proportional(12.0),
        p.status_ink(color),
    );
    let fill = if color == p.success {
        p.success_soft
    } else if color == p.warning {
        p.warning_soft
    } else if color == p.error {
        p.error_soft
    } else {
        p.info_soft
    };
    let bar = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 3., rect.center().y),
        egui::vec2(3., 15.),
    );
    painter.rect_filled(bar, 1.5, color);
    if response.hovered() {
        painter.rect_filled(rect.shrink2(egui::vec2(6., 1.)), 10., fill);
    }
    painter.galley(
        egui::pos2(
            rect.center().x - galley.size().x / 2.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        p.status_ink(color),
    );
    response.on_hover_text(row.status.clone());
}

/// 上个视图的滚轮余量。新的滚轮事件或拖动立即接管。
pub(super) fn residual_scroll(ui: &egui::Ui) -> bool {
    ui.input(|i| i.is_scrolling() && i.time_since_last_scroll() > 0. && !i.pointer.any_down())
}

/// 现代数据表：横向 ScrollArea、固定最小宽度、列宽预扣 cell 间距、说明列自动换行。
/// 表格最小宽度 1000px：窗口窄于此值时出现横向滚动条；否则按 viewport 自适应。
///
/// 结果页缓存负责筛选结果、可变行高和前缀偏移；这里通过 `show_viewport` 只布局
/// 当前可见行，避免“全部状态”下每帧创建数百甚至数千个文本控件。
pub(super) fn draw_audit_table(
    ui: &mut egui::Ui,
    result: &CheckResult,
    cache: &mut ResultViewCache,
    icons: &mut IconCache,
) {
    let all_rows = &result.rows;
    let p = palette(ui);
    if cache.visible_indices.is_empty() {
        empty_notice(
            ui,
            ui.available_height(),
            "当前筛选无记录",
            "请更换关键词或调整核查类别和筛选条件。",
        );
        return;
    }
    let headers = ["类别", "核查状态", "引文或原文", "说明", "操作"];
    const MIN_TABLE_WIDTH: f32 = 1000.0;
    const ROW_SPACING: f32 = 12.0;
    let card_width = ui.available_width();
    let table_width = card_width.max(MIN_TABLE_WIDTH);
    let widths = column_widths_for_width(table_width, ROW_SPACING);
    let reflow_y = cache.reflow_table(ui, table_width);
    let visible_count = cache.visible_indices.len();

    let mut toggle_row = None;
    let viewport_height = (ui.available_height() - 105.0).max(48.0);

    egui::ScrollArea::horizontal()
        // 横向滚动时表头和内容同步移动。
        .id_salt("audit_table_horizontal")
        // 表格内容允许保持最小宽度并横向滚动，但滚动区外框必须服从卡片内容宽度，
        // 否则 1000px 的表格内容会把明细卡片整体撑出上方卡片的左右边界。
        .min_scrolled_width(card_width)
        .max_width(card_width)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.set_min_width(table_width);

            // 表头
            egui::Frame::new()
                .fill(glass::sheet(ui))
                .corner_radius(8.)
                .inner_margin(egui::Margin::symmetric(12, 7))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = ROW_SPACING;
                    ui.horizontal(|ui| {
                        for (header, width) in headers.iter().zip(widths) {
                            // 与数据行 cell 完全一致（高度 22 + .truncate()）：add_sized
                            // 内部用 `Layout::centered_and_justified`，单子项 +
                            // `with_main_justify(true)` 的实际水平起点受 Label 配置
                            // 影响；表头若用 18 高且无 truncate，字形会比数据行
                            // 右偏数像素（窄窗口横向滚动后肉眼可见）。
                            ui.add_sized(
                                [width, 22.0],
                                egui::Label::new(heading(header, 13.).color(p.text_dim))
                                    .halign(egui::Align::Min)
                                    .truncate(),
                            );
                        }
                    });
                });
            ui.add_space(4.0);

            // 数据行使用独立的垂直视口。行高由缓存中的 detail galley 决定，保留完整
            // 自动换行；只渲染当前视口附近的行，tooltip 仍绑定到实际说明文本。
            let mut scroll = egui::ScrollArea::vertical().id_salt("audit_table_vertical");
            if let Some(y) = reflow_y {
                scroll = scroll.vertical_scroll_offset(y);
            }
            let body = scroll
                .min_scrolled_height(viewport_height)
                .max_height(viewport_height)
                .auto_shrink([false, false])
                .show_viewport(ui, |ui, viewport| {
                    let total_height = cache.table_total_height();
                    ui.set_min_width(table_width);
                    ui.set_min_height(total_height);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let range = cache.visible_table_range(viewport);
                    cache.drawn_rows = range.len();
                    if range.is_empty() {
                        return;
                    }
                    ui.skip_ahead_auto_ids(range.start);
                    ui.add_space(cache.row_offset(range.start));
                    let divider = glass::row_divider(ui);

                    for local_index in range {
                        let source_index = cache.visible_indices[local_index];
                        let row = &all_rows[source_index];
                        let display = &cache.rows[source_index];
                        let row_height = cache.row_height(local_index);
                        let content_height = cache.base_height(local_index);
                        let expanded = cache.expanded.contains(&source_index);
                        // 预算行矩形用于 hover 检测（无闪烁）。
                        let row_rect = egui::Rect::from_min_size(
                            ui.cursor().min,
                            egui::vec2(table_width, row_height),
                        );
                        let hovered = ui.rect_contains_pointer(row_rect);
                        glass::row(ui, row_rect, expanded, hovered);
                        egui::Frame::new()
                            .inner_margin(egui::Margin::symmetric(12, 6))
                            .show(ui, |ui| {
                                ui.set_min_height(content_height);
                                ui.set_width(table_width - 24.0);
                                ui.spacing_mut().item_spacing.y = CONTROL_GAP;
                                ui.spacing_mut().item_spacing.x = ROW_SPACING;
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        [widths[0], 22.0],
                                        egui::Label::new(
                                            egui::RichText::new(category_label(row))
                                                .size(13.0)
                                                .color(p.status_ink(category_color(p, row))),
                                        )
                                        .halign(egui::Align::Min)
                                        .truncate(),
                                    );
                                    status_cell(ui, widths[1], row);
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(widths[2], content_height),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            ui.set_min_width(widths[2]);
                                            let response = ui
                                                .add(
                                                    egui::Label::new(
                                                        egui::RichText::new(&row.raw_text)
                                                            .size(cache.reading - 1.)
                                                            .color(p.text),
                                                    )
                                                    .wrap()
                                                    .halign(egui::Align::Min),
                                                )
                                                .on_hover_text("点击展开或收起详情");
                                            if response.interact(egui::Sense::click()).clicked() {
                                                toggle_row = Some(source_index);
                                            }
                                        },
                                    );
                                    let detail = display.detail.as_str();
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(widths[3], content_height),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            ui.set_min_width(widths[3]);
                                            ui.add(
                                                egui::Label::new(detail_job(
                                                    detail,
                                                    p.text,
                                                    cache.reading,
                                                ))
                                                .wrap()
                                                .halign(egui::Align::Min),
                                            )
                                            .on_hover_text(&display.tooltip);
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(widths[4], content_height),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            let detail = choice(
                                                if expanded { "收起" } else { "详情" },
                                                expanded,
                                            );
                                            if ui
                                                .add_sized([widths[4], CONTROL_HEIGHT], detail)
                                                .clicked()
                                            {
                                                toggle_row = Some(source_index);
                                            }
                                            let copied =
                                                cache.copied.is_some_and(|(index, when)| {
                                                    index == source_index
                                                        && when.elapsed().as_secs_f32() < 1.5
                                                });
                                            if copied {
                                                ui.label(
                                                    egui::RichText::new("已复制")
                                                        .size(11.0)
                                                        .color(p.status_ink(p.success)),
                                                );
                                                ui.ctx().request_repaint_after(
                                                    std::time::Duration::from_millis(100),
                                                );
                                            } else if copy_cell(
                                                ui,
                                                widths[4],
                                                icons,
                                                audit_copy_label(row),
                                            ) {
                                                ui.ctx().copy_text(audit_copy_text(row));
                                                cache.copied =
                                                    Some((source_index, std::time::Instant::now()));
                                                ui.ctx().request_repaint();
                                            }
                                        },
                                    );
                                });
                                if expanded {
                                    ui.add_space(8.0 - ui.spacing().item_spacing.y);
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&display.expanded_detail)
                                                .size(cache.reading - 1.)
                                                .color(p.text),
                                        )
                                        .wrap(),
                                    );
                                    ui.push_id(source_index, |ui| lookup::row(ui, result, row));
                                }
                            });
                        if local_index + 1 < visible_count {
                            let (line_rect, _) = ui.allocate_exact_size(
                                egui::vec2(table_width, 1.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(line_rect, 0.0, divider);
                        }
                    }
                });
            // 新筛选尚未稳定时，上一张表的滚轮余量不能带走首行。新的滚动或拖动立即接管。
            if cache.scroll_y.is_some() || !residual_scroll(ui) {
                cache.scroll_y = Some(body.state.clamped_offset().y);
            }
        });

    if let Some(index) = toggle_row {
        cache.toggle_expanded(index);
        ui.ctx().request_repaint();
    }
    ui.add_space(10.0);
    // 仅保留筛选后的记录数。
    ui.label(
        egui::RichText::new(format!("共 {visible_count} 条"))
            .size(13.)
            .color(p.text_dim),
    );
}

pub(super) fn source_context(section: &str, location: &str) -> Option<String> {
    let part = location.split("段落").next().unwrap().trim();
    match (section.trim(), part) {
        ("", "" | "正文") => None,
        (s, "" | "正文") => Some(s.to_owned()),
        ("", part) => Some(part.to_owned()),
        (s, part) => Some(format!("{s}　{part}")),
    }
}

/// 说明列文本：显示统一的简短结论，并保留完整候选文本供直接对照。
pub(super) fn audit_detail(row: &AuditRow) -> String {
    if row.kind() == Some(AuditKind::Citation(CitationStatus::Matched))
        && !row.reference_text.is_empty()
    {
        return format!("匹配 #{}：{}", row.reference_id, row.reference_text);
    }
    if row.kind() == Some(AuditKind::CslRecommendation) && !row.candidates.is_empty() {
        return format!("{}\n{}", row.message, row.candidates.replace(" | ", "\n"));
    }
    let mut text = row
        .candidate_reason()
        .unwrap_or_else(|| row.concise_message());
    if !row.candidates.trim().is_empty() {
        text.push('\n');
        text.push_str("候选：");
        text.push_str(&row.candidates.replace(" | #", "\n候选：#"));
    }
    text
}

/// 说明列悬停文本：完整保留原始说明、候选和匹配参考文献。
pub(super) fn audit_detail_tooltip(row: &AuditRow) -> String {
    let mut text = row.message.clone();
    if row.kind() == Some(AuditKind::Citation(CitationStatus::Matched))
        && !row.reference_text.is_empty()
    {
        if !text.trim().is_empty() {
            text.push('\n');
        }
        text.push_str(&format!(
            "匹配 #{}：{}",
            row.reference_id, row.reference_text
        ));
    }
    if !row.candidates.is_empty() {
        if !text.trim().is_empty() {
            text.push('\n');
        }
        text.push_str("候选：");
        text.push_str(&row.candidates);
    }
    if text.trim().is_empty() {
        audit_detail(row)
    } else {
        text
    }
}

/// 复制明细行时只复制待处理对象本身：缺失引文复制正文引文，未被引用复制参考文献。
pub(super) fn audit_copy_text(row: &AuditRow) -> String {
    match row.category() {
        Some(RowCategory::Reference) if !row.reference_text.trim().is_empty() => {
            row.reference_text.clone()
        }
        Some(RowCategory::Diagnostic) if !row.message.trim().is_empty() => row.message.clone(),
        _ => row.raw_text.clone(),
    }
}

pub(super) fn audit_copy_label(row: &AuditRow) -> &'static str {
    match (row.category(), row.kind()) {
        (Some(RowCategory::Citation), Some(AuditKind::Citation(CitationStatus::Missing))) => {
            "复制缺失引文"
        }
        (Some(RowCategory::Reference), Some(AuditKind::Reference(ReferenceStatus::Uncited))) => {
            "复制未引用参考文献"
        }
        (Some(RowCategory::Citation), _) => "复制引文",
        (Some(RowCategory::Reference), _) => "复制参考文献",
        (Some(RowCategory::Diagnostic), _) => "复制提示",
        (None, _) => "复制对象",
    }
}

/// 明细行的紧凑复制按钮：只在行内提供图标，完整文字通过 tooltip 与剪贴板输出。
fn copy_cell(ui: &mut egui::Ui, width: f32, icons: &mut IconCache, tooltip: &str) -> bool {
    let image = icons
        .image(ui, IconId::Clipboard, 16., palette(ui).icon)
        .alt_text(tooltip);
    ui.add_sized([width, CONTROL_HEIGHT], framed(egui::Button::image(image)))
        .on_hover_text(tooltip)
        .clicked()
}

/// 表列宽：5 列按 10/13/29/42/6 分配（状态列更紧凑，说明列保留更多空间）；预先扣除
/// 两侧内边距与 (列数-1) × spacing 避免撑爆 Frame。
/// 接收显式 `table_width` 而非 `ui.available_width()`，因为 ScrollArea 内部 ui 的
/// available_width 在不同情况下语义不一致。
pub(super) fn column_widths_for_width(table_width: f32, spacing: f32) -> [f32; 5] {
    let spacing_total = 4.0 * spacing;
    let content = (table_width - 24.0 - spacing_total).max(0.0);
    [
        content * 0.10, // 类别
        content * 0.13, // 本地状态
        content * 0.29, // 引文 / 原文
        content * 0.42, // 说明（自动换行）
        content * 0.06, // 操作
    ]
}

/// 突出首行依据，候选全文逐条换行；测量与绘制共用同一文本布局。
pub(super) fn detail_job(text: &str, color: egui::Color32, reading: f32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let (headline, rest) = text.split_once('\n').unwrap_or((text, ""));
    job.append(
        headline,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(reading),
            color,
            ..Default::default()
        },
    );
    if !rest.is_empty() {
        job.append(
            &format!("\n{rest}"),
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::proportional(reading - 1.),
                color,
                ..Default::default()
            },
        );
    }
    job
}

pub(super) fn audit_expanded_detail(row: &AuditRow, context: Option<&str>) -> String {
    let mut lines = vec![format!("核查状态：{}", row.status)];
    if let Some(context) = source_context(&row.section, &row.location) {
        lines.push(context);
    }

    if let Some(context) = context.filter(|text| !text.is_empty()) {
        lines.push(format!("正文上下文：{context}"));
    } else if row.category() == Some(RowCategory::Reference) {
        lines.push(format!("参考文献：{}", audit_copy_text(row)));
    }
    lines.push(format!("判定原因：{}", audit_detail_tooltip(row)));
    if !row.evidence.is_empty() {
        lines.push(row.evidence.join("\n"));
    }
    lines.join("\n")
}
