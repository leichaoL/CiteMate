//! GUI 纯逻辑回归测试。

use super::theme;
use super::widgets::*;
use super::*;
use citemate::Paragraph;
use citemate::SummaryStats;
use std::path::{Path, PathBuf};

fn test_audit_row() -> AuditRow {
    AuditRow {
        category: "文内引文".to_owned(),
        status: "近似匹配".to_owned(),
        severity: "错误".to_owned(),
        citation_style: "著者-出版年制".to_owned(),
        story: "正文".to_owned(),
        location: "正文段落 3".to_owned(),
        paragraph_id: "p-3".to_owned(),
        section: "引言".to_owned(),
        raw_text: "（Smith，2024）".to_owned(),
        normalized_key: "smith 2024".to_owned(),
        reference_id: "2".to_owned(),
        reference_text: "Smith J. (2024). A title.".to_owned(),
        candidates: "#2: Smith J. (2023). A title.".to_owned(),
        message: "首位作者和年份相近，但第二作者不一致；未自动视为匹配。".to_owned(),
        ..Default::default()
    }
}

#[test]
fn audit_detail_shows_fuzzy_candidates_in_message_column() {
    // 模糊匹配（近似匹配/歧义/带候选的缺失条目）：结论后追加候选文献内容。
    let detail = audit_detail(&test_audit_row());
    assert!(detail.starts_with("首位作者和年份相近，但第二作者不一致。"));
    assert!(!detail.contains("作者或年份近似，需确认。"));
    assert!(!detail.contains("候选原因："));
    assert!(detail.contains("候选：#2: Smith J. (2023). A title."));

    // 已匹配行：展示对应参考文献原文，不混入候选。
    let mut matched = test_audit_row();
    matched.status = "已匹配".to_owned();
    matched.message.clear();
    matched.candidates.clear();
    assert_eq!(audit_detail(&matched), "匹配 #2：Smith J. (2024). A title.");

    // 无候选：只保留原结论，不追加空候选块。
    let mut no_candidate = test_audit_row();
    no_candidate.candidates.clear();
    assert_eq!(audit_detail(&no_candidate), "作者或年份近似，需确认。");
}

#[test]
fn audit_detail_shows_structured_candidate_reason_before_candidate_text() {
    let mut row = test_audit_row();
    row.status = "缺失条目".to_owned();
    row.message = "未在参考文献列表中找到严格匹配；需人工核对。".to_owned();
    row.evidence = vec!["候选 #2：作者接近但年份相差 1 年（引文 2024 vs 条目 2023）".to_owned()];
    let detail = audit_detail(&row);
    assert!(detail.contains("作者接近但年份相差 1 年（引文 2024 vs 条目 2023）"));
    assert!(!detail.contains("候选原因："));
    assert!(detail.contains("候选：#2: Smith J. (2023). A title."));
    assert!(
        detail.find("作者接近但年份相差 1 年").unwrap() < detail.find("候选：").unwrap(),
        "候选依据应显示在候选条目之前：{detail}"
    );
}

#[test]
fn audit_detail_does_not_repeat_embedded_mismatch_reason() {
    let mut row = test_audit_row();
    row.message =
        "未找到严格匹配；候选 #2：第二作者不一致（引文“brown”；条目“jones”）。需人工核对。"
            .to_owned();
    let detail = audit_detail(&row);
    assert_eq!(detail.matches("第二作者不一致").count(), 1);
    assert!(detail.contains("候选：#2: Smith J. (2023). A title."));
}

#[test]
fn dark_layers_share_the_glass_panel_palette() {
    assert_eq!(theme::DARK.bg, egui::Color32::from_rgb(35, 43, 55));
    assert_eq!(theme::DARK.card, egui::Color32::from_rgb(26, 31, 39));
    assert_eq!(theme::DARK.control, egui::Color32::from_rgb(29, 36, 46));
    assert_eq!(theme::DARK.hover, egui::Color32::from_rgb(44, 54, 69));
    assert_eq!(theme::DARK.border, egui::Color32::from_rgb(64, 75, 90));
    assert_eq!(theme::DARK.divider, egui::Color32::from_rgb(49, 59, 73));
    assert_eq!(theme::DARK.accent_soft, egui::Color32::from_rgb(31, 65, 96));
    assert_eq!(theme::DARK.primary_bg, egui::Color32::from_rgb(20, 97, 174));
    assert_eq!(
        theme::DARK.primary_hover,
        egui::Color32::from_rgb(19, 86, 155)
    );
    assert_eq!(
        theme::DARK.primary_pressed,
        egui::Color32::from_rgb(18, 70, 127)
    );
    assert_eq!(theme::DARK.accent, egui::Color32::from_rgb(65, 165, 238));
    assert_eq!(
        theme::DARK.primary_text,
        egui::Color32::from_rgb(255, 255, 255)
    );
}

#[test]
fn light_theme_uses_one_blue_for_actions_and_links() {
    let word_blue = egui::Color32::from_rgb(20, 97, 174);
    assert_eq!(theme::LIGHT.accent, word_blue);
    assert_eq!(theme::LIGHT.primary_bg, word_blue);
    assert_eq!(
        theme::LIGHT.accent_soft,
        egui::Color32::from_rgb(232, 241, 251)
    );
    assert_eq!(theme::LIGHT.info_soft, theme::LIGHT.accent_soft);
    assert_eq!(
        theme::LIGHT.primary_hover,
        egui::Color32::from_rgb(19, 86, 155)
    );
    assert_eq!(
        theme::LIGHT.primary_pressed,
        egui::Color32::from_rgb(18, 70, 127)
    );
}

#[test]
fn primary_and_secondary_controls_follow_the_theme_on_every_surface() {
    fn has_fill(shape: &egui::Shape, color: egui::Color32) -> bool {
        match shape {
            egui::Shape::Rect(r) => r.fill == color && r.rect.width() > 110.,
            egui::Shape::Vec(v) => v.iter().any(|s| has_fill(s, color)),
            _ => false,
        }
    }
    for mode in [egui::Theme::Light, egui::Theme::Dark] {
        let p = theme::for_theme(mode);
        for (opaque, blur) in [(true, false), (false, false), (false, true)] {
            let ctx = egui::Context::default();
            ctx.set_theme(mode);
            glass::set_effects(&ctx, opaque, blur);
            apply_style(&ctx, mode);
            let widgets = &ctx.global_style().visuals.widgets;
            assert_eq!(widgets.open, widgets.active);
            for (state, fill) in [
                (widgets.hovered, p.hover_fill(!opaque)),
                (widgets.active, p.selected_fill(!opaque)),
            ] {
                assert_eq!(
                    state.corner_radius,
                    egui::CornerRadius::from(CONTROL_RADIUS)
                );
                assert_eq!(state.weak_bg_fill, fill);
                assert_eq!(state.bg_fill, fill);
                assert_eq!(state.bg_stroke.color, p.accent);
            }
            let pos = egui::pos2(60., 18.);
            let press = egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            };
            for (events, enabled, fill) in [
                (vec![], true, p.primary_bg),
                (vec![egui::Event::PointerMoved(pos)], true, p.primary_hover),
                (vec![press], true, p.primary_pressed),
                (vec![], false, p.hover),
            ] {
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let out = crate::gui::test_frame::ui(ctx.clone(), input, |root| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(root, |ui| {
                            let button = primary_action(ui, "test", enabled);
                            assert_eq!(button.enabled(), enabled);
                            assert_eq!(button.rect.height(), CONTROL_HEIGHT);
                        });
                });
                assert!(
                    out.shapes.iter().any(|s| has_fill(&s.shape, fill)),
                    "{mode:?} opaque={opaque} blur={blur} 预期按钮底色 {fill:?}"
                );
            }
        }
    }
}

