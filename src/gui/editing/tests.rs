mod cancel;
mod commit;
mod eligibility;
mod version;

use super::*;
use citemate::check_document;
use std::fs;

impl Session {
    pub(in crate::gui) fn set_test_undo(&mut self, path: PathBuf) {
        // 仅给内存窗口提供撤销入口，空快照不会与虚构 DOCX 相符。
        self.undo = Some(Arc::new(Undo {
            path,
            before: vec![],
            after: vec![],
            mode: TargetMode::Original,
        }));
    }

    pub(in crate::gui) fn set_test_report(&mut self) {
        let report = Report::default();
        self.notice = Some(report.summary());
        self.report = Some(report);
    }
}

#[test]
fn only_plain_edits_are_preselected_and_unknown_text_never_reaches_the_writer() {
    let body = [
        "文中（李明, 2022；黄英，2018）。",
        "参考文献",
        "李明. 市场研究[J]. 示例学报, 2022, 16(1):23-30. DOI:10.1234/test.",
        "黄英. 市场份额[M]. 北京: 示例出版社, 2018. 【保留手工备注】",
    ]
    .map(|s| format!("<w:p><w:r><w:t>{s}</w:t></w:r></w:p>"))
    .concat();
    let doc = batch_doc(&body);
    let input = doc.input.clone();
    let bytes = fs::read(&input).unwrap();
    let result = &doc.result;
    let batch = || Preview::batch(copy_path(&input), TargetMode::Copy, &doc).unwrap();
    let p = batch();
    assert_eq!(p.selected, [true, false]);
    assert!(p.skipped.iter().any(|(_, s)| s.contains("保留手工备注")));
    let one = Preview::single(
        copy_path(&input),
        TargetMode::Copy,
        &doc,
        p.edits[1].clone(),
    )
    .unwrap();
    assert_eq!(one.count(), 0);
    assert!(one.edits[0]
        .review
        .iter()
        .any(|s| s.contains("10.1234/test")));
    for consent in [false, true] {
        let mut p = batch();
        p.selected[1] = consent;
        let edits = p.chosen().edits;
        let revised = replace_docx(&bytes, doc.options.revision_view, &edits).unwrap();
        assert!(revised.outcomes.iter().all(Result::is_ok));
        let copy = copy_path(&input);
        fs::write(&copy, revised.bytes).unwrap();
        let after = check_document(&copy, &doc.options).unwrap();
        assert_eq!(after.bibliography[0].raw.contains("10.1234/test"), !consent);
        assert_eq!(after.bibliography[1].raw, result.bibliography[1].raw);
        assert_eq!(after.stats().matched, 2);
    }
    assert_eq!(fs::read(input).unwrap(), bytes);
}

fn checked(path: &Path) -> CheckedDocument {
    checked_with(path, "管理世界")
}

fn batch_doc(body: &str) -> CheckedDocument {
    checked_with(&crate::gui::test_frame::manuscript(body), "经济研究")
}

fn checked_with(path: &Path, style: &str) -> CheckedDocument {
    let options = CheckOptions {
        csl: CslMode::parse(style).unwrap(),
        format_references: true,
        ..Default::default()
    };
    CheckedDocument {
        input: path.to_owned(),
        version: crate::job::version(path).unwrap(),
        result: check_document(path, &options).unwrap(),
        options,
    }
}

fn field_doc() -> CheckedDocument {
    batch_doc(concat!(
        r#"<w:p><w:r><w:t>见（林远, 2022）。</w:t></w:r><w:fldSimple w:instr="REF Test"><w:r><w:t>又见（林远, 2022）。</w:t></w:r></w:fldSimple></w:p>"#,
        "<w:p><w:r><w:t>See (Marlow, 2019) and (Jones, 2021).</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>参考文献</w:t></w:r></w:p>",
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText>ADDIN Mendeley Bibliography</w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        "<w:r><w:t>Marlow, J. (2019). Market Trends. Example Review, 8(2), 12-16.</w:t></w:r></w:p>",
        r#"<w:p><w:r><w:t>林远. 市场研究[J]. 示例学报, 2022, 16(1):23-30. DOI:10.1234/test.</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
        "<w:p><w:r><w:t>Jones, M. (2021). Market Shifts. Example Review, 9(2), 17-21.</w:t></w:r></w:p>"
    ))
}

