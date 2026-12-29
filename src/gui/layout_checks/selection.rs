//! 在内存窗口中按实际操作顺序复验批量选择。
mod confirmation;
mod saved;
use super::*;

fn selection_document() -> Arc<CheckedDocument> {
    let body = [
        "见（林远, 2022）。又见（林远, 2022）。另见（林远, 2022）。",
        "引用（谢言, 2021）。又见（谢言, 2021）。",
        "See (Marlow, 2019) and (Jones, 2021).",
        "参考文献",
        "Marlow, J. (2019). Market Trends. Example Review, 8(2), 12-16.",
        "Jones, M. (2021). Market Shifts. Example Review, 9(2), 17-21.",
        "林远. 市场研究[J]. 示例学报, 2022, 16(1):23-30. DOI:10.1234/test.",
        "谢言. 企业研究[J]. 乙学报, 2021, 12(1):22-36. DOI:10.1234/sample.",
    ]
    .map(|s| format!("<w:p><w:r><w:t>{s}</w:t></w:r></w:p>"))
    .concat();
    replacement_document(&body)
}

fn long_path_document() -> Arc<CheckedDocument> {
    let doc = selection_document();
    let folder = long_test_folder(&doc);
    let input = folder.join("虚构稿.docx");
    std::fs::copy(&doc.input, &input).unwrap();
    replacement_source(input)
}

#[test]
fn long_target_keeps_batch_actions_and_hidden_selection_reachable() {
    let doc = long_path_document();
    let original = format!("直接修改原稿　{}", doc.input.display());
    let copy = format!(
        "修订副本　{}",
        doc.input.with_file_name("虚构稿-修订副本.docx").display()
    );
    for (mode, theme, size, reading) in [
        (editing::TargetMode::Original, Theme::Dark, [920., 700.], 18),
        (editing::TargetMode::Copy, Theme::Light, [1080., 840.], 16),
        (
            editing::TargetMode::Original,
            Theme::Light,
            [1366., 768.],
            14,
        ),
        (editing::TargetMode::Copy, Theme::Dark, [1920., 1080.], 18),
    ] {
        let mut w = Window::results(&doc, size.into(), theme, reading);
        w.app.show_audit(DetailFilter::All, String::new());
        w.ctx.enable_accesskit();
        w.app.target_mode = mode;
        w.frame(vec![]);
        w.click("批量替换");
        w.frame(vec![]);
        w.click("文末文献");
        for height in [size[1], 540., 420., size[1]] {
            w.bounds.max.y = height;
            for _ in 0..3 {
                w.frame(vec![]);
            }
            w.label("批量替换");
            if mode == editing::TargetMode::Original {
                w.label(&original);
                w.label("确认后将更新这份原稿，并在同一目录保留修改前的备份。");
            } else {
                w.label(&copy);
            }
            check_confirmation(&w, 7, false);
            for label in [
                "取消",
                "返回全部核对",
                "其中 5 处不在当前范围",
                "全选纯格式项",
            ] {
                w.label(label);
            }
            let (item, clip) = w.scroll_text("第 6 处 · 纯格式调整");
            assert!(clip.contains_rect(item));
            let cancel = w.control(egui::Role::Button, "取消");
            assert!(clip.bottom() < cancel.top(), "底栏与明细重叠");
            if height == size[1] {
                assert!(
                    (clip.height() - height * 0.40).abs() <= 1.,
                    "常规高度 {height}，列表 {clip:?}"
                );
            }
            if height == 420. {
                w.wheel_at(clip.center(), egui::vec2(0., -24000.));
                w.label("已核对上述变化，允许替换第 9 处");
                assert_eq!(cancel, w.control(egui::Role::Button, "取消"));
                w.wheel_at(clip.center(), egui::vec2(0., 24000.));
            }
        }
        w.click("返回全部核对");
        check_confirmation(&w, 7, true);
        w.click("取消");
        original_only(&w);
    }
}