fn assert_legible(ink: egui::Color32, fill: egui::Color32) {
    fn luminance(color: egui::Color32) -> f32 {
        let [r, g, b, _] = egui::Rgba::from(color).to_array();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
    let (a, b) = (luminance(ink), luminance(fill));
    let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
    assert!(contrast >= 4.5, "{ink:?} / {fill:?} 对比度 {contrast}");
}

#[test]
fn action_labels_and_status_text_contrast_with_their_fills() {
    for p in [&theme::LIGHT, &theme::DARK] {
        for (ink, fill) in [
            (p.primary_text, p.primary_bg),
            (p.primary_text, p.primary_hover),
            (p.primary_text, p.primary_pressed),
            (p.text_dim, p.hover),
            (p.text, p.mark),
            (p.status_ink(p.success), p.success_soft),
            (p.status_ink(p.warning), p.warning_soft),
            (p.status_ink(p.error), p.error_soft),
            (p.status_ink(p.accent), p.info_soft),
            (p.accent, p.card),
        ] {
            assert_legible(ink, fill);
        }
    }
}

#[test]
fn glass_reading_text_and_titles_contrast_on_black_and_white_desktops() {
    use egui::Color32;
    fn over(top: Color32, bottom: Color32) -> Color32 {
        let mix = |a: u8, b: u8| a + ((u16::from(b) * u16::from(255 - top.a()) + 127) / 255) as u8;
        Color32::from_rgb(
            mix(top.r(), bottom.r()),
            mix(top.g(), bottom.g()),
            mix(top.b(), bottom.b()),
        )
    }
    let texture = glass::texture();
    for mode in [egui::Theme::Light, egui::Theme::Dark] {
        let ctx = egui::Context::default();
        ctx.set_theme(mode);
        glass::set_effects(&ctx, false, true);
        apply_style(&ctx, mode);
        let mut colors = std::collections::HashSet::new();
        for (palette, _) in glass::BackgroundPalette::OPTIONS {
            let dark = mode == egui::Theme::Dark;
            let reading = glass::Background::Reading(palette).colors(&texture, dark, false);
            assert!(reading.len() > 1);
            colors.extend(reading);
            // 选稿页只有标题栏文字直接覆盖光带，中央文案位于玻璃卡片上。
            colors.extend(glass::Background::Home(palette).colors(&texture, dark, true));
        }
        colors.insert(theme::for_theme(mode).card);
        crate::gui::test_frame::ui(ctx.clone(), Default::default(), |ui| {
            let p = palette(ui);
            for desktop in [Color32::BLACK, Color32::WHITE] {
                for percent in 8..=70 {
                    let opacity = 1. - f32::from(percent) / 100.;
                    assert_eq!(
                        glass::window_fill(ui.ctx(), percent),
                        p.card.gamma_multiply(opacity)
                    );
                    for color in &colors {
                        let window = over(color.gamma_multiply(opacity), desktop);
                        let panel = over(glass::reading_fill(ui), window);
                        assert_legible(p.text, panel);
                        assert_legible(p.text_dim, panel);
                        let edge =
                            glass::edge_color(ui, percent).map_or(window, |c| over(c, window));
                        assert_legible(p.text, edge);
                    }
                }
            }
        });
    }
}

#[test]
fn light_theme_keeps_paper_white_and_highlight_colors_unchanged() {
    assert_eq!(theme::LIGHT.bg, egui::Color32::from_rgb(249, 250, 251));
    assert_eq!(theme::LIGHT.control, egui::Color32::from_rgb(255, 255, 255));
    assert_eq!(theme::LIGHT.hover, egui::Color32::from_rgb(237, 240, 244));
    assert_eq!(theme::LIGHT.border, egui::Color32::from_rgb(216, 218, 222));
    assert_eq!(theme::LIGHT.divider, egui::Color32::from_rgb(230, 232, 234));
    assert_eq!(theme::LIGHT.canvas, egui::Color32::WHITE);
    assert_eq!(theme::LIGHT.accent, egui::Color32::from_rgb(20, 97, 174));
    assert_eq!(theme::LIGHT.success, egui::Color32::from_rgb(63, 143, 107));
    assert_eq!(theme::LIGHT.warning, egui::Color32::from_rgb(168, 121, 46));
    assert_eq!(theme::LIGHT.error, egui::Color32::from_rgb(182, 92, 92));
}

#[test]
fn paper_and_controls_have_distinct_roles_in_both_themes() {
    let ctx = egui::Context::default();
    let fonts = theme::configure_fonts(&ctx);
    let light = fonts.font_data.contains_key("msyhl.ttc");
    ctx.set_fonts(fonts);
    for mode in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.set_theme(mode);
        apply_style(&ctx, mode);
        let p = theme::for_theme(mode);
        assert!(p.text.r().abs_diff(p.bar.r()) > 160);
        assert_ne!(p.bar, p.card);
        assert_ne!(p.bg, p.card);
        let style = ctx.global_style();
        for role in [egui::TextStyle::Body, egui::TextStyle::Heading] {
            assert_eq!(
                style.text_styles[&role].family,
                egui::FontFamily::Proportional
            );
        }
        if light {
            assert_eq!(
                style.text_styles[&egui::TextStyle::Button].family,
                egui::FontFamily::Name("controls".into())
            );
        }
    }
}

#[test]
fn popup_and_choice_buttons_share_the_normal_button_style() {
    for mode in [egui::Theme::Light, egui::Theme::Dark] {
        let ctx = egui::Context::default();
        ctx.set_theme(mode);
        apply_style(&ctx, mode);
        let visual = &ctx.global_style().visuals.widgets;
        for selected in [false, true] {
            let out = crate::gui::test_frame::ui(ctx.clone(), egui::RawInput::default(), |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    #[expect(clippy::disallowed_methods, reason = "这里用原生按钮作为样式对照")]
                    let _ = ui.button("核查选项");
                    let _ = ui.add(choice("全部", selected));
                    popup_button(ui, "选择范围", selected, egui::PopupKind::Popup, |_| {});
                });
            });
            let buttons = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Rect(r) if r.rect.height() == CONTROL_HEIGHT => Some(r),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(buttons.len(), 3);
            for (index, button) in buttons.iter().enumerate() {
                let expected = if selected && index > 0 {
                    visual.active
                } else {
                    visual.inactive
                };
                assert_eq!(
                    button.corner_radius,
                    egui::CornerRadius::from(CONTROL_RADIUS)
                );
                assert_eq!(button.fill, expected.weak_bg_fill);
                assert_eq!(button.stroke, expected.bg_stroke);
            }
        }
    }
}

#[test]
fn review_checkbox_keeps_its_outline_and_restores_button_style() {
    for mode in [egui::Theme::Light, egui::Theme::Dark] {
        let ctx = egui::Context::default();
        ctx.set_theme(mode);
        apply_style(&ctx, mode);
        let p = palette_ctx(&ctx);
        let output = crate::gui::test_frame::ui(ctx.clone(), egui::RawInput::default(), |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let normal = ui.visuals().widgets.inactive;
                for mut state in [false, true] {
                    let check = checkbox(ui, &mut state, "已复核");
                    assert_eq!(check.rect.height(), CONTROL_HEIGHT);
                }
                assert_eq!(ui.visuals().widgets.inactive, normal);
            });
        });
        for color in [p.icon, p.accent] {
            assert!(output.shapes.iter().any(|shape| matches!(
                &shape.shape, egui::Shape::Rect(r) if r.stroke.color == color && r.stroke.width >= 1.
            )), "{mode:?} 缺少复选框边线 {color:?}");
        }
    }
}

#[test]
fn selection_background_is_soft() {
    let ctx = egui::Context::default();
    let dark = theme::build_visuals(&ctx, egui::Theme::Dark);
    let light = theme::build_visuals(&ctx, egui::Theme::Light);
    assert_eq!(dark.selection.bg_fill, dark.widgets.active.bg_fill);
    assert_eq!(light.selection.bg_fill, light.widgets.active.bg_fill);
    assert_eq!(dark.selection.stroke.color, theme::DARK.accent);
    assert_eq!(light.selection.stroke.color, theme::LIGHT.accent);
}

