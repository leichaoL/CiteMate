//! 原生控件管理布局、交互与无障碍节点，只替换勾选图形和滑杆的绘制。
use super::{label_text, CONTROL_HEIGHT, CONTROL_RADIUS};
use crate::gui::{glass, palette, preferences};
use eframe::egui::{self, vec2, Color32, Rect, Response, Stroke, StrokeKind, Ui};

const TRACK_WIDTH: f32 = 152.;

fn native_control(ui: &mut Ui, checkbox: bool) {
    ui.spacing_mut().interact_size.y = CONTROL_HEIGHT;
    let widgets = &mut ui.visuals_mut().widgets;
    for state in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
    ] {
        state.bg_fill = Color32::TRANSPARENT;
        // 保留数值编辑框的文字色与按钮背景。
        state.fg_stroke.width = 0.;
        if checkbox {
            state.bg_stroke = Stroke::NONE;
        }
    }
}

pub(in crate::gui) fn checkbox(ui: &mut Ui, checked: &mut bool, label: &str) -> Response {
    checkbox_state(ui, checked, label, false)
}

pub(in crate::gui) fn select_all(ui: &mut Ui, selected: &mut [bool], label: &str) -> Response {
    let count = selected.iter().filter(|&&v| v).count();
    let mut all = count > 0 && count == selected.len();
    let mixed = count > 0 && !all;
    let response = ui.add_enabled(!selected.is_empty(), |ui: &mut Ui| {
        checkbox_state(ui, &mut all, label, mixed)
    });
    if response.changed() {
        selected.fill(all);
    }
    response
}

fn checkbox_state(ui: &mut Ui, checked: &mut bool, label: &str, mixed: bool) -> Response {
    let p = palette(ui);
    ui.scope(|ui| {
        native_control(ui, true);
        ui.spacing_mut().icon_width = 16.;
        let response = ui.add(
            egui::Checkbox::new(checked, label_text(label).color(p.text)).indeterminate(mixed),
        );
        if !ui.is_rect_visible(response.rect) {
            return response;
        }
        let (_, icon) = ui.spacing().icon_rectangles(response.rect);
        let down = response.enabled() && response.is_pointer_button_down_on();
        let press = ui
            .ctx()
            .animate_bool_responsive(response.id.with("press"), down);
        let box_rect = icon.shrink(press * 0.6);
        let (fill, border) = if *checked || mixed {
            let blue = if response.hovered() {
                p.primary_hover
            } else {
                p.primary_bg
            };
            (blue.lerp_to_gamma(p.primary_pressed, press), p.accent)
        } else if response.hovered() {
            (p.hover.lerp_to_gamma(p.accent_soft, press), p.accent)
        } else {
            (p.control, p.icon)
        };
        let painter = ui.painter();
        painter.rect(
            box_rect,
            4.,
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        if glass::active(ui.ctx()) {
            painter.add(glass::bead(
                ui,
                box_rect,
                4.,
                if response.hovered() { 1. } else { 0. },
            ));
        } else if glass::enabled(ui.ctx()) {
            let edge = box_rect.shrink2(vec2(3., 1.2));
            let light = if response.hovered() { 100 } else { 48 };
            painter.hline(
                edge.x_range(),
                edge.top(),
                Stroke::new(1.0_f32, Color32::from_white_alpha(light)),
            );
        }
        if mixed {
            painter.rect_filled(
                Rect::from_center_size(box_rect.center(), vec2(9., 2.)),
                1.,
                p.primary_text,
            );
        } else if *checked {
            super::checkmark(ui, box_rect.center(), p.primary_text);
        }
        if response.enabled() && response.has_focus() {
            glass::focus_ring(ui, icon, 4.);
        }
        response
    })
    .inner
}

pub(in crate::gui) fn transparency_slider(ui: &mut Ui, percent: &mut u8) -> Response {
    adjustment_slider(
        ui,
        "透明度",
        percent,
        preferences::TRANSPARENCY_RANGE,
        "%",
        1.,
        0,
    )
    .on_hover_text("拖动滑块或点击百分比输入数值。透明度越高，窗后内容越明显。")
}

pub(in crate::gui) fn blur_slider(ui: &mut Ui, amount: &mut f32) -> Response {
    adjustment_slider(
        ui,
        "背景模糊程度",
        amount,
        0.0..=preferences::MAX_BLUR,
        " px",
        preferences::BLUR_STEP.into(),
        1,
    )
    .on_hover_text("拖动滑块或点击数值输入模糊程度。调到 0 可看清窗后内容。")
}

fn adjustment_slider<N: egui::emath::Numeric>(
    ui: &mut Ui,
    label: &str,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
    suffix: &str,
    step: f64,
    decimals: usize,
) -> Response {
    let p = palette(ui);
    let (min, max) = (range.start().to_f64(), range.end().to_f64());
    ui.scope(|ui| {
        native_control(ui, false);
        ui.spacing_mut().slider_width = TRACK_WIDTH;
        // 为最长的「18.0 px」留足空间，拖动时不挤动右侧的控件。
        ui.spacing_mut().interact_size.x = 68.;
        ui.visuals_mut().selection.bg_fill = p.mark;
        ui.visuals_mut().selection.stroke.color = p.text;
        let response = ui.add(
            egui::Slider::new(value, range)
                .handle_shape(egui::style::HandleShape::Circle)
                .trailing_fill(false)
                .step_by(step)
                .fixed_decimals(decimals)
                .suffix(suffix),
        );
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_label(label));
        if ui.is_rect_visible(response.rect) {
            let fraction = (value.to_f64() - min) / (max - min);
            paint_slider(ui, &response, fraction as f32);
        }
        response
    })
    .inner
}

