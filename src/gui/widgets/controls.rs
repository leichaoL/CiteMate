//! 单一控件入口。页面负责内容、位置与宽度，主题决定颜色，控件决定尺寸和交互状态。
use crate::gui::*;
use eframe::egui::{self, vec2, Color32, Response, Stroke, StrokeKind, Ui, Widget};

pub(in crate::gui) const CONTROL_GAP: f32 = 8.;
pub(in crate::gui) const CONTROL_HEIGHT: f32 = 34.;
pub(in crate::gui) const CONTROL_RADIUS: f32 = CONTROL_HEIGHT * 0.5;
const INSET: i8 = 10;
const MENU_ROW_RADIUS: u8 = 12;
const POPUP_GAP: f32 = 5.;

pub(in crate::gui) fn apply_control_spacing(spacing: &mut egui::style::Spacing) {
    spacing.interact_size.y = CONTROL_HEIGHT;
    spacing.button_padding = egui::vec2(INSET as f32, 5.);
    spacing.item_spacing = egui::Vec2::splat(CONTROL_GAP);
}

/// 工具栏按钮保留透明底层，交互反馈叠在各自的玻璃上。
pub(in crate::gui) fn bar_style(ui: &mut Ui) {
    let p = palette(ui);
    let widgets = &mut ui.visuals_mut().widgets;
    for (state, alpha) in [
        (&mut widgets.inactive, 0.),
        (&mut widgets.hovered, 0.085),
        (&mut widgets.active, 0.16),
    ] {
        let fill = p.text.gamma_multiply(alpha);
        state.weak_bg_fill = fill;
        state.bg_fill = fill;
        state.bg_stroke = Stroke::NONE;
    }
    widgets.open = widgets.active;
}

/// 不改变布局或命中框。悬停时光沿圆弧移动，按下时向内收束，松开后淡出。
fn finish(ui: &Ui, response: &Response, surface: egui::layers::ShapeIdx) {
    if !response.enabled() || !ui.is_rect_visible(response.rect) {
        return;
    }
    let menu_row = ui.stack().contained_in(egui::UiKind::Menu);
    if !menu_row && glass::active(ui.ctx()) {
        ui.painter()
            .set(surface, glass::control(ui, response, false));
    } else if !menu_row && glass::enabled(ui.ctx()) {
        let down = response.is_pointer_button_down_on();
        let hover = ui.ctx().animate_bool_with_time(
            response.id.with("light"),
            response.hovered() || down,
            0.13,
        );
        // 工具栏已经有外层高光，内容区的按钮保留一层很薄的静态亮边。
        let idle = if ui.visuals().widgets.inactive.bg_stroke.is_empty() {
            0.
        } else {
            0.36
        };
        let brightness = egui::lerp(idle..=1., hover);
        if brightness > 0. {
            let pressed = ui
                .ctx()
                .animate_bool_with_time(response.id.with("pressure"), down, 0.08);
            let rect = response.rect.shrink(pressed);
            let mut painter = ui.painter().clone();
            painter.multiply_opacity(brightness);
            if pressed > 0. {
                painter.rect_filled(
                    rect,
                    CONTROL_RADIUS,
                    palette(ui).text.gamma_multiply(0.09 * pressed),
                );
            }
            painter.add(glass::control_rim(ui, rect, CONTROL_RADIUS));
        }
    }
    if response.has_focus() {
        let radius = ui.visuals().widgets.inactive.corner_radius.nw as f32;
        glass::focus_ring(ui, response.rect, radius);
    }
}