fn request_one(doc: &Arc<CheckedDocument>, item: Item) -> Session {
    let ctx = egui::Context::default();
    let mut app = ReferenceCheckerApp {
        session: DocumentSession {
            screen: AppScreen::Results,
            result: Some(ResultPage::new(Arc::clone(doc))),
            path: doc.input.display().to_string(),
            ..Default::default()
        },
        target_mode: TargetMode::Copy,
        ..Default::default()
    };
    app.edits.preview_one(&ctx, app.target_mode, doc, item);
    let start = std::time::Instant::now();
    loop {
        let _ = test_frame::pass(ctx.clone(), Default::default(), |ctx| app.edit_dialog(ctx));
        if app.edits.preparing.is_none() {
            return app.edits;
        }
        assert!(start.elapsed() < std::time::Duration::from_secs(30));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn citation_item(doc: &CheckedDocument, index: usize) -> Item {
    let id = doc.result.citations[index].citation_id;
    let row = doc
        .result
        .rows
        .iter()
        .position(|r| r.engine_kind() == Some(AuditKind::CslCitation) && r.citation_id == Some(id))
        .unwrap();
    Item::Citation(row)
}

#[test]
fn single_preview_checks_the_exact_occurrence_and_protected_bibliography_before_confirmation() {
    let doc = Arc::new(field_doc());
    let before = fs::read(&doc.input).unwrap();
    let plain = citation_item(&doc, 0);
    let field = citation_item(&doc, 1);
    let a = plain.edit(&doc.result).unwrap();
    let b = field.edit(&doc.result).unwrap();
    assert_eq!(a.original, b.original);
    assert_ne!(a.span, b.span);
    let allowed = request_one(&doc, plain).preview.unwrap();
    assert_eq!(allowed.edits[0].span, a.span);
    assert_eq!(allowed.selected, [true]);
    for item in [field, Item::Reference(1), Item::Reference(2)] {
        let edit = item.edit(&doc.result).unwrap();
        let attempted = replace_docx(&before, doc.options.revision_view, &[edit]).unwrap();
        let reason = attempted.outcomes[0].as_ref().unwrap_err();
        assert!(reason.contains("Word 域"));
        assert_eq!(attempted.bytes, before);
        let session = request_one(&doc, item);
        assert!(session.preview.is_none(), "受保护的 {item:?} 进入了确认框");
        assert!(session.notice.unwrap().contains(reason));
    }
    assert_eq!(fs::read(&doc.input).unwrap(), before);
    assert_eq!(
        fs::read_dir(doc.input.parent().unwrap()).unwrap().count(),
        1
    );
}

#[test]
fn single_preview_refuses_a_stale_document() {
    let mut doc = mixed_batch();
    let first = citation_item(&doc, 0);
    doc.version.len += 1;
    let doc = Arc::new(doc);
    let session = request_one(&doc, first);
    assert!(session.preview.is_none(), "过期文稿进入了确认框");
    assert!(session.notice.unwrap().contains("重新核查"));
    assert_eq!(
        fs::read_dir(doc.input.parent().unwrap()).unwrap().count(),
        1
    );
}

#[test]
fn batch_preflight_protects_fields_before_default_and_manual_choices() {
    let doc = field_doc();
    assert_eq!(doc.result.stats().matched, 4);
    assert!(
        Replacement::reference(&doc.result, &doc.result.bibliography[0])
            .unwrap()
            .review
            .is_empty()
    );
    assert!(
        !Replacement::reference(&doc.result, &doc.result.bibliography[1])
            .unwrap()
            .review
            .is_empty()
    );
    let before = fs::read(&doc.input).unwrap();
    let target = copy_path(&doc.input);
    let p = Preview::batch(target.clone(), TargetMode::Copy, &doc).unwrap();
    assert_eq!(
        p.skipped
            .iter()
            .filter(|(_, s)| s.contains("Word 域"))
            .count(),
        3,
        "{:?}",
        p.skipped
    );
    assert!(p.edits.iter().all(|e| e.review.is_empty()));
    let blocked = p
        .skipped
        .iter()
        .filter(|(kind, _)| *kind == Scope::References)
        .map(|(_, reason)| reason.split('　').next().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(blocked, ["文末第 1 条", "文末第 2 条"]);
    assert_eq!(p.edits.iter().filter(|e| e.span.is_none()).count(), 1);
    let edits = p.chosen().edits;
    assert!(edits
        .iter()
        .any(|e| e.original.contains("Jones") && e.span.is_none()));
    assert_eq!(
        edits.iter().filter(|e| e.original.contains("林远")).count(),
        1
    );
    let result = replace_docx(&before, doc.options.revision_view, &edits).unwrap();
    assert!(result.outcomes.iter().all(Result::is_ok));
    assert_eq!(fs::read(&doc.input).unwrap(), before);
    assert!(!target.exists());
}

fn mixed_batch() -> CheckedDocument {
    let body = [
        "见（林远, 2022）。又见（林远, 2022）。",
        "See (Marlow, 2019) and (Jones, 2021).",
        "参考文献",
        "Marlow, J. (2019). Market Trends. Example Review, 8(2), 12-16.",
        "林远. 市场研究[J]. 示例学报, 2022, 16(1):23-30. DOI:10.1234/test.",
        "Jones, M. (2021). Market Shifts. Example Review, 9(2), 17-21.",
    ]
    .map(|s| format!("<w:p><w:r><w:t>{s}</w:t></w:r></w:p>"))
    .concat();
    batch_doc(&body)
}

#[test]
fn display_only_and_non_csl_rows_cannot_supply_a_citation_edit() {
    let mut doc = mixed_batch();
    let before = fs::read(&doc.input).unwrap();
    let target = copy_path(&doc.input);
    let index = doc
        .result
        .rows
        .iter()
        .position(|r| {
            r.engine_kind() == Some(AuditKind::CslCitation) && r.citation_suggestion.is_some()
        })
        .unwrap();
    let item = Item::Citation(index);
    let genuine = item.edit(&doc.result).unwrap();
    let matched = doc
        .result
        .rows
        .iter()
        .find(|r| r.engine_kind() == Some(AuditKind::Citation(CitationStatus::Matched)))
        .unwrap()
        .facts
        .clone();
    let in_batch = |doc: &CheckedDocument| {
        let preview = Preview::batch(target.clone(), TargetMode::Copy, doc).unwrap();
        preview
            .edits
            .iter()
            .any(|edit| edit.block_index == genuine.block_index && edit.span == genuine.span)
    };
    let original = doc.result.rows[index].clone();
    assert!(in_batch(&doc));
    for facts in [None, matched] {
        doc.result.rows[index].facts = facts;
        assert_eq!(doc.result.rows[index].status, "CSL 格式");
        assert!(item
            .edit(&doc.result)
            .unwrap_err()
            .contains("与核查位置不一致"));
        assert!(!in_batch(&doc));
    }
    doc.result.rows[index] = original;
    doc.result.rows[index].status = "新标签".into();
    doc.result.rows[index].message.clear();
    assert_eq!(
        item.edit(&doc.result).unwrap().suggested.text,
        genuine.suggested.text
    );
    assert!(in_batch(&doc));
    assert!(!target.exists());
    assert_eq!(fs::read(&doc.input).unwrap(), before);
}

#[test]
fn batch_inversion_changes_only_the_visible_plain_items_for_every_subset() {
    let doc = mixed_batch();
    let mut p = Preview::batch(copy_path(&doc.input), TargetMode::Copy, &doc).unwrap();
    assert_eq!(
        p.edits
            .iter()
            .filter(|e| e.span.is_none() && e.review.is_empty())
            .count(),
        2
    );
    assert!(p.edits.iter().filter(|e| e.span.is_some()).count() >= 2);
    assert_eq!(p.edits.len() - p.count(), 1);
    for mask in 0..(1usize << p.edits.len()) {
        let before: Vec<_> = (0..p.edits.len()).map(|i| mask & (1 << i) != 0).collect();
        for scope in [Scope::All, Scope::Citations, Scope::References] {
            p.scope = scope;
            p.selected.clone_from(&before);
            let visible = |e: &Replacement| match scope {
                Scope::All => true,
                Scope::Citations => e.span.is_some(),
                Scope::References => e.span.is_none(),
            };
            let hidden = p
                .edits
                .iter()
                .enumerate()
                .filter(|(i, e)| before[*i] && !visible(e))
                .count();
            p.invert_plain();
            assert_eq!(p.hidden_count(), hidden);
            for (i, e) in p.edits.iter().enumerate() {
                assert_eq!(
                    p.selected[i],
                    before[i] ^ (visible(e) && e.review.is_empty())
                );
            }
            p.invert_plain();
            assert_eq!(p.selected, before);
        }
    }
}

#[test]
fn batch_selection_writes_exactly_the_chosen_locations() {
    // 引文解析会归一化全角标点，直接核对副本里的 Word 文字。
    fn text(bytes: &[u8]) -> String {
        use std::io::{Cursor, Read};
        let mut doc = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut xml = String::new();
        doc.by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        roxmltree::Document::parse(&xml)
            .unwrap()
            .descendants()
            .filter(|n| n.has_tag_name("t"))
            .filter_map(|n| n.text())
            .collect()
    }

    let doc = mixed_batch();
    let before = fs::read(&doc.input).unwrap();
    let batch = || Preview::batch(copy_path(&doc.input), TargetMode::Copy, &doc).unwrap();
    let mut hidden = batch();
    hidden.scope = Scope::References;
    let blocked_target = hidden.target.clone();
    assert!(apply_with_check(&doc, hidden, |_, _| panic!("有隐藏选择时不能进入保存环节")).is_err());
    assert!(!blocked_target.exists());

    for scope in [Scope::Citations, Scope::References] {
        let mut preview = batch();
        preview.scope = scope;
        preview.invert_plain();
        assert_eq!(preview.hidden_count(), preview.count());
        preview.scope = Scope::All;
        let target = preview.target.clone();
        let edits = preview.chosen().edits;
        assert!(!edits.is_empty());
        assert!(edits
            .iter()
            .all(|e| Scope::of(e) != scope && e.review.is_empty()));
        let written = replace_docx(&before, doc.options.revision_view, &edits).unwrap();
        assert!(written.outcomes.iter().all(Result::is_ok));
        let mut expected = text(&before);
        for edit in &edits {
            assert!(expected.contains(&edit.original));
            expected = expected.replacen(&edit.original, &edit.suggested.text, 1);
        }
        assert_eq!(text(&written.bytes), expected);
        fs::write(&target, written.bytes).unwrap();
        let after = check_document(&target, &doc.options).unwrap();
        assert_eq!(after.stats().matched, 4);
        assert_eq!(after.citations.len(), 4);
        assert_eq!(after.bibliography.len(), 3);
        assert!(after.bibliography[1].raw.contains("10.1234/test"));
    }
    assert_eq!(fs::read(&doc.input).unwrap(), before);

    // 第一段的原文完全相同。只选第二处和另一条文末，明细编号必须跟着预览。
    let mut selected = batch();
    assert_eq!(selected.edits[0].original, selected.edits[1].original);
    selected.selected.fill(false);
    selected.selected[1] = true;
    selected.selected[3] = true;
    let done = apply_with_check(&doc, selected, offline_check).unwrap();
    let actual = text(&fs::read(&done.path).unwrap());
    assert!(
        actual.starts_with("见（林远, 2022）。又见（林远，2022）。"),
        "{actual}"
    );
    assert_eq!(done.report.changed.len(), 2);
    assert_eq!(done.report.skipped.len(), 3);
    for (list, numbers) in [
        (&done.report.changed, &[2, 4][..]),
        (&done.report.skipped, &[1, 3, 5][..]),
    ] {
        for (item, n) in list.iter().zip(numbers) {
            assert!(item.starts_with(&format!("第 {n} 处　")), "{item}");
        }
    }
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
}

#[test]
fn cancelling_batch_preparation_discards_a_late_preview() {
    let doc = Arc::new(mixed_batch());
    let (tx, rx) = std::sync::mpsc::channel();
    let mut session = Session {
        preparing: Some(rx),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    for close in [false, true] {
        let mut input = egui::RawInput::default();
        if close {
            input.events.push(egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            });
        }
        let _ =
            crate::gui::test_frame::pass(ctx.clone(), input, |ctx| session.show_preview(ctx, &doc));
        assert_eq!(session.modal(), !close);
    }
    let target = copy_path(&doc.input);
    assert!(tx
        .send(Preview::batch(target.clone(), TargetMode::Copy, &doc))
        .is_err());
    assert!(!target.exists() && !session.busy());
}

#[test]
fn batch_rejects_a_stale_version_before_offering_choices() {
    let mut doc = mixed_batch();
    doc.version.len += 1;
    let target = copy_path(&doc.input);
    let err = Preview::batch(target.clone(), TargetMode::Copy, &doc)
        .err()
        .unwrap();
    assert!(err.to_string().contains("重新核查"));
    assert!(!target.exists());
}

fn citations(doc: &CheckedDocument) -> Vec<Replacement> {
    doc.result
        .rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.citation_suggestion.is_some())
        .map(|(i, _)| Item::Citation(i).edit(&doc.result).unwrap())
        .collect()
}

fn undo_after_target_switch(original: &Path, copy: &Path, undo: Undo) -> Arc<Undo> {
    let (other, other_mode) = match undo.mode {
        TargetMode::Copy => (original, TargetMode::Original),
        TargetMode::Original => (copy, TargetMode::Copy),
    };
    let mut app = ReferenceCheckerApp {
        session: DocumentSession {
            path: undo.path.display().to_string(),
            ..Default::default()
        },
        target_mode: other_mode,
        edits: Session {
            original: Some(original.to_owned()),
            copy: Some(copy.to_owned()),
            undo: Some(Arc::new(undo)),
            ..Default::default()
        },
        ..Default::default()
    };
    app.close_preferences();
    assert_eq!(Path::new(&app.session.path), other);
    assert!(!app.edits.can_undo(other, other_mode));
    let saved = app.edits.undo.as_ref().unwrap().clone();
    assert!(restore_with_check(&checked(other), &saved, |_, _| panic!(
        "目标不符时不能进入撤销保存环节"
    ))
    .is_err());
    app.target_mode = saved.mode;
    app.close_preferences();
    assert!(app
        .edits
        .can_undo(Path::new(&app.session.path), app.target_mode));
    saved
}

#[test]
#[ignore = "由 scripts/verify-replacement.ps1 用新建虚构稿运行"]
fn word_fixture() {
    let input = PathBuf::from(std::env::var_os("WRC_EDIT_TEST").unwrap());
    replacement_sequence(input, apply, restore);
}

#[test]
fn replacement_and_undo_preserve_the_actual_file_at_each_step() {
    let input = test_frame::manuscript(concat!(
        "<w:p><w:r><w:t>研究（林远和周宁, 2024；李明，2022）。此外（林远与周宁, 2024）也有讨论。</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>参考文献</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>林远、周宁，2024：《甲》，《示例学报》第2期。</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>李明，2022：《乙》，《示例学报》第3期。</w:t></w:r></w:p>",
    ));
    replacement_sequence(
        input,
        |doc, preview| apply_with_check(doc, preview, offline_check),
        |doc, undo| restore_with_check(doc, undo, offline_check),
    );
}

// 内存测试不连接桌面 Word，文件版本、XML、备份和撤销仍走正式流程。
fn offline_check(doc: &CheckedDocument, target: &Path) -> Result<()> {
    assert_eq!(doc.input.parent(), target.parent());
    assert_eq!(crate::job::version(&doc.input)?, doc.version);
    Ok(())
}

fn replacement_sequence(
    input: PathBuf,
    apply: fn(&CheckedDocument, Preview) -> Result<Done>,
    restore: fn(&CheckedDocument, &Undo) -> Result<Done>,
) {
    let original = checked(&input);
    let target = copy_path(&input);
    let changes = citations(&original);
    assert_eq!(changes.len(), 2);
    let first = apply(
        &original,
        Preview::single(
            target.clone(),
            TargetMode::Copy,
            &original,
            changes[0].clone(),
        )
        .unwrap(),
    )
    .unwrap();
    let middle = checked(&first.path);
    let remaining = citations(&middle);
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].original, changes[1].original);
    let second = apply(
        &middle,
        Preview::single(
            target.clone(),
            TargetMode::Copy,
            &middle,
            remaining[0].clone(),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(citations(&checked(&target)).is_empty());
    let last = undo_after_target_switch(&input, &target, second.undo.unwrap());
    restore(&checked(&target), &last).unwrap();
    assert_eq!(fs::read(&target).unwrap(), first.undo.unwrap().after);
    let restored = checked(&target);
    assert_eq!(citations(&restored).len(), 1);
    apply(
        &restored,
        Preview::single(
            target.clone(),
            TargetMode::Copy,
            &restored,
            remaining[0].clone(),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(citations(&checked(&target)).is_empty());
    assert_ne!(target, copy_path(&input));
    let batch_target = input.with_file_name("批量验证.docx");
    let batch = Preview::batch(batch_target.clone(), TargetMode::Copy, &original).unwrap();
    assert_eq!(batch.count(), 2);
    let updated = apply(&original, batch).unwrap();
    assert_eq!(updated.report.changed.len(), 2);
    assert!(updated.report.failed.is_empty());
    assert!(updated.report.backup.is_none());
    let corrected = checked(&target);
    assert_eq!(
        checked(&batch_target).result.citations[0].paragraph.text,
        corrected.result.citations[0].paragraph.text
    );
    let before = fs::read(&input).unwrap();
    restore(&checked(&batch_target), updated.undo.as_ref().unwrap()).unwrap();
    assert_eq!(fs::read(&batch_target).unwrap(), before);
    let partial = input.with_file_name("勾选验证.docx");
    let mut preview = Preview::batch(partial.clone(), TargetMode::Copy, &original).unwrap();
    preview.selected[0] = false;
    let selected = apply(&original, preview).unwrap();
    assert_eq!(selected.report.changed.len(), 1);
    assert!(selected.report.skipped.iter().any(|s| s.contains("未勾选")));
    assert_eq!(
        citations(&checked(&partial))[0].original,
        changes[0].original
    );

    // 仅在本次验证目录新建独立的虚构原稿，按单条、撤销、批量顺序执行。
    use std::io::Write;
    let sample = input.with_file_name("原稿模式验证.docx");
    fs::File::create_new(&sample)
        .unwrap()
        .write_all(&before)
        .unwrap();
    let cancelled = Arc::new(checked(&sample));
    let mut session = Session {
        preview: Some(Preview::batch(sample.clone(), TargetMode::Original, &cancelled).unwrap()),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    for close in [false, true] {
        let mut raw = egui::RawInput::default();
        if close {
            raw.events.push(egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            });
        }
        let _ = crate::gui::test_frame::pass(ctx.clone(), raw, |ctx| {
            session.show_preview(ctx, &cancelled)
        });
    }
    assert!(!session.modal() && !session.busy());
    assert_eq!(fs::read(&sample).unwrap(), before);
    let initial = checked(&sample);
    let single = Preview::single(
        sample.clone(),
        TargetMode::Original,
        &initial,
        changes[0].clone(),
    )
    .unwrap();
    let first = apply(&initial, single).unwrap();
    assert_eq!(fs::read(first.report.backup.unwrap()).unwrap(), before);
    assert_eq!(citations(&checked(&sample)).len(), 1);
    let last = undo_after_target_switch(&sample, &target, first.undo.unwrap());
    let undo = restore(&checked(&sample), &last).unwrap();
    let preserved = undo.report.backup.unwrap();
    assert!(
        regex::Regex::new(r"\.修改前备份-[0-9]{8}-[0-9]{6}-[0-9]{9}\.docx$")
            .unwrap()
            .is_match(preserved.file_name().unwrap().to_str().unwrap())
    );
    assert_eq!(fs::read(&preserved).unwrap(), last.after);
    assert_eq!(fs::read(&sample).unwrap(), before);
    let fresh = checked(&sample);
    let preview = Preview::batch(sample.clone(), TargetMode::Original, &fresh).unwrap();
    let stale = Preview::batch(sample.clone(), TargetMode::Original, &fresh).unwrap();
    let result = apply(&fresh, preview).unwrap();
    assert_eq!(result.report.changed.len(), 2);
    let backup = result.report.backup.unwrap();
    assert_ne!(preserved, backup);
    assert_eq!(fs::read(backup).unwrap(), before);
    assert_eq!(fs::read(&preserved).unwrap(), last.after);
    assert!(citations(&checked(&sample)).is_empty());
    let new_bytes = fs::read(&sample).unwrap();
    let rejected = apply(&fresh, stale).unwrap();
    assert!(rejected.undo.is_none());
    assert_eq!(rejected.report.failed.len(), 2);
    assert_eq!(fs::read(&sample).unwrap(), new_bytes);
    assert_eq!(original.version, crate::job::version(&input).unwrap());
}

#[test]
fn original_confirmations_use_warning_ink_and_keep_the_disabled_state() {
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::configure_fonts(&ctx));
    for mode in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.set_theme(mode);
        theme::apply_style(&ctx, mode);
        let p = theme::for_theme(mode);
        let ink = p.status_ink(p.error);
        let out = crate::gui::test_frame::ui(ctx.clone(), Default::default(), |ui| {
            let original = TargetMode::Original.confirm_button(ui, "确认撤销", true);
            let copy = TargetMode::Copy.confirm_button(ui, "确认替换", true);
            assert_eq!(original.rect.size(), copy.rect.size());
            for target in [TargetMode::Original, TargetMode::Copy] {
                assert!(!target.confirm_button(ui, "确认替换 0 处", false).enabled());
            }
        });
        for (label, color) in [("确认撤销", ink), ("确认替换", p.primary_text)] {
            assert!(out
                .shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Text(t)
                if t.galley.job.text == label && t.galley.job.sections[0].format.color == color)));
        }
        assert!(out
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, egui::Shape::Rect(rect)
            if rect.stroke.color == ink && rect.fill != p.primary_bg)));
    }
}

