//! 亮暗主题、字体和 egui 视觉样式。

use super::widgets::{apply_control_spacing, CONTROL_RADIUS};
use eframe::egui;
use eframe::egui::{Color32, Theme};

pub(super) const SHADE: Color32 = Color32::from_rgb(16, 31, 50);
pub(super) const CLOSE_HOVER: Color32 = Color32::from_rgb(176, 57, 63);

/// 一组语义颜色，供界面绘制时按当前主题取用。
pub struct ThemeColors {
    pub canvas: Color32,
    pub bar: Color32,
    pub bg: Color32,
    pub card: Color32,
    pub control: Color32,
    pub hover: Color32,
    pub border: Color32,
    pub divider: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    /// 中性 SVG 图标颜色。
    pub icon: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub mark: Color32,
    /// 提示状态胶囊的底色；与选中控件的弱蓝底分开，便于亮色主题保持浅色提示。
    pub info_soft: Color32,
    pub primary_bg: Color32,
    pub primary_hover: Color32,
    pub primary_pressed: Color32,
    pub primary_text: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub error: Color32,
    pub success_soft: Color32,
    pub warning_soft: Color32,
    pub error_soft: Color32,
}

/// 正文、侧栏和工具栏使用相邻的中性灰。
pub const DARK: ThemeColors = ThemeColors {
    canvas: Color32::from_rgb(26, 31, 39),
    bar: Color32::from_rgb(33, 40, 50),
    bg: Color32::from_rgb(35, 43, 55),
    card: Color32::from_rgb(26, 31, 39),
    control: Color32::from_rgb(29, 36, 46),
    hover: Color32::from_rgb(44, 54, 69),
    border: Color32::from_rgb(64, 75, 90),
    divider: Color32::from_rgb(49, 59, 73),
    text: Color32::from_rgb(240, 240, 240),
    text_dim: Color32::from_rgb(167, 167, 167),
    icon: Color32::from_rgb(167, 167, 167),
    accent: Color32::from_rgb(65, 165, 238),
    accent_soft: Color32::from_rgb(31, 65, 96),
    mark: Color32::from_rgb(31, 75, 117),
    info_soft: Color32::from_rgb(31, 65, 96),
    primary_bg: Color32::from_rgb(20, 97, 174),
    primary_hover: Color32::from_rgb(19, 86, 155),
    primary_pressed: Color32::from_rgb(18, 70, 127),
    primary_text: Color32::from_rgb(255, 255, 255),
    success: Color32::from_rgb(117, 185, 154),
    warning: Color32::from_rgb(208, 168, 106),
    error: Color32::from_rgb(213, 138, 138),
    success_soft: Color32::from_rgb(35, 59, 50),
    warning_soft: Color32::from_rgb(64, 55, 39),
    error_soft: Color32::from_rgb(64, 43, 46),
};

/// 白色文稿与浅灰工具区域，状态色同时用于 Word 高亮。
pub const LIGHT: ThemeColors = ThemeColors {
    canvas: Color32::WHITE,
    bar: Color32::from_rgb(248, 249, 250),
    bg: Color32::from_rgb(249, 250, 251),
    card: Color32::WHITE,
    control: Color32::WHITE,
    hover: Color32::from_rgb(237, 240, 244),
    border: Color32::from_rgb(216, 218, 222),
    divider: Color32::from_rgb(230, 232, 234),
    text: Color32::from_rgb(35, 37, 40),
    text_dim: Color32::from_rgb(90, 96, 100),
    icon: Color32::from_rgb(100, 108, 116),
    accent: Color32::from_rgb(20, 97, 174),
    accent_soft: Color32::from_rgb(232, 241, 251),
    mark: Color32::from_rgb(166, 208, 249),
    info_soft: Color32::from_rgb(232, 241, 251),
    primary_bg: Color32::from_rgb(20, 97, 174),
    primary_hover: Color32::from_rgb(19, 86, 155),
    primary_pressed: Color32::from_rgb(18, 70, 127),
    primary_text: Color32::from_rgb(255, 255, 255),
    success: Color32::from_rgb(63, 143, 107),
    warning: Color32::from_rgb(168, 121, 46),
    error: Color32::from_rgb(182, 92, 92),
    success_soft: Color32::from_rgb(229, 242, 236),
    warning_soft: Color32::from_rgb(246, 238, 223),
    error_soft: Color32::from_rgb(247, 231, 231),
};

impl ThemeColors {
    /// 小字适当靠近正文色，状态图例和 Word 底纹保留原色。
    pub fn status_ink(&self, color: Color32) -> Color32 {
        if [self.success, self.warning, self.error, self.accent].contains(&color) {
            color.lerp_to_gamma(self.text, 0.36)
        } else {
            color
        }
    }

    pub fn hover_fill(&self, glass: bool) -> Color32 {
        if glass {
            self.text.gamma_multiply(0.12)
        } else {
            self.hover
        }
    }