#[test]
fn single_edit_keeps_the_path_and_cancel_visible_in_a_short_window() {
    let doc = long_path_document();
    for mode in [editing::TargetMode::Copy, editing::TargetMode::Original] {
        let mut w = Window::results(&doc, egui::vec2(920., 700.), Theme::Light, 16);
        w.ctx.enable_accesskit();
        w.app.target_mode = mode;
        w.frame(vec![]);
        w.click("替换此处");
        w.bounds.max.y = 540.;
        for _ in 0..3 {
            w.frame(vec![]);
        }
        w.label("确认替换");
        if mode == editing::TargetMode::Original {
            w.label(&format!("直接修改原稿　{}", doc.input.display()));
            w.label("确认后将更新这份原稿，并在同一目录保留修改前的备份。");
        } else {
            w.label(&format!(
                "修订副本　{}",
                doc.input.with_file_name("虚构稿-修订副本.docx").display()
            ));
        }
        check_confirmation(&w, 1, true);
        w.click("取消");
        assert!(!w.app.edits.modal());
        original_only(&w);
    }
}

fn check_confirmation(window: &Window, count: usize, enabled: bool) {
    let name = match window.app.target_mode {
        editing::TargetMode::Copy => format!("确认替换 {count} 处"),
        editing::TargetMode::Original => format!("确认修改原稿 {count} 处"),
    };
    window.label(&name);
    let (_, button) = window
        .output
        .platform_output
        .accesskit_update
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some(&name) && n.role() == egui::Role::Button)
        .unwrap();
    assert_eq!(!button.is_disabled(), enabled, "{name}");
    assert!(window.app.edits.modal() && !window.app.edits.busy());
}

#[test]
fn batch_selection_retains_manual_approval_only_until_cleared_or_closed() {
    let doc = selection_document();
    check_selection(&doc);
    assert_eq!(
        std::fs::read_dir(doc.input.parent().unwrap())
            .unwrap()
            .count(),
        1
    );
}

fn choose_three(window: &mut Window) {
    check_confirmation(window, 7, true);
    window.click("文末纯格式 2");
    check_confirmation(window, 5, true);
    window.click("反选纯格式项");
    check_confirmation(window, 2, true);
    window.click("文末文献");
    let approve = "已核对上述变化，允许替换第 8 处";
    reveal_approval(window, approve);
    window.click(approve);
    check_confirmation(window, 3, true);
}

fn check_selection(doc: &Arc<CheckedDocument>) {
    for (width, height, theme, reading) in [
        (1920., 1080., Theme::Light, 14),
        (1366., 768., Theme::Dark, 16),
        (1080., 840., Theme::Light, 16),
        (920., 700., Theme::Dark, 18),
    ] {
        let mut window = Window::results(doc, egui::vec2(width, height), theme, reading);
        window.ctx.enable_accesskit();
        window.click("批量替换");
        window.frame(vec![]);
        choose_three(&mut window);
        window.click("反选纯格式项");
        window.label("其中 1 处已逐条同意");
        check_confirmation(&window, 1, true);
        window.click("全选纯格式项");
        check_confirmation(&window, 3, true);
        window.click("正文引文");
        window.label("其中 3 处不在当前范围");
        check_confirmation(&window, 3, false);
        window.click("返回全部核对");
        check_confirmation(&window, 3, true);
        window.click("取消全部选择");
        check_confirmation(&window, 0, false);
        window.click("取消");
        assert!(!window.app.edits.modal());
        window.click("批量替换");
        window.frame(vec![]);
        check_confirmation(&window, 7, true);
        window.click("取消");
        assert!(!window.app.edits.modal());
    }
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
}

// 两份稿的文末长度不同，逐屏查找完整的选项。
fn reveal_approval(window: &mut Window, approve: &str) {
    for _ in 0..12 {
        if window.output.shapes.iter().any(|s| {
            matches!(&s.shape, egui::Shape::Text(t) if t.galley.job.text == approve
                && s.clip_rect.contains_rect(t.visual_bounding_rect()))
        }) {
            return;
        }
        window.wheel(egui::vec2(0., -120.));
    }
    panic!("未显示完整的「{approve}」");
}

#[test]
fn cancelling_a_batch_discards_both_manual_approvals() {
    let doc = selection_document();
    for escape in [true, false] {
        let mut w = Window::results(&doc, egui::vec2(920., 700.), Theme::Dark, 18);
        w.ctx.enable_accesskit();
        w.click("批量替换");
        w.frame(vec![]);
        w.click("正文纯格式 5");
        w.click("文末文献");
        for n in [8, 9] {
            let name = format!("已核对上述变化，允许替换第 {n} 处");
            reveal_approval(&mut w, &name);
            w.click(&name);
        }
        w.label("其中 2 处已逐条同意");
        check_confirmation(&w, 4, true);
        if escape {
            w.key(Modifiers::NONE, Key::Escape);
        } else {
            w.click("取消");
        }
        assert!(!w.app.edits.modal() && !w.app.edits.busy());
        w.click("批量替换");
        w.frame(vec![]);
        check_confirmation(&w, 7, true);
        w.click("全选纯格式项");
        check_confirmation(&w, 0, false);
        w.click("取消");
        original_only(&w);
    }
}