#[test]
fn switching_targets_keeps_the_two_documents_separate() {
    let original = PathBuf::from("稿件.docx");
    let copy = PathBuf::from("稿件-修订副本.docx");
    let mut app = ReferenceCheckerApp {
        session: DocumentSession {
            path: copy.display().to_string(),
            ..Default::default()
        },
        target_mode: TargetMode::Original,
        edits: Session {
            original: Some(original.clone()),
            copy: Some(copy.clone()),
            undo: Some(Arc::new(Undo {
                path: copy.clone(),
                before: vec![1],
                after: vec![2],
                mode: TargetMode::Copy,
            })),
            ..Default::default()
        },
        ..Default::default()
    };
    app.close_preferences();
    assert_eq!(Path::new(&app.session.path), original);
    assert!(!app.edits.can_undo(&original, app.target_mode));
    assert!(!app.edits.can_undo(&copy, app.target_mode));
    app.target_mode = TargetMode::Copy;
    app.close_preferences();
    assert_eq!(Path::new(&app.session.path), copy);
    assert!(app.edits.can_undo(&copy, app.target_mode));
    assert!(!app.edits.can_undo(&original, app.target_mode));
    app.set_document_path(copy.clone());
    assert!(app.edits.can_undo(&copy, app.target_mode));
    app.set_document_path("另一篇.docx".into());
    assert!(app.edits.original.is_none() && app.edits.copy.is_none());
    assert!(app.edits.undo.is_none());
}