#[test]
fn audit_copy_text_targets_the_citation_or_reference_only() {
    let row = test_audit_row();
    let copied = audit_copy_text(&row);
    assert_eq!(copied, "（Smith，2024）");
    assert_eq!(audit_copy_label(&row), "复制引文");

    let mut reference = row;
    reference.category = "参考文献".to_owned();
    reference.status = "未被引用".to_owned();
    reference.raw_text = "Smith J. (2024). A title.".to_owned();
    reference.reference_text = reference.raw_text.clone();
    assert_eq!(audit_copy_text(&reference), "Smith J. (2024). A title.");
    assert_eq!(audit_copy_label(&reference), "复制未引用参考文献");
}

#[test]
fn audit_status_colors_follow_pass_pending_missing_semantics() {
    let mut row = test_audit_row();

    // 近似匹配与带候选的缺失：黄色，表示待人工确认。
    assert_eq!(status_color(&theme::DARK, &row), theme::DARK.warning);
    row.status = "缺失条目".to_owned();
    assert_eq!(status_color(&theme::DARK, &row), theme::DARK.warning);

    // 没有候选的缺失、未被引用：红色，表示确实存在问题。
    row.candidates.clear();
    assert_eq!(status_color(&theme::DARK, &row), theme::DARK.error);
    row.status = "未被引用".to_owned();
    assert_eq!(status_color(&theme::DARK, &row), theme::DARK.error);

    // 已匹配/已引用：绿色，表示通过；诊断提示保留蓝色。
    row.status = "已匹配".to_owned();
    assert_eq!(status_color(&theme::DARK, &row), theme::DARK.success);
    row.status = "已引用".to_owned();
    assert_eq!(status_color(&theme::DARK, &row), theme::DARK.success);
    row.status = "检查提示".to_owned();
    assert_eq!(status_color(&theme::DARK, &row), theme::DARK.accent);
}

#[test]
fn diagnostic_category_uses_status_color() {
    let mut row = test_audit_row();
    row.category = "诊断".to_owned();
    row.status = "检查提示".to_owned();
    assert_eq!(category_color(&theme::DARK, &row), theme::DARK.accent);

    row.status = "重复参考键".to_owned();
    assert_eq!(category_color(&theme::DARK, &row), theme::DARK.error);
}

#[test]
fn match_rate_text_uses_count_and_percentage_without_zero_percent() {
    let stats = SummaryStats {
        total_citations: 81,
        total_references: 58,
        matched: 76,
        missing: 5,
        uncited: 0,
        tips: 0,
        needs_review: 5,
        ..SummaryStats::default()
    };
    assert_eq!(match_rate_text(stats), "76 / 81（93.8%）");

    let no_citations = SummaryStats {
        total_citations: 0,
        ..stats
    };
    assert_eq!(match_rate_text(no_citations), "未检测到正文引文");
}

#[test]
fn journal_checks_ignore_stale_manual_delimiters_and_preserve_mixed_style_detection() {
    let mut app = ReferenceCheckerApp {
        form: CheckForm {
            citation_style: CitationStyle::Numeric,
            numeric_delimiter: NumericDelimiter::Paren,
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(
        app.check_options().numeric_delimiter,
        NumericDelimiter::Paren
    );
    for mode in [
        CslMode::parse("金融研究").unwrap(),
        CslMode::Recommend,
        CslMode::Builtin(CSL_PRESETS[0]),
        CslMode::File("local.csl".into()),
    ] {
        app.form.csl = mode;
        assert_eq!(app.check_options().citation_style, CitationStyle::Auto);
        assert_eq!(
            app.check_options().numeric_delimiter,
            NumericDelimiter::Bracket
        );
    }
}

#[test]
fn audit_detail_keeps_full_explanation_and_candidates_in_tooltip() {
    let row = test_audit_row();
    let tooltip = audit_detail_tooltip(&row);
    assert!(tooltip.contains("首位作者和年份相近，但第二作者不一致；未自动视为匹配。"));
    assert!(tooltip.contains("候选：#2: Smith J. (2023). A title."));

    let mut matched = row;
    matched.status = "已匹配".to_owned();
    matched.message = "按连字符并列作者写法匹配。".to_owned();
    let tooltip = audit_detail_tooltip(&matched);
    assert!(tooltip.contains("按连字符并列作者写法匹配。"));
    assert!(tooltip.contains("匹配 #2：Smith J. (2024). A title."));
}

fn setup_frame(
    ctx: &egui::Context,
    app: &mut ReferenceCheckerApp,
    size: egui::Vec2,
    input: egui::RawInput,
) -> egui::FullOutput {
    crate::gui::test_frame::ui(
        ctx.clone(),
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..input
        },
        |root| {
            egui::CentralPanel::default()
                .frame(egui::Frame::new())
                .show(root, |ui| {
                    let rect = ui.max_rect();
                    app.draw_setup_view(ui);
                    assert!(rect.expand(1.).contains_rect(ui.min_rect()));
                });
        },
    )
}

fn setup_label(out: &egui::FullOutput, label: &str) -> egui::Rect {
    out.shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.job.text == label => {
                let rect = t.visual_bounding_rect();
                assert!(
                    s.clip_rect.expand(1.).contains_rect(rect),
                    "{label} 被裁切 {rect:?}"
                );
                Some(rect)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("找不到 {label}"))
}

#[test]
fn home_and_preferences_use_the_same_controls_and_open_from_more() {
    let size = egui::vec2(920., 700.);
    for mode in [egui::Theme::Light, egui::Theme::Dark] {
        let ctx = egui::Context::default();
        ctx.set_theme(mode);
        ctx.set_fonts(theme::configure_fonts(&ctx));
        apply_style(&ctx, mode);
        let mut app = ReferenceCheckerApp::default();
        let home = setup_frame(&ctx, &mut app, size, Default::default());
        let check = |frame: &egui::FullOutput, label: &str, track: bool| {
            let center = setup_label(frame, label).center();
            assert!(
                frame.shapes.iter().any(|s| matches!(
                    &s.shape,egui::Shape::Rect(r) if r.rect.contains(center)
                    && r.rect.height()==CONTROL_HEIGHT
                    && r.corner_radius==egui::CornerRadius::from(CONTROL_RADIUS)
                    && r.stroke == egui::Stroke::NONE
                    && if track { r.rect.width()>=2.*CONTROL_HEIGHT && r.fill!=egui::Color32::TRANSPARENT }
                    else { r.fill==egui::Color32::TRANSPARENT }
                )),
                "控件样式偏离主题 {label}"
            );
        };
        check(&home, "更多", false);
        let mut loaded = ReferenceCheckerApp::default();
        loaded.set_document_path(test_frame::manuscript("<w:p/>"));
        let ready = setup_frame(&ctx, &mut loaded, size, Default::default());
        check(&ready, "核查选项", false);
        let mut click = |pos| {
            for pressed in [true, false] {
                setup_frame(
                    &ctx,
                    &mut app,
                    size,
                    egui::RawInput {
                        events: vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ],
                        ..Default::default()
                    },
                );
            }
            setup_frame(&ctx, &mut app, size, Default::default())
        };
        let menu = click(setup_label(&home, "更多").center());
        click(setup_label(&menu, "应用设置").center());
        assert!(app.app_settings);
        let settings = crate::gui::test_frame::ui(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| app.draw_preferences(ui));
            },
        );
        check(&settings, "直接修改原稿", true);
        check(&settings, "深色", true);
    }
}

