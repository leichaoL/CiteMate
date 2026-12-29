//! Windows 10 和 11 共用客户区标题栏。移动、贴靠与缩放由系统处理。
use eframe::egui::emath::GuiRounding;
use eframe::egui::{self, pos2, vec2, Color32, Rect, Stroke, StrokeKind, ViewportCommand};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winapi::{
    shared::windef::{HDC, HWND, POINT, RECT},
    um::{commctrl, wingdi, winuser::*},
};

pub(super) const HEIGHT: f32 = 32.;
const BUTTON: f32 = 46.;
const ICON_SIZE: f32 = 20.;

fn hit(x: f32, y: f32, w: f32, h: f32, scale: f32, maximized: bool) -> isize {
    if !(0.0..w).contains(&x) || !(0.0..h).contains(&y) {
        return HTNOWHERE;
    }
    if !maximized {
        let border = 5. * scale;
        let left = x < border;
        let right = x >= w - border;
        if y < border {
            return if left {
                HTTOPLEFT
            } else if right {
                HTTOPRIGHT
            } else {
                HTTOP
            };
        }
        if y >= h - border {
            return if left {
                HTBOTTOMLEFT
            } else if right {
                HTBOTTOMRIGHT
            } else {
                HTBOTTOM
            };
        }
        if left {
            return HTLEFT;
        }
        if right {
            return HTRIGHT;
        }
    }
    // 保留原始像素坐标。分别缩小坐标和窗口宽度会让按钮边界相差一个像素。
    let height = HEIGHT * scale;
    let button = BUTTON * scale;
    if y >= height {
        return HTCLIENT;
    }
    if x < height {
        HTSYSMENU
    } else if x < w - button * 3. {
        HTCAPTION
    } else if x >= w - 2. * button && x < w - button {
        // 让 Windows 11 识别贴靠布局的最大化和还原区域。
        HTMAXBUTTON
    } else {
        HTCLIENT
    }
}

fn mouse_point(lp: isize) -> POINT {
    POINT {
        x: lp as i16 as i32,
        y: (lp >> 16) as i16 as i32,
    }
}

unsafe fn client_hit(hwnd: HWND, pt: POINT) -> isize {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if GetClientRect(hwnd, &mut rect) == 0 {
        return HTNOWHERE;
    }
    let scale = GetDpiForWindow(hwnd) as f32 / 96.;
    hit(
        pt.x as f32,
        pt.y as f32,
        rect.right as f32,
        rect.bottom as f32,
        scale,
        IsZoomed(hwnd) != 0,
    )
}

const PRESSED: usize = 1;
const HOVER: usize = 2;
// 由同一窗口线程读取子类状态，兼容未导出 GetWindowSubclass 的系统控件库。
const CAPTION_STATE: u32 = WM_APP + 42;

unsafe fn button_state(hwnd: HWND) -> usize {
    SendMessageW(hwnd, CAPTION_STATE, 0, 0) as usize
}

