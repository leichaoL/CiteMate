//! 在桌面支持的客户区内，以实际绘制的文字定位操作，不依赖固定点击坐标。
mod candidates;
mod checking;
mod consistency;
mod keyboard;
mod reading;
mod return_path;
mod selection;
mod workflow;
mod zotero;

use super::*;
use egui::{Event, Key, Modifiers, Rect, Theme};

struct Window {
    ctx: egui::Context,
    bounds: Rect,
    app: ReferenceCheckerApp,
    output: egui::FullOutput,
}

impl Window {
    fn setup(size: egui::Vec2, mode: Theme, reading: u8) -> Self {
        let ctx = egui::Context::default();
        ctx.set_theme(mode);
        ctx.set_fonts(theme::configure_fonts(&ctx));
        apply_style(&ctx, mode);
        Window {
            ctx,
            bounds: Rect::from_min_size(egui::Pos2::ZERO, size),
            app: ReferenceCheckerApp {
                display: WindowAppearance {
                    active_theme: mode,
                    ..Default::default()
                },
                session: DocumentSession::default(),
                reading,
                ..Default::default()
            },
            output: Default::default(),
        }
    }

    fn results(doc: &Arc<CheckedDocument>, size: egui::Vec2, mode: Theme, reading: u8) -> Self {
        let mut window = Self::setup(size, mode, reading);
        window.app.session.screen = AppScreen::Results;
        window.app.session.path = doc.input.display().to_string();
        window.app.session.result = Some(ResultPage::new(doc.clone()));
        window.app.apply_check_options(doc.options.clone());
        window.app.desk.update(doc);
        window.frame(vec![]);
        window
    }

    fn wheel(&mut self, delta: egui::Vec2) {
        self.wheel_at(self.bounds.center(), delta);
    }

    fn wheel_at(&mut self, point: egui::Pos2, delta: egui::Vec2) {
        self.frame(vec![Event::PointerMoved(point)]);
        self.frame(vec![Event::MouseWheel {
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            unit: egui::MouseWheelUnit::Point,
            delta,
            modifiers: Modifiers::NONE,
        }]);
        for _ in 0..4 {
            self.frame(vec![]);
        }
    }

    fn check_surfaces(&self) {
        if !glass::frosted(&self.ctx) {
            return;
        }
        fn check(shape: &egui::Shape) {
            match shape {
                egui::Shape::Vec(shapes) => shapes.iter().for_each(check),
                egui::Shape::Rect(r)
                    if r.brush.is_none() && r.rect.width() > 220. && r.rect.height() > 65. =>
                {
                    assert!(r.fill.a() < 240, "大面积实色遮挡窗口背景 {r:?}");
                }
                _ => {}
            }
        }
        for item in &self.output.shapes {
            check(&item.shape);
        }
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.input(egui::RawInput {
            events,
            ..Default::default()
        });
    }

    fn input(&mut self, mut input: egui::RawInput) {
        input.screen_rect = Some(self.bounds);
        let app = &mut self.app;
        eframe::App::raw_input_hook(app, &self.ctx, &mut input);
        self.output = test_frame::ui(self.ctx.clone(), input, |root| {
            app.poll_tasks(root.ctx());
            app.shortcuts(root.ctx());
            let theme = root.ctx().theme();
            app.sync_display(root, theme);
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(root, |ui| {
                    let bounds = ui.max_rect();
                    app.draw_page(ui);
                    assert!(
                        bounds.expand(1.).contains_rect(ui.min_rect()),
                        "{bounds:?} {:?} {} px，内容越界 {:?}",
                        app.display.active_theme,
                        app.reading,
                        ui.min_rect()
                    );
                });
            app.draw_dialogs(root.ctx());
        });
    }

    fn finish_pending(&mut self) {
        let started = std::time::Instant::now();
        while self.app.checking() || self.app.export.running() || self.app.edits.preparing_preview()
        {
            assert!(started.elapsed() < std::time::Duration::from_secs(30));
            self.frame(vec![]);
        }
        self.frame(vec![]);
    }

