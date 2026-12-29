//! 系统合成窗口背景，egui 绘制控件的透光层、边缘光与按压动画。
use super::theme::SHADE;
use super::widgets::{CONTROL_HEIGHT, CONTROL_RADIUS};
use eframe::egui::{self, vec2, Color32, Rect, Shape, Stroke, StrokeKind};

mod background;
mod optics;
mod scene;
#[cfg(test)]
pub(super) use background::texture;
pub(super) use background::{Background, BackgroundPalette};

use optics::{lens, Face, Material};

mod refraction;
pub(super) use refraction::{active, dialog, landing, reading_panel, settings, toolbar, Optics};
#[cfg(test)]
pub(super) use refraction::{landing_style, reading_style};

#[cfg(test)]
#[derive(Clone)]
pub(super) struct FlatLanding;

fn layer_panel(ui: &egui::Ui, rect: Rect) -> Shape {
    if !active(ui.ctx()) || !ui.is_rect_visible(rect) {
        return Shape::Noop;
    }
    lens(ui, rect, 20., Material::Paper)
}

pub(super) fn control(ui: &egui::Ui, response: &egui::Response, recessed: bool) -> Shape {
    if !active(ui.ctx()) || !ui.is_rect_visible(response.rect) {
        return Shape::Noop;
    }
    let down = response.is_pointer_button_down_on();
    let lift = ui.ctx().animate_bool_with_time(
        response.id.with("lift"),
        response.hovered() || response.has_focus(),
        0.13,
    );
    let press = ui
        .ctx()
        .animate_bool_with_time(response.id.with("depth"), down, 0.08);
    let rect = response.rect.shrink(0.8 * press);
    let radius = CONTROL_RADIUS.min(rect.size().min_elem() * 0.5);
    let face = if recessed || down {
        Face::Inset
    } else {
        Face::Raised
    };
    optics::meniscus(ui, rect, radius, lift, face)
}

/// 焦点环画在命中范围外，输入光标、选区和按压反馈各自独立。
pub(super) fn focus_ring(ui: &egui::Ui, rect: Rect, radius: f32) {
    let color = super::palette(ui).accent;
    let r = rect.expand(2.5);
    ui.painter().rect_stroke(
        r,
        radius + 2.5,
        Stroke::new(2.0_f32, color.gamma_multiply(0.85)),
        StrokeKind::Inside,
    );
}

pub(super) fn bead(ui: &egui::Ui, rect: Rect, radius: f32, lift: f32) -> Shape {
    optics::meniscus(ui, rect, radius, lift, Face::Bead)
}