pub(in crate::gui) fn framed(button: egui::Button<'_>) -> impl Widget + '_ {
    move |ui: &mut Ui| {
        let surface = ui.painter().add(egui::Shape::Noop);
        let response = ui.add(button);
        finish(ui, &response, surface);
        response
    }
}

fn label_text(label: impl Into<egui::WidgetText>) -> egui::WidgetText {
    // egui 0.37 的按钮默认沿用 Body。切换阅读字号时保持操作栏和表格按钮等宽。
    label.into().text_style(egui::TextStyle::Button)
}

pub(in crate::gui) fn button(label: impl Into<egui::WidgetText>) -> impl Widget {
    framed(egui::Button::new(label_text(label)))
}

fn menu_items(style: &mut egui::Style) {
    let v = &mut style.visuals;
    let p = theme::for_theme(if v.dark_mode {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
    // 菜单可直接覆盖密集的引文或表格，文字区采用实色衬底。
    v.window_fill = p.card;
    let widgets = &mut v.widgets;
    for (state, fill) in [
        (&mut widgets.inactive, Color32::TRANSPARENT),
        (&mut widgets.hovered, p.accent.gamma_multiply(0.15)),
        (&mut widgets.active, p.accent.gamma_multiply(0.24)),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::NONE;
        state.corner_radius = egui::CornerRadius::same(MENU_ROW_RADIUS);
    }
    widgets.open = widgets.active;
    style.spacing.item_spacing.y = 2.;
    style.spacing.interact_size.y = CONTROL_HEIGHT;
}

pub(in crate::gui) fn menu(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui)) {
    let open = ui
        .ctx()
        .read_response(ui.next_auto_id())
        .is_some_and(|response| {
            egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response))
        });
    let surface = ui.painter().add(egui::Shape::Noop);
    let (response, popup) = egui::menu::MenuButton::from_button(trigger(ui, label, open))
        .config(
            egui::menu::MenuConfig::new()
                .style(menu_items)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
        )
        .ui(ui, body);
    finish(ui, &response, surface);
    arrow(
        ui,
        response.rect.right_center() - egui::vec2(14., 0.),
        popup.is_some(),
    );
}

/// 子菜单的朝向以最终弹出位置为准，贴近窗口右缘时向左展开。
pub(in crate::gui) fn submenu(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui)) -> Response {
    const WIDTH: f32 = 300.;
    let slot = egui::Atom::custom(egui::IdSalt::new("submenu_arrow"), vec2(10., 10.));
    let button = egui::Button::new(label_text(label)).right_text(slot);
    let (response, popup) = egui::menu::SubMenuButton::from_button(button).ui(ui, |ui| {
        ui.set_width(WIDTH);
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        egui::Frame::NONE.inner_margin(7.).show(ui, body);
    });
    let left = popup.map_or_else(
        || ui.ctx().content_rect().right() - response.rect.right() < WIDTH + 20.,
        |p| p.response.rect.center().x < response.rect.center().x,
    );
    let dir = if left { -1. } else { 1. };
    let center = response.rect.right_center() - vec2(15., 0.);
    ui.painter().line(
        vec![
            center + vec2(-dir * 2., -4.),
            center + vec2(dir * 2., 0.),
            center + vec2(-dir * 2., 4.),
        ],
        Stroke::new(1.5_f32, palette(ui).text_dim),
    );
    response
}

fn arrow(ui: &Ui, center: egui::Pos2, open: bool) {
    let y = if open { -2. } else { 2. };
    let p = palette(ui);
    ui.painter().add(egui::Shape::line(
        vec![
            center + vec2(-4., -y),
            center + vec2(0., y),
            center + vec2(4., -y),
        ],
        Stroke::new(1.5_f32, if open { p.accent } else { p.text_dim }),
    ));
}

fn trigger(ui: &Ui, label: &str, selected: bool) -> egui::Button<'static> {
    choice_button(ui, label_text(label), selected).right_text(egui::Atom::custom(
        egui::IdSalt::new("chevron"),
        vec2(8., 8.),
    ))
}

pub(in crate::gui) fn square(ui: &mut Ui, button: impl Widget) -> Response {
    ui.scope(|ui| {
        // 内容在固定方框内居中，左右留白无需再按文字按钮的宽度计算。
        ui.spacing_mut().button_padding.x = 0.;
        ui.add_sized(egui::Vec2::splat(CONTROL_HEIGHT), button)
    })
    .inner
}