    fn shows(&self, name: &str) -> bool {
        self.output
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.job.text == name))
    }

    fn scroll_text(&self, part: &str) -> (Rect, Rect) {
        self.output
            .shapes
            .iter()
            .rev()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text.contains(part) => {
                    assert!(!t.galley.elided);
                    Some((t.visual_bounding_rect(), self.bounds.intersect(s.clip_rect)))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("未绘制「{part}」"))
    }

    fn label(&self, name: &str) -> Rect {
        let case = format!(
            "{:?} {:?} {} px opaque={} blur={}",
            self.bounds.size(),
            self.app.display.active_theme,
            self.app.reading,
            self.app.display.opaque,
            self.app.display.blur
        );
        // 模态框可能与背后的结果页同名，优先操作最上层控件。
        for shape in self.output.shapes.iter().rev() {
            if let egui::Shape::Text(t) = &shape.shape {
                if t.galley.job.text == name {
                    let rect = t.visual_bounding_rect();
                    let clip = self.bounds.intersect(shape.clip_rect);
                    assert!(
                        !t.galley.elided && clip.expand(1.).contains_rect(rect),
                        "{case} 的「{name}」被裁切，文字 {rect:?}，可见区 {clip:?}"
                    );
                    return rect;
                }
            }
        }
        panic!("{case} 缺少「{name}」");
    }

    fn click(&mut self, name: &str) {
        self.click_at(self.label(name).center());
    }

    fn click_at(&mut self, pos: egui::Pos2) {
        for pressed in [true, false] {
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
        self.finish_pending();
    }

    fn key(&mut self, modifiers: Modifiers, key: Key) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
    }

    fn check_options(&mut self) {
        self.frame(vec![]);
        self.check_surfaces();
        self.label("选择文稿");
        self.label("在本机核对引文和参考文献，原稿保持不变");
        for label in ["开始核查", "核查选项", "不限定期刊", "期刊格式（可选）"]
        {
            assert!(!self.shows(label), "未选稿时出现了 {label}");
        }
        self.click("更多");
        self.label("期刊格式…");
        self.click("核查选项");
        self.label("数字引文形式");
        self.label("重置核查选项");
        assert!(self.label("参考文献标题").right() < self.label("结束标题").left());
        self.click("正文与脚注、尾注");
        self.click("仅正文");
        assert!(!self.app.form.include_notes && self.app.settings_open);
        self.click("完成");
        assert!(!self.app.settings_open);
    }

    fn check_results(&mut self, doc: &Arc<CheckedDocument>) {
        self.app.session.result = Some(ResultPage::new(Arc::clone(doc)));
        self.app.desk.update(doc);
        self.app.return_to_results();
        self.frame(vec![]);
        self.check_surfaces();
        self.label("核查设置");
        assert!(self.label("重新核查").right() < self.label("导出…").left());
        let citations = self.label("未识别到引文");
        let references = self.label("未识别到文献");
        let first = self.label("在 Word 保存修改后，按 F5 复查");
        assert!(citations.right() < references.left() && references.right() < first.left());
        self.app.desk.update(doc);
        self.frame(vec![]);
        let changes = self.label("两次问题清单均为空");
        assert!(
            references.right() < changes.left() && changes.right() < self.label("查看变化").left()
        );
        assert!(self.label("导出…").right() < self.label("帮助与快捷键").left());
        self.click("全文查漏");
        self.check_surfaces();
        assert!(self.app.desk.full_text);
        self.label("下一处疑点");
        self.label("显示所有年份");
        self.click("问题清单");
        self.click("查看全部明细");
        self.check_surfaces();
        assert_eq!(self.app.desk.filter, DetailFilter::All);
        self.key(Modifiers::CTRL, Key::F);
        self.frame(vec![Event::Text("林远".into())]);
        assert_eq!(self.app.desk.query, "林远");
        self.click("林远（2024）");
        assert!(self
            .app
            .session
            .result
            .as_ref()
            .unwrap()
            .cache
            .expanded
            .contains(&0));

        self.click("更多");
        self.click("应用设置");
        self.check_surfaces();
        self.label("修订副本");
        self.label("直接修改原稿");
        self.label("文末 DOI");
        self.label("指定期刊后可设置");
        self.label("跟随系统");
        self.label("背景配色");
        for (_, name) in glass::BackgroundPalette::OPTIONS {
            self.label(name);
        }
        self.click("暖银灰");
        assert_eq!(
            self.app.display.background_palette,
            glass::BackgroundPalette::Silver
        );
        self.click("显示背景图");
        assert!(!self.app.display.background_image);
        self.click("显示背景图");
        assert!(self.app.display.background_image);
        assert_eq!(
            self.app.display.background_palette,
            glass::BackgroundPalette::Silver
        );
        let display = (
            self.app.display.opaque,
            self.app.display.blur,
            self.app.display.transparency,
        );
        self.click("透明效果");
        assert_ne!(self.app.display.opaque, display.0);
        self.click("透明效果");
        if self.app.display.opaque {
            assert!(!self.output.shapes.iter().any(
                |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.job.text == "实时背景模糊")
            ));
        } else {
            self.click("实时背景模糊");
            assert_ne!(self.app.display.blur, display.1);
            self.click("实时背景模糊");
        }
        assert_eq!(
            (
                self.app.display.opaque,
                self.app.display.blur,
                self.app.display.transparency
            ),
            display
        );
        self.check_surfaces();
        let reading = self.app.reading;
        self.click(if reading == 14 { "16 px" } else { "14 px" });
        assert_ne!(self.app.reading, reading);
        self.click(&format!("{reading} px"));
        assert_eq!(self.app.reading, reading);
        self.click("←  返回核查结果");

        self.key(Modifiers::NONE, Key::F1);
        for label in ["文稿与核查", "Ctrl+S", "查找与复核", "Ctrl+Z"] {
            self.label(label);
        }
        self.click("关闭");
        assert!(!self.app.show_help);
        self.click("导出…");
        for label in ["导出核查结果", "高亮 Word 副本", "CSV 明细", "导出"] {
            self.label(label);
        }
        self.click("取消");
        assert!(!self.app.export.is_open());
        self.key(Modifiers::CTRL, Key::S);
        assert!(self.app.export.is_open());
        self.key(Modifiers::NONE, Key::Escape);
        assert!(!self.app.export.is_open() && !self.app.export.running());
        assert!(self.app.session.screen == AppScreen::Results && !self.app.desk.open);
        assert_eq!(self.app.desk.filter, DetailFilter::All);
        assert_eq!(self.app.desk.query, "林远");
        let cache = &self.app.session.result.as_ref().unwrap().cache;
        assert_eq!(cache.visible_indices, [0]);
        assert!(cache.expanded.contains(&0));
        self.label("林远（2024）");
    }
}

