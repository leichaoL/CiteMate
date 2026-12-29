//! 每个窗口共用一份玻璃背景。只有文稿从底栏下方穿过时才离屏排版。
use super::{background, enabled, lens, Background, Material};
use crate::gui::{
    theme,
    widgets::{bar_style, CONTROL_RADIUS},
};
use eframe::egui::{self, Color32, Margin, Rect, Ui};
use egui_glass::{Glass, GlassContext, GlassStyle, LiveBackdropQuality};

pub(in crate::gui) struct Optics {
    glass: GlassContext,
}

impl Optics {
    pub(in crate::gui) fn new(cc: &eframe::CreationContext<'_>) -> anyhow::Result<Self> {
        let state = cc.wgpu_render_state.as_ref().expect("已选择 wgpu 渲染器");
        let glass = GlassContext::new(&cc.egui_ctx, state, 1)?;
        glass.set_fonts(theme::configure_fonts(&cc.egui_ctx));
        Ok(Self { glass })
    }

    pub(in crate::gui) fn prepare(&self, root: &mut Ui, percent: u8, background: Background) {
        // 切换配色、页面和主题只改取样坐标，避免重新绑定时短暂采到上一帧的预览文字。
        if egui_glass::backdrop_size(root.ctx()).is_none() {
            self.glass
                .set_backdrop(&background::texture())
                .expect("设置窗口背景");
        }
        let rect = root.ctx().viewport_rect();
        let mapping = background.mapping(root.ctx(), rect, root.visuals().dark_mode);
        let mut layer = root.new_child(egui::UiBuilder::new().max_rect(rect));
        if enabled(root.ctx()) {
            layer.set_opacity(1. - f32::from(percent) / 100.);
        }
        egui_glass::show_backdrop_mapped(&mut layer, mapping, rect, crate::gui::palette(root).card);
    }

    pub(in crate::gui) fn preview(&self, ui: &mut Ui, draw: impl FnMut(&mut Ui)) {
        let clear = base(ui.visuals().dark_mode);
        self.glass
            .live_backdrop()
            .run_with_quality(ui, clear, LiveBackdropQuality::Balanced, draw);
    }
}

fn base(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(26, 31, 41)
    } else {
        Color32::from_rgb(235, 239, 245)
    }
}

pub(in crate::gui) fn active(ctx: &egui::Context) -> bool {
    enabled(ctx) && egui_glass::backdrop_size(ctx).is_some()
}

pub(in crate::gui) fn landing_style(
    dark: bool,
    radius: f32,
    lift: f32,
    picture: bool,
) -> GlassStyle {
    // 让穿过玻璃边缘的光带保留轮廓，纯色底沿用原来的磨砂材质。
    let tint = if dark {
        Color32::from_rgba_unmultiplied(12, 25, 47, if picture { 94 } else { 146 })
    } else {
        Color32::from_rgba_unmultiplied(246, 252, 255, if picture { 94 } else { 144 })
    };
    GlassStyle {
        corner_smoothing: 0.,
        blur: if picture { 3. + lift } else { 16. + 3. * lift },
        refraction: (if picture { 110. } else { 76. }) + 18. * lift,
        edge_width: if picture { 46. } else { 42. },
        chromatic: if picture { 0.08 } else { 0.13 },
        saturation: 1.12,
        brightness: if dark || picture { 1. } else { 1.06 },
        tint,
        specular: 0.65,
        border: 0.32,
        shadow: if dark { 0.28 } else { 0.115 },
        shadow_offset: 12. + 4. * lift,
        shadow_radius: 48.,
        ..style(dark, radius)
    }
}

pub(in crate::gui) fn landing(ui: &mut Ui, bounds: Rect, dragging: bool, picture: bool) {
    if !active(ui.ctx()) {
        if picture && !enabled(ui.ctx()) {
            ui.painter()
                .rect_filled(bounds, 56., crate::gui::palette(ui).card);
        }
        return;
    }
    let near = ui.is_enabled() && ui.rect_contains_pointer(bounds);
    let lift =
        ui.ctx()
            .animate_bool_with_time(ui.scope_id().with("glass_lift"), near || dragging, 0.22);
    let drag = ui
        .ctx()
        .animate_bool_with_time(ui.scope_id().with("glass_drag"), dragging, 0.16);
    let rect = bounds.expand(1.6 * lift + 5. * drag);
    let radius = 56. + 4. * lift;
    let material = landing_style(ui.visuals().dark_mode, radius, lift, picture);
    #[cfg(test)]
    let material = if ui
        .ctx()
        .data(|d| d.get_temp::<super::FlatLanding>(egui::Id::NULL).is_some())
    {
        GlassStyle {
            refraction: 0.,
            ..material
        }
    } else {
        material
    };
    let mut layer = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    layer.set_opacity(0.925);
    egui_glass::paint_glass(&layer, rect, &material);
    ui.painter().add(lens(ui, rect, radius, Material::Crystal));
    if drag > 0. {
        let accent = crate::gui::palette(ui).accent.gamma_multiply(drag);
        ui.painter().rect_stroke(
            rect.expand(4.),
            radius + 4.,
            egui::Stroke::new(2., accent),
            egui::StrokeKind::Outside,
        );
    }
}