#[test]
fn reopened_preview_names_a_free_copy_and_keeps_the_confirmed_path_until_cancelled() {
    let doc = replacement_fixture();
    let mut window = Window::results(&doc, egui::vec2(1080., 840.), Theme::Light, 16);
    let copy = |name: &str| doc.input.with_file_name(name);
    let first = copy("虚构稿-修订副本.docx");
    let second = copy("虚构稿-修订副本 (2).docx");
    let third = copy("虚构稿-修订副本 (3).docx");
    let label = |path: &std::path::Path| format!("修订副本　{}", path.display());
    window.click("批量替换");
    window.frame(vec![]);
    window.label(&label(&first));
    std::fs::write(&first, b"reserved first").unwrap();
    window.frame(vec![]);
    window.label(&label(&first));
    window.click("取消");

    window.click("替换此处");
    window.frame(vec![]);
    window.label(&label(&second));
    window.click("取消");
    std::fs::write(&second, b"reserved second").unwrap();
    window.click("批量替换");
    window.frame(vec![]);
    window.label(&label(&third));
    window.click("取消");
    assert_eq!(std::fs::read(&first).unwrap(), b"reserved first");
    assert_eq!(std::fs::read(&second).unwrap(), b"reserved second");
    assert!(!third.exists());
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
}

pub(super) fn request(window: &Window, name: &str) -> Event {
    let (id, _) = window
        .output
        .platform_output
        .accesskit_update
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .find(|(_, n)| {
            matches!(n.role(), egui::Role::Button | egui::Role::CheckBox) && n.label() == Some(name)
        })
        .unwrap_or_else(|| panic!("找不到按钮或复选框 {name}"));
    Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
        action: egui::accesskit::Action::Click,
        target_tree: egui::accesskit::TreeId::ROOT,
        target_node: *id,
        data: None,
    })
}

#[test]
fn setup_dialog_wins_over_a_simultaneous_start_request() {
    let source = replacement_fixture();
    for action in ["核查选项", "期刊格式（可选）"] {
        let mut w = Window::setup(egui::vec2(920., 700.), Theme::Dark, 18);
        w.app.set_document_path(source.input.clone());
        w.ctx.enable_accesskit();
        w.frame(vec![]);
        w.frame(vec![request(&w, action), request(&w, "开始核查")]);
        assert_eq!(w.app.settings_open, action == "核查选项");
        assert_eq!(w.app.style_picker.is_some(), action == "期刊格式（可选）");
        assert!(!w.app.checking() && w.app.session.result.is_none());
    }
}

#[test]
fn dropping_a_manuscript_discards_previous_document_and_menu_requests() {
    let old = replacement_fixture();
    let next = replacement_fixture();
    for action in ["开始核查", "移除文稿", "期刊格式…", "核查选项"] {
        let mut w = Window::setup(egui::vec2(920., 700.), Theme::Light, 14);
        let from_menu = matches!(action, "期刊格式…" | "核查选项");
        if !from_menu {
            w.app.set_document_path(old.input.clone());
        }
        w.ctx.enable_accesskit();
        w.frame(vec![]);
        if from_menu {
            w.click("更多");
        }
        let previous = request(&w, action);
        w.input(egui::RawInput {
            dropped_files: vec![Arc::new(test_frame::TestDrop(next.input.clone()))],
            events: vec![previous],
            ..Default::default()
        });
        assert_eq!(Path::new(&w.app.session.path), next.input, "{action}");
        assert!(!w.app.checking() && w.app.session.result.is_none());
        assert!(!w.app.app_settings && !w.app.settings_open && w.app.style_picker.is_none());
        w.frame(vec![]);
        w.click("开始核查");
        assert_eq!(
            w.app.session.result.as_ref().unwrap().document.input,
            next.input
        );
    }
}

