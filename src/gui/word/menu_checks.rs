//! 仅收集界面发出的命令，不执行系统剪贴板或 Word 操作。
use super::*;
use egui::{Event, Modifiers, PointerButton, Rect, Theme};

const COPY: &str = "复制原文";

fn menu_panel(shape: &egui::Shape, row: Rect) -> Option<&egui::epaint::RectShape> {
    match shape {
        egui::Shape::Vec(items) => items.iter().find_map(|item| menu_panel(item, row)),
        egui::Shape::Rect(r)
            if r.rect.contains_rect(row) && r.rect != row && !r.stroke.is_empty() =>
        {
            Some(r)
        }
        _ => None,
    }
}

struct Page {
    ctx: egui::Context,
    bridge: Bridge,
    output: egui::FullOutput,
}

impl Page {
    fn new(theme: Theme) -> Self {
        let ctx = egui::Context::default();
        ctx.set_theme(theme);
        ctx.set_fonts(theme::configure_fonts(&ctx));
        ctx.enable_accesskit();
        apply_style(&ctx, theme);
        let mut page = Page {
            ctx,
            bridge: Bridge::default(),
            output: Default::default(),
        };
        page.frame(vec![]);
        page
    }

    fn frame(&mut self, events: Vec<Event>) {
        let input = egui::RawInput {
            // 两个空帧越过弹出菜单的淡入阶段。
            predicted_dt: 0.1,
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(420., 240.),
            )),
            events,
            ..Default::default()
        };
        self.output = test_frame::ui(self.ctx.clone(), input, |root| {
            egui::CentralPanel::default().show(root, |ui| {
                ui.horizontal(|ui| {
                    self.bridge.locate(ui, Target::text("林远（2021）"));
                    widgets::menu(ui, "逐条复核", |ui| {
                        self.bridge
                            .locate_as(ui, Target::text("陈禾，2023"), "组内第一条");
                        self.bridge
                            .locate_as(ui, Target::text("周宁，2019"), "组内第二条");
                    });
                });
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Max), |ui| {
                    self.bridge
                        .locate_as(ui, Target::text("林远，2020，《春山》。"), "定位文献");
                });
            });
        });
    }

    fn button(&self, name: &str) -> Rect {
        let tree = self
            .output
            .platform_output
            .accesskit_update
            .as_ref()
            .unwrap();
        let (_, n) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.role() == egui::Role::Button && n.label() == Some(name))
            .unwrap_or_else(|| panic!("缺少「{name}」"));
        let r = n.bounds().unwrap();
        Rect::from_min_max(
            egui::pos2(r.x0 as f32, r.y0 as f32),
            egui::pos2(r.x1 as f32, r.y1 as f32),
        )
    }

    fn click(&mut self, name: &str, button: PointerButton) {
        let pos = self.button(name).center();
        for pressed in [true, false] {
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
    }

    fn open_copy(&mut self, name: &str) {
        let source = self.button(name);
        self.click(name, PointerButton::Secondary);
        self.frame(vec![]);
        self.frame(vec![]);
        let row = self.button(COPY);
        assert!(self.bridge.request.is_none());
        assert_eq!(row.height(), widgets::CONTROL_HEIGHT);
        let panel = self
            .output
            .shapes
            .iter()
            .rev()
            .find_map(|item| menu_panel(&item.shape, row))
            .expect("复制菜单缺少独立边框");
        assert!(
            !source.intersects(panel.rect),
            "菜单 {:?} 遮挡「{name}」{source:?}",
            panel.rect
        );
        assert!(self.ctx.content_rect().contains_rect(panel.rect));
        assert_eq!(panel.fill, palette_ctx(&self.ctx).card);
        assert!(self
            .output
            .shapes
            .iter()
            .any(|item| matches!(&item.shape, egui::Shape::Rect(r)
            if r.rect == row && r.fill == egui::Color32::TRANSPARENT && r.stroke.is_empty())));
    }

    fn copy(&mut self, expected: &str) {
        self.click(COPY, PointerButton::Primary);
        assert!(matches!(self.output.platform_output.commands.as_slice(),
            [egui::OutputCommand::CopyText(text)] if text == expected));
        self.frame(vec![]);
        assert!(self.bridge.request.is_none());
        assert!(self.output.platform_output.commands.is_empty());
        assert!(!self
            .output
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.job.text == COPY)));
    }
}

#[test]
fn copy_menu_clears_the_trigger_and_flips_at_the_bottom_right() {
    for theme in [Theme::Light, Theme::Dark] {
        let mut page = Page::new(theme);
        page.open_copy("定位到 Word");
        page.copy("林远（2021）");
        page.open_copy("定位文献");
        page.copy("林远，2020，《春山》。");
        page.open_copy("定位文献");
        page.frame(vec![Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        assert!(!egui::Popup::is_any_open(&page.ctx));
        assert!(page.output.platform_output.commands.is_empty() && page.bridge.request.is_none());
        page.frame(vec![]);
        page.click("定位到 Word", PointerButton::Primary);
        assert_eq!(page.bridge.request.unwrap().text, "林远（2021）");
    }
}

#[test]
fn nested_copy_keeps_the_current_review_target() {
    for theme in [Theme::Light, Theme::Dark] {
        let mut page = Page::new(theme);
        page.click("逐条复核", PointerButton::Primary);
        page.frame(vec![]);
        page.open_copy("组内第二条");
        page.button("组内第一条");
        page.copy("周宁，2019");
    }
}
