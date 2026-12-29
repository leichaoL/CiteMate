//! 用真实的核查任务接收虚构稿的保存结果，不连接桌面 Word。
use super::*;

fn finish_recheck(app: &mut ReferenceCheckerApp, expected: &Path) -> Arc<CheckedDocument> {
    assert!(app.checking() && app.session.result.is_none());
    let start = std::time::Instant::now();
    while app.checking() {
        assert!(start.elapsed() < std::time::Duration::from_secs(30));
        app.poll_job();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(
        app.session.error_message.is_none(),
        "{:?}",
        app.session.error_message
    );
    assert!(app.session.screen == AppScreen::Results);
    let doc = Arc::clone(&app.session.result.as_ref().unwrap().document);
    assert_eq!(doc.input, expected);
    assert_eq!(doc.version, crate::job::version(expected).unwrap());
    doc
}

fn receive(app: &mut ReferenceCheckerApp, done: Done) -> Arc<CheckedDocument> {
    assert!(done.report.failed.is_empty(), "{:?}", done.report.failed);
    let path = done.path.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    app.edits.task = Some(rx);
    tx.send(Ok(done)).unwrap();
    app.poll_edits();
    finish_recheck(app, &path)
}

#[test]
fn each_change_rechecks_the_shifted_second_occurrence_and_undo_reloads_the_copy() {
    let initial = Arc::new(mixed_batch());
    let input = &initial.input;
    let copy = copy_path(input);
    let mut app = ReferenceCheckerApp {
        session: DocumentSession {
            screen: AppScreen::Results,
            path: input.display().to_string(),
            result: Some(ResultPage::new(initial.clone())),
            ..Default::default()
        },
        ..Default::default()
    };
    app.desk.update(&initial);
    let second = &initial.result.citations[1];
    let first = citation_item(&initial, 0).edit(&initial.result).unwrap();
    let shift = first.suggested.text.len() as isize - first.original.len() as isize;
    assert_ne!(shift, 0);
    let preview = Preview::single(copy.clone(), TargetMode::Copy, &initial, first).unwrap();
    let saved = apply_with_check(&initial, preview, offline_check).unwrap();
    assert_eq!(saved.report.changed.len(), 1);
    assert!(!saved.report.changed[0].starts_with("第 "));
    let middle = receive(&mut app, saved);
    assert_eq!(app.edits.original.as_ref(), Some(input));
    let again = app.edits.target(&middle.input, TargetMode::Copy);
    assert_eq!(again, copy);
    let moved = citation_item(&middle, 1).edit(&middle.result).unwrap();
    let (start, end) = second.span.unwrap();
    assert_eq!(
        moved.span,
        Some((
            start.checked_add_signed(shift).unwrap(),
            end.checked_add_signed(shift).unwrap()
        ))
    );
    let expected = fs::read(&copy).unwrap();
    let preview = Preview::single(again, TargetMode::Copy, &middle, moved).unwrap();
    let complete = receive(
        &mut app,
        apply_with_check(&middle, preview, offline_check).unwrap(),
    );
    assert_eq!(complete.result.stats().matched, 4);
    assert!(citations(&complete).is_empty());
    let undo = Arc::clone(app.edits.undo.as_ref().unwrap());
    assert_eq!(undo.before, expected);
    app.target_mode = TargetMode::Original;
    app.close_preferences();
    let original = finish_recheck(&mut app, input);
    assert_eq!(original.version, initial.version);
    assert_eq!(citations(&original).len(), 2);
    assert!(!app.edits.can_undo(input, TargetMode::Original));
    app.target_mode = TargetMode::Copy;
    app.close_preferences();
    let current = finish_recheck(&mut app, &copy);
    assert_eq!(current.version, complete.version);
    assert!(app.edits.can_undo(&copy, TargetMode::Copy));
    let restored = receive(
        &mut app,
        restore_with_check(&current, &undo, offline_check).unwrap(),
    );
    assert_eq!(fs::read(&copy).unwrap(), expected);
    assert!(app.edits.undo.is_none());
    assert_eq!(citations(&restored).len(), 1);
    assert_eq!(crate::job::version(input).unwrap(), initial.version);
    assert_eq!(fs::read_dir(input.parent().unwrap()).unwrap().count(), 2);
}

fn cancel_undo(doc: &Arc<CheckedDocument>, undo: Arc<Undo>) {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::configure_fonts(&ctx));
    let mut session = Session {
        undo: Some(undo),
        confirm_undo: true,
        ..Default::default()
    };
    let mut draw = |events| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(920., 700.),
            )),
            events,
            ..Default::default()
        };
        test_frame::pass(ctx.clone(), input, |ctx| session.show_undo(ctx, doc))
    };
    draw(vec![]);
    let shown = draw(vec![]);
    for expected in [
        "确认撤销",
        "将修改原稿，并保留撤销前的备份。",
        &doc.input.display().to_string(),
    ] {
        assert!(
            shown.shapes.iter().any(
                |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.job.text.contains(expected))
            ),
            "{expected}"
        );
    }
    draw(vec![egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    assert!(!session.modal() && !session.busy());
    assert!(session.can_undo(&doc.input, TargetMode::Original));
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
    assert_eq!(
        fs::read_dir(doc.input.parent().unwrap()).unwrap().count(),
        2
    );
}

#[test]
fn batch_details_keep_preview_numbers_for_overlap_and_save_failure() {
    let doc = mixed_batch();
    let target = copy_path(&doc.input);
    let mut p = Preview::batch(target.clone(), TargetMode::Copy, &doc).unwrap();
    // 模拟执行时出现重叠，剩余两处通过校验，但在最终保存时遇到文件占用。
    p.edits[1].span = p.edits[0].span;
    let result = apply_with_check(&doc, p, |_, _| anyhow::bail!("模拟占用")).unwrap();
    let report = result.report;
    assert!(result.undo.is_none() && report.changed.is_empty());
    assert_eq!((report.skipped.len(), report.failed.len()), (3, 2));
    for n in [1, 2] {
        assert!(
            report
                .skipped
                .iter()
                .any(|s| s.starts_with(&format!("第 {n} 处　")) && s.contains("重叠")),
            "{:?}",
            report.skipped
        );
    }
    for (item, n) in report.failed.iter().zip([3, 4]) {
        assert!(item.starts_with(&format!("第 {n} 处　")) && item.contains("模拟占用"));
    }
    assert!(report
        .skipped
        .iter()
        .any(|s| s.starts_with("第 5 处　") && s.contains("未勾选")));
    assert!(!target.exists());
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
}

#[test]
fn stop_before_backup_on_word_refusal_or_external_change_since_previous_write() {
    let doc = mixed_batch();
    let file = &doc.input;
    let before = fs::read(file).unwrap();
    let preview = || Preview::batch(file.clone(), TargetMode::Original, &doc).unwrap();
    let fail = |_: &CheckedDocument, path: &Path| -> Result<()> {
        assert_eq!(path, file);
        anyhow::bail!("模拟 Word 占用")
    };
    let refused = apply_with_check(&doc, preview(), fail).unwrap();
    assert!(refused.undo.is_none() && refused.report.changed.is_empty());
    assert_eq!(refused.report.failed.len(), preview().count());
    assert!(refused
        .report
        .failed
        .iter()
        .all(|s| s.contains("模拟 Word 占用")));
    assert_eq!(fs::read(file).unwrap(), before);
    assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
    let saved = apply_with_check(&doc, preview(), offline_check).unwrap();
    let backup = saved.report.backup.unwrap();
    let undo = Arc::new(saved.undo.unwrap());
    let fresh = Arc::new(checked_with(file, "经济研究"));
    cancel_undo(&fresh, undo.clone());
    assert!(restore_with_check(&fresh, &undo, fail).is_err());
    assert_eq!(fs::read(file).unwrap(), undo.after);
    // 在独立测试目录中以另一份可正常核查的虚构稿模拟外部编辑。
    let other = field_doc();
    let external = fs::read(other.input).unwrap();
    fs::write(file, &external).unwrap();
    let reopened = checked_with(file, "经济研究");
    assert!(restore_with_check(&reopened, &undo, offline_check).is_err());
    assert_eq!(fs::read(file).unwrap(), external);
    assert_eq!(fs::read(backup).unwrap(), before);
    assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 2);
}