fn replacement_fixture() -> Arc<CheckedDocument> {
    replacement_document(concat!(
        "<w:p><w:r><w:t>见（林远, 2022）。</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>参考文献</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>林远. 市场研究[J]. 示例学报, 2022, 16(1):23-30.</w:t></w:r></w:p>"
    ))
}

fn replacement_document(body: &str) -> Arc<CheckedDocument> {
    replacement_source(test_frame::manuscript(body))
}

fn long_test_folder(doc: &CheckedDocument) -> PathBuf {
    // 常规用户目录和沙箱的临时路径长度不同。将文件目录固定在约 200 个字符。
    let parent = doc.input.parent().unwrap();
    let len = parent.to_string_lossy().encode_utf16().count();
    let folder = parent.join("样稿复核".repeat(1 + 200usize.saturating_sub(len) / 4));
    std::fs::create_dir(&folder).unwrap();
    folder
}

fn replacement_source(input: PathBuf) -> Arc<CheckedDocument> {
    let options = CheckOptions {
        csl: CslMode::parse("经济研究").unwrap(),
        format_references: true,
        ..Default::default()
    };
    Arc::new(CheckedDocument {
        result: citemate::check_document(&input, &options).unwrap(),
        version: crate::job::version(&input).unwrap(),
        input,
        options,
    })
}