pub(in crate::gui) fn select_value<T: PartialEq>(
    ui: &mut egui::Ui,
    current: &mut T,
    value: T,
    label: impl Into<egui::WidgetText>,
) -> egui::Response {
    let mut r = ui.add(menu_choice(label, *current == value));
    if r.clicked() && *current != value {
        *current = value;
        r.mark_changed();
    }
    r
}

/// 一组互斥选项共用底轨。选中片在轨道内移动，控件自身保留键盘响应和选中语义。
pub(in crate::gui) fn segmented<T: Copy + Eq>(
    ui: &mut Ui,
    group: &str,
    current: &mut T,
    options: &[(T, &str)],
    width: f32,
) -> bool {
    ui.horizontal(|ui| {
        let p = palette(ui);
        ui.spacing_mut().item_spacing.x = 0.;
        let rail = ui.painter().add(egui::Shape::Noop);
        let knob = ui.painter().add(egui::Shape::Noop);
        let cell = width / options.len() as f32;
        let mut bounds = egui::Rect::NOTHING;
        let mut changed = false;
        let active = *current;
        for &(value, label) in options {
            let selected = active == value;
            let ink = if selected { p.text } else { p.text_dim };
            let b = egui::Button::new(label_text(label).color(ink))
                .frame(false)
                .selected(selected);
            let r = ui.add_sized(vec2(cell, CONTROL_HEIGHT), b);
            bounds = bounds.union(r.rect);
            if r.is_pointer_button_down_on() || (!selected && r.hovered()) {
                let alpha = if r.is_pointer_button_down_on() {
                    0.10
                } else {
                    0.05
                };
                ui.painter().rect_filled(
                    r.rect.shrink(2.),
                    CONTROL_RADIUS - 2.,
                    p.text.gamma_multiply(alpha),
                );
            }
            if r.has_focus() {
                glass::focus_ring(ui, r.rect, CONTROL_RADIUS);
            }
            if r.clicked() && !selected {
                *current = value;
                changed = true;
            }
        }
        ui.painter().set(rail, glass::track(ui, bounds));
        if let Some(index) = options.iter().position(|(value, _)| value == current) {
            let first = egui::Rect::from_min_size(bounds.min, vec2(cell, CONTROL_HEIGHT));
            let id = ui.make_persistent_id(("selection", group));
            ui.painter().set(knob, glass::thumb(ui, id, first, index));
        }
        changed
    })
    .inner
}

pub(in crate::gui) struct Combo(egui::ComboBox<'static>, &'static str);

pub(in crate::gui) fn combo(id: impl egui::AsIdSalt, name: &'static str) -> Combo {
    Combo(
        egui::ComboBox::from_id_salt(id)
            .height(360.)
            .popup_style(menu_items.into())
            .icon(|ui, rect, _, open| {
                let p = palette(ui);
                let stroke = Stroke::new(1.5_f32, if open { p.accent } else { p.text_dim });
                for sign in [-1., 1.] {
                    let center = rect.center() + vec2(0., sign * 2.);
                    ui.painter().line(
                        vec![
                            center + vec2(-3.7, 0.),
                            center + vec2(0., sign * 3.5),
                            center + vec2(3.7, 0.),
                        ],
                        stroke,
                    );
                }
            }),
        name,
    )
}

impl Combo {
    pub(in crate::gui) fn height(self, height: f32) -> Self {
        Self(self.0.height(height), self.1)
    }

    pub(in crate::gui) fn width(self, width: f32) -> Self {
        Self(self.0.width(width), self.1)
    }

    pub(in crate::gui) fn selected_text(self, label: impl Into<egui::WidgetText>) -> Self {
        Self(self.0.selected_text(label_text(label)), self.1)
    }

    pub(in crate::gui) fn show_ui<R>(
        self,
        ui: &mut Ui,
        body: impl FnOnce(&mut Ui) -> R,
    ) -> egui::InnerResponse<Option<R>> {
        let surface = ui.painter().add(egui::Shape::Noop);
        let mut result = self.0.show_ui(ui, body);
        result.response = result.response.accessible_name(self.1);
        finish(ui, &result.response, surface);
        result
    }
}

