//! 确认只对当前预览和选择生效。本模块用版本已过期的虚构稿验证确认请求。
use super::*;

fn guarded_batch(doc: &Arc<CheckedDocument>, mode: editing::TargetMode) -> Window {
    let mut window = Window::results(doc, egui::vec2(1080., 840.), Theme::Dark, 18);
    window.app.target_mode = mode;
    window.ctx.enable_accesskit();
    window.frame(vec![]);
    window.click("批量替换");
    window.frame(vec![]);
    expire_version(&mut window);
    window
}

// 只让内存里的核查版本过期。即使误启动任务，版本核对也会在写入和 Word 检查前拦住。
fn expire_version(w: &mut Window) {
    let page = w.app.session.result.as_mut().unwrap();
    Arc::make_mut(&mut page.document).version = crate::job::DocumentVersion::FIXTURE;
}

pub(super) fn finish_edit(w: &mut Window) {
    let started = std::time::Instant::now();
    while w.app.edits.busy() {
        assert!(started.elapsed().as_secs() < 10);
        w.frame(vec![]);
    }
}

#[test]
fn reopening_undo_discards_the_cancelled_confirmation() {
    let doc = replacement_fixture();
    let mut w = Window::results(&doc, egui::vec2(1080., 840.), Theme::Light, 16);
    w.ctx.enable_accesskit();
    w.app.target_mode = editing::TargetMode::Original;
    w.app.edits.set_test_undo(doc.input.clone());
    expire_version(&mut w);
    w.frame(vec![]);
    w.click("撤销上次替换");
    w.frame(vec![]);
    let old = request(&w, "确认撤销");
    w.click("取消");
    assert!(!w.app.edits.modal());
    w.click("撤销上次替换");
    w.frame(vec![old]);
    assert!(
        w.app.edits.modal() && !w.app.edits.busy(),
        "撤销接收了已取消的确认"
    );
    w.label("将修改原稿，并保留撤销前的备份。");
    w.click("确认撤销");
    finish_edit(&mut w);
    w.label("未能修改　文稿已更新，请按 F5 重新核查。");
    w.label("撤销上次替换");
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
}

#[test]
fn reopening_a_preview_discards_confirmation_for_the_previous_target() {
    let doc = replacement_fixture();
    let mut w = Window::results(&doc, egui::vec2(1080., 840.), Theme::Light, 16);
    w.ctx.enable_accesskit();
    w.click("替换此处");
    w.frame(vec![]);
    check_confirmation(&w, 1, true);
    let old = request(&w, "确认替换 1 处");
    w.key(Modifiers::NONE, Key::Escape);
    assert!(!w.app.edits.modal());
    let reserved = doc.input.with_file_name("虚构稿-修订副本.docx");
    std::fs::write(&reserved, b"reserved").unwrap();
    w.click("替换此处");
    w.frame(vec![]);
    let next = doc.input.with_file_name("虚构稿-修订副本 (2).docx");
    w.label(&format!("修订副本　{}", next.display()));
    check_confirmation(&w, 1, true);
    expire_version(&mut w);
    w.frame(vec![old]);
    check_confirmation(&w, 1, true);
    assert!(!next.exists());
    assert_eq!(std::fs::read(&reserved).unwrap(), b"reserved");
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
}