#[test]
fn modal_prevents_accessibility_actions_on_the_underlying_target() {
    let doc = replacement_fixture();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    ctx.set_fonts(theme::configure_fonts(&ctx));
    apply_style(&ctx, Theme::Light);
    for mode in [editing::TargetMode::Copy, editing::TargetMode::Original] {
        for trigger in ["替换此处", "批量替换"] {
            let mut window = Window {
                ctx: ctx.clone(),
                bounds: Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1080., 840.)),
                app: ReferenceCheckerApp {
                    session: DocumentSession {
                        path: doc.input.display().to_string(),
                        result: Some(ResultPage::new(doc.clone())),
                        screen: AppScreen::Results,
                        ..Default::default()
                    },
                    target_mode: mode,
                    ..Default::default()
                },
                output: Default::default(),
            };
            window.app.desk.update(&doc);
            window.frame(vec![]);
            window.click(trigger);
            window.frame(vec![]);
            assert!(window.app.edits.modal(), "{trigger}");
            let target_node = window
                .output
                .platform_output
                .accesskit_update
                .as_ref()
                .unwrap()
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some(mode.label()) && n.role() == egui::Role::Button)
                .unwrap()
                .0;
            let click = || {
                Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
                    action: egui::accesskit::Action::Click,
                    target_tree: egui::accesskit::TreeId::ROOT,
                    target_node,
                    data: None,
                })
            };
            window.frame(vec![click()]);
            assert!(
                !window.app.app_settings,
                "确认框后面的目标仍可点击 {mode:?} {trigger}"
            );
            assert!(window.app.edits.modal());
            window.click("取消");
            assert!(!window.app.edits.modal());
            window.frame(vec![click()]);
            assert!(window.app.app_settings);
        }
    }
}