fn choice_button(ui: &Ui, label: egui::WidgetText, selected: bool) -> egui::Button<'static> {
    let button = egui::Button::new(label)
        .selected(selected)
        .min_size(vec2(0., CONTROL_HEIGHT));
    if selected {
        // 0.37 的 selected 只更新填充和前景，选中边框需单独指定。
        button.stroke(ui.visuals().widgets.active.bg_stroke)
    } else {
        button
    }
}

pub(in crate::gui) fn choice(label: impl Into<egui::WidgetText>, selected: bool) -> impl Widget {
    let label = label_text(label);
    move |ui: &mut Ui| framed(choice_button(ui, label, selected)).ui(ui)
}

pub(in crate::gui) fn checkmark(ui: &Ui, center: egui::Pos2, color: Color32) {
    let points = [
        center + vec2(-4., -0.1),
        center + vec2(-1., 3.),
        center + vec2(4.2, -3.4),
    ];
    let painter = ui.painter();
    painter.line(points.to_vec(), Stroke::new(1.9_f32, color));
    for end in [points[0], points[2]] {
        painter.circle_filled(end, 0.95, color);
    }
}

pub(in crate::gui) fn menu_choice(
    label: impl Into<egui::WidgetText>,
    selected: bool,
) -> impl Widget {
    let mark = egui::Atom::paint(vec2(12., 12.), move |ui, args| {
        if selected {
            checkmark(ui, args.rect.center(), palette(ui).accent);
        }
    });
    framed(
        egui::Button::new((mark, label_text(label)))
            .gap(7.)
            .selected(selected),
    )
}

/// 操作菜单靠按钮边缘展开，保留触发位置和当前条目的上下文。
pub(in crate::gui) fn context_menu(ui: &Ui, response: &Response, body: impl FnOnce(&mut Ui)) {
    let popup = egui::Popup::context_menu(response)
        .anchor(response)
        .style(menu_items);
    let content = |ui: &mut Ui| {
        ui.set_min_width(96.);
        body(ui);
    };
    if !ui.stack().contained_in(egui::UiKind::Menu) {
        popup.gap(POPUP_GAP).show(content);
        return;
    }

    // 每个窗口只保留一个顶级弹出项。“逐条复核”中的右键操作归父菜单管理。
    let id = popup.get_id();
    let clicked = response.secondary_clicked();
    let mut open = egui::menu::MenuState::from_ui(ui, |state, _| {
        if clicked {
            state.open_item = Some(id);
        }
        state.open_item == Some(id)
    });
    if open {
        popup
            .align(egui::RectAlign::RIGHT_START)
            .gap(egui::Frame::menu(ui.style()).total_margin().right + POPUP_GAP)
            .open_bool(&mut open)
            .show(content);
        if !open {
            egui::menu::MenuState::from_ui(ui, |state, _| state.open_item = None);
        }
    }
}

mod adjustments;
pub(in crate::gui) use adjustments::{blur_slider, checkbox, select_all, transparency_slider};

/// 复核检索和期刊筛选共用的下拉控件。按钮与菜单沿用窗口主题。
pub(in crate::gui) fn popup_button<R>(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    kind: egui::PopupKind,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let id = ui.make_persistent_id(("popup", label));
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("WRC_SNAPSHOT").map(std::path::PathBuf::from) {
        if matches!(
            (path.file_stem().and_then(|s| s.to_str()), label),
            (Some("filters"), "筛选") | (Some("websites"), "更多网站")
        ) {
            egui::Popup::open_id(ui.ctx(), id);
        }
    }
    let open = egui::Popup::is_id_open(ui.ctx(), id);
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            ui.add(framed(trigger(ui, label, active || open)))
        })
        .inner;
    arrow(ui, response.rect.right_center() - egui::vec2(14., 0.), open);
    let above = response.rect.center().y > ui.ctx().content_rect().center().y;
    let side = if above {
        egui::RectAlign::TOP_START
    } else {
        egui::RectAlign::BOTTOM_START
    };
    let popup = egui::Popup::from_toggle_button_response(&response)
        .id(id)
        .kind(kind)
        .align(side)
        .gap(POPUP_GAP)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let result = if kind == egui::PopupKind::Menu {
        popup.style(menu_items).show(content)
    } else {
        popup.show(|ui| {
            apply_control_spacing(ui.spacing_mut());
            content(ui)
        })
    };
    result.map(|response| response.inner)
}