#[test]
fn reading_animation_does_not_move_theme_or_target_selection() {
    for mode in [egui::Theme::Light, egui::Theme::Dark] {
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::configure_fonts(&ctx));
        ctx.set_theme(mode);
        apply_style(&ctx, mode);
        let mut app = ReferenceCheckerApp {
            display: WindowAppearance {
                theme_choice: settings::Appearance::System,
                ..Default::default()
            },
            target_mode: editing::TargetMode::Copy,
            ..Default::default()
        };
        for (step, reading) in [14, 14, 16, 16, 16, 18, 18, 18].into_iter().enumerate() {
            app.reading = reading;
            let out = crate::gui::test_frame::ui(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(920., 700.),
                    )),
                    time: Some(step as f64 * 0.11),
                    ..Default::default()
                },
                |root| {
                    egui::CentralPanel::default().show(root, |ui| app.draw_preferences(ui));
                },
            );
            let selected = |label: &str| {
                let center = setup_label(&out, label).center();
                assert!(out.shapes.iter().any(|s|matches!(&s.shape,
                    egui::Shape::Vec(parts) if parts.iter().any(|shape| matches!(shape,
                        egui::Shape::Rect(r) if r.rect.height()==CONTROL_HEIGHT-4. && r.rect.contains(center)
                    ))
                )), "{mode:?} 选中片未覆盖 {label}，字号 {reading}，第 {step} 帧");
            };
            selected("修订副本");
            selected("跟随系统");
            if matches!(step, 1 | 4 | 7) {
                selected(&format!("{reading} px"));
            }
        }
    }
}

#[test]
fn journal_button_keeps_its_whole_outline() {
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let ctx = egui::Context::default();
        ctx.set_theme(theme);
        ctx.set_fonts(theme::configure_fonts(&ctx));
        glass::set_effects(&ctx, false, true);
        apply_style(&ctx, theme);
        let mut app = ReferenceCheckerApp::default();
        app.set_document_path(test_frame::manuscript("<w:p/>"));
        app.form.csl = CslMode::Recommend;
        for scale in [1., 1.25, 1.5, 2.] {
            let mut input = egui::RawInput::default();
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let size = egui::vec2(1080., 840.);
            let initial = setup_frame(&ctx, &mut app, size, input.clone());
            {
                let label = "自动推荐";
                let text = setup_label(&initial, label);
                input.events = vec![egui::Event::PointerMoved(text.center())];
                let out = setup_frame(&ctx, &mut app, size, input.clone());
                assert_eq!(out.pixels_per_point, scale);
                let (rect, clip) = out
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Rect(r)
                            if r.rect.contains(text.center())
                                && r.stroke.color == palette_ctx(&ctx).accent =>
                        {
                            Some((r.rect, s.clip_rect))
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("未找到高亮选框 {label}"));
                assert!(
                    clip.contains_rect(rect),
                    "{label} {scale}× 边框 {rect:?} 被裁切至 {clip:?}"
                );
                assert_eq!(setup_label(&out, label), text);
            }
        }
    }
}

#[test]
fn frosted_panels_let_the_background_through_in_both_themes() {
    fn assert_translucent(shape: &egui::Shape) {
        match shape {
            egui::Shape::Vec(parts) => parts.iter().for_each(assert_translucent),
            egui::Shape::Rect(r) => assert!(r.fill.a() <= 150),
            _ => {}
        }
    }
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let ctx = egui::Context::default();
        ctx.set_theme(theme);
        glass::set_effects(&ctx, false, true);
        apply_style(&ctx, theme);
        let out = crate::gui::test_frame::ui(ctx.clone(), Default::default(), |root| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(root, |ui| {
                    let panel =
                        egui::Rect::from_min_size(egui::pos2(20., 20.), egui::vec2(420., 350.));
                    glass::toolbar(ui, |ui| {
                        ui.set_min_size(egui::vec2(300., 34.));
                    });
                    glass::settings(ui, panel, false);
                    glass::paper(ui, panel);
                    assert!((100..=150).contains(&glass::reading_fill(ui).a()));
                    assert!(glass::detail_fill(ui).a() < glass::reading_fill(ui).a());
                    assert_eq!(glass::sheet(ui), egui::Color32::TRANSPARENT);
                    assert!(!ui.visuals().widgets.inactive.weak_bg_fill.is_opaque());
                    assert_eq!(ui.visuals().extreme_bg_color, egui::Color32::TRANSPARENT);
                    assert_eq!(glass::window_fill(ui.ctx(), 26).a(), 189);
                });
        });
        for shape in &out.shapes {
            assert_translucent(&shape.shape);
        }
    }
}

#[test]
fn selected_rows_and_hover_use_different_tints_without_moving_text() {
    for mode in [egui::Theme::Light, egui::Theme::Dark] {
        let ctx = egui::Context::default();
        ctx.set_theme(mode);
        for (opaque, blur) in [(false, true), (false, false), (true, false)] {
            glass::set_effects(&ctx, opaque, blur);
            apply_style(&ctx, mode);
            let rect = egui::Rect::from_min_size(egui::pos2(50., 40.), egui::vec2(360., 41.));
            let output = crate::gui::test_frame::ui(ctx.clone(), Default::default(), |root| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(root, |ui| {
                        let cursor = ui.cursor();
                        glass::row(ui, rect, true, true);
                        glass::row(ui, rect.translate(egui::vec2(0., 41.)), false, true);
                        assert_eq!(cursor, ui.cursor());
                    });
            });
            let fills: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Rect(r) if r.fill.a() > 0 => Some(r),
                    _ => None,
                })
                .collect();
            assert_eq!(fills.len(), 3);
            assert!(rect.contains_rect(fills[0].rect));
            assert_eq!(fills[1].fill, palette_ctx(&ctx).accent);
            assert_eq!(fills[1].rect.width(), 3.);
            assert_ne!(fills[0].fill, fills[2].fill);
            if opaque {
                assert_eq!(fills[0].fill, palette_ctx(&ctx).accent_soft);
            } else {
                assert!(fills[0].fill.a() < 255);
                assert!(fills[0].fill.a() > fills[2].fill.a());
                assert!(fills[0].corner_radius.nw > 0);
                for color in [fills[0].fill, fills[0].stroke.color, fills[2].fill] {
                    assert!(
                        color.r().max(color.g()).max(color.b()) <= color.a(),
                        "{color:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn transparency_slider_keeps_a_visible_track_on_glass() {
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let ctx = egui::Context::default();
        ctx.set_theme(theme);
        glass::set_effects(&ctx, false, true);
        apply_style(&ctx, theme);
        let mut app = ReferenceCheckerApp::default();
        let out = crate::gui::test_frame::ui(ctx.clone(), Default::default(), |root| {
            egui::CentralPanel::default().show(root, |ui| {
                app.transparency_choice(ui);
                assert!(!ui.visuals().widgets.inactive.bg_fill.is_opaque());
            });
        });
        assert!(out.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Rect(r) if r.rect.width() == 152. && r.rect.height() == 3. && r.fill.is_opaque()
        )));
    }
}

#[test]
fn clear_and_opaque_modes_keep_reading_surfaces_even_when_blur_is_off() {
    let ctx = egui::Context::default();
    for (opaque, blur) in [
        (false, true),
        (false, false),
        (true, false),
        (false, false),
        (false, true),
    ] {
        assert!(glass::set_effects(&ctx, opaque, blur));
        assert!(!glass::set_effects(&ctx, opaque, blur));
        apply_style(&ctx, egui::Theme::Light);
        let _ = crate::gui::test_frame::ui(ctx.clone(), Default::default(), |root| {
            egui::CentralPanel::default().show(root, |ui| {
                assert_eq!(glass::window_fill(ui.ctx(), 70).is_opaque(), opaque);
                assert_eq!(glass::sheet(ui).is_opaque(), !blur);
                assert_eq!(ui.visuals().extreme_bg_color.is_opaque(), !blur);
            });
        });
    }
}