#[test]
fn changing_selection_discards_confirmation_for_previous_items() {
    let doc = selection_document();
    let mut w = guarded_batch(&doc, editing::TargetMode::Copy);
    w.click("文末纯格式 2");
    check_confirmation(&w, 5, true);
    w.frame(vec![
        request(&w, "反选纯格式项"),
        request(&w, "确认替换 5 处"),
    ]);
    assert!(
        w.app.edits.modal() && !w.app.edits.busy(),
        "反选后沿用了此前的确认"
    );
    w.frame(vec![]);
    check_confirmation(&w, 2, true);
    // 重新核对后单独确认，只有这两处进入版本核对。
    w.click("确认替换 2 处");
    finish_edit(&mut w);
    w.label("已替换 0 处　跳过 7 处　失败 2 处");
    w.click("查看明细");
    assert!(w
        .output
        .shapes
        .iter()
        .any(|s| matches!(&s.shape, egui::Shape::Text(t)
        if t.galley.job.text.contains("文稿自核查后已变化"))));
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
    assert_eq!(
        std::fs::read_dir(doc.input.parent().unwrap())
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn swapping_equal_numbers_or_switching_scope_requires_a_new_confirmation() {
    let doc = selection_document();
    let mut w = guarded_batch(&doc, editing::TargetMode::Original);
    let first = "第 1 处 · 纯格式调整";
    let second = "第 2 处 · 纯格式调整";
    w.click(first);
    check_confirmation(&w, 6, true);
    w.frame(vec![
        request(&w, "确认修改原稿 6 处"),
        request(&w, first),
        request(&w, second),
    ]);
    check_confirmation(&w, 6, true);
    w.click(first);
    check_confirmation(&w, 5, true);
    w.click("文末纯格式 2");
    check_confirmation(&w, 3, true);
    w.frame(vec![
        request(&w, "正文引文"),
        request(&w, "确认修改原稿 3 处"),
    ]);
    w.frame(vec![]);
    check_confirmation(&w, 3, true);
    assert!(!w.shows("文末纯格式 2"));
    w.click("文末文献");
    check_confirmation(&w, 3, false);
    w.frame(vec![
        request(&w, "返回全部核对"),
        request(&w, "确认修改原稿 3 处"),
    ]);
    w.frame(vec![]);
    check_confirmation(&w, 3, true);
    w.frame(vec![
        request(&w, "取消全部选择"),
        request(&w, "确认修改原稿 3 处"),
    ]);
    w.frame(vec![]);
    check_confirmation(&w, 0, false);
    w.frame(vec![
        request(&w, "全选纯格式项"),
        request(&w, "确认修改原稿 0 处"),
    ]);
    w.frame(vec![]);
    check_confirmation(&w, 7, true);
    w.frame(vec![request(&w, "取消"), request(&w, "确认修改原稿 7 处")]);
    assert!(!w.app.edits.modal() && !w.app.edits.busy());
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
}

#[test]
fn releasing_a_held_confirmation_after_a_selection_change_keeps_the_preview_open() {
    let doc = selection_document();
    let mut w = guarded_batch(&doc, editing::TargetMode::Copy);
    let pos = w.label("确认替换 7 处").center();
    let pointer = |pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    w.frame(vec![Event::PointerMoved(pos), pointer(true)]);
    w.frame(vec![request(&w, "文末纯格式 2")]);
    check_confirmation(&w, 5, true);
    w.frame(vec![pointer(false)]);
    check_confirmation(&w, 5, true);
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
}

#[test]
fn confirming_the_reviewed_original_uses_only_the_three_visible_choices() {
    let doc = long_path_document();
    let mut w = guarded_batch(&doc, editing::TargetMode::Original);
    w.click("文末纯格式 2");
    w.click("第 1 处 · 纯格式调整");
    w.click("第 2 处 · 纯格式调整");
    w.frame(vec![
        request(&w, "正文引文"),
        request(&w, "确认修改原稿 3 处"),
    ]);
    w.frame(vec![]);
    check_confirmation(&w, 3, true);
    w.click("确认修改原稿 3 处");
    finish_edit(&mut w);
    w.label("已替换 0 处　跳过 6 处　失败 3 处");
    w.click("查看明细");
    let failed: Vec<_> = w
        .output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.job.text.contains("文稿自核查后已变化") => {
                Some(&t.galley.job.text)
            }
            _ => None,
        })
        .collect();
    assert_eq!(failed.len(), 3);
    assert!(failed[0].contains("林远"));
    assert!(failed[1].contains("谢言") && failed[2].contains("谢言"));
    w.label(&format!("目标文件（未写入）　{}", doc.input.display()));
    for (s, number) in failed.iter().zip(3..=5) {
        assert!(s.starts_with(&format!("第 {number} 处　")), "{s}");
    }
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
    assert_eq!(
        std::fs::read_dir(doc.input.parent().unwrap())
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn a_new_report_starts_at_the_first_item_even_for_the_same_target() {
    let doc = replacement_document(&format!(
        "<w:p><w:r><w:t>{}</w:t></w:r></w:p>\
         <w:p><w:r><w:t>参考文献</w:t></w:r></w:p>\
         <w:p><w:r><w:t>林远. 市场研究[J]. 示例学报, 2022, 16(1):23-30. DOI:10.1234/test.</w:t></w:r></w:p>",
        "见（林远, 2022）。".repeat(32)
    ));
    let mut w = Window::results(&doc, egui::vec2(920., 700.), Theme::Dark, 18);
    w.app.target_mode = editing::TargetMode::Original;
    for _ in 0..2 {
        w.app.session.result.as_mut().unwrap().document = doc.clone();
        w.click("批量替换");
        w.frame(vec![]);
        expire_version(&mut w);
        w.click("确认修改原稿 32 处");
        finish_edit(&mut w);
        w.click("查看明细");
        w.frame(vec![]);
        w.label("已替换 0 处　跳过 1 处　失败 32 处");
        w.label("失败");
        w.wheel(egui::vec2(0., -1200.));
        w.label("跳过");
        assert!(!w.shows("失败"), "明细应已滚过首项");
        w.label("修改明细");
        w.key(Modifiers::NONE, Key::Escape);
        w.frame(vec![]);
        assert!(!w.app.edits.modal());
    }
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
}

#[test]
fn manual_approval_does_not_also_confirm_a_single_edit() {
    let doc = replacement_fixture();
    let mut w = Window::results(&doc, egui::vec2(1080., 840.), Theme::Light, 16);
    w.ctx.enable_accesskit();
    w.click("原文旁注");
    w.click("文献写法");
    w.click("替换此处");
    w.frame(vec![]);
    check_confirmation(&w, 0, false);
    expire_version(&mut w);
    w.frame(vec![
        request(&w, "已核对上述变化，允许替换此处"),
        request(&w, "确认替换 0 处"),
    ]);
    w.frame(vec![]);
    check_confirmation(&w, 1, true);
    w.click("确认替换 1 处");
    finish_edit(&mut w);
    w.label("已替换 0 处　跳过 0 处　失败 1 处");
    w.click("查看明细");
    assert!(w
        .output
        .shapes
        .iter()
        .any(|s| matches!(&s.shape, egui::Shape::Text(t)
        if t.galley.job.text.contains("文稿自核查后已变化"))));
    assert_eq!(
        std::fs::read_dir(doc.input.parent().unwrap())
            .unwrap()
            .count(),
        1
    );
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
}