pub(in crate::gui) fn icon_button(
    ui: &mut egui::Ui,
    icons: &mut IconCache,
    icon: IconId,
    tooltip: &str,
    p: &theme::ThemeColors,
) -> egui::Response {
    let image = icons.image(ui, icon, 16., p.icon).alt_text(tooltip);
    square(ui, framed(egui::Button::image(image))).on_hover_text(tooltip)
}

pub(in crate::gui) fn primary_action(
    ui: &mut egui::Ui,
    label: &str,
    enabled: bool,
) -> egui::Response {
    let p = palette(ui);
    ui.scope(|ui| {
        let background = ui.painter().add(egui::Shape::Noop);
        let ink = if enabled && ui.is_enabled() {
            p.primary_text
        } else {
            // 底色和字色均已使用禁用配色，避免 egui 再给文字降低一次不透明度。
            ui.visuals_mut().disabled_alpha = 1.;
            p.text_dim
        };
        let response = ui.add_enabled(
            enabled,
            egui::Button::new(label_text(label).color(ink))
                .fill(egui::Color32::TRANSPARENT)
                .stroke(egui::Stroke::NONE)
                .min_size(egui::vec2(
                    ui.spacing().interact_size.x.max(124.),
                    CONTROL_HEIGHT,
                )),
        );
        ui.painter().set(background, glass::primary(ui, &response));
        if response.has_focus() {
            glass::focus_ring(ui, response.rect, CONTROL_RADIUS);
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    })
    .inner
}

struct TextInput<'a> {
    edit: egui::TextEdit<'a>,
    search: bool,
}

fn search_accessories(ui: &mut Ui, field: &mut Response, text: &mut dyn egui::TextBuffer) {
    let p = palette(ui);
    let icon = if field.has_focus() { p.accent } else { p.icon };
    let center = field.rect.left_center() + vec2(15.5, -1.4);
    let stroke = Stroke::new(1.5_f32, icon);
    ui.painter().circle_stroke(center, 5., stroke);
    ui.painter()
        .line_segment([center + vec2(3.5, 3.5), center + vec2(7.5, 7.5)], stroke);
    if text.as_str().is_empty() {
        return;
    }
    let center = field.rect.right_center() - vec2(17., 0.);
    let rect = egui::Rect::from_center_size(center, vec2(26., 26.));
    let clear = ui
        .interact(rect, field.id.with("clear"), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("清空搜索");
    clear
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, clear.enabled(), "清空搜索"));
    let ink = if clear.hovered() || clear.has_focus() {
        p.accent
    } else {
        p.text_dim
    };
    ui.painter().circle_filled(
        center,
        if clear.is_pointer_button_down_on() {
            6.
        } else {
            7.
        },
        ink,
    );
    for d in [vec2(2.6, 2.6), vec2(2.6, -2.6)] {
        ui.painter()
            .line_segment([center - d, center + d], Stroke::new(1.4_f32, p.card));
    }
    if clear.has_focus() {
        glass::focus_ring(ui, rect.shrink(5.), 8.);
    }
    if clear.clicked() {
        text.clear();
        field.mark_changed();
        field.request_focus();
        ui.ctx().request_repaint();
    }
}