#[test]
fn closing_settings_preserves_review_filters() {
    let mut app = ReferenceCheckerApp {
        session: DocumentSession {
            screen: AppScreen::Results,
            ..Default::default()
        },
        app_settings: true,
        ..Default::default()
    };
    app.desk.query = "测试词".into();
    app.desk.margin = true;
    let ctx = egui::Context::default();
    let _ = crate::gui::test_frame::pass(
        ctx.clone(),
        egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
            ..Default::default()
        },
        |ctx| app.shortcuts(ctx),
    );
    assert!(!app.app_settings && app.desk.margin);
    assert!(app.session.screen == AppScreen::Results);
    assert_eq!(app.desk.query, "测试词");
}

#[test]
fn preview_and_write_share_progress_and_the_report_closes_in_the_header() {
    let doc = Arc::new(mixed_batch());
    let before = fs::read(&doc.input).unwrap();
    let mut app = ReferenceCheckerApp {
        session: DocumentSession {
            screen: AppScreen::Results,
            result: Some(ResultPage::new(Arc::clone(&doc))),
            path: doc.input.display().to_string(),
            ..Default::default()
        },
        ..Default::default()
    };
    let ctx = egui::Context::default();
    ctx.set_fonts(theme::configure_fonts(&ctx));
    apply_style(&ctx, egui::Theme::Light);
    let frame = |app: &mut ReferenceCheckerApp| {
        test_frame::ui(ctx.clone(), Default::default(), |ui| {
            app.edit_bar(ui);
            app.edit_dialog(ui.ctx());
        })
    };
    let check = |out: &egui::FullOutput, label: &str| {
        assert!(out
            .shapes
            .iter()
            .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.job.text==label)));
        assert_eq!(
            out.shapes
                .iter()
                .filter(|s| matches!(&s.shape,egui::Shape::Circle(c) if c.radius==1.45))
                .count(),
            8
        );
    };
    let (_pending, rx) = std::sync::mpsc::channel();
    app.edits.preparing = Some(rx);
    frame(&mut app);
    check(&frame(&mut app), "正在核对替换位置和 Word 保护范围…");
    app.edits.preparing = None;
    let (_writing, rx) = std::sync::mpsc::channel();
    app.edits.task = Some(rx);
    check(&frame(&mut app), "正在处理文稿…");
    app.edits.task = None;
    let report = Report {
        changed: vec!["测试条目".into()],
        ..Default::default()
    };
    app.edits.notice = Some(report.summary());
    app.edits.report = Some(report);
    app.edits.show_report = true;
    frame(&mut app);
    let out = frame(&mut app);
    let center = |text: &str| {
        out.shapes
            .iter()
            .rev()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text == text => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap()
    };
    let title = center("修改明细");
    let close = center("关闭");
    assert!(close.x > title.x && (close.y - title.y).abs() < 3.);
    assert!(center("测试条目").y > close.y);
    assert_eq!(fs::read(&doc.input).unwrap(), before);
}
