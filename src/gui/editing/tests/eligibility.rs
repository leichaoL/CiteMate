//! 复核页使用的建议、单条和批量预览必须指向同一次核查的同一位置。
use super::*;

#[test]
fn single_and_batch_preserve_the_same_text_style_location_and_approval() {
    let doc = Arc::new(mixed_batch());
    let target = copy_path(&doc.input);
    let batch = Preview::batch(target.clone(), TargetMode::Copy, &doc).unwrap();
    assert_eq!(batch.selected, [true, true, true, true, false]);
    assert_ne!(batch.edits[0].span, batch.edits[1].span);
    let items = [
        citation_item(&doc, 0),
        citation_item(&doc, 1),
        Item::Reference(1),
        Item::Reference(3),
        Item::Reference(2),
    ];
    for (index, item) in items.into_iter().enumerate() {
        let single = request_one(&doc, item).preview.unwrap();
        assert_eq!(single.target, target);
        assert_eq!(single.selected, [batch.selected[index]]);
        let edit = &single.edits[0];
        let group = &batch.edits[index];
        assert_eq!(edit.story, group.story);
        assert_eq!(edit.paragraph_id, group.paragraph_id);
        assert_eq!(edit.block_index, group.block_index);
        assert_eq!(edit.span, group.span);
        assert_eq!(edit.review, group.review);
        assert_eq!(edit.original, group.original);
        let expected = match item {
            Item::Citation(row) => {
                let citation = &doc.result.citations[index];
                let (start, end) = citation.span.unwrap();
                assert_eq!(edit.span, citation.span);
                assert_eq!(edit.original, citation.paragraph.text[start..end]);
                assert_eq!(
                    edit.suggested.text,
                    doc.result.rows[row].citation_suggestion.as_deref().unwrap()
                );
                assert!(edit.suggested.italics.is_empty() && edit.suggested.bold.is_empty());
                &edit.suggested
            }
            Item::Reference(id) => {
                let record = &doc.result.bibliography[id - 1];
                assert_eq!(edit.original, record.raw);
                record.suggestion.as_ref().unwrap().as_ref().unwrap()
            }
        };
        for entry in [&edit.suggested, &group.suggested] {
            assert_eq!(entry.text, expected.text);
            assert_eq!(entry.italics, expected.italics);
            assert_eq!(entry.bold, expected.bold);
            assert_eq!(entry.automatic_label, expected.automatic_label);
        }
        if !batch.selected[index] {
            assert!(edit.review.iter().any(|r| r.contains("10.1234/test")));
            assert!(single.chosen().edits.is_empty());
        }
    }
    assert!(!target.exists());
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
}

#[test]
fn journal_layout_warning_alone_does_not_allow_rewriting_the_same_text() {
    let body = crate::gui::test_frame::journal_entry("0", true);
    let input = crate::gui::test_frame::manuscript(&body);
    let mut doc = checked_with(&input, "the-quarterly-journal-of-economics");
    assert!(doc
        .result
        .rows
        .iter()
        .any(|row| row.format_rules() == [citemate::FormatRule::ItalicJournal]));
    let record = &mut doc.result.bibliography[0];
    let name = record.raw.find("Journal of Examples").unwrap();
    record.suggestion = Some(Ok(citemate::FormattedReference {
        text: record.raw.clone(),
        italics: std::iter::once(name..name + "Journal of Examples".len()).collect(),
        ..Default::default()
    }));
    assert_eq!(
        Item::Reference(1).edit(&doc.result).unwrap_err(),
        "原文与建议写法相同。"
    );
    let target = copy_path(&input);
    let batch = Preview::batch(target.clone(), TargetMode::Copy, &doc).unwrap();
    assert!(batch.edits.is_empty());
    assert!(!target.exists());
    assert_eq!(crate::job::version(&input).unwrap(), doc.version);
}

#[test]
fn uncited_reference_is_single_only_and_missing_required_doi_stays_blocked() {
    let doc = Arc::new(batch_doc(concat!(
        "<w:p><w:r><w:t>见（林远, 2022）。</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>参考文献</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>林远. 市场研究[J]. 示例学报, 2022, 16(1):23-30.</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>李明. 价格研究[J]. 示例学报, 2020, 12(2):31-39.</w:t></w:r></w:p>",
    )));
    let target = copy_path(&doc.input);
    assert!(doc.result.references[1].used_by.is_empty());
    let single = request_one(&doc, Item::Reference(2)).preview.unwrap();
    let unused = &single.edits[0];
    assert_eq!(unused.original, doc.result.bibliography[1].raw);
    let batch = Preview::batch(target.clone(), TargetMode::Copy, &doc).unwrap();
    assert!(batch.edits.iter().all(|e| e.original != unused.original));
    assert!(batch
        .skipped
        .iter()
        .any(|(_, reason)| reason.contains("文末第 2 条")
            && reason.contains("没有确定对应的正文引文")));

    let apa = Arc::new(checked_with(&doc.input, "apa"));
    for record in &apa.result.bibliography {
        assert!(record.missing_required_doi());
        let session = request_one(&apa, Item::Reference(record.id));
        assert!(session.preview.is_none());
        assert!(session.notice.unwrap().contains("DOI"));
    }
    let batch = Preview::batch(target.clone(), TargetMode::Copy, &apa).unwrap();
    assert!(batch.edits.iter().all(|e| e.span.is_some()));
    assert_eq!(
        batch
            .skipped
            .iter()
            .filter(|(scope, s)| *scope == Scope::References && s.contains("要求 DOI"))
            .count(),
        2
    );
    assert!(!target.exists());
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
}