pub(super) fn control_rim(ui: &egui::Ui, rect: Rect, radius: f32) -> Shape {
    if enabled(ui.ctx()) {
        lens(
            ui,
            rect,
            radius.min(rect.size().min_elem() * 0.5),
            Material::Control,
        )
    } else {
        Shape::Noop
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Surface {
    Opaque,
    #[default]
    Clear,
    Frosted,
}

pub(super) fn set_effects(ctx: &egui::Context, opaque: bool, blur: bool) -> bool {
    let surface = if opaque {
        Surface::Opaque
    } else if blur {
        Surface::Frosted
    } else {
        Surface::Clear
    };
    ctx.data_mut(|d| {
        let current = d.get_temp_mut_or_default::<Surface>(egui::Id::unique("surface"));
        std::mem::replace(current, surface) != surface
    })
}

fn surface(ctx: &egui::Context) -> Surface {
    ctx.data(|d| d.get_temp(egui::Id::unique("surface")).unwrap_or_default())
}

pub(super) fn enabled(ctx: &egui::Context) -> bool {
    surface(ctx) != Surface::Opaque
}

pub(super) fn frosted(ctx: &egui::Context) -> bool {
    surface(ctx) == Surface::Frosted
}

pub(super) fn shadow(dark: bool) -> egui::Shadow {
    egui::Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: if dark {
            Color32::from_black_alpha(54)
        } else {
            SHADE.gamma_multiply(0.10)
        },
    }
}

pub(super) fn window_fill(ctx: &egui::Context, percent: u8) -> Color32 {
    let color = super::palette_ctx(ctx).card;
    if enabled(ctx) {
        color.gamma_multiply(1. - f32::from(percent) / 100.)
    } else {
        color
    }
}

/// 在标题栏分配高度前一次铺满整个窗口，避免不同缩放下出现接缝。
pub(super) fn paint_window(ctx: &egui::Context, percent: u8) -> Color32 {
    let tint = window_fill(ctx, percent);
    ctx.layer_painter(egui::LayerId::background())
        .rect_filled(ctx.viewport_rect(), 0., tint);
    tint
}

pub(super) fn window_rim(root: &egui::Ui) {
    if enabled(root.ctx()) {
        let rect = root.ctx().viewport_rect();
        let radius = if root.input(|i| i.viewport().maximized == Some(true)) {
            0.
        } else {
            8.
        };
        root.painter()
            .add(lens(root, rect, radius, Material::Window));
    }
}

// 直接画在窗口上的文字和图标在高透明度下只描字形，保持周围玻璃连贯。
pub(super) fn edge_color(ui: &egui::Ui, percent: u8) -> Option<Color32> {
    (percent > 25 && enabled(ui.ctx())).then(|| {
        super::palette(ui)
            .card
            .gamma_multiply(1. - 25. / f32::from(percent))
    })
}

pub(super) fn text_edge(ui: &egui::Ui, rect: Rect, title: &str, size: f32, percent: u8) -> Shape {
    let Some(edge) = edge_color(ui, percent) else {
        return Shape::Noop;
    };
    let galley =
        ui.painter()
            .layout_no_wrap(title.to_owned(), egui::FontId::proportional(size), edge);
    let pos = rect.center() - galley.size() * 0.5;
    let pixel = 1. / ui.ctx().pixels_per_point();
    Shape::Vec(
        [vec2(-1., 0.), vec2(1., 0.), vec2(0., -1.), vec2(0., 1.)]
            .into_iter()
            .map(|offset| Shape::galley(pos + offset * pixel, galley.clone(), edge))
            .collect(),
    )
}

pub(super) fn heading(ui: &mut egui::Ui, title: &str, size: f32, percent: u8) {
    let slot = ui.painter().add(Shape::Noop);
    let rect = ui.label(super::widgets::heading(title, size)).rect;
    ui.painter()
        .set(slot, text_edge(ui, rect, title, size, percent));
}

/// 透光的阅读底减弱背景明暗对比。直接透视时仍隔开后方窗口的字形。
pub(super) fn reading_fill(ui: &egui::Ui) -> Color32 {
    let color = super::palette(ui).canvas;
    if frosted(ui.ctx()) {
        let paper = if ui.visuals().dark_mode {
            Color32::from_rgb(5, 10, 22)
        } else {
            color
        };
        paper.gamma_multiply(0.58)
    } else {
        color
    }
}

pub(super) fn detail_fill(ui: &egui::Ui) -> Color32 {
    let color = super::palette(ui).bg;
    if frosted(ui.ctx()) {
        color.gamma_multiply(0.35)
    } else {
        color
    }
}

pub(super) fn paper(ui: &egui::Ui, rect: Rect) {
    let p = super::palette(ui);
    let painter = ui.painter();
    if frosted(ui.ctx()) {
        painter.rect_filled(rect, 20., reading_fill(ui));
        painter.add(layer_panel(ui, rect));
        painter.rect_stroke(
            rect,
            20.,
            Stroke::new(1.0_f32, row_divider(ui)),
            StrokeKind::Inside,
        );
        return;
    }
    painter.add(shadow(ui.visuals().dark_mode).as_shape(rect, 20.));
    painter.rect_filled(rect, 20., p.canvas);
    painter.rect_stroke(
        rect,
        20.,
        Stroke::new(1.0_f32, p.divider),
        StrokeKind::Inside,
    );
}

/// 模糊区共用窗口底色，直接透视和实色模式给文字保留阅读底。
pub(super) fn sheet(ui: &egui::Ui) -> Color32 {
    if frosted(ui.ctx()) {
        Color32::TRANSPARENT
    } else {
        super::palette(ui).bg
    }
}

pub(super) fn row_divider(ui: &egui::Ui) -> Color32 {
    let p = super::palette(ui);
    if enabled(ui.ctx()) {
        p.text.gamma_multiply(0.11)
    } else {
        p.divider
    }
}

/// 选中行、鼠标悬停共用原来的命中矩形，仅将底色向内收。
pub(super) fn row(ui: &egui::Ui, rect: Rect, selected: bool, hovered: bool) {
    if !selected && !hovered {
        return;
    }
    let p = super::palette(ui);
    let painter = ui.painter();
    let glass = enabled(ui.ctx());
    let fill = if selected && glass {
        p.accent_soft
            .lerp_to_gamma(p.accent, if hovered { 0.11 } else { 0.07 })
            .gamma_multiply(0.92)
    } else if selected {
        p.accent_soft
    } else {
        p.hover_fill(glass)
    };
    painter.rect_filled(rect.shrink2(vec2(0., 1.5)), 9., fill);
    if selected {
        let bar = Rect::from_center_size(
            rect.left_center() + vec2(4.5, 0.),
            vec2(3., (rect.height() - 14.).min(26.)),
        );
        painter.rect_filled(bar, 2., p.accent);
    }
}

pub(super) fn track(ui: &egui::Ui, rect: Rect) -> Shape {
    let p = super::palette(ui);
    let tint = if ui.visuals().dark_mode { 0.065 } else { 0.085 };
    let base = p.canvas.lerp_to_gamma(p.text, tint);
    let base = if active(ui.ctx()) {
        p.text.gamma_multiply(0.09)
    } else if enabled(ui.ctx()) {
        base.lerp_to_gamma(p.accent, 0.05).gamma_multiply(0.83)
    } else {
        base
    };
    let fill = Shape::rect_filled(rect, rect.height() * 0.5, base);
    if active(ui.ctx()) {
        Shape::Vec(vec![
            fill,
            optics::meniscus(ui, rect, rect.height() * 0.5, 0., Face::Inset),
        ])
    } else {
        fill
    }
}

// 两侧到达的时间不同。跨过中间页和中途反向都从当前位置接续。
pub(super) fn thumb(ui: &egui::Ui, id: egui::Id, first: Rect, selected: usize) -> Shape {
    let p = super::palette(ui);
    let dark = ui.visuals().dark_mode;
    let glass = enabled(ui.ctx());
    let position = |key, time| {
        ui.ctx()
            .animate_value_with_time(id.with(key), selected as f32, time)
    };
    let lead = position("lead", 0.135);
    let tail = if glass { position("tail", 0.20) } else { lead };
    let rect = thumb_bounds(first, lead, tail);
    let rect = rect.shrink(2.);
    let radius = rect.height() * 0.5;
    let fill = if active(ui.ctx()) && dark {
        Color32::from_rgb(24, 88, 145)
    } else if glass && dark {
        p.canvas.lerp_to_gamma(p.accent, 0.24)
    } else if dark {
        p.canvas.lerp_to_gamma(p.text, 0.2)
    } else {
        p.canvas
    };
    let shade = egui::Shadow {
        offset: [0, 1],
        blur: 3,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 55 } else { 30 }),
    };
    Shape::Vec(vec![
        shade.as_shape(rect, radius).into(),
        Shape::rect_filled(rect, radius, fill),
        if active(ui.ctx()) {
            bead(ui, rect, radius, 0.)
        } else if glass {
            lens(ui, rect, radius, Material::Rim)
        } else {
            Shape::Noop
        },
    ])
}