    pub fn selected_fill(&self, glass: bool) -> Color32 {
        if glass {
            self.accent_soft.gamma_multiply(0.86)
        } else {
            self.accent_soft
        }
    }
}

/// 按当前主题取色板。
pub fn for_theme(theme: Theme) -> &'static ThemeColors {
    match theme {
        Theme::Dark => &DARK,
        Theme::Light => &LIGHT,
    }
}

fn display_colors(theme: Theme, frosted: bool) -> &'static ThemeColors {
    const DARK_GLASS: ThemeColors = ThemeColors {
        text_dim: Color32::from_rgb(218, 222, 226),
        icon: Color32::from_rgb(202, 209, 218),
        ..DARK
    };
    const LIGHT_GLASS: ThemeColors = ThemeColors {
        text_dim: Color32::from_rgb(53, 59, 65),
        icon: Color32::from_rgb(67, 75, 84),
        ..LIGHT
    };
    match (theme, frosted) {
        (Theme::Dark, true) => &DARK_GLASS,
        (Theme::Light, true) => &LIGHT_GLASS,
        _ => for_theme(theme),
    }
}

pub(super) fn build_visuals(context: &egui::Context, theme: egui::Theme) -> egui::Visuals {
    let frosted = super::glass::frosted(context);
    let p = display_colors(theme, frosted);
    let mut visuals = match theme {
        egui::Theme::Dark => egui::Visuals::dark(),
        egui::Theme::Light => egui::Visuals::light(),
    };
    let glass = super::glass::enabled(context);
    // 内容区使用薄的中性填充。轮廓和玻璃容器的投影分开处理。
    let control = if glass {
        p.text
            .gamma_multiply(if visuals.dark_mode { 0.092 } else { 0.058 })
    } else {
        p.control
    };
    let border = if glass {
        p.text
            .gamma_multiply(if visuals.dark_mode { 0.115 } else { 0.075 })
    } else {
        p.border
    };
    let divider = if glass {
        p.text.gamma_multiply(0.13)
    } else {
        p.divider
    };
    visuals.window_corner_radius = egui::CornerRadius::same(24);
    visuals.menu_corner_radius = egui::CornerRadius::same(20);
    visuals.popup_shadow = super::glass::shadow(visuals.dark_mode);
    visuals.window_shadow = visuals.popup_shadow;
    visuals.panel_fill = p.bg;
    visuals.window_fill = if glass {
        p.card.gamma_multiply(0.988)
    } else {
        p.card
    };
    visuals.extreme_bg_color = if frosted {
        Color32::TRANSPARENT
    } else {
        p.control
    };
    visuals.faint_bg_color = visuals.extreme_bg_color;
    // 单行输入覆盖浮动面板时仍需看清粘贴内容、占位文字与输入法预编辑串。
    visuals.text_edit_bg_color = Some(if glass {
        p.control
            .lerp_to_gamma(p.text, if visuals.dark_mode { 0.035 } else { 0.055 })
            .gamma_multiply(0.96)
    } else {
        p.control
    });
    visuals.override_text_color = Some(p.text);
    visuals.weak_text_color = Some(p.text_dim);
    visuals.selection.bg_fill = p.selected_fill(glass);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, p.accent);
    visuals.hyperlink_color = p.accent;
    visuals.error_fg_color = p.status_ink(p.error);
    visuals.warn_fg_color = p.status_ink(p.warning);
    visuals.window_stroke = egui::Stroke::new(1.0_f32, border);
    visuals.text_cursor.stroke = egui::Stroke::new(2.0_f32, p.accent);
    visuals.ime_composition.legacy_visuals = false;
    visuals.ime_composition.active_underline_stroke = egui::Stroke::new(2.0_f32, p.accent);
    visuals.ime_composition.inactive_underline_stroke = egui::Stroke::new(1.0_f32, p.text_dim);
    visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
    visuals.disabled_alpha = 0.55;
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = p.card;
    widgets.noninteractive.weak_bg_fill = p.control;
    widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, divider);
    widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, p.text_dim);
    widgets.noninteractive.corner_radius = CONTROL_RADIUS.into();
    for (state, fill, rim) in [
        (&mut widgets.inactive, control, border),
        (&mut widgets.hovered, p.hover_fill(glass), p.accent),
        (&mut widgets.active, p.selected_fill(glass), p.accent),
    ] {
        state.corner_radius = CONTROL_RADIUS.into();
        state.expansion = 0.;
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = egui::Stroke::new(
            if glass && rim == border {
                0.7_f32
            } else {
                1.0_f32
            },
            rim,
        );
        state.fg_stroke = egui::Stroke::new(1.0_f32, p.text);
    }
    widgets.open = widgets.active;
    visuals
}

pub fn resolved_theme(context: &egui::Context) -> egui::Theme {
    match std::env::var("WRC_THEME").ok().as_deref() {
        Some("light" | "Light") => egui::Theme::Light,
        Some("dark" | "Dark") => egui::Theme::Dark,
        _ => context.theme(),
    }
}

pub fn palette_ctx(context: &egui::Context) -> &'static ThemeColors {
    display_colors(resolved_theme(context), super::glass::frosted(context))
}