#[test]
fn glass_can_be_disabled_without_changing_the_document_or_typography() {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::configure_fonts(&ctx));
    let mut app = ReferenceCheckerApp::default();
    for mode in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.set_theme(mode);
        let mut positions = Vec::new();
        let mut manuscripts = Vec::new();
        for opaque in [false, true, false] {
            glass::set_effects(&ctx, opaque, true);
            apply_style(&ctx, mode);
            let out = setup_frame(&ctx, &mut app, egui::vec2(920., 700.), Default::default());
            let fill = glass::window_fill(&ctx, app.display.transparency);
            assert_eq!(fill.is_opaque(), opaque);
            if !opaque {
                assert_eq!(fill.a(), 189);
                assert!(glass::window_fill(&ctx, 45).a() < fill.a());
                assert!((76..=77).contains(&glass::window_fill(&ctx, 70).a()));
            }
            assert!(out.shapes.iter().all(
                |s| !matches!(&s.shape, egui::Shape::Mesh(mesh) if mesh.calc_bounds().height()>600.)
            ));
            let text = &ctx.global_style().text_styles[&egui::TextStyle::Body];
            assert_eq!(text, &egui::FontId::proportional(14.));
            positions.push(setup_label(&out, "选择文稿"));
            let illustration = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Rect(r)
                        if r.rect.height() >= 152.
                            && r.fill_texture_id() != egui::TextureId::default() =>
                    {
                        Some((r.fill_texture_id(), r.rect))
                    }
                    _ => None,
                })
                .expect("首页显示文稿插画");
            manuscripts.push(illustration);
            assert!(!ctx.tessellate(out.shapes, out.pixels_per_point).is_empty());
        }
        assert!(positions.windows(2).all(|pair| pair[0] == pair[1]));
        assert!(manuscripts.windows(2).all(|pair| pair[0] == pair[1]));
        assert!(app.session.path.is_empty());
    }
}

#[test]
fn setup_accepts_drop_and_keeps_common_actions_above_fold() {
    use super::test_frame::TestDrop;
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let ctx = egui::Context::default();
        ctx.set_theme(theme);
        apply_style(&ctx, theme);
        let mut app = ReferenceCheckerApp::default();
        ctx.set_fonts(theme::configure_fonts(&ctx));
        for (width, height) in [
            (920., 700.),
            (1080., 840.),
            (1192., 700.),
            (1366., 768.),
            (1920., 1080.),
        ] {
            let result = setup_frame(
                &ctx,
                &mut app,
                egui::vec2(width, height),
                egui::RawInput {
                    dropped_files: vec![Arc::new(TestDrop(PathBuf::from("核查样稿.DOCX")))],
                    ..Default::default()
                },
            );
            assert_eq!(app.session.path, "核查样稿.DOCX");
            let zone = result
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Rect(r)
                        if r.fill == palette_ctx(&ctx).canvas && r.rect.height() > 140. =>
                    {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .unwrap();
            let journal = setup_label(&result, "期刊格式（可选）");
            let start = setup_label(&result, "开始核查");
            let options = setup_label(&result, "核查选项");
            assert!(zone.width() > width * 0.9 && zone.bottom() < start.top());
            assert!((zone.center().x - width * 0.5).abs() < 1.);
            assert!(journal.right() < options.left() && options.right() < start.left());
            assert!(start.bottom() > height - 76.);
            let change = setup_label(&result, "更换文稿…");
            assert!(
                setup_label(&result, "核查样稿.DOCX").right() < change.left()
                    && change.right() < zone.right()
            );
            for hidden in [
                "检查范围",
                "修订文字",
                "搜索期刊",
                "生成高亮副本",
                "生成 CSV 明细",
                "输出方式",
                "结束标题",
                "常用规范",
                "用 Excel 筛选",
                "在 Word 副本中",
                "仅预览",
                "本机核查，原稿只读",
            ] {
                assert!(!result.shapes.iter().any(|s| {
                    matches!(&s.shape, egui::Shape::Text(t) if t.galley.job.text.contains(hidden))
                }));
            }
        }
    }
}

#[test]
fn long_filename_keeps_file_actions_and_settings_in_their_own_panes() {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::configure_fonts(&ctx));
    apply_style(&ctx, egui::Theme::Light);
    let name = format!("{}.docx", "中文期刊核查示例与投稿修订稿".repeat(6));
    let mut app = ReferenceCheckerApp::default();
    app.set_document_path(PathBuf::from(&name));
    let out = setup_frame(&ctx, &mut app, egui::vec2(920., 700.), Default::default());
    let file = setup_label(&out, &name);
    let change = setup_label(&out, "更换文稿…");
    let settings = setup_label(&out, "核查选项");
    assert!(file.right() < change.left());
    assert!(change.bottom() < settings.top());
    assert_eq!(app.session.path, name);
}

#[test]
fn setup_keeps_start_action_when_resized_and_expanded() {
    let ctx = egui::Context::default();
    apply_style(&ctx, egui::Theme::Light);
    let mut app = ReferenceCheckerApp::default();
    ctx.set_fonts(theme::configure_fonts(&ctx));
    let wide = egui::vec2(1366., 768.);
    let narrow = egui::vec2(920., 700.);
    let click = |app: &mut ReferenceCheckerApp, size, pos| {
        for pressed in [true, false] {
            setup_frame(
                &ctx,
                app,
                size,
                egui::RawInput {
                    events: vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
            );
        }
    };
    app.set_document_path(test_frame::manuscript("<w:p/>"));
    setup_frame(&ctx, &mut app, wide, Default::default());
    let resized = setup_frame(&ctx, &mut app, narrow, Default::default());
    click(
        &mut app,
        narrow,
        setup_label(&resized, "期刊格式（可选）").center(),
    );
    assert!(app.style_picker.is_some());
    app.style_picker = None;
    let resized = setup_frame(&ctx, &mut app, narrow, Default::default());
    let start = setup_label(&resized, "开始核查");
    click(&mut app, narrow, setup_label(&resized, "核查选项").center());
    assert!(app.settings_open);
    for _ in 0..3 {
        setup_frame(&ctx, &mut app, narrow, Default::default());
    }
    let opened = setup_frame(&ctx, &mut app, narrow, Default::default());
    for name in ["参考文献标题", "检查范围", "修订文字", "引文格式"] {
        setup_label(&opened, name);
    }
    assert_eq!(start, setup_label(&opened, "开始核查"));
    let visible = |out: &egui::FullOutput, label: &str| {
        out.shapes
            .iter()
            .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.job.text==label))
    };
    assert!(!visible(&opened, "数字引文形式"));
    app.form.citation_style = CitationStyle::Numeric;
    assert!(visible(
        &setup_frame(&ctx, &mut app, narrow, Default::default()),
        "数字引文形式"
    ));
    app.form.csl = CslMode::Recommend;
    let journal = setup_frame(&ctx, &mut app, narrow, Default::default());
    assert!(!visible(&journal, "引文格式") && !visible(&journal, "数字引文形式"));
}

pub(super) fn test_result_with_rows(rows: Vec<AuditRow>) -> CheckResult {
    CheckResult {
        body: Vec::new(),
        bibliography: Vec::new(),
        csl_ranking: None,
        citation_style: CitationStyle::AuthorYear,
        reference_heading: Paragraph {
            text: "参考文献".to_owned(),
            story: "正文".to_owned(),
            location: "正文段落 1".to_owned(),
            block_index: 1,
            root_order: Some(0),
            is_top_level: true,
            style_id: None,
            outline_level: Some(0),
            auto_number: None,
            paragraph_id: String::new(),
            note_type: None,
            superscript_spans: Vec::new(),
            table_cell: None,
            field_codes: Vec::new(),
            section: String::new(),
        },
        references: Vec::new(),
        citations: Vec::new(),
        rows,
        warnings: Vec::new(),
    }
}

fn cache_row(category: &str, status: &str, severity: &str, raw_text: &str) -> AuditRow {
    AuditRow {
        category: category.to_owned(),
        status: status.to_owned(),
        severity: severity.to_owned(),
        citation_style: "著者-出版年制".to_owned(),
        story: "正文".to_owned(),
        location: "正文段落 3".to_owned(),
        paragraph_id: "p-3".to_owned(),
        section: "引言".to_owned(),
        raw_text: raw_text.to_owned(),
        normalized_key: String::new(),
        reference_id: String::new(),
        reference_text: String::new(),
        candidates: String::new(),
        message: format!("说明 {raw_text}"),
        ..Default::default()
    }
}