fn thumb_bounds(first: Rect, lead: f32, tail: f32) -> Rect {
    let length = first.width();
    let stretch = (lead - tail).abs().min(0.26);
    first
        .translate(vec2(0.5 * (lead + tail) * length, 0.))
        .expand2(vec2(0.5 * stretch * length, -stretch * 4.))
}

pub(super) fn indicator(ui: &egui::Ui, tabs: [Rect; 3], selected: usize) -> Shape {
    let bounds = tabs[0].union(tabs[2]);
    Shape::Vec(vec![
        track(ui, bounds),
        thumb(ui, ui.scope_id().with("review_slide"), tabs[0], selected),
    ])
}

pub(super) fn segment(
    ui: &mut egui::Ui,
    image: egui::Image<'_>,
    title: &str,
    selected: bool,
) -> egui::Response {
    let p = super::palette(ui);
    let tint = ui.painter().add(Shape::Noop);
    let button = egui::Button::image_and_text(
        image,
        egui::RichText::new(title)
            .text_style(egui::TextStyle::Button)
            .color(if selected { p.text } else { p.text_dim }),
    )
    .selected(selected)
    .gap(6.)
    .frame(false);
    let response = ui.add_sized(vec2(109., CONTROL_HEIGHT), button);
    let pressed = response.is_pointer_button_down_on();
    if pressed || (!selected && response.hovered()) {
        let area = response.rect.shrink(2.);
        let color = if pressed {
            Color32::from_black_alpha(22)
        } else {
            p.text.gamma_multiply(0.05)
        };
        ui.painter()
            .set(tint, Shape::rect_filled(area, area.height() * 0.5, color));
    }
    if response.has_focus() {
        focus_ring(ui, response.rect, CONTROL_RADIUS);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// 在原有按钮响应范围下绘制材质，让键盘焦点、点击范围和可访问名称保持一致。
pub(super) fn primary(ui: &egui::Ui, response: &egui::Response) -> Shape {
    let rect = response.rect;
    let p = super::palette(ui);
    let r = CONTROL_RADIUS;
    if !response.enabled() {
        return Shape::rect_filled(rect, r, p.hover);
    }
    let pressed = response.is_pointer_button_down_on() || response.clicked();
    let hover = response.hovered() || response.has_focus();
    let fill = if pressed {
        p.primary_pressed
    } else if hover {
        p.primary_hover
    } else {
        p.primary_bg
    };
    if !enabled(ui.ctx()) {
        return Shape::rect_filled(rect, r, fill);
    }
    let down = ui
        .ctx()
        .animate_bool_with_time(response.id.with("compress"), pressed, 0.095);
    let inset = 1.15 * down;
    lens(ui, rect.shrink(inset), r - inset, Material::Action(fill))
}

#[cfg(test)]
mod transition_tests {
    use super::*;

    #[test]
    fn moving_thumb_stretches_in_both_directions_and_stays_on_track() {
        let first = Rect::from_min_size(egui::pos2(10., 42.), vec2(100., 34.));
        let track = first.union(first.translate(vec2(200., 0.)));
        for target in [0., 1., 2.] {
            let rest = thumb_bounds(first, target, target);
            assert_eq!(rest, first.translate(vec2(target * 100., 0.)));
        }
        for (head, tail) in [(0., 0.2), (0.7, 1.2), (1.3, 0.3), (2., 1.8)] {
            let moving = thumb_bounds(first, head, tail);
            assert!(track.contains_rect(moving));
            assert_eq!(moving, thumb_bounds(first, tail, head));
            assert!((101. ..=126.01).contains(&moving.width()));
            assert!(moving.height() < first.height());
        }
    }

    #[test]
    fn window_transitions_do_not_flash_a_solid_frame() {
        for mode in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            ctx.set_theme(mode);
            let alpha = |time, maximized, blur| {
                let mut input = egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                };
                input
                    .viewports
                    .get_mut(&egui::ViewportId::ROOT)
                    .unwrap()
                    .maximized = Some(maximized);
                let mut a = 0;
                let _ = crate::gui::test_frame::pass(ctx.clone(), input, |ctx| {
                    set_effects(ctx, false, blur);
                    a = paint_window(ctx, 35).a();
                });
                a
            };
            let normal = alpha(0., false, true);
            assert!(normal < 255);
            for (time, maximized) in [
                (1., true),
                (1.02, false),
                (1.21, true),
                (1.3, true),
                (2., false),
            ] {
                assert_eq!(alpha(time, maximized, true), normal);
                assert_eq!(alpha(time, maximized, false), normal);
            }
        }
    }
}