#[cfg(windows)]
fn font_directory() -> windows::core::Result<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Fonts, SHGetKnownFolderPath, KF_FLAG_DEFAULT},
    };
    // 系统返回已分配的 UTF-16 字符串。复制出路径后立即释放。
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Fonts, KF_FLAG_DEFAULT, None)?;
        let folder = std::ffi::OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0.cast()));
        Ok(folder.into())
    }
}

pub(super) fn configure_fonts(context: &egui::Context) -> egui::FontDefinitions {
    #[cfg(windows)]
    match font_directory() {
        Ok(dir) => return fonts_from(context, &dir),
        Err(error) => eprintln!("无法读取系统字体目录，使用界面默认字体。{error}"),
    }
    egui::FontDefinitions::default()
}

/// 正文、表格与标题共用常规字重，只有控件文字使用雅黑细体。
fn fonts_from(context: &egui::Context, folder: &std::path::Path) -> egui::FontDefinitions {
    use egui::{FontFamily, TextStyle};
    let mut fonts = egui::FontDefinitions::default();
    for file in [
        "segoeui.ttf",
        "msyh.ttc",
        "msyhl.ttc",
        "simhei.ttf",
        "simsun.ttc",
    ] {
        if let Ok(bytes) = std::fs::read(folder.join(file)) {
            fonts
                .font_data
                .insert(file.into(), egui::FontData::from_owned(bytes).into());
        }
    }
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        let order = fonts.families.get_mut(&family).unwrap();
        for file in ["simsun.ttc", "simhei.ttf", "msyh.ttc", "segoeui.ttf"] {
            if fonts.font_data.contains_key(file) {
                order.insert(0, file.into());
            }
        }
    }
    if fonts.font_data.contains_key("msyhl.ttc") {
        let controls = FontFamily::Name("controls".into());
        let mut order = fonts.families[&FontFamily::Proportional].clone();
        let index = usize::from(fonts.font_data.contains_key("segoeui.ttf"));
        order.insert(index, "msyhl.ttc".into());
        fonts.families.insert(controls.clone(), order);
        context.all_styles_mut(|style| {
            style
                .text_styles
                .insert(TextStyle::Button, egui::FontId::new(14., controls.clone()));
        });
    }
    fonts
}

#[cfg(windows)]
#[test]
fn fonts_follow_the_system_folder_and_available_weights() {
    use egui::FontFamily;
    let system = font_directory().unwrap();
    assert!(system.is_absolute() && system.is_dir());
    let actual = configure_fonts(&egui::Context::default());
    for file in [
        "segoeui.ttf",
        "msyh.ttc",
        "msyhl.ttc",
        "simhei.ttf",
        "simsun.ttc",
    ] {
        assert_eq!(
            actual.font_data.contains_key(file),
            system.join(file).is_file()
        );
    }
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("自定义 字体目录");
    std::fs::create_dir(&folder).unwrap();
    let controls = FontFamily::Name("controls".into());
    let body = FontFamily::Proportional;
    let load = || fonts_from(&egui::Context::default(), &folder);
    let empty = load();
    assert!(!empty.families[&body].is_empty());
    assert!(!empty.families.contains_key(&controls));
    // 只核对字体注册顺序，使用已有的内置字体构造测试文件。
    let sample = empty.font_data[&empty.families[&body][0]].font.as_ref();
    for name in ["simsun.ttc", "msyh.ttc"] {
        std::fs::write(folder.join(name), sample).unwrap();
    }
    let regular = load();
    assert_eq!(regular.families[&body][..2], ["msyh.ttc", "simsun.ttc"]);
    assert!(!regular.families.contains_key(&controls));
    std::fs::write(folder.join("msyhl.ttc"), sample).unwrap();
    assert_eq!(load().families[&controls][0], "msyhl.ttc");
    std::fs::write(folder.join("segoeui.ttf"), sample).unwrap();
    let both = load();
    assert_eq!(
        both.families[&controls][..3],
        ["segoeui.ttf", "msyhl.ttc", "msyh.ttc"]
    );
    assert_eq!(
        both.families[&body][..3],
        ["segoeui.ttf", "msyh.ttc", "simsun.ttc"]
    );
}

pub fn apply_style(context: &egui::Context, theme: egui::Theme) {
    let mut style = (*context.global_style()).clone();
    style.visuals = build_visuals(context, theme);
    apply_control_spacing(&mut style.spacing);
    style.spacing.interact_size.x = 34.;
    style.spacing.menu_margin = egui::Margin::same(7);
    // ComboBox 的高度还会受到首次弹出时 Area 初始高度的限制。
    style.spacing.default_area_size.y = 480.;
    style.animation_time = 0.15;
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
    style
        .text_styles
        .get_mut(&egui::TextStyle::Button)
        .unwrap()
        .size = 14.;
    style
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, egui::FontId::proportional(20.0));
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, egui::FontId::monospace(13.0));
    context.set_global_style(style);
}