// 非客户区的悬停不会进入 egui，只在按钮状态变化时要求窗口重绘。
unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    id: usize,
    state: usize,
) -> isize {
    let pressed = state & PRESSED != 0;
    let update = |next| {
        if next != state {
            commctrl::SetWindowSubclass(hwnd, Some(window_proc), id, next);
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    };
    match msg {
        CAPTION_STATE => return state as isize,
        WM_ERASEBKGND => {
            // Windows 显示窗口时会初始化 GPU 画面下方的位图。置零以免旧尺寸的白底留在窗口内。
            let mut rect: RECT = std::mem::zeroed();
            if GetClientRect(hwnd, &mut rect) != 0 {
                return wingdi::PatBlt(wp as HDC, 0, 0, rect.right, rect.bottom, wingdi::BLACKNESS)
                    as isize;
            }
        }
        WM_NCCALCSIZE if wp != 0 => {
            // 普通窗口保留完整客户区。winit 为阴影下移的 1 像素会阻止系统贴靠面板。
            // 最大化时仍由 winit 计算工作区，尺寸变化时重画整窗。
            let flags = if IsZoomed(hwnd) != 0 {
                commctrl::DefSubclassProc(hwnd, msg, wp, lp)
            } else {
                0
            };
            return if flags == 0 { WVR_REDRAW } else { flags };
        }
        WM_NCHITTEST => {
            let mut pt = mouse_point(lp);
            if ScreenToClient(hwnd, &mut pt) != 0 {
                return client_hit(hwnd, pt);
            }
        }
        WM_NCMOUSEMOVE if wp as isize == HTMAXBUTTON => {
            if state & HOVER == 0 {
                TrackMouseEvent(&mut TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_NONCLIENT | TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                });
                update(state | HOVER);
            }
        }
        WM_MOUSEMOVE if pressed => {
            let inside = client_hit(hwnd, mouse_point(lp)) == HTMAXBUTTON;
            update(if inside { PRESSED | HOVER } else { PRESSED });
        }
        WM_NCMOUSEMOVE | WM_NCMOUSELEAVE | WM_MOUSEMOVE => update(state & !HOVER),
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if wp as isize == HTMAXBUTTON => {
            update(PRESSED | HOVER);
            SetCapture(hwnd);
            return 0;
        }
        WM_LBUTTONUP if pressed => {
            // 捕获后的抬起坐标已在客户区，移出按钮松开时取消操作。
            let inside = client_hit(hwnd, mouse_point(lp)) == HTMAXBUTTON;
            ReleaseCapture();
            if inside {
                let command = if IsZoomed(hwnd) != 0 {
                    SC_RESTORE
                } else {
                    SC_MAXIMIZE
                };
                SendMessageW(hwnd, WM_SYSCOMMAND, command, 0);
            }
            return 0;
        }
        WM_CAPTURECHANGED => update(0),
        WM_CANCELMODE | WM_SIZE => {
            // 按下期间改变尺寸会取消本次操作，此时不再等待松开。
            update(0);
            if pressed && GetCapture() == hwnd {
                ReleaseCapture();
            }
        }
        WM_NCDESTROY => {
            commctrl::RemoveWindowSubclass(hwnd, Some(window_proc), id);
        }
        _ => {}
    }
    commctrl::DefSubclassProc(hwnd, msg, wp, lp)
}

pub(super) struct Caption {
    hwnd: HWND,
    icon: egui::TextureHandle,
}

fn icon_pixels(ctx: &egui::Context) -> u32 {
    (ICON_SIZE * ctx.pixels_per_point() / ctx.zoom_factor()).round() as u32
}