fn paint_slider(ui: &Ui, response: &Response, fraction: f32) {
    let p = palette(ui);
    // 与 egui 0.37 的 SliderGeometry::position_range 对齐。拖动时只放大外观。
    let inset = CONTROL_HEIGHT / 2.5;
    let track = Rect::from_center_size(
        response.rect.left_center() + vec2(TRACK_WIDTH * 0.5, 0.),
        vec2(TRACK_WIDTH, 3.),
    );
    let x = egui::lerp(track.x_range().shrink(inset), fraction);
    let center = egui::pos2(x, track.center().y);
    let active = response.enabled()
        && (response.dragged() || response.is_pointer_button_down_on() || response.changed());
    let press = ui.ctx().animate_bool_with_time_and_easing(
        ui.scope_id().with("thumb"),
        active,
        ui.style().animation_time,
        egui::emath::easing::back_out,
    );
    let thumb = Rect::from_center_size(center, vec2(inset * 2., 17.) + vec2(5., 4.) * press);
    let radius = thumb.height() * 0.5;
    let painter = ui.painter();
    let rail = p.border.lerp_to_gamma(p.icon, 0.30);
    painter.rect_filled(track, 1.5, rail);
    painter.rect_filled(track.with_max_x(x), 1.5, p.accent);
    let lift = if glass::enabled(ui.ctx()) && response.enabled() {
        press.clamp(0., 1.)
    } else {
        0.
    };
    let shadow = egui::Shadow {
        offset: [0, 1],
        blur: 5,
        spread: 0,
        color: Color32::from_black_alpha(if ui.visuals().dark_mode { 80 } else { 38 }),
    };
    painter.add(shadow.as_shape(thumb, radius));
    if lift > 0. {
        // 滑块内放大同一条双色轨道，无需额外抓取窗口纹理。
        let lens = Rect::from_center_size(center, vec2(thumb.width() - 5., 3. + 3. * lift));
        painter.rect_filled(lens, 3., rail);
        painter.rect_filled(lens.with_max_x(x), 3., p.accent);
        let glow = egui::Shadow {
            offset: [0, 0],
            blur: 9,
            spread: 2,
            color: p.accent.gamma_multiply(0.24 * lift),
        };
        painter.add(glow.as_shape(thumb, radius));
    }
    let tint = Color32::from_white_alpha(if ui.visuals().dark_mode { 84 } else { 126 });
    let border = Color32::from_black_alpha(26).lerp_to_gamma(Color32::from_white_alpha(152), lift);
    painter.rect(
        thumb,
        radius,
        Color32::WHITE.lerp_to_gamma(tint, lift),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    if glass::active(ui.ctx()) {
        painter.add(glass::bead(ui, thumb, radius, lift));
    } else if lift > 0. {
        let mut rim = painter.clone();
        rim.multiply_opacity(lift);
        rim.add(glass::control_rim(ui, thumb, radius));
    }
    if response.enabled() && response.has_focus() {
        // Slider 将键盘焦点交给数值编辑框时，联合响应使用编辑框的 id。
        if let Some(focus) = ui.ctx().read_response(response.id) {
            if focus.rect.contains(track.center()) {
                glass::focus_ring(ui, thumb, radius);
            } else {
                glass::focus_ring(ui, focus.rect, CONTROL_RADIUS);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::{test_frame, theme};
    use egui::{Event, Key, Modifiers};

    fn key(key: Key) -> Vec<Event> {
        vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]
    }

    fn pointer(pos: egui::Pos2, pressed: bool) -> Vec<Event> {
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]
    }

    #[test]
    fn select_all_reports_mixed_and_disables_an_empty_batch() {
        use egui::accesskit::Toggled;

        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        theme::apply_style(&ctx, ctx.theme());
        let frame = |selected: &mut [bool], events| {
            let mut response = None;
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let out = test_frame::ui(ctx.clone(), input, |ui| {
                response = Some(select_all(ui, selected, "全选纯格式项"));
            });
            let r = response.unwrap();
            let tree = out.platform_output.accesskit_update.unwrap();
            let (_, node) = tree
                .nodes
                .iter()
                .find(|(id, _)| *id == r.id.accesskit_id())
                .unwrap();
            assert_eq!(node.label(), Some("全选纯格式项"));
            assert_eq!(node.role(), egui::Role::CheckBox);
            assert_eq!(node.is_disabled(), !r.enabled());
            let state = node.toggled().unwrap();
            let dash = out.shapes.iter().any(|s| {
                matches!(&s.shape, egui::Shape::Rect(rect)
                    if rect.rect.size() == vec2(9., 2.) && r.rect.contains_rect(rect.rect))
            });
            assert_eq!(dash, state == Toggled::Mixed);
            (r, state)
        };

        let mut selected = [true, false, true];
        let (partial, state) = frame(&mut selected, vec![]);
        assert_eq!(state, Toggled::Mixed);
        let pos = partial.rect.center();
        frame(&mut selected, pointer(pos, true));
        let (all, _) = frame(&mut selected, pointer(pos, false));
        assert!(all.changed() && selected == [true; 3]);
        assert_eq!(frame(&mut selected, vec![]).1, Toggled::True);
        ctx.memory_mut(|m| m.request_focus(all.id));
        frame(&mut selected, key(Key::Space));
        assert_eq!(selected, [false; 3]);
        assert_eq!(frame(&mut selected, vec![]).1, Toggled::False);
        let (empty, state) = frame(&mut [], vec![]);
        assert!(!empty.enabled() && !empty.changed());
        assert_eq!(state, Toggled::False);
    }

    #[test]
    fn adjustments_keep_native_keyboard_drag_and_numeric_editing() {
        let ctx = egui::Context::default();
        glass::set_effects(&ctx, false, true);
        theme::apply_style(&ctx, ctx.theme());
        let mut checked = false;
        let mut percent = 26;
        let mut frame = |enabled: bool, events| {
            let mut pair = None;
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let out = test_frame::ui(ctx.clone(), input, |ui| {
                if !enabled {
                    ui.disable();
                }
                let check = checkbox(ui, &mut checked, "透明效果");
                let slider = transparency_slider(ui, &mut percent);
                pair = Some((check, slider));
            });
            let (check, slider) = pair.unwrap();
            (check, slider, checked, percent, out)
        };
        let (check, slider, ..) = frame(true, vec![]);
        assert_eq!(slider.rect.height(), CONTROL_HEIGHT);
        ctx.memory_mut(|m| m.request_focus(check.id));
        let (check, _, checked, ..) = frame(true, key(Key::Space));
        assert!(check.changed() && checked);
        ctx.memory_mut(|m| m.request_focus(slider.id));
        frame(true, vec![]);
        let (_, slider, _, percent, _) = frame(true, key(Key::ArrowRight));
        assert!(slider.changed());
        assert_eq!(percent, 27);

        let left = slider.rect.left_center() + vec2(1., 0.);
        let right = left + vec2(TRACK_WIDTH - 2., 0.);
        frame(true, pointer(left, true));
        let (_, drag, _, percent, out) = frame(true, vec![Event::PointerMoved(right)]);
        assert!(drag.dragged() && drag.changed());
        assert_eq!(percent, *preferences::TRANSPARENCY_RANGE.end());
        assert!(out.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Rect(r) if r.rect.height() > 17. && r.rect.height() < CONTROL_HEIGHT
                && r.fill.a() > 0 && !r.fill.is_opaque() && r.rect.contains(right)
        )));
        assert!(frame(true, pointer(right, false)).1.drag_stopped());

        let editor = slider.rect.right_center() - vec2(12., 0.);
        frame(true, pointer(editor, true));
        frame(true, pointer(editor, false));
        let (_, edit, _, percent, _) = frame(true, vec![Event::Text("43".into())]);
        assert!(edit.changed());
        assert_eq!(percent, 43);
        frame(false, vec![]);
        frame(false, pointer(left, true));
        let (_, disabled, _, percent, _) = frame(false, pointer(left, false));
        assert!(!disabled.enabled() && !disabled.changed());
        assert_eq!(percent, 43);
    }
}