impl Widget for TextInput<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = palette(ui);
        // 两侧图标在文字剪裁范围之外，长检索词与 IME 预编辑都在中间滚动。
        let inset = if self.search { 34 } else { INSET };
        let surface = ui.painter().add(egui::Shape::Noop);
        let frame = egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(inset, 2))
            .corner_radius(CONTROL_RADIUS)
            .fill(if glass::active(ui.ctx()) {
                Color32::TRANSPARENT
            } else {
                ui.visuals().text_edit_bg_color()
            });
        let (out, text) = ui
            .scope(|ui| {
                let selection = &mut ui.visuals_mut().selection;
                selection.bg_fill = p.mark;
                selection.stroke.color = p.text;
                self.edit.frame(frame).show_returning_text(ui)
            })
            .inner;
        let mut response = out.response.response;
        ui.painter()
            .set(surface, glass::control(ui, &response, true));
        let hover = ui
            .ctx()
            .animate_bool_responsive(response.id.with("border"), response.hovered());
        let tint = if glass::active(ui.ctx()) {
            egui::lerp(0.08..=0.2, hover)
        } else {
            egui::lerp(0.16..=0.33, hover)
        };
        let border = if glass::enabled(ui.ctx()) {
            p.text.gamma_multiply(tint)
        } else {
            p.border
        };
        ui.painter().rect_stroke(
            response.rect,
            CONTROL_RADIUS,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        if self.search {
            search_accessories(ui, &mut response, text);
        }
        if response.has_focus() {
            glass::focus_ring(ui, response.rect, CONTROL_RADIUS);
        }
        response
    }
}

pub(in crate::gui) fn text_input<'a>(
    value: &'a mut String,
    hint: &'a str,
    id: egui::Id,
) -> impl Widget + 'a {
    input_field(value, hint, id, false)
}

pub(in crate::gui) fn search_input<'a>(
    value: &'a mut String,
    hint: &'a str,
    id: egui::Id,
) -> impl Widget + 'a {
    input_field(value, hint, id, true)
}

pub(in crate::gui) fn ime_owner() -> egui::Id {
    egui::Id::unique("ime_owner")
}

#[derive(Clone, Default)]
struct InputDraft {
    text: String,
    state: egui::text_edit::TextEditState,
}

