//! 只绘制本窗口的半透明控件。圆弧边缘通过法线计算反光。
use eframe::egui::{self, vec2, Color32, Mesh, Pos2, Rect, Shape, Vec2};
use std::f32::consts::FRAC_PI_2;

#[derive(Clone, Copy)]
pub(super) enum Material {
    Window,
    Paper,
    Pane,
    Dialog,
    Crystal,
    Rim,
    Toolbar,
    Action(Color32),
    Control,
}

fn outline(rect: Rect, radius: f32) -> Vec<(Pos2, Vec2)> {
    let inner = rect.shrink(radius);
    let corners = [
        inner.right_top(),
        inner.right_bottom(),
        inner.left_bottom(),
        inner.left_top(),
    ];
    let mut line = Vec::new();
    let steps = if radius > 32. { 32 } else { 14 };
    for (i, center) in corners.into_iter().enumerate() {
        for j in 0..=steps {
            let angle = (i as f32 - 1. + j as f32 / steps as f32) * FRAC_PI_2;
            let n = Vec2::angled(angle);
            line.push((center + n * radius, n));
        }
        let edge = corners[(i + 1) % 4] - center;
        let count = (edge.length() / 26.).ceil() as usize;
        let n = Vec2::angled(i as f32 * FRAC_PI_2);
        for j in 1..count {
            line.push((center + n * radius + edge * (j as f32 / count as f32), n));
        }
    }
    line
}

fn join(mesh: &mut Mesh, count: u32) {
    let end = mesh.vertices.len() as u32;
    let first = end - count;
    if first == 0 {
        return;
    }
    for v in first..end {
        let next = if v + 1 == end { first } else { v + 1 };
        mesh.add_triangle(v - count, next - count, v);
        mesh.add_triangle(next - count, next, v);
    }
}

// 内沿反射窗口底色，亮边和指针高光单独绘制。
fn reflection(ui: &egui::Ui, line: &[(Pos2, Vec2)], width: f32, intensity: f32) -> Option<Shape> {
    if !super::active(ui.ctx()) {
        return None;
    }
    let color = super::super::palette(ui).card;
    let mut mesh = Mesh::default();
    let rings = [
        (0., 0.),
        (0.08, 0.2),
        (0.22, 0.53),
        (0.48, 0.43),
        (0.72, 0.19),
        (1., 0.),
    ];
    mesh.vertices.reserve(line.len() * rings.len());
    for (t, opacity) in rings {
        let inset = width * t;
        let tint = color.gamma_multiply(opacity * intensity);
        for &(edge, n) in line {
            mesh.colored_vertex(edge - n * inset, tint);
        }
        join(&mut mesh, line.len() as u32);
    }
    Some(Shape::mesh(mesh))
}

pub(super) enum Face {
    Raised,
    Inset,
    Bead,
}

// 小控件只在边缘绘制曲面高光，中心保留清晰的标签。
pub(super) fn meniscus(ui: &egui::Ui, rect: Rect, radius: f32, lift: f32, face: Face) -> Shape {
    let inset = matches!(face, Face::Inset);
    let dark = ui.visuals().dark_mode;
    let mut layers = Vec::new();
    if !matches!(face, Face::Bead) {
        let body = super::super::palette(ui).control;
        layers.push(Shape::rect_filled(
            rect,
            radius,
            body.gamma_multiply(if inset { 0.46 } else { 0.39 }),
        ));
    }

    // 边缘的明暗由透明白光和中性阴影构成。
    let dir = if inset { -1. } else { 1. };
    let points = outline(rect, radius);
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let mut mesh = Mesh::default();
    let width = radius.min(10.);
    let raised = matches!(face, Face::Raised);
    let rings = [
        (-0.53, 0.),
        (-0.14, -0.065),
        (-0.045, -0.11),
        (0.035, 0.93),
        (0.108, 0.49),
        (0.215, -0.087),
        (0.41, 0.21),
        (0.73, 0.055),
        (1., 0.),
    ];
    let lights: Vec<_> = points
        .iter()
        .map(|&(pos, n)| {
            let side = ((pos.x - rect.center().x) / rect.width()) * 2.;
            let spot = pointer.map_or(0., |p| (1. - p.distance(pos) / 86.).max(0.).powi(2));
            let facing = -(n.y * 0.94 + n.x * 0.36) * dir;
            let glint = facing.max(0.).powi(5) * (0.7 - 0.45 * side)
                + (-facing).max(0.).powi(6) * (0.55 + 0.4 * side);
            (glint + spot * 0.9 + lift * 0.18).min(1.)
        })
        .collect();
    mesh.vertices.reserve(points.len() * rings.len());
    for (depth, strength) in rings {
        for (&(pos, n), &light) in points.iter().zip(&lights) {
            let color = if depth < 0. {
                let shadow = if raised { (n.y + 0.5).max(0.) } else { 0. };
                Color32::BLACK.gamma_multiply(-strength * shadow * if dark { 1.55 } else { 0.8 })
            } else if strength < 0. {
                Color32::BLACK.gamma_multiply(-strength * (1. - 0.85 * light))
            } else {
                let peak = if dark { 0.67 } else { 1. };
                Color32::WHITE.gamma_multiply(strength * peak * (0.14 + 0.86 * light))
            };
            mesh.colored_vertex(pos - n * width * depth, color);
        }
        join(&mut mesh, points.len() as u32);
    }
    layers.extend(reflection(ui, &points, width, 0.38));
    layers.push(Shape::mesh(mesh));
    Shape::Vec(layers)
}