impl Caption {
    pub(super) fn new(
        cc: &eframe::CreationContext<'_>,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let RawWindowHandle::Win32(window) = cc.window_handle()?.as_raw() else {
            return Err("缺少 Win32 窗口句柄".into());
        };
        let hwnd = window.hwnd.get() as HWND;
        if unsafe { commctrl::SetWindowSubclass(hwnd, Some(window_proc), 1, 0) } == 0 {
            return Err("无法注册标题栏与窗口边缘操作".into());
        }
        // 创建原生窗口时已经算过边框，立即按上面的规则重算首次显示的客户区。
        let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        if unsafe { SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, flags) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(Self::with_window(&cc.egui_ctx, hwnd))
    }

    fn with_window(ctx: &egui::Context, hwnd: HWND) -> Self {
        let image = super::icons::caption_image(icon_pixels(ctx));
        let icon = ctx.load_texture("caption-manuscript", image, egui::TextureOptions::LINEAR);
        Self { hwnd, icon }
    }

    pub(super) fn show(&mut self, root: &mut egui::Ui, percent: u8) {
        self.draw(root, unsafe { button_state(self.hwnd) }, percent);
    }

    fn draw(&mut self, root: &mut egui::Ui, state: usize, percent: u8) {
        let ctx = root.ctx();
        // 标题栏跟随显示器 DPI，独立于正文缩放。
        let unit = 1. / ctx.zoom_factor();
        let pixels = icon_pixels(ctx);
        if self.icon.size()[0] != pixels as usize {
            self.icon.set(
                super::icons::caption_image(pixels),
                egui::TextureOptions::LINEAR,
            );
        }
        let maximized = ctx.input(|i| i.viewport().maximized == Some(true));
        egui::Panel::top("caption")
            .exact_size(HEIGHT * unit)
            .frame(egui::Frame::NONE)
            .show(root, |_| {});
        // Win32 以当前客户区右缘命中窗口按钮，与正文布局分开计算。
        let ctx = root.ctx();
        let viewport = ctx.viewport_rect();
        let bar = viewport.with_max_y(viewport.top() + HEIGHT * unit);
        // 标题按钮独立于文稿区域，打开帮助或样式库时也能操作窗口。
        egui::Area::new(egui::Id::unique("caption_controls"))
            .fixed_pos(bar.min)
            .order(egui::Order::Foreground)
            .constrain(false)
            .fade_in(false)
            .default_size(bar.size())
            .show(ctx, |ui| {
                ui.set_min_size(bar.size());
                let p = super::palette(ui);
                let size = egui::Vec2::splat(pixels as f32 / ctx.pixels_per_point());
                let center = pos2(16. * unit, bar.center().y);
                let icon = Rect::from_min_size(
                    (center - size * 0.5).round_to_pixels(ctx.pixels_per_point()),
                    size,
                );
                ui.painter().image(
                    self.icon.id(),
                    icon,
                    Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                    Color32::WHITE,
                );
                let slot = ui.painter().add(egui::Shape::Noop);
                let title = ui.painter().text(
                    pos2(32. * unit, bar.center().y),
                    egui::Align2::LEFT_CENTER,
                    super::APP_NAME,
                    egui::FontId::proportional(13. * unit),
                    p.text,
                );
                ui.painter().set(
                    slot,
                    super::glass::text_edge(ui, title, super::APP_NAME, 13. * unit, percent),
                );
                for (i, (name, command)) in [
                    ("关闭窗口", ViewportCommand::Close),
                    (
                        if maximized { "还原" } else { "最大化" },
                        ViewportCommand::Maximized(!maximized),
                    ),
                    ("最小化", ViewportCommand::Minimized(true)),
                ]
                .into_iter()
                .enumerate()
                {
                    let center = pos2(
                        bar.right() - (i as f32 + 0.5) * BUTTON * unit,
                        bar.center().y,
                    );
                    let rect = Rect::from_center_size(center, vec2(BUTTON, HEIGHT) * unit);
                    let r = ui.interact(rect, ui.scope_id().with(i), egui::Sense::click());
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                    let mut color = p.text;
                    let native_hover = i == 1 && state & HOVER != 0;
                    if native_hover || r.hovered() || r.has_focus() {
                        let fill = if i == 0 {
                            color = p.primary_text;
                            super::theme::CLOSE_HOVER
                        } else if native_hover {
                            let widgets = &ui.visuals().widgets;
                            if state & PRESSED != 0 {
                                widgets.active.weak_bg_fill
                            } else {
                                widgets.hovered.weak_bg_fill
                            }
                        } else {
                            ui.style().interact(&r).weak_bg_fill
                        };
                        // 只收进可见的按钮，Win32 贴靠与窗口缩放仍使用完整命中区域。
                        let down =
                            r.is_pointer_button_down_on() || (native_hover && state & PRESSED != 0);
                        let inset = if down { 4. } else { 3. };
                        let cap = rect.shrink(inset * unit);
                        let radius = cap.height() * 0.5;
                        ui.painter().rect_filled(cap, radius, fill);
                        ui.painter().add(super::glass::control_rim(ui, cap, radius));
                        if r.has_focus() {
                            super::glass::focus_ring(ui, cap, radius);
                        }
                    }
                    let glyph = Rect::from_center_size(center, vec2(10., 10.) * unit);
                    let pen = ui.painter();
                    let paint = |ink: Stroke| match i {
                        0 => {
                            pen.line_segment([glyph.min, glyph.max], ink);
                            pen.line_segment([glyph.right_top(), glyph.left_bottom()], ink);
                        }
                        1 if maximized => {
                            let offset = vec2(2., -2.) * unit;
                            let front = Rect::from_min_max(
                                glyph.min + vec2(0., 2.) * unit,
                                glyph.max - vec2(2., 0.) * unit,
                            );
                            let back = front.translate(offset);
                            pen.rect_stroke(front.shrink(unit * 0.5), 0., ink, StrokeKind::Middle);
                            pen.add(egui::Shape::line(
                                vec![
                                    front.left_top() + vec2(2., 0.) * unit,
                                    back.min,
                                    back.right_top(),
                                    back.max,
                                    front.right_bottom() - vec2(0., 2.) * unit,
                                ],
                                ink,
                            ));
                        }
                        1 => {
                            pen.rect_stroke(glyph.shrink(unit * 0.5), 0., ink, StrokeKind::Middle);
                        }
                        _ => {
                            pen.hline(glyph.x_range(), center.y, ink);
                        }
                    };
                    if let Some(edge) = super::glass::edge_color(ui, percent) {
                        paint(Stroke::new(unit + 2. / ctx.pixels_per_point(), edge));
                    }
                    paint(Stroke::new(unit, color));
                    if r.clicked() {
                        ctx.send_viewport_cmd(command);
                    }
                }
            });
    }
}