#[test]
fn doi_preference_refreshes_the_open_review_and_batch_preview() {
    use std::time::{Duration, Instant};
    fn finish(app: &mut ReferenceCheckerApp) {
        let started = Instant::now();
        while app.checking() {
            assert!(started.elapsed() < Duration::from_secs(120));
            std::thread::sleep(Duration::from_millis(10));
            app.poll_job();
        }
        assert!(
            app.session.error_message.is_none(),
            "{:?}",
            app.session.error_message
        );
    }
    let input = test_frame::manuscript(concat!(
        "<w:p><w:r><w:t>见（林远, 2022）。</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>参考文献</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>林远. 市场研究[J]. 示例学报, 2022, 16(1):23-30. DOI:10.1234/Test+5.</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>陈明. 对照研究[J]. 示例学报, 2020, 14(1):42-46.</w:t></w:r></w:p>"
    ));
    let before = (
        crate::job::version(&input).unwrap(),
        std::fs::read(&input).unwrap(),
    );
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::configure_fonts(&ctx));
    apply_style(&ctx, Theme::Dark);
    let mut window = Window {
        ctx,
        bounds: Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(920., 700.)),
        app: ReferenceCheckerApp {
            session: DocumentSession {
                path: input.display().to_string(),
                ..Default::default()
            },
            form: CheckForm {
                csl: CslMode::parse("经济研究").unwrap(),
                ..Default::default()
            },
            ..Default::default()
        },
        output: Default::default(),
    };
    window.app.start_check();
    finish(&mut window.app);
    window.app.show_audit(DetailFilter::All, "林远".into());
    for (append, name) in [
        (false, "按期刊样式"),
        (true, "补上原稿 DOI"),
        (false, "按期刊样式"),
    ] {
        window.frame(vec![]);
        if append != window.app.check_options().append_optional_doi {
            window.click("修订副本");
            assert!(
                window.label("期刊未要求时，补上原稿 DOI").right() + 15.
                    < window.label("当前样式　经济研究").left()
            );
            window.click("期刊未要求时，补上原稿 DOI");
            window.click("←  返回核查结果");
            finish(&mut window.app);
            window.frame(vec![]);
        }
        assert_eq!(window.app.desk.query, "林远");
        let doc = &window.app.session.result.as_ref().unwrap().document;
        assert_eq!(doc.options.append_optional_doi, append);
        let b = &doc.result.bibliography[0];
        assert_eq!(b.doi.as_deref(), Some("10.1234/Test+5"));
        let edit = citemate::Replacement::reference(&doc.result, b).unwrap();
        assert_eq!(edit.suggested.text.contains("10.1234/Test+5"), append);
        assert_eq!(edit.review.iter().any(|s| s.contains("省略 DOI")), !append);
        window.click("批量替换");
        window.frame(vec![]);
        window.label(&format!("文末 DOI · {name}"));
        window.label("确认替换 1 处");
        window.click("取消");
    }
    window.app.form.csl = CslMode::parse("apa").unwrap();
    window.app.start_check();
    finish(&mut window.app);
    window.frame(vec![]);
    window.click("待补 DOI · 1");
    assert_eq!(window.app.desk.query, "待补 DOI");
    let doc = &window.app.session.result.as_ref().unwrap().document;
    assert!(doc.result.bibliography[1]
        .suggestion
        .as_ref()
        .unwrap()
        .is_err());
    assert_eq!(doc.result.bibliography[1].doi_required, Some(true));
    window.click("修订副本");
    assert!(
        window.label("期刊要求，必须保留").right() + 15.
            < window.label("当前样式　APA 第 7 版").left()
    );
    assert!(!window.output.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.job.text=="期刊未要求时，补上原稿 DOI")));
    window.click("←  返回核查结果");
    window.click("批量替换");
    window.frame(vec![]);
    window.label("文末 DOI · 期刊要求 2 条，待补 1 条");
    window.click("取消");
    assert_eq!(
        before,
        (
            crate::job::version(&input).unwrap(),
            std::fs::read(input).unwrap()
        )
    );
}

#[test]
fn batch_shortcuts_respect_scope_and_hidden_choices_prevent_confirmation() {
    let doc = replacement_document(concat!(
        "<w:p><w:r><w:t>见（林远, 2022）。又见（林远, 2022）。See (Marlow, 2019).</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>参考文献</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>林远. 市场研究[J]. 示例学报, 2022, 16(1):23-30.</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>Marlow, J. (2019). Market Trends. Example Review, 8(2), 12-16.</w:t></w:r></w:p>"
    ));
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    ctx.set_fonts(theme::configure_fonts(&ctx));
    apply_style(&ctx, Theme::Light);
    let mut window = Window {
        ctx,
        bounds: Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(920., 700.)),
        app: ReferenceCheckerApp {
            session: DocumentSession {
                path: doc.input.display().to_string(),
                result: Some(ResultPage::new(doc.clone())),
                screen: AppScreen::Results,
                ..Default::default()
            },
            ..Default::default()
        },
        output: Default::default(),
    };
    window.app.desk.update(&doc);
    window.frame(vec![]);
    window.click("批量替换");
    window.frame(vec![]);
    window.label("确认替换 3 处");
    window.click("第 1 处 · 纯格式调整");
    window.label("确认替换 2 处");
    window.click("正文纯格式 2");
    window.click("文末纯格式 1");
    window.label("确认替换 2 处");
    window.click("反选纯格式项");
    window.label("确认替换 1 处");
    window.click("正文引文");
    window.click("反选纯格式项");
    window.label("其中 1 处不在当前范围");
    let (target_node, button) = window
        .output
        .platform_output
        .accesskit_update
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("确认替换 3 处") && n.role() == egui::Role::Button)
        .unwrap();
    assert!(button.is_disabled());
    window.frame(vec![Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::Click,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: *target_node,
            data: None,
        },
    )]);
    window.click("确认替换 3 处");
    assert!(window.app.edits.modal() && !window.app.edits.busy());
    window.click("返回全部核对");
    window.label("确认替换 3 处");
    window.click("文末文献");
    window.label("其中 2 处不在当前范围");
    window.click("取消全部选择");
    window.label("确认替换 0 处");
    window.click("全选纯格式项");
    window.label("确认替换 1 处");
    window.click("取消");
    assert!(!window.app.edits.modal());
}