#[test]
fn result_view_cache_preserves_filter_semantics() {
    let result = test_result_with_rows(vec![
        cache_row("文内引文", "缺失条目", "错误", "张三（2024）"),
        cache_row("文内引文", "已匹配", "信息", "李四（2023）"),
        cache_row("参考文献", "未被引用", "错误", "Smith 2022"),
        cache_row("诊断", "检查提示", "警告", "结构提醒"),
    ]);
    let mut cache = ResultViewCache::from_result(&result);

    assert_eq!(
        cache.visible_indices,
        vec![0, 2],
        "默认视图只显示需要人工核对的非提示行"
    );
    assert!(!cache.sync_filters(&result.rows, "", DetailFilter::NeedsAttention, None,));

    assert!(cache.sync_filters(&result.rows, "张三", DetailFilter::NeedsAttention, None,));
    assert_eq!(cache.visible_indices, vec![0]);

    assert!(cache.sync_filters(&result.rows, "", DetailFilter::Matched, None,));
    assert_eq!(cache.visible_indices, vec![1]);

    assert!(cache.sync_filters(
        &result.rows,
        "",
        DetailFilter::NeedsAttention,
        Some(RowCategory::Reference),
    ));
    assert_eq!(cache.visible_indices, vec![2]);

    assert!(cache.sync_filters(&result.rows, "", DetailFilter::All, None,));
    assert_eq!(cache.visible_indices, vec![0, 1, 2, 3]);
}

#[test]
fn result_view_cache_does_not_fallback_to_info_rows() {
    let rows = (0..35)
        .map(|index| cache_row("参考文献", "已引用", "信息", &format!("条目 {index}")))
        .collect();
    let result = test_result_with_rows(rows);
    let cache = ResultViewCache::from_result(&result);
    assert!(cache.visible_indices.is_empty());
}

#[test]
fn result_view_cache_searches_displayed_detail_and_normalizes_query() {
    let mut matched = cache_row("文内引文", "已匹配", "信息", "Smith（2024）");
    matched.reference_id = "2".to_owned();
    matched.reference_text = "Smith J. (2024). A distinctive title.".to_owned();

    let mut candidate = cache_row("文内引文", "缺失条目", "错误", "张三（2023）");
    candidate.candidates = "#4: Candidate-only reference title.".to_owned();

    let result = test_result_with_rows(vec![matched, candidate]);
    let mut cache = ResultViewCache::from_result(&result);

    assert!(cache.sync_filters(
        &result.rows,
        "  DISTINCTIVE TITLE  ",
        DetailFilter::All,
        None,
    ));
    assert_eq!(cache.visible_indices, vec![0]);

    assert!(cache.sync_filters(
        &result.rows,
        "candidate-only reference",
        DetailFilter::All,
        None,
    ));
    assert_eq!(cache.visible_indices, vec![1]);

    assert!(!cache.sync_filters(
        &result.rows,
        "candidate-only reference",
        DetailFilter::All,
        None,
    ));
}

#[test]
fn result_table_layout_only_returns_viewport_rows() {
    let rows = (0..1000)
        .map(|index| cache_row("参考文献", "已引用", "信息", &format!("条目 {index}")))
        .collect();
    let result = test_result_with_rows(rows);
    let cache = std::cell::RefCell::new(ResultViewCache::from_result(&result));
    assert!(cache
        .borrow_mut()
        .sync_filters(&result.rows, "", DetailFilter::All, None));

    egui::__run_test_ui(|ui| {
        cache.borrow_mut().ensure_table_layout(ui, 1080.0);
        let viewport = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1080.0, 520.0));
        let cache = cache.borrow();
        let visible = cache.visible_table_range(viewport);
        assert!(visible.len() < cache.visible_indices.len() / 10);
        assert!(cache.table_total_height() > 30_000.0);
    });

    egui::__run_test_ui(|ui| {
        ui.set_min_width(1080.0);
        let mut icons = IconCache::default();
        draw_audit_table(ui, &result, &mut cache.borrow_mut(), &mut icons);
    });
}

#[test]
fn pending_filter_preserves_missing_status_and_respects_search() {
    let mut candidate = test_audit_row();
    candidate.status = "缺失条目".to_owned();
    let result = test_result_with_rows(vec![
        candidate,
        test_audit_row(),
        cache_row("文内引文", "缺失条目", "错误", "无候选"),
        cache_row("文内引文", "歧义", "错误", "多个对应"),
        cache_row("文内引文", "已匹配", "信息", "已通过"),
    ]);
    let mut cache = ResultViewCache::from_result(&result);
    cache.sync_filters(&result.rows, "", DetailFilter::Pending, None);
    assert_eq!(cache.visible_indices, vec![0, 1, 3]);
    assert_eq!(result.rows[0].status, "缺失条目");
    assert_eq!(
        cache.filter_count(
            &result.rows,
            DetailFilter::Pending,
            "Smith",
            Some(RowCategory::Citation)
        ),
        2
    );
    assert_eq!(
        cache.filter_count(
            &result.rows,
            DetailFilter::Pending,
            "Smith",
            Some(RowCategory::Reference)
        ),
        0
    );
}

#[test]
fn detail_keeps_multiple_candidates_and_original_status() {
    let mut row = test_audit_row();
    row.candidates
        .push_str(" | #3: Doe J. (2023). Another title.");
    let text = audit_detail(&row);
    assert!(text.contains("\n候选：#2:"));
    assert!(text.contains("\n候选：#3:"));
    let expanded = audit_expanded_detail(&row, Some("研究表明（Smith，2024）有此现象。"));
    assert!(!expanded.contains("正文段落"));
    assert_eq!(
        source_context("引言", "脚注 6 段落 3").as_deref(),
        Some("引言　脚注 6")
    );
    assert_eq!(source_context("", "正文段落 3"), None);
    for expected in ["核查状态：近似匹配", "引言", "研究表明", "#3: Doe"] {
        assert!(expanded.contains(expected), "{expanded}");
    }
}

#[test]
fn maximize_and_restore_reuse_only_matching_row_measurements() {
    let mut row = test_audit_row();
    row.raw_text = "Reference text across multiple lines. ".repeat(10);
    let result = test_result_with_rows(vec![row; 1000]);
    let mut cache = ResultViewCache::from_result(&result);
    let ctx = egui::Context::default();
    let measure = |cache: &mut ResultViewCache, width, scale| {
        let mut input = egui::RawInput::default();
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(scale);
        let mut rebuilt = false;
        let _ = crate::gui::test_frame::ui(ctx.clone(), input, |root| {
            egui::CentralPanel::default().show(root, |ui| {
                rebuilt |= cache.ensure_table_layout(ui, width);
            });
        });
        rebuilt
    };
    assert!(measure(&mut cache, 1080., 1.));
    let normal = cache.table_total_height();
    assert!(measure(&mut cache, 1920., 1.));
    let maximized = cache.table_total_height();
    assert!(maximized < normal);
    for _ in 0..3 {
        assert!(!measure(&mut cache, 1080., 1.));
        assert_eq!(cache.table_total_height(), normal);
        assert!(!measure(&mut cache, 1920., 1.));
        assert_eq!(cache.table_total_height(), maximized);
    }
    cache.toggle_expanded(0);
    assert!(measure(&mut cache, 1080., 1.));
    assert!(cache.table_total_height() > normal);
    assert!(measure(&mut cache, 1920., 1.));
    assert!(cache.table_total_height() > maximized);
    cache.reading = 18.;
    assert!(measure(&mut cache, 1080., 1.));
    assert!(measure(&mut cache, 1080., 1.5));
    cache.sync_filters(&result.rows, "无此结果", DetailFilter::All, None);
    assert!(measure(&mut cache, 1080., 1.5));
    assert_eq!(cache.table_total_height(), 0.);
}