fn style(dark: bool, radius: f32) -> GlassStyle {
    GlassStyle {
        corner_radius: radius,
        corner_smoothing: 0.,
        blur: 5.,
        refraction: 24.,
        edge_width: 15.,
        chromatic: 0.08,
        tint: if dark {
            Color32::from_rgba_unmultiplied(27, 33, 43, 82)
        } else {
            Color32::from_white_alpha(78)
        },
        brightness: if dark { 1.03 } else { 1.01 },
        saturation: 1.08,
        specular: if dark { 0.4 } else { 0.58 },
        border: if dark { 0.22 } else { 0.27 },
        shadow: if dark { 0.27 } else { 0.12 },
        shadow_radius: 16.,
        shadow_offset: 4.,
        ..GlassStyle::regular()
    }
}

fn raised<T>(
    ui: &mut Ui,
    radius: f32,
    margin: Margin,
    surface: Material,
    contents: impl FnOnce(&mut Ui) -> T,
) -> T {
    let slot = ui.painter().add(egui::Shape::Noop);
    let body = egui::Frame::NONE.inner_margin(margin).show(ui, contents);
    ui.painter()
        .set(slot, lens(ui, body.response.rect, radius, surface));
    body.inner
}

pub(in crate::gui) fn toolbar(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    egui::Frame::NONE
        .inner_margin(Margin::symmetric(14, 5))
        .show(ui, |ui| {
            raised(
                ui,
                CONTROL_RADIUS + 5.,
                Margin::symmetric(8, 5),
                Material::Toolbar,
                |ui| {
                    bar_style(ui);
                    contents(ui);
                },
            );
        });
}

// 先画折射、再画镜面反光，字形和控件位于两者之上。
fn refracted<T>(
    ui: &mut Ui,
    margin: Margin,
    material: GlassStyle,
    opacity: f32,
    edge: Material,
    contents: impl FnOnce(&mut Ui) -> T,
) -> T {
    let original = ui.opacity();
    ui.multiply_opacity(opacity);
    let radius = material.corner_radius;
    let panel = Glass::new(material)
        .inner_margin(margin)
        .preserve_theme(true)
        .show(ui, |ui| {
            ui.set_opacity(original);
            (ui.painter().add(egui::Shape::Noop), contents(ui))
        });
    ui.set_opacity(original);
    let (slot, inner) = panel.inner;
    ui.painter()
        .set(slot, lens(ui, panel.response.rect, radius, edge));
    inner
}

pub(in crate::gui) fn reading_panel<T>(
    ui: &mut Ui,
    frame: egui::Frame,
    contents: impl FnOnce(&mut Ui) -> T,
) -> T {
    if !active(ui.ctx()) || !super::frosted(ui.ctx()) {
        return frame
            .fill(super::reading_fill(ui))
            .corner_radius(20.)
            .show(ui, contents)
            .inner;
    }
    refracted(
        ui,
        frame.total_margin().into(),
        reading_style(ui),
        0.78,
        Material::Paper,
        contents,
    )
}

pub(in crate::gui) fn reading_style(ui: &Ui) -> GlassStyle {
    let dark = ui.visuals().dark_mode;
    GlassStyle {
        blur: 22.,
        refraction: 48.,
        edge_width: 22.,
        chromatic: 0.015,
        tint: super::reading_fill(ui),
        specular: 0.58,
        border: 0.3,
        shadow: if dark { 0.35 } else { 0.15 },
        shadow_radius: 18.,
        shadow_offset: 5.,
        ..style(dark, 20.)
    }
}

pub(in crate::gui) fn dialog<T>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> T) -> T {
    let dark = ui.visuals().dark_mode;
    let margin = Margin::same(22);
    let radius = CONTROL_RADIUS + 22.;
    if !active(ui.ctx()) {
        return raised(ui, radius, margin, Material::Dialog, contents);
    }
    let material = GlassStyle {
        blur: 22.,
        refraction: 52.,
        edge_width: 27.,
        chromatic: 0.015,
        tint: if dark {
            Color32::from_rgba_unmultiplied(17, 36, 70, 170)
        } else {
            Color32::from_rgba_unmultiplied(211, 234, 255, 160)
        },
        shadow: if dark { 0.32 } else { 0.13 },
        shadow_radius: 22.,
        shadow_offset: 7.,
        ..style(dark, radius)
    };
    refracted(ui, margin, material, 1., Material::Paper, contents)
}