#[test]
fn batch_select_all_does_not_approve_field_omissions() {
    let doc = replacement_fixture();
    for mode in [Theme::Light, Theme::Dark] {
        let ctx = egui::Context::default();
        ctx.set_theme(mode);
        ctx.set_fonts(theme::configure_fonts(&ctx));
        apply_style(&ctx, mode);
        for (w, h) in [(920., 700.), (1080., 840.), (1366., 768.), (1920., 1080.)] {
            for reading in [14, 16, 18] {
                let mut window = Window {
                    ctx: ctx.clone(),
                    bounds: Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h)),
                    app: ReferenceCheckerApp {
                        display: WindowAppearance {
                            active_theme: mode,
                            ..Default::default()
                        },
                        session: DocumentSession {
                            path: doc.input.display().to_string(),
                            result: Some(ResultPage::new(doc.clone())),
                            screen: AppScreen::Results,
                            ..Default::default()
                        },
                        reading,
                        ..Default::default()
                    },
                    output: Default::default(),
                };
                window.app.desk.update(&doc);
                window.frame(vec![]);
                window.click("批量替换");
                window.frame(vec![]);
                window.label("确认替换 1 处");
                window.click("全选纯格式项");
                window.label("确认替换 0 处");
                window.click("全选纯格式项");
                window.label("确认替换 1 处");
                window.wheel(egui::vec2(0., -800.));
                window.click("已核对上述变化，允许替换第 2 处");
                window.label("确认替换 2 处");
                window.click("全选纯格式项");
                window.label("确认替换 1 处");
                window.click("取消");
                assert!(!window.app.edits.modal());
            }
        }
    }
}

#[test]
fn desktop_actions_fit_and_keep_detail_state_across_sizes_themes_and_reading_sizes() {
    let rows = ["林远（2024）", "陈明（2023）"].map(|raw| AuditRow {
        category: "文内引文".into(),
        severity: "信息".into(),
        status: "已匹配".into(),
        raw_text: raw.into(),
        ..Default::default()
    });
    let doc = Arc::new(CheckedDocument {
        input: "虚构文稿.docx".into(),
        options: Default::default(),
        result: tests::test_result_with_rows(rows.into()),
        version: crate::job::DocumentVersion::FIXTURE,
    });
    for mode in [Theme::Light, Theme::Dark] {
        let ctx = egui::Context::default();
        ctx.set_theme(mode);
        ctx.set_fonts(theme::configure_fonts(&ctx));
        for (opaque, blur) in [(false, true), (false, false), (true, false)] {
            glass::set_effects(&ctx, opaque, blur);
            apply_style(&ctx, mode);
            for (w, h) in [(920., 700.), (1080., 840.), (1366., 768.), (1920., 1080.)] {
                for reading in [14, 16, 18] {
                    let mut window = Window {
                        ctx: ctx.clone(),
                        bounds: Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h)),
                        app: ReferenceCheckerApp {
                            display: WindowAppearance {
                                active_theme: mode,
                                opaque,
                                blur,
                                ..Default::default()
                            },
                            session: DocumentSession::default(),
                            reading,
                            form: CheckForm {
                                citation_style: CitationStyle::Numeric,
                                ..Default::default()
                            },
                            ..Default::default()
                        },
                        output: Default::default(),
                    };
                    window.check_options();
                    window.check_results(&doc);
                }
            }
        }
    }
}