#[test]
fn expanded_row_updates_virtual_offsets_and_restores_height() {
    let result = test_result_with_rows(vec![test_audit_row(), test_audit_row()]);
    egui::__run_test_ui(|ui| {
        let mut cache = ResultViewCache::from_result(&result);
        cache.ensure_table_layout(ui, 1080.0);
        let original = cache.table_total_height();
        let offset = cache.row_offset(1);
        cache.toggle_expanded(0);
        cache.ensure_table_layout(ui, 1080.0);
        assert!(cache.row_offset(1) > offset);
        assert!(cache.table_total_height() > original);
        cache.toggle_expanded(0);
        cache.ensure_table_layout(ui, 1080.0);
        assert_eq!(cache.row_offset(1), offset);
        assert_eq!(cache.table_total_height(), original);
    });
}

#[test]
fn result_page_fits_supported_window_sizes() {
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        for size in [
            egui::vec2(920.0, 700.0),
            egui::vec2(1080.0, 840.0),
            egui::vec2(1920.0, 1080.0),
        ] {
            let ctx = egui::Context::default();
            apply_style(&ctx, theme);
            let document = Arc::new(CheckedDocument {
                input: PathBuf::from("样稿.docx"),
                options: CheckOptions::default(),
                result: test_result_with_rows((0..100).map(|_| test_audit_row()).collect()),
                version: crate::job::DocumentVersion::FIXTURE,
            });
            let mut app = ReferenceCheckerApp {
                session: DocumentSession {
                    screen: AppScreen::Results,
                    result: Some(ResultPage::new(document)),
                    ..Default::default()
                },
                ..Default::default()
            };
            ctx.set_fonts(theme::configure_fonts(&ctx));
            app.session.result.as_mut().unwrap().cache.csl_summary =
                Some("金融研究，最相近，推荐分 95.5%，正文 64/66 处。".into());
            app.session
                .result
                .as_mut()
                .unwrap()
                .cache
                .toggle_expanded(0);
            for _ in 0..2 {
                let _ = crate::gui::test_frame::ui(
                    ctx.clone(),
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |root| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::new().inner_margin(egui::Margin {
                                left: 24,
                                right: 24,
                                top: 16,
                                bottom: 20,
                            }))
                            .show(root, |ui| {
                                let available = ui.max_rect();
                                app.draw_results_view(ui);
                                assert!(
                                    ui.min_rect().bottom() <= available.bottom() + 1.0,
                                    "{size:?}: {:?} exceeds {available:?}",
                                    ui.min_rect()
                                );
                            });
                    },
                );
            }
        }
    }
}

#[test]
fn escape_exits_review_and_ctrl_f_focuses_search() {
    let ctx = egui::Context::default();
    let mut app = ReferenceCheckerApp {
        session: DocumentSession {
            screen: AppScreen::Results,
            ..Default::default()
        },
        ..Default::default()
    };
    app.desk.open = true;
    for (key, mods) in [
        (egui::Key::Escape, egui::Modifiers::NONE),
        (egui::Key::F, egui::Modifiers::CTRL),
    ] {
        let _ = crate::gui::test_frame::pass(
            ctx.clone(),
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: mods,
                }],
                ..Default::default()
            },
            |ctx| {
                app.shortcuts(ctx);
                assert!(!app.desk.open);
                if key == egui::Key::F {
                    assert!(ctx.memory(|m| m.has_focus(egui::Id::unique("audit_search"))));
                }
            },
        );
    }
}

#[test]
fn table_details_and_copy_respond_to_pointer_clicks() {
    let ctx = egui::Context::default();
    apply_style(&ctx, egui::Theme::Light);
    let result = test_result_with_rows(vec![test_audit_row()]);
    let mut cache = ResultViewCache::from_result(&result);
    let mut icons = IconCache::default();
    let mut frame = |events| {
        crate::gui::test_frame::ui(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1080.0, 700.0),
                )),
                events,
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    draw_audit_table(ui, &result, &mut cache, &mut icons);
                });
            },
        )
    };
    let output = frame(vec![]);
    let details = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::epaint::Shape::Text(text) if text.galley.job.text == "详情" => {
                Some(text.pos + text.galley.size() / 2.0)
            }
            _ => None,
        })
        .expect("详情按钮应可见");
    let click = |pos, pressed| {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    };
    frame(click(details, true));
    frame(click(details, false));
    let expanded = frame(vec![]);
    assert!(expanded.shapes.iter().any(|shape| matches!(&shape.shape, egui::epaint::Shape::Text(text) if text.galley.job.text.contains("核查状态：近似匹配"))));
    let copy_pos = details + egui::vec2(0.0, 30.0);
    frame(click(copy_pos, true));
    let copied = frame(click(copy_pos, false));
    assert!(copied.platform_output.commands.iter().any(|command| matches!(command, egui::OutputCommand::CopyText(text) if text.as_str() == result.rows[0].raw_text.as_str())));
    let feedback = frame(vec![]);
    assert!(feedback.shapes.iter().any(|shape| matches!(&shape.shape, egui::epaint::Shape::Text(text) if text.galley.job.text == "已复制")));
}

#[test]
fn ux_chinese_journal_workload_keeps_the_original_findings() {
    let path = crate::gui::test_frame::journal_example().into_os_string();
    let options = CheckOptions {
        csl: CslMode::parse("金融研究").unwrap(),
        ..Default::default()
    };
    let result = citemate::check_document(Path::new(&path), &options).unwrap();
    assert_eq!(result.stats().needs_review, 57);
    let format = result
        .rows
        .iter()
        .filter(|row| row.needs_review() && row.status.contains("格式"))
        .count();
    assert_eq!(format, 49);
    assert_eq!(result.stats().matched, 77);
    let doc = CheckedDocument {
        input: path.into(),
        options,
        result,
        version: crate::job::DocumentVersion::FIXTURE,
    };
    let mut app = ReferenceCheckerApp::default();
    app.desk.update(&doc);
    assert!(app.desk.open);
    app.session.result = Some(ResultPage::new(Arc::new(doc)));
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::configure_fonts(&ctx));
    for size in [egui::vec2(920., 700.), egui::vec2(1080., 840.)] {
        let _ = crate::gui::test_frame::ui(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let rect = ui.max_rect();
                    app.draw_results_view(ui);
                    assert!(ui.min_rect().bottom() <= rect.bottom() + 1.);
                });
            },
        );
    }
}

#[test]
fn ux_view_only_never_preflights_or_writes_exports() {
    let path = crate::gui::test_frame::journal_example().into_os_string();
    let mut app = ReferenceCheckerApp::default();
    app.set_document_path(path.into());
    app.start_check();
    for message in app.session.receiver.take().unwrap() {
        assert!(matches!(
            message,
            JobMessage::Checked(..) | JobMessage::Completed(_)
        ));
    }
}

#[test]
fn ux_large_results_frame_baseline() {
    let ctx = egui::Context::default();
    apply_style(&ctx, egui::Theme::Light);
    let document = Arc::new(CheckedDocument {
        input: PathBuf::from("复核基准.docx"),
        options: Default::default(),
        result: test_result_with_rows((0..1000).map(|_| test_audit_row()).collect()),
        version: crate::job::DocumentVersion::FIXTURE,
    });
    let mut app = ReferenceCheckerApp {
        session: DocumentSession {
            screen: AppScreen::Results,
            result: Some(ResultPage::new(document)),
            ..Default::default()
        },
        ..Default::default()
    };
    ctx.set_fonts(theme::configure_fonts(&ctx));
    let mut times = Vec::new();
    for _ in 0..11 {
        let start = std::time::Instant::now();
        let _ = crate::gui::test_frame::ui(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1080., 840.),
                )),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let m = app.draw_results_view(ui).unwrap();
                    assert_eq!(m.total_rows, 1000);
                    assert!((1..50).contains(&m.visible_rows));
                });
            },
        );
        times.push(start.elapsed());
    }
    times.sort();
    println!("UX 1000 rows / 11 frames p50 {:?}", times[5]);
}