#[test]
fn document_protection_blocks_both_targets_even_after_a_preview() {
    use std::io::Write;
    let old = mixed_batch();
    let input = &old.input;
    let mut pending = [
        (copy_path(input), TargetMode::Copy),
        (input.clone(), TargetMode::Original),
    ]
    .map(|(path, mode)| Preview::batch(path, mode, &old).unwrap());
    let single = Preview::single(
        copy_path(input),
        TargetMode::Copy,
        &old,
        pending[0].edits[0].clone(),
    )
    .unwrap();
    let file = fs::File::options()
        .read(true)
        .write(true)
        .open(input)
        .unwrap();
    let mut zip = zip::ZipWriter::new_append(file).unwrap();
    zip.start_file(
        "word/settings.xml",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(br#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:documentProtection w:edit="readOnly" w:enforcement="1"/></w:settings>"#).unwrap();
    zip.finish().unwrap();

    let fresh = checked_with(input, "经济研究");
    assert_eq!(fresh.result.stats().matched, 4);
    let stale = apply_with_check(&old, single, |_, _| panic!("旧预览不得进入写入")).unwrap();
    assert!(stale.report.failed[0].contains("重新核查"));
    for p in &mut pending {
        assert_eq!(p.edits.len(), 5);
        for edit in &p.edits {
            let Err(err) = Preview::single(p.target.clone(), p.mode, &fresh, edit.clone()) else {
                panic!("受限稿进入了单条确认");
            };
            assert!(err.to_string().contains("限制编辑"));
        }
        let blocked = Preview::batch(p.target.clone(), p.mode, &fresh).unwrap();
        assert!(blocked.edits.is_empty() && blocked.selected.is_empty());
        assert_eq!(
            blocked
                .skipped
                .iter()
                .filter(|(_, msg)| msg.contains("限制编辑"))
                .count(),
            5
        );
        p.selected.fill(true);
    }
    // 即使把旧勾选连同新版本一并交给保存入口，仍须在调用 Word、备份或写入前拦截。
    for p in pending {
        let done = apply_with_check(&fresh, p, |_, _| panic!("受限稿不得进入写入")).unwrap();
        assert!(done.report.changed.is_empty() && done.report.failed.is_empty());
        assert_eq!(
            done.report
                .skipped
                .iter()
                .filter(|msg| msg.contains("限制编辑"))
                .count(),
            5
        );
        assert!(done.report.backup.is_none() && done.undo.is_none());
        assert_eq!(crate::job::version(input).unwrap(), fresh.version);
        assert_eq!(fs::read_dir(input.parent().unwrap()).unwrap().count(), 1);
    }
}

#[test]
fn internal_xml_markers_block_single_and_batch_preview_before_creating_files() {
    let doc = batch_doc(concat!(
        "<w:p><w:r><w:t>见（林远, 2022）<?pin x?>。</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>参考文献</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>林远. 市场研究[J]. 示例学报, 2022, 16(1):23-30.</w:t></w:r></w:p>"
    ));
    let input = &doc.input;
    let edit = citation_item(&doc, 0).edit(&doc.result).unwrap();
    for (target, mode) in [
        (copy_path(input), TargetMode::Copy),
        (input.clone(), TargetMode::Original),
    ] {
        let Err(blocked) = Preview::single(target.clone(), mode, &doc, edit.clone()) else {
            panic!("含 XML 标记的文字不应进入确认");
        };
        let reason = blocked.to_string();
        assert!(reason.contains("XML"));
        let batch = Preview::batch(target, mode, &doc).unwrap();
        assert!(batch.skipped.iter().any(|(_, msg)| msg.contains(&reason)));
        assert!(!batch
            .edits
            .iter()
            .any(|item| item.original == edit.original));
        assert_eq!(crate::job::version(input).unwrap(), doc.version);
        assert_eq!(fs::read_dir(input.parent().unwrap()).unwrap().count(), 1);
    }
}