pub(in crate::gui) fn settings(ui: &mut Ui, rect: Rect, over_preview: bool) {
    let radius = rect.height() * 0.5;
    if !over_preview {
        ui.painter().add(lens(ui, rect, radius, Material::Pane));
        return;
    }
    let dark = ui.visuals().dark_mode;
    // 折射层只采样应用内文字，仍让系统合成的背景从底部透过。
    let mut layer = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    layer.set_opacity(0.76);
    egui_glass::paint_glass(&layer, rect, &style(dark, radius));
    ui.painter()
        .add(egui::Shape::mesh(reading_tint(rect, dark)));
    ui.painter().add(lens(ui, rect, radius, Material::Rim));
}

// 底栏中段压低下方文字的对比度，四周保留可见的动态折射。
fn reading_tint(rect: Rect, dark: bool) -> egui::Mesh {
    let fill = if dark {
        Color32::from_rgb(27, 34, 46)
    } else {
        Color32::from_rgb(246, 249, 253)
    };
    let strength = if dark { 0.46 } else { 0.42 };
    let mut mesh = egui::Mesh::default();
    let h = rect.height();
    let bands = [
        (0., 0.),
        (4., 0.08),
        (9., 0.45),
        (13., 0.85),
        (18., 1.),
        (h - 18., 1.),
        (h - 13., 0.85),
        (h - 9., 0.45),
        (h - 4., 0.08),
        (h, 0.),
    ];
    let r = h * 0.5;
    for (row, (inset, a)) in bands.into_iter().enumerate() {
        let edge = (r - (inset * (h - inset)).sqrt()).max(8.);
        let columns = [
            (rect.left() + edge, 0.),
            (rect.left() + r, 1.),
            (rect.right() - r, 1.),
            (rect.right() - edge, 0.),
        ];
        for (col, (x, b)) in columns.into_iter().enumerate() {
            let vertex = egui::pos2(x, rect.top() + inset);
            mesh.colored_vertex(vertex, fill.gamma_multiply(a * b * strength));
            if row > 0 && col > 0 {
                let k = (4 * row + col) as u32;
                mesh.add_triangle(k - 5, k - 4, k - 1);
                mesh.add_triangle(k - 4, k, k - 1);
            }
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_tint_covers_the_viewport_and_stays_put_under_the_pointer() {
        use egui::Event::{PointerGone, PointerMoved};
        for (w, h) in [(920., 732.), (1080., 872.), (1366., 800.), (1920., 1112.)] {
            let ctx = egui::Context::default();
            let viewport = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h));
            for event in [
                PointerMoved(viewport.left_top()),
                PointerMoved(viewport.right_bottom()),
                PointerGone,
            ] {
                let input = egui::RawInput {
                    events: vec![event],
                    screen_rect: Some(viewport),
                    ..Default::default()
                };
                let frame = crate::gui::test_frame::pass(ctx.clone(), input, |ctx| {
                    super::super::paint_window(ctx, 26);
                });
                assert!(frame.shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::Rect(r) if r.rect == viewport && r.fill == super::super::window_fill(&ctx, 26)
                )));
            }
        }
    }

    #[test]
    fn reading_tint_keeps_the_lens_edges_clear() {
        let rect = Rect::from_min_size(egui::pos2(12., 42.), egui::vec2(800., 58.));
        let radius = rect.height() * 0.5;
        for dark in [true, false] {
            let mesh = reading_tint(rect, dark);
            assert!(mesh.is_valid());
            assert!((100..=120).contains(&mesh.vertices[17].color.a()));
            for (i, v) in mesh.vertices.iter().enumerate() {
                let axis = rect.shrink(radius).clamp(v.pos);
                assert!(axis.distance(v.pos) <= radius + 0.001);
                if i % 4 == 0 || i % 4 == 3 || !(4..36).contains(&i) {
                    assert_eq!(v.color.a(), 0);
                }
            }
            assert!(style(dark, radius).refraction > style(dark, radius).blur);
        }
    }
    #[test]
    fn layout_without_a_gpu_never_queues_glass_callbacks() {
        let ctx = egui::Context::default();
        for opaque in [true, false] {
            super::super::set_effects(&ctx, opaque, true);
            let out = crate::gui::test_frame::ui(ctx.clone(), Default::default(), |ui| {
                assert!(!active(ui.ctx()));
                settings(
                    ui,
                    Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 74.)),
                    false,
                );
            });
            assert!(out
                .shapes
                .iter()
                .all(|s| !matches!(s.shape, egui::Shape::Callback(_))));
        }
    }
}