fn input_field<'a>(
    value: &'a mut String,
    hint: &'a str,
    id: egui::Id,
    search: bool,
) -> impl Widget + 'a {
    move |ui: &mut Ui| {
        let draw = |ui: &mut Ui, text: &mut String| {
            TextInput {
                edit: egui::TextEdit::singleline(text)
                    .id(id)
                    .text_color(palette(ui).text)
                    .hint_text(hint)
                    .align(egui::Align2::LEFT_CENTER),
                search,
            }
            .ui(ui)
        };
        let draft_key = id.with(hint);
        let draft = ui.data_mut(|d| d.remove_temp::<InputDraft>(draft_key));
        if !ui.memory(|m| m.has_focus(id))
            || ui.data(|d| d.get_temp::<egui::Id>(ime_owner())) != Some(id)
        {
            return draw(ui, value);
        }
        // egui 会把未选定的拼音写入文本。预编辑单独保留选区和撤销记录，提交后再改原值。
        let mut saved = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
        let mut draft = draft.unwrap_or_else(|| {
            let mut state = egui::text_edit::TextEditState::default();
            state.cursor = saved.cursor;
            InputDraft {
                text: value.clone(),
                state,
            }
        });
        draft.state.store(ui.ctx(), id);
        let mut response = draw(ui, &mut draft.text);
        draft.state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap();
        // 同帧可先提交上一个词，再开始下一个词。egui 的当前选区只包含后者。
        let committed = ui.input(|i| i.events.iter().any(|e| matches!(e,
            egui::Event::Text(s) | egui::Event::Paste(s) | egui::Event::Ime(egui::ImeEvent::Commit(s)) if !s.is_empty()
        )));
        if let (true, Some(range)) = (committed, draft.state.cursor.char_range()) {
            value.clone_from(&draft.text);
            let cursor = egui::TextBuffer::delete_selected(value, &range);
            saved
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(cursor)));
        } else {
            response.flags.remove(egui::response::Flags::CHANGED);
        }
        saved.store(ui.ctx(), id);
        if response.has_focus() {
            ui.data_mut(|d| d.insert_temp(draft_key, draft));
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, ImeEvent, Key, Modifiers};

    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn click(pos: egui::Pos2, pressed: bool) -> Vec<Event> {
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
    fn search_clear_keeps_focus_and_does_not_cover_long_text() {
        for mode in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            ctx.set_fonts(theme::configure_fonts(&ctx));
            ctx.set_theme(mode);
            apply_style(&ctx, mode);
            let id = egui::Id::unique("search_clear");
            ctx.memory_mut(|m| m.request_focus(id));
            let draw = |value: &mut String, events| {
                let mut response = None;
                let out = crate::gui::test_frame::ui(
                    ctx.clone(),
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        response = Some(ui.add_sized(
                            vec2(184., CONTROL_HEIGHT),
                            search_input(value, "查找", id),
                        ));
                    },
                );
                (response.unwrap(), out)
            };
            let mut value = "期刊名称".repeat(10);
            draw(&mut value, vec![]);
            let (r, out) = draw(&mut value, vec![key(Key::End, Modifiers::NONE)]);
            let cursor = out.platform_output.ime.unwrap().cursor_rect;
            let clear = ctx.read_response(id.with("clear")).unwrap().rect;
            assert!(
                r.rect.contains_rect(clear) && cursor.right() < clear.left(),
                "{:?} {clear:?} {cursor:?}",
                r.rect
            );
            assert!(out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)
                if t.galley.job.text==value && s.clip_rect.right()<=clear.left() && s.clip_rect.left()>=r.rect.left()+29.)));
            draw(&mut value, click(clear.center(), true));
            let (r, _) = draw(&mut value, click(clear.center(), false));
            assert!(r.changed() && r.has_focus() && value.is_empty());
            draw(&mut value, vec![Event::Text("金融".into())]);
            assert_eq!(value, "金融");
        }
    }

    #[test]
    fn review_menu_fits_both_sections_without_clipping_the_last_row() {
        let ctx = egui::Context::default();
        apply_style(&ctx, ctx.theme());
        let mut last = egui::Rect::NOTHING;
        let mut clip = last;
        for _ in 0..4 {
            let _ = crate::gui::test_frame::ui(
                ctx.clone(),
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(920., 700.),
                    )),
                    ..Default::default()
                },
                |root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        ui.add_space(140.);
                        let id = ui.make_persistent_id(egui::IdSalt::new("review_test"));
                        egui::Popup::open_id(ui.ctx(), id.with("popup"));
                        combo("review_test", "范围")
                            .height(464.)
                            .width(154.)
                            .selected_text("复核")
                            .show_ui(ui, |ui| {
                                for i in 0..12 {
                                    if i == 5 {
                                        ui.separator();
                                    }
                                    last = ui.add(menu_choice(format!("item {i}"), i == 0)).rect;
                                }
                                clip = ui.clip_rect();
                            });
                    });
                },
            );
        }
        assert!(
            last.is_positive() && clip.contains_rect(last),
            "{last:?} {clip:?}"
        );
    }

    #[test]
    fn dropdown_marks_the_current_item_and_closes_on_selection() {
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::configure_fonts(&ctx));
        apply_style(&ctx, ctx.theme());
        let mut current = true;
        let mut frame = |events| {
            let mut trigger = None;
            let mut target = None;
            let out = crate::gui::test_frame::ui(
                ctx.clone(),
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let result = combo("scope_test", "检查范围")
                        .width(260.)
                        .selected_text(if current { "全文" } else { "正文" })
                        .show_ui(ui, |ui| {
                            select_value(ui, &mut current, true, "全文");
                            target = Some(select_value(ui, &mut current, false, "正文"));
                        });
                    trigger = Some(result.response);
                },
            );
            (trigger.unwrap(), target, out, current)
        };
        let pos = frame(vec![]).0.rect.center();
        frame(click(pos, true));
        frame(click(pos, false));
        let (trigger, target, out, _) = frame(vec![]);
        let item = target.unwrap();
        assert!(egui::ComboBox::is_open(&ctx, trigger.id));
        assert_eq!(item.rect.height(), CONTROL_HEIGHT);
        assert!(out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Path(t)
            if t.points.len()==3 && t.points[0].y>trigger.rect.bottom() && t.points[0].y<item.rect.top())));
        frame(click(item.rect.center(), true));
        let (_, target, _, value) = frame(click(item.rect.center(), false));
        assert!(!value && target.unwrap().changed());
        assert!(frame(vec![]).1.is_none());
    }

    #[test]
    fn text_input_keeps_ime_cursor_and_selection_inside_the_field() {
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::configure_fonts(&ctx));
        for mode in [egui::Theme::Light, egui::Theme::Dark] {
            ctx.set_theme(mode);
            for (opaque, blur) in [(true, false), (false, false), (false, true)] {
                glass::set_effects(&ctx, opaque, blur);
                apply_style(&ctx, mode);
                let p = crate::gui::palette_ctx(&ctx);
                let id = egui::Id::unique(("search", mode == egui::Theme::Dark, opaque, blur));
                ctx.memory_mut(|m| m.request_focus(id));
                let mut app = crate::gui::ReferenceCheckerApp::default();
                let mut render = |value: &mut String, events| {
                    let mut input = egui::RawInput {
                        events,
                        ..Default::default()
                    };
                    eframe::App::raw_input_hook(&mut app, &ctx, &mut input);
                    let mut field = egui::Rect::NOTHING;
                    let out = crate::gui::test_frame::ui(ctx.clone(), input, |ui| {
                        let selection = ui.visuals().selection;
                        let size = vec2(170., CONTROL_HEIGHT);
                        let response = ui.add_sized(size, text_input(value, "查找", id));
                        assert_eq!(response.id, id);
                        assert_eq!(response.rect.size(), size);
                        assert_eq!(ui.visuals().selection, selection);
                        field = response.rect;
                    });
                    let cursor = out.platform_output.ime.as_ref().unwrap().cursor_rect;
                    assert!(field.contains_rect(cursor), "{mode:?} {cursor:?} {field:?}");
                    (out, cursor.center().x)
                };
                let mut value = String::new();
                let (empty, start) = render(&mut value, vec![]);
                assert!(empty.shapes.iter().any(|s| matches!(&s.shape,
                    egui::Shape::Text(t) if t.galley.job.text == "查找"
                        && t.galley.job.sections[0].format.color == p.text_dim
                )));
                render(
                    &mut value,
                    vec![Event::Ime(ImeEvent::Preedit {
                        text: "yinwen".into(),
                        active_range_chars: Some(0..6),
                    })],
                );
                assert!(value.is_empty());
                // 从占位文字开始输入时，egui 在下一帧排版首个预编辑串。
                let (composition, preedit) = render(&mut value, vec![]);
                assert!(composition.shapes.iter().any(|s| matches!(&s.shape,
                    egui::Shape::Text(t) if t.galley.job.text == "yinwen"
                )));
                assert!(preedit > start);
                assert!(composition.shapes.iter().any(|s| matches!(&s.shape,
                    egui::Shape::LineSegment { points, stroke }
                        if *stroke == ctx.global_style().visuals.ime_composition.active_underline_stroke
                        && points[0].y == points[1].y && points[1].x > points[0].x
                )));
                render(
                    &mut value,
                    vec![Event::Ime(ImeEvent::Commit("引文".into()))],
                );
                assert_eq!(value, "引文");
                let tail = "与参考文献的对应关系".repeat(5);
                let (_, end) = render(&mut value, vec![Event::Paste(tail.clone())]);
                assert_eq!(value, format!("引文{tail}"));
                assert!(end - start > 140.);
                let (_, home) = render(&mut value, vec![key(Key::Home, Modifiers::NONE)]);
                assert!((home - start).abs() < 1.);
                let (selected, _) = render(&mut value, vec![key(Key::A, Modifiers::COMMAND)]);
                assert!(selected.shapes.iter().any(|s| matches!(&s.shape,
                    egui::Shape::Text(t) if t.galley.rows.iter().any(|row|
                        row.visuals.mesh.vertices.iter().any(|v| v.color == p.mark))
                )));
                render(&mut value, vec![Event::Text("文献".into())]);
                assert_eq!(value, "文献");
            }
        }
    }
}