#[cfg(test)]
mod offscreen;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_and_body_share_one_tint_in_both_themes() {
        for mode in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            ctx.set_theme(mode);
            let mut title = Caption::with_window(&ctx, std::ptr::null_mut());
            for (opaque, blur) in [(false, true), (false, false), (true, false)] {
                super::super::glass::set_effects(&ctx, opaque, blur);
                for percent in [8, 26, 70] {
                    let input = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1080., 872.))),
                        ..Default::default()
                    };
                    let expected = super::super::glass::window_fill(&ctx, percent);
                    let out = crate::gui::test_frame::ui(ctx.clone(), input, |root| {
                        super::super::glass::paint_window(root.ctx(), percent);
                        title.draw(root, 0, percent);
                        egui::CentralPanel::default()
                            .frame(egui::Frame::NONE)
                            .show(root, |ui| {
                                assert_eq!(ui.max_rect().top(), HEIGHT);
                            });
                    });
                    for y in [16., HEIGHT - 0.25, HEIGHT + 0.25, 400.] {
                        let at = pos2(480., y);
                        let fills: Vec<_> = out
                            .shapes
                            .iter()
                            .filter_map(|entry| match &entry.shape {
                                egui::Shape::Rect(r)
                                    if r.rect.contains(at)
                                        && entry.clip_rect.contains(at)
                                        && r.fill.a() != 0 =>
                                {
                                    Some(r.fill)
                                }
                                _ => None,
                            })
                            .collect();
                        assert_eq!(fills, [expected], "{mode:?} {percent}% y={y}");
                    }
                }
            }
        }
    }

    #[test]
    fn caption_reserves_the_same_space_at_all_monitor_scales() {
        let ctx = egui::Context::default();
        let mut title = Caption::with_window(&ctx, std::ptr::null_mut());
        let id = title.icon.id();
        for (scale, pixels) in [(1., 20), (1.25, 25), (1.5, 30), (2., 40), (1., 20)] {
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(920., 700. + HEIGHT),
                )),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            for _ in 0..3 {
                let out = crate::gui::test_frame::ui(ctx.clone(), input.clone(), |root| {
                    title.draw(root, 0, 70);
                    assert_eq!(root.available_rect_before_wrap().top(), HEIGHT);
                    assert_eq!(root.available_rect_before_wrap().height(), 700.);
                });
                assert_eq!(out.pixels_per_point, scale);
                assert_eq!(title.icon.id(), id);
                assert_eq!(title.icon.size(), [pixels, pixels]);
            }
        }
    }

    #[test]
    fn caption_commands_and_icon_sizes_follow_dpi_independently_of_document_zoom() {
        use egui::{accesskit, Theme, ViewportId};
        for mode in [Theme::Light, Theme::Dark] {
            let ctx = egui::Context::default();
            ctx.set_theme(mode);
            ctx.enable_accesskit();
            super::super::theme::apply_style(&ctx, mode);
            let mut bar = Caption::with_window(&ctx, std::ptr::null_mut());
            let atlas = bar.icon.id();
            for (scale, zoom, maximized) in [
                (1., 1., false),
                (1.25, 1.5, true),
                (1.5, 0.8, false),
                (1.75, 1.25, true),
                (2., 1.5, false),
                (3., 1., true),
                (1., 1., false),
            ] {
                ctx.set_zoom_factor(zoom);
                let mut input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(1080., 872.) / zoom,
                    )),
                    ..Default::default()
                };
                let viewport = input.viewports.get_mut(&ViewportId::ROOT).unwrap();
                viewport.native_pixels_per_point = Some(scale);
                viewport.maximized = Some(maximized);
                let mut draw = |input: egui::RawInput| {
                    crate::gui::test_frame::ui(ctx.clone(), input, |ui| bar.draw(ui, HOVER, 49))
                };
                let _ = draw(input.clone());
                let out = draw(input.clone());
                let ppp = out.pixels_per_point;
                assert!((ppp - scale * zoom).abs() < 0.001);
                let ink = ctx.global_style().visuals.widgets.hovered.weak_bg_fill;
                let cap = out
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Rect(r) if r.fill == ink => Some(r.rect),
                        _ => None,
                    })
                    .unwrap();
                let center = cap.center() * ppp;
                assert!((center.x - (1080. - 1.5 * BUTTON) * scale).abs() < 1.);
                assert!((center.y - HEIGHT / 2. * scale).abs() < 1.);
                assert_eq!(
                    hit(
                        center.x,
                        center.y,
                        1080. * scale,
                        872. * scale,
                        scale,
                        maximized
                    ),
                    HTMAXBUTTON
                );
                let name = if maximized { "还原" } else { "最大化" };
                let nodes = out.platform_output.accesskit_update.as_ref().unwrap();
                for (label, expected) in [
                    (name, ViewportCommand::Maximized(!maximized)),
                    ("最小化", ViewportCommand::Minimized(true)),
                    ("关闭窗口", ViewportCommand::Close),
                ] {
                    let target = nodes
                        .nodes
                        .iter()
                        .find(|(_, n)| n.role() == egui::Role::Button && n.label() == Some(label))
                        .unwrap()
                        .0;
                    let mut action = input.clone();
                    action.events.push(egui::Event::AccessKitActionRequest(
                        accesskit::ActionRequest {
                            action: accesskit::Action::Click,
                            target_tree: accesskit::TreeId::ROOT,
                            target_node: target,
                            data: None,
                        },
                    ));
                    let out = draw(action);
                    assert_eq!(out.viewport_output[&ViewportId::ROOT].commands, [expected]);
                    assert!(draw(input.clone()).viewport_output[&ViewportId::ROOT]
                        .commands
                        .is_empty());
                }
                assert_eq!(bar.icon.id(), atlas);
                assert_eq!(bar.icon.size(), [(20. * scale).round() as usize; 2]);
            }
        }
    }

    #[test]
    fn setup_keeps_one_title_on_maximize_and_restore() {
        use super::super::{theme, ReferenceCheckerApp};
        for mode in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            ctx.set_theme(mode);
            ctx.set_fonts(theme::configure_fonts(&ctx));
            theme::apply_style(&ctx, mode);
            let mut title = Caption::with_window(&ctx, std::ptr::null_mut());
            let mut app = ReferenceCheckerApp::default();
            let _ = crate::gui::test_frame::ui(ctx.clone(), Default::default(), |root| {
                title.draw(root, 0, app.display.transparency)
            });
            for (w, h, maximized) in [
                (920., 700., false),
                (1920., 1080., true),
                (920., 700., false),
            ] {
                let mut input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(w, h + HEIGHT))),
                    ..Default::default()
                };
                input
                    .viewports
                    .get_mut(&egui::ViewportId::ROOT)
                    .unwrap()
                    .maximized = Some(maximized);
                let out = crate::gui::test_frame::ui(ctx.clone(), input, |root| {
                    title.draw(root, HOVER, app.display.transparency);
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(root, |ui| {
                            assert_eq!(ui.max_rect().top(), HEIGHT);
                            app.draw_setup_view(ui);
                        });
                });
                let labels: Vec<_> = out
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Text(t) => Some(t.galley.job.text.as_str()),
                        _ => None,
                    })
                    .collect();
                assert_eq!(labels.iter().filter(|&&t| t == "引文助手").count(), 1);
                assert!(!labels.contains(&"引文核查"));
                assert_eq!(labels.contains(&"最近文稿"), app.history.is_some());
                let expected = Rect::from_center_size(
                    pos2(w - 1.5 * BUTTON, HEIGHT / 2.),
                    vec2(BUTTON, HEIGHT),
                )
                .shrink(3.);
                let buttons: Vec<_> = out
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Rect(r) if r.rect.top() < HEIGHT => Some(r.rect),
                        _ => None,
                    })
                    .collect();
                assert!(
                    buttons.contains(&expected),
                    "{mode:?} maximized={maximized} expected {expected:?}, got {buttons:?}"
                );
                app.history = Some(vec!["示例.docx".into()]);
            }
        }
    }

    #[test]
    fn maximize_hover_and_restore_use_the_standard_button_fill() {
        for mode in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            ctx.set_theme(mode);
            super::super::theme::apply_style(&ctx, mode);
            let mut title = Caption::with_window(&ctx, std::ptr::null_mut());
            for maximized in [false, true] {
                for state in [0, HOVER, PRESSED | HOVER, 0] {
                    let mut input = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(920., 732.))),
                        ..Default::default()
                    };
                    input
                        .viewports
                        .get_mut(&egui::ViewportId::ROOT)
                        .unwrap()
                        .maximized = Some(maximized);
                    let output = crate::gui::test_frame::ui(ctx.clone(), input, |root| {
                        title.draw(root, state, 49)
                    });
                    let inset = if state & PRESSED == 0 { 3. } else { 4. };
                    let expected_rect =
                        Rect::from_center_size(pos2(851., 16.), vec2(BUTTON, HEIGHT)).shrink(inset);
                    let fill = output.shapes.iter().find_map(|s| match &s.shape {
                        egui::Shape::Rect(r) if r.rect == expected_rect => {
                            assert_eq!(
                                r.corner_radius,
                                egui::CornerRadius::from(expected_rect.height() / 2.)
                            );
                            Some(r.fill)
                        }
                        _ => None,
                    });
                    let widgets = &ctx.global_style().visuals.widgets;
                    let expected = if state == 0 {
                        None
                    } else if state == HOVER {
                        Some(widgets.hovered.weak_bg_fill)
                    } else {
                        Some(widgets.active.weak_bg_fill)
                    };
                    assert_eq!(fill, expected);
                }
            }
        }
    }

    #[test]
    fn native_button_sends_one_command_only_on_release_inside() {
        use std::ptr::{null, null_mut};
        use winapi::shared::windef::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, DPI_AWARENESS_CONTEXT_UNAWARE,
        };

        // 模拟 winit 普通窗口的阴影偏移和最大化时的工作区限制。
        unsafe extern "system" fn record(
            hwnd: HWND,
            msg: u32,
            wp: usize,
            lp: isize,
            _: usize,
            _: usize,
        ) -> isize {
            if msg == WM_NCCALCSIZE && wp != 0 {
                let params = &mut *(lp as *mut NCCALCSIZE_PARAMS);
                if IsZoomed(hwnd) == 0 {
                    params.rgrc[0].top += 1;
                    params.rgrc[0].bottom += 1;
                } else {
                    params.rgrc[0].bottom = params.rgrc[0].bottom.min(1040);
                }
                return 0;
            }
            if msg == WM_SYSCOMMAND {
                let sum = GetWindowLongPtrW(hwnd, GWLP_USERDATA) + wp as isize;
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, sum);
                return 0;
            }
            commctrl::DefSubclassProc(hwnd, msg, wp, lp)
        }

        let class: Vec<_> = "STATIC\0".encode_utf16().collect();
        for context in [
            DPI_AWARENESS_CONTEXT_UNAWARE,
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        ] {
            unsafe {
                let old = SetThreadDpiAwarenessContext(context);
                assert!(!old.is_null());
                let hwnd = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    null(),
                    WS_POPUP,
                    0,
                    0,
                    800,
                    600,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                );
                assert!(!hwnd.is_null());
                assert_ne!(commctrl::SetWindowSubclass(hwnd, Some(record), 1, 0), 0);
                assert_ne!(
                    commctrl::SetWindowSubclass(hwnd, Some(window_proc), 1, 0),
                    0
                );
                let dpi = GetDpiForWindow(hwnd) as isize;
                for (style, bottom) in [
                    (WS_POPUP, 1080),
                    (WS_POPUP | WS_MAXIMIZE, 1040),
                    (WS_POPUP, 1080),
                ] {
                    SetWindowLongW(hwnd, GWL_STYLE, style as i32);
                    let mut params: NCCALCSIZE_PARAMS = std::mem::zeroed();
                    params.rgrc[0].bottom = 1080;
                    let redraw = SendMessageW(
                        hwnd,
                        WM_NCCALCSIZE,
                        1,
                        std::ptr::from_mut(&mut params) as isize,
                    );
                    assert_eq!(params.rgrc[0].top, 0);
                    assert_eq!(params.rgrc[0].bottom, bottom);
                    assert_eq!(redraw, WVR_REDRAW);
                }
                let inside = ((16 * dpi / 96) << 16) | (800 - 69 * dpi / 96);
                let target = SendMessageW(hwnd, WM_NCHITTEST, 0, inside);
                assert_eq!(target, HTMAXBUTTON);
                SendMessageW(hwnd, WM_NCMOUSEMOVE, target as usize, inside);
                assert_eq!(button_state(hwnd), HOVER);
                SendMessageW(hwnd, WM_NCMOUSELEAVE, 0, 0);
                assert_eq!(button_state(hwnd), 0);
                for (style, release, command) in [
                    (WS_POPUP, 0, 0),
                    (WS_POPUP, inside, SC_MAXIMIZE),
                    (WS_POPUP | WS_MAXIMIZE, inside, SC_RESTORE),
                ] {
                    SetWindowLongW(hwnd, GWL_STYLE, style as i32);
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    SendMessageW(hwnd, WM_NCLBUTTONDOWN, target as usize, inside);
                    assert_eq!(GetCapture(), hwnd);
                    assert_eq!(GetWindowLongPtrW(hwnd, GWLP_USERDATA), 0);
                    SendMessageW(hwnd, WM_LBUTTONUP, 0, release);
                    assert_ne!(GetCapture(), hwnd);
                    SendMessageW(hwnd, WM_LBUTTONUP, 0, inside);
                    assert_eq!(GetWindowLongPtrW(hwnd, GWLP_USERDATA), command as isize);
                }
                // 双击的第二次按下同样以松开为准。移出再移入仍按最后的位置判断。
                for (style, command) in [
                    (WS_POPUP, SC_MAXIMIZE),
                    (WS_POPUP | WS_MAXIMIZE, SC_RESTORE),
                ] {
                    SetWindowLongW(hwnd, GWL_STYLE, style as i32);
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    SendMessageW(hwnd, WM_NCLBUTTONDBLCLK, target as usize, inside);
                    assert_eq!(button_state(hwnd), PRESSED | HOVER);
                    SendMessageW(hwnd, WM_MOUSEMOVE, MK_LBUTTON, 0);
                    assert_eq!(button_state(hwnd), PRESSED);
                    SendMessageW(hwnd, WM_MOUSEMOVE, MK_LBUTTON, inside);
                    assert_eq!(button_state(hwnd), PRESSED | HOVER);
                    assert_eq!(GetWindowLongPtrW(hwnd, GWLP_USERDATA), 0);
                    SendMessageW(hwnd, WM_LBUTTONUP, 0, inside);
                    assert_eq!(button_state(hwnd), 0);
                    assert_ne!(GetCapture(), hwnd);
                    assert_eq!(GetWindowLongPtrW(hwnd, GWLP_USERDATA), command as isize);
                }
                let mut captured = Vec::new();
                for interrupt in [WM_CANCELMODE, WM_SIZE] {
                    SetWindowLongW(hwnd, GWL_STYLE, WS_POPUP as i32);
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    SendMessageW(hwnd, WM_NCLBUTTONDOWN, target as usize, inside);
                    assert_eq!(GetCapture(), hwnd);
                    SendMessageW(hwnd, interrupt, 0, 0);
                    assert_eq!(button_state(hwnd), 0);
                    if GetCapture() == hwnd {
                        captured.push(interrupt);
                        ReleaseCapture();
                    }
                    SendMessageW(hwnd, WM_LBUTTONUP, 0, inside);
                    assert_eq!(GetWindowLongPtrW(hwnd, GWLP_USERDATA), 0);
                }
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, target as usize, inside);
                ReleaseCapture();
                assert_eq!(button_state(hwnd), 0);
                SendMessageW(hwnd, WM_LBUTTONUP, 0, inside);
                assert_eq!(GetWindowLongPtrW(hwnd, GWLP_USERDATA), 0);
                // 其他控件的捕获不属于标题栏。
                SetCapture(hwnd);
                SendMessageW(hwnd, WM_SIZE, 0, 0);
                assert_eq!(GetCapture(), hwnd);
                ReleaseCapture();
                assert_eq!(IsWindowVisible(hwnd), 0);
                assert_ne!(DestroyWindow(hwnd), 0);
                SetThreadDpiAwarenessContext(old);
                assert!(captured.is_empty(), "中断消息后仍捕获鼠标 {captured:x?}");
                eprintln!("标题栏按下、取消、最大化和还原通过，窗口 DPI = {dpi}");
            }
        }
    }

    #[test]
    fn captured_release_checks_the_same_button_at_each_dpi() {
        for scale in [1., 1.25, 1.5, 2.] {
            for maximized in [false, true] {
                for (x, y, inside) in [
                    (851., 16., true),
                    (830., 6., true),
                    (810., 16., false),
                    (890., 16., false),
                    (851., 33., false),
                    (851., -8., false),
                    (-8., 16., false),
                ] {
                    let lp =
                        ((y * scale) as i16 as isize) << 16 | (x * scale) as i16 as u16 as isize;
                    let pt = mouse_point(lp);
                    let target = hit(
                        pt.x as f32,
                        pt.y as f32,
                        920. * scale,
                        732. * scale,
                        scale,
                        maximized,
                    );
                    assert_eq!(target == HTMAXBUTTON, inside, "{scale} {x} {y}");
                }
            }
        }
    }

    #[test]
    fn button_boundaries_track_the_physical_right_edge_for_each_window_width() {
        for dpi in [96, 110, 120, 144, 168, 192, 216, 240, 288] {
            let scale = dpi as f32 / 96.;
            for width in (920 * dpi / 96)..=(1920 * dpi / 96) {
                let nearest = width - 5 * dpi / 96;
                for (px, target) in [(nearest - 1, HTCLIENT), (nearest, HTRIGHT)] {
                    let w = width as f32;
                    assert_eq!(hit(px as f32, w / 2., w, w, scale, false), target);
                    assert_eq!(hit(px as f32, w / 2., w, w, scale, true), HTCLIENT);
                    let bottom = if target == HTCLIENT {
                        HTCLIENT
                    } else {
                        HTBOTTOM
                    };
                    assert_eq!(hit(w / 2., px as f32, w, w, scale, false), bottom);
                    assert_eq!(hit(w / 2., px as f32, w, w, scale, true), HTCLIENT);
                }
                let right = |multiples| width - multiples * 46 * dpi / 96;
                for (x, expected) in [
                    (right(3) - 1, HTCAPTION),
                    (right(3), HTCLIENT),
                    (right(2) - 1, HTCLIENT),
                    (right(2), HTMAXBUTTON),
                    (right(1) - 1, HTMAXBUTTON),
                    (right(1), HTCLIENT),
                ] {
                    for maximized in [false, true] {
                        assert_eq!(
                            hit(
                                x as f32,
                                16. * scale,
                                width as f32,
                                732. * scale,
                                scale,
                                maximized
                            ),
                            expected,
                            "dpi={dpi} width={width} x={x} maximized={maximized}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn window_hit_targets_distinguish_snap_button_and_maximized_edges() {
        for (x, y, target) in [
            (0., 0., HTTOPLEFT),
            (450., 1., HTTOP),
            (918., 0., HTTOPRIGHT),
            (1., 120., HTLEFT),
            (919., 120., HTRIGHT),
            (0., 730., HTBOTTOMLEFT),
            (450., 731., HTBOTTOM),
            (919., 731., HTBOTTOMRIGHT),
            (14., 12., HTSYSMENU),
            (781., 16., HTCAPTION),
            (782., 16., HTCLIENT),
            (827., 16., HTCLIENT),
            (828., 16., HTMAXBUTTON),
            (873., 16., HTMAXBUTTON),
            (874., 16., HTCLIENT),
            (890., 16., HTCLIENT),
            (400., 32., HTCLIENT),
        ] {
            assert_eq!(hit(x, y, 920., 732., 1., false), target);
        }
        assert_eq!(hit(919., 0., 920., 732., 1., true), HTCLIENT);
        assert_eq!(hit(850., 0., 920., 732., 1., true), HTMAXBUTTON);
        assert_eq!(hit(450., 0., 920., 732., 1., true), HTCAPTION);
    }
}