#[test]
fn reading_size_invalidates_cached_row_heights_and_fits_desktop_windows() {
    let ctx = egui::Context::default();
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.set_theme(theme);
        apply_style(&ctx, theme);
        let mut row = test_audit_row();
        row.reference_id.clear();
        row.raw_text = "研究结论的多行中文对照与引用位置说明。".repeat(20);
        let doc = Arc::new(CheckedDocument {
            input: "虚构超长文件名用于核对缩放及高对比度测试文稿.docx".into(),
            options: Default::default(),
            result: test_result_with_rows(vec![row; 30]),
            version: crate::job::DocumentVersion::FIXTURE,
        });
        let mut app = ReferenceCheckerApp {
            session: DocumentSession {
                screen: AppScreen::Results,
                result: Some(ResultPage::new(doc.clone())),
                ..Default::default()
            },
            ..Default::default()
        };
        ctx.set_fonts(theme::configure_fonts(&ctx));
        app.desk.update(&doc);
        for (w, h) in [(920., 700.), (1080., 840.), (1366., 768.), (1920., 1080.)] {
            let mut measured = Vec::new();
            for (open, margin) in [(false, false), (true, false), (true, true)] {
                app.desk.open = open;
                app.desk.margin = margin;
                for font in [14, 16, 18] {
                    app.reading = font;
                    let size = egui::vec2(w, h);
                    let frame = egui::Frame::new().inner_margin(egui::Margin::symmetric(24, 20));
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    };
                    let _ = crate::gui::test_frame::ui(ctx.clone(), input, |root| {
                        egui::CentralPanel::default().frame(frame).show(root, |ui| {
                            let rect = ui.max_rect();
                            app.draw_results_view(ui);
                            let actual = ui.min_rect();
                            assert!(
                                rect.expand(1.).contains_rect(actual),
                                "{size:?} font {font} review {open} margin {margin} {actual:?} overflow {rect:?}"
                            );
                        });
                    });
                    if !open {
                        measured.push(app.session.result.as_ref().unwrap().cache.row_height(0));
                    }
                }
            }
            assert!(measured.windows(2).all(|v| v[1] > v[0]));
        }
    }
}

#[test]
fn clean_checklist_opens_all_rows_without_stale_detail_filters() {
    let ctx = egui::Context::default();
    apply_style(&ctx, egui::Theme::Light);
    let doc = Arc::new(CheckedDocument {
        input: "已核对.docx".into(),
        options: Default::default(),
        result: test_result_with_rows(vec![
            cache_row("文内引文", "已匹配", "信息", "李四（2023）"),
            cache_row("参考文献", "已引用", "信息", "李四，2023"),
        ]),
        version: crate::job::DocumentVersion::FIXTURE,
    });
    let mut app = ReferenceCheckerApp {
        session: DocumentSession {
            screen: AppScreen::Results,
            result: Some(ResultPage::new(doc.clone())),
            ..Default::default()
        },
        ..Default::default()
    };
    app.desk.update(&doc);
    app.desk.category = Some(RowCategory::Reference);
    app.desk.filter = DetailFilter::Missing;
    app.desk.query = "旧筛选".into();
    ctx.set_fonts(theme::configure_fonts(&ctx));
    let frame = |app: &mut ReferenceCheckerApp, events| {
        crate::gui::test_frame::ui(
            ctx.clone(),
            egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(920., 700.),
                )),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let rect = ui.max_rect();
                    app.draw_results_view(ui);
                    assert!(rect.expand(1.).contains_rect(ui.min_rect()));
                });
            },
        )
    };
    let out = frame(&mut app, vec![]);
    let pos = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.job.text == "查看全部明细" => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .unwrap();
    for pressed in [true, false] {
        frame(
            &mut app,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    assert!(!app.desk.open);
    assert_eq!(
        app.session.result.as_ref().unwrap().cache.visible_indices,
        [0, 1]
    );
    app.desk.open = true;
    let _ = crate::gui::test_frame::pass(
        ctx.clone(),
        egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::F,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::CTRL,
            }],
            ..Default::default()
        },
        |ctx| {
            app.shortcuts(ctx);
            assert!(!app.desk.open);
            assert!(ctx.memory(|m| m.has_focus(egui::Id::unique("audit_search"))));
        },
    );
}

#[test]
fn help_is_visible_on_both_pages_and_keeps_review_keys_in_the_dialog() {
    let key = |key| {
        vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]
    };
    for (screen, theme) in [
        (AppScreen::Setup, egui::Theme::Light),
        (AppScreen::Results, egui::Theme::Dark),
    ] {
        let ctx = egui::Context::default();
        ctx.set_theme(theme);
        apply_style(&ctx, theme);
        let doc = Arc::new(CheckedDocument {
            input: "测试文稿.docx".into(),
            options: Default::default(),
            result: test_result_with_rows(vec![cache_row(
                "文内引文",
                "缺失条目",
                "错误",
                "王明（2024）",
            )]),
            version: crate::job::DocumentVersion::FIXTURE,
        });
        let mut app = ReferenceCheckerApp {
            session: DocumentSession {
                screen,
                result: Some(ResultPage::new(doc.clone())),
                ..Default::default()
            },
            ..Default::default()
        };
        ctx.set_fonts(theme::configure_fonts(&ctx));
        app.desk.update(&doc);
        let frame = |app: &mut ReferenceCheckerApp, events| {
            let out = crate::gui::test_frame::ui(
                ctx.clone(),
                egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(920., 700.),
                    )),
                    ..Default::default()
                },
                |root| {
                    app.shortcuts(root.ctx());
                    egui::CentralPanel::default().show(root, |ui| {
                        if app.show_help {
                            ui.disable();
                        }
                        if app.session.screen == AppScreen::Setup {
                            app.draw_setup_view(ui);
                        } else {
                            app.draw_results_view(ui);
                        }
                    });
                    if app.show_help {
                        draw_help_modal(root.ctx(), &mut app.show_help, &mut app.icon_cache);
                    }
                },
            );
            out.shapes
                .into_iter()
                .filter_map(|s| match s.shape {
                    egui::Shape::Text(t) => {
                        Some((t.galley.job.text.clone(), t.visual_bounding_rect().center()))
                    }
                    _ => None,
                })
                .collect::<std::collections::HashMap<_, _>>()
        };
        let tools = frame(&mut app, vec![]);
        assert!(tools.contains_key("更多"));
        let pos = tools["帮助与快捷键"];
        for pressed in [true, false] {
            frame(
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
        assert!(app.show_help);
        frame(&mut app, vec![]);
        let dialog = frame(&mut app, key(egui::Key::Space));
        for label in [
            "文稿与核查",
            "查找与复核",
            "F1",
            "Ctrl+O",
            "Ctrl+Enter",
            "F5",
            "保存 Word 文稿后复查，点「查看变化」对比",
            "Ctrl+S",
            "打开导出窗口，选择 Word 副本或 CSV 明细",
            "Ctrl+F",
            "↑  /  ↓",
            "空格",
            "标为已复核并继续，匹配结果不变",
            "Ctrl+Z",
            "Esc",
        ] {
            let pos = dialog
                .get(label)
                .unwrap_or_else(|| panic!("帮助缺少 {label}"));
            assert!((0.0..700.).contains(&pos.y));
        }
        frame(&mut app, key(egui::Key::Escape));
        assert!(!app.show_help && app.desk.open);
        if app.session.screen == AppScreen::Results {
            assert!(frame(&mut app, vec![]).contains_key("标为已复核"));
        }
        frame(&mut app, key(egui::Key::F1));
        assert!(app.show_help);
    }
}