pub(super) fn lens(ui: &egui::Ui, rect: Rect, radius: f32, material: Material) -> Shape {
    let dark = ui.visuals().dark_mode;
    let p = super::super::palette(ui);
    if !super::enabled(ui.ctx()) {
        let fill = match material {
            Material::Toolbar => p.bar,
            Material::Pane => p.bg,
            Material::Dialog => p.card,
            Material::Action(fill) => fill,
            Material::Control
            | Material::Window
            | Material::Crystal
            | Material::Rim
            | Material::Paper => return Shape::Noop,
        };
        return Shape::Vec(vec![
            super::shadow(dark).as_shape(rect, radius).into(),
            Shape::rect_filled(rect, radius, fill),
        ]);
    }
    // 投影会填满中心。透光的表面用亮边和薄底区分层次。
    let (bezel, elevation, fill) = match material {
        Material::Window => (10., 0, Color32::TRANSPARENT),
        Material::Paper => (17., 0, Color32::TRANSPARENT),
        Material::Crystal => (19., 0, Color32::TRANSPARENT),
        Material::Rim => (10., 0, Color32::TRANSPARENT),
        Material::Toolbar | Material::Pane if super::frosted(ui.ctx()) => {
            (15., 3, p.bar.gamma_multiply(if dark { 0.57 } else { 0.49 }))
        }
        Material::Control => (6.5, 0, Color32::TRANSPARENT),
        Material::Dialog => (12., 9, p.card),
        Material::Pane => (14., 6, p.card.gamma_multiply(0.58)),
        Material::Toolbar => (10., 2, p.card.gamma_multiply(0.54)),
        Material::Action(fill) => (9., 2, fill),
    };
    let outline = outline(rect, radius);
    let count = outline.len() as u32;
    let mut glint = Mesh::default();
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let sun = vec2(-0.45, -1.).normalized();
    let light = pointer.map_or(sun, |p| {
        let offset = (p - rect.center()) / rect.size();
        offset / (0.5 + offset.length_sq()).sqrt()
    });
    // 环形高光沿法线变化。鼠标只影响光源方向与局部亮度，静止时无需刷新。
    let specular: Vec<_> = outline
        .iter()
        .map(|&(pos, n)| {
            let point = pointer.map_or(0., |p| (1. - p.distance(pos) / 166.).max(0.));
            let facing = n.dot(sun);
            (0.07
                + 0.72 * facing.max(0.).powi(7)
                + 0.58 * (-facing).max(0.).powi(8)
                + 0.46 * n.dot(light).max(0.).powi(3)
                + 1.22 * point * point)
                .min(1.)
        })
        .collect();

    let intensity = match material {
        Material::Window => 0.44,
        Material::Crystal => 1.,
        Material::Rim | Material::Paper | Material::Toolbar | Material::Pane => {
            if dark {
                0.62
            } else {
                0.88
            }
        }
        Material::Action(_) => 0.93,
        Material::Control => {
            if dark {
                0.21
            } else {
                0.35
            }
        }
        _ if elevation == 0 => 0.7,
        _ => 1.,
    };
    let clear = matches!(
        material,
        Material::Crystal | Material::Rim | Material::Paper | Material::Toolbar | Material::Pane
    );
    let action = matches!(material, Material::Action(_));
    let bands = [
        (-0.5, 0.),
        (0.35, 1.),
        (1.05, 0.78),
        (1.85, -0.26),
        (2.7, -0.08),
        (
            bezel * 0.5,
            if action {
                0.32
            } else if clear {
                if matches!(material, Material::Crystal) {
                    0.17
                } else {
                    0.31
                }
            } else if dark {
                0.09
            } else {
                0.19
            },
        ),
        (bezel, 0.),
    ];
    glint.vertices.reserve(outline.len() * bands.len());
    for (inset, power) in bands {
        for (&(edge, n), &shine) in outline.iter().zip(&specular) {
            let reflection = if power < 0. {
                super::SHADE.gamma_multiply(-power * (1. - 0.7 * shine))
            } else {
                Color32::WHITE.gamma_multiply(power * (0.18 + 0.82 * shine))
            };
            glint.colored_vertex(edge - n * inset, reflection.gamma_multiply(intensity));
        }
        join(&mut glint, count);
    }
    let shadow = egui::Shadow {
        offset: [0, elevation],
        blur: (elevation * 3 + 4) as u8,
        spread: 0,
        color: if dark {
            Color32::from_black_alpha(86)
        } else {
            super::SHADE.gamma_multiply(0.14)
        },
    };
    let mut shapes = Vec::new();
    if elevation > 0 {
        shapes.push(shadow.as_shape(rect, radius).into());
    }
    if fill != Color32::TRANSPARENT {
        shapes.push(Shape::rect_filled(rect, radius, fill));
    }
    if matches!(
        material,
        Material::Crystal | Material::Toolbar | Material::Pane | Material::Rim | Material::Paper
    ) {
        let amount = if matches!(material, Material::Crystal) {
            1.
        } else {
            0.68
        };
        shapes.extend(reflection(ui, &outline, bezel, amount));
    }
    shapes.push(Shape::mesh(glint));
    Shape::Vec(shapes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn controls_take_their_edge_color_only_from_the_background() {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            ctx.set_theme(theme);
            let mut out = ctx.run_ui(Default::default(), |ui| {
                for (face, size, radius) in [
                    (Face::Raised, vec2(80., 34.), 17.),
                    (Face::Inset, vec2(220., 34.), 17.),
                    (Face::Bead, vec2(16., 16.), 4.),
                ] {
                    let rect = Rect::from_min_size(pos2(8., 8.), size);
                    let Shape::Vec(layers) = meniscus(ui, rect, radius, 0.5, face) else {
                        unreachable!()
                    };
                    let Some(Shape::Mesh(edge)) = layers.last() else {
                        unreachable!()
                    };
                    assert!(edge.is_valid());
                    assert!(edge.vertices.iter().any(|v| v.color.a() > 90));
                    for v in &edge.vertices {
                        let [r, g, b, _] = v.color.to_array();
                        assert!(r == g && g == b);
                        assert!(!rect.shrink(radius * 0.9).contains(v.pos) || v.color.a() == 0);
                    }
                }
            });
            out.textures_delta.clear();
        }
    }

    #[test]
    fn pointer_moves_reflections_without_loading_a_background() {
        let ctx = egui::Context::default();
        let mut frames = Vec::new();
        for x in [18., 240., 240.] {
            let input = egui::RawInput {
                events: vec![egui::Event::PointerMoved(pos2(x, 30.))],
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400., 300.))),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    frames.push(lens(
                        ui,
                        Rect::from_min_size(pos2(20., 16.), vec2(230., 180.)),
                        29.,
                        Material::Pane,
                    ));
                });
            });
            assert!(out
                .textures_delta
                .set
                .iter()
                .all(|(id, _)| *id == egui::TextureId::default()));
            out.textures_delta.clear();
        }
        assert_ne!(frames[0], frames[1]);
        assert_eq!(frames[1], frames[2]);
    }
}