#[test]
fn simultaneous_help_and_setup_menu_open_only_help() {
    for action in ["核查选项", "期刊格式…"] {
        let mut w = Window::setup(egui::vec2(920., 700.), Theme::Light, 14);
        w.ctx.enable_accesskit();
        w.frame(vec![]);
        w.click("更多");
        w.frame(vec![request(&w, "帮助与快捷键"), request(&w, action)]);
        assert!(w.app.show_help);
        assert!(!w.app.settings_open && w.app.style_picker.is_none());
    }
}

fn simultaneous_settings_and_replacement(trigger: &str) {
    let doc = replacement_fixture();
    let mut window = Window::results(&doc, egui::vec2(1080., 840.), Theme::Light, 16);
    window.app.target_mode = editing::TargetMode::Original;
    window.ctx.enable_accesskit();
    window.frame(vec![]);
    window.frame(vec![
        request(&window, "直接修改原稿"),
        request(&window, trigger),
    ]);
    assert!(window.app.app_settings);
    window.frame(vec![]);
    let pos = window.label("修订副本").center();
    for pressed in [true, false] {
        window.frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }
    assert_eq!(window.app.target_mode, editing::TargetMode::Copy);
    window.key(Modifiers::NONE, Key::Escape);
    window.frame(vec![]);
    assert!(!window.app.app_settings);
    assert!(
        !window.app.edits.modal(),
        "切换目标后仍然接收同帧的「{trigger}」请求"
    );
    window.click(trigger);
    window.frame(vec![]);
    window.label(&format!(
        "修订副本　{}",
        doc.input.with_file_name("虚构稿-修订副本.docx").display()
    ));
    window.click("取消");
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
    assert_eq!(
        std::fs::read_dir(doc.input.parent().unwrap())
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn changing_target_discards_a_simultaneous_batch_request() {
    simultaneous_settings_and_replacement("批量替换");
}

#[test]
fn changing_target_discards_a_simultaneous_single_request() {
    simultaneous_settings_and_replacement("替换此处");
}
fn simultaneous(command: &str, trigger: &str) -> Window {
    let doc = replacement_fixture();
    let mut w = Window::results(&doc, egui::vec2(1080., 840.), Theme::Light, 16);
    w.ctx.enable_accesskit();
    w.frame(vec![]);
    let first = request(&w, command);
    let second = request(&w, trigger);
    w.frame(vec![first, second]);
    w.frame(vec![]);
    w
}

fn original_only(w: &Window) {
    let doc = &w.app.session.result.as_ref().unwrap().document;
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
    assert_eq!(
        std::fs::read_dir(doc.input.parent().unwrap())
            .unwrap()
            .count(),
        1
    );
}

fn simultaneous_back(trigger: &str) {
    let mut w = simultaneous("核查设置", trigger);
    assert!(w.app.session.screen == AppScreen::Setup);
    assert!(!w.app.edits.modal(), "回到设置后有隐藏的替换请求");
    w.label("返回结果");
    w.click("返回结果");
    assert!(w.app.session.screen == AppScreen::Results);
    assert!(
        !w.app.edits.modal() && !w.app.export.is_open(),
        "返回结果接收了「{trigger}」"
    );
    original_only(&w);
}
#[test]
fn simultaneous_back_and_single() {
    simultaneous_back("替换此处");
}
#[test]
fn simultaneous_back_and_batch() {
    simultaneous_back("批量替换");
}
#[test]
fn simultaneous_back_and_export() {
    simultaneous_back("导出…");
}

fn simultaneous_export(trigger: &str) {
    let mut w = simultaneous("导出…", trigger);
    assert!(w.app.export.is_open());
    w.label("导出核查结果");
    assert!(!w.app.edits.modal(), "导出和「{trigger}」同时开启");
    w.key(Modifiers::NONE, Key::Escape);
    assert!(!w.app.export.is_open() && !w.app.edits.modal());
    original_only(&w);
}

#[test]
fn simultaneous_export_and_single() {
    simultaneous_export("替换此处");
}
#[test]
fn simultaneous_export_and_batch() {
    simultaneous_export("批量替换");
}

#[test]
fn simultaneous_export_and_recheck() {
    let mut w = simultaneous("导出…", "重新核查");
    assert!(w.app.session.screen == AppScreen::Results && !w.app.checking());
    assert!(w.app.export.is_open());
    w.label("导出核查结果");
    w.key(Modifiers::NONE, Key::Escape);
    original_only(&w);
}

#[test]
fn simultaneous_help_and_single() {
    let mut w = simultaneous("帮助与快捷键", "替换此处");
    assert!(w.app.show_help);
    assert!(!w.app.edits.modal());
    w.key(Modifiers::NONE, Key::Escape);
    assert!(!w.app.show_help && !w.app.edits.modal());
    original_only(&w);
}

#[test]
fn simultaneous_back_cannot_replay_an_old_suggestion_on_another_paper() {
    let mut w = simultaneous("核查设置", "替换此处");
    let old = w.app.session.result.as_ref().unwrap().document.clone();
    assert!(w.app.session.screen == AppScreen::Setup);
    let next = replacement_document(concat!(
        "<w:p><w:r><w:t>见（周宁, 2024）。</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>参考文献</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>周宁. 水文研究[J]. 实验学报, 2024, 18(1):23-30.</w:t></w:r></w:p>"
    ));
    assert_ne!(old.input, next.input);
    assert_eq!(old.result.rows.len(), next.result.rows.len());
    w.app.set_document_path(next.input.clone());
    w.app.apply_check_options(next.options.clone());
    w.frame(vec![]);
    w.click("开始核查");

    assert_eq!(
        w.app.session.result.as_ref().unwrap().document.input,
        next.input
    );
    assert!(!w.app.edits.modal(), "换稿后仍然弹出了前一篇文稿的替换请求");
    w.click("替换此处");
    w.frame(vec![]);
    w.label(&format!(
        "修订副本　{}",
        next.input.with_file_name("虚构稿-修订副本.docx").display()
    ));
    w.click("取消");
    assert_eq!(crate::job::version(&old.input).unwrap(), old.version);
    original_only(&w);
}
#[test]
fn simultaneous_back_returns_without_rechecking() {
    let w = simultaneous("核查设置", "重新核查");
    assert!(w.app.session.screen == AppScreen::Setup);
    assert!(w.app.session.result.is_some() && !w.app.checking());
    original_only(&w);
}

#[test]
fn each_review_layout_previews_its_current_document_and_paragraph() {
    let doc = replacement_fixture();
    let row = doc
        .result
        .rows
        .iter()
        .find(|r| r.citation_suggestion.is_some())
        .unwrap();
    let body = citemate::Replacement::citation(&doc.result, row).unwrap();
    let entry = citemate::Replacement::reference(&doc.result, &doc.result.bibliography[0]).unwrap();
    assert_ne!(body.paragraph_id, entry.paragraph_id);
    let mut w = Window::results(&doc, egui::vec2(1366., 768.), Theme::Dark, 16);
    let preview = |w: &mut Window, expected: &citemate::Replacement| {
        w.click("替换此处");
        w.frame(vec![]);
        w.label("确认替换");
        w.label(&format!("{}　{}", expected.story, expected.paragraph_id));
        w.label(&format!(
            "修订副本　{}",
            doc.input.with_file_name("虚构稿-修订副本.docx").display()
        ));
        w.click("取消");
        assert!(!w.app.edits.modal());
        original_only(w);
    };
    preview(&mut w, &body);
    w.click("原文旁注");
    preview(&mut w, &body);
    w.click("文献写法");
    preview(&mut w, &entry);
    w.key(Modifiers::NONE, Key::Escape);
    preview(&mut w, &body);
}

#[test]
fn opening_one_preview_does_not_also_mark_or_advance_the_underlying_review() {
    let doc = replacement_fixture();
    let mut w = Window::results(&doc, egui::vec2(1080., 840.), Theme::Light, 16);
    w.ctx.enable_accesskit();
    w.frame(vec![]);
    let before = super::return_path::counter(&w);
    w.frame(vec![request(&w, "替换此处"), request(&w, "标为已复核")]);
    w.finish_pending();
    assert!(w.app.edits.modal());
    w.frame(vec![]);
    w.label("确认替换");
    w.click("取消");
    assert_eq!(super::return_path::counter(&w), before);
    assert!(!w
        .output
        .shapes
        .iter()
        .any(|item| matches!(&item.shape,egui::Shape::Text(t) if t.galley.job.text=="撤销")));
    w.click("标为已复核");
    w.label("撤销");
    w.click("撤销");
    assert_eq!(super::return_path::counter(&w), before);
    original_only(&w);
}
