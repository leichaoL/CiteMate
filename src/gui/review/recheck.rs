//! 在内存中复查同一稿件的两个版本，核对人工标记与证据的一致性。
use super::behavior::{check, check_xml};
use super::*;

#[test]
fn review_progress_follows_context_when_an_occurrence_moves_or_disappears() {
    let d1 = "农田观测；详见（陈禾，2018）。";
    let d2 = "水温记录；详见（陈禾，2018）。";
    let a = "作物样本（陈禾，2018）。";
    let b = "地形资料（陈禾，2018）。";
    let c = "温度记录（陈禾，2018）。";
    let doc = |mut lines: Vec<&str>| {
        lines.extend(["参考文献", "陈禾，2019，《虚构书目》。"]);
        check(&lines, CslMode::Off)
    };
    for (before, marked, after, expected) in [
        (vec![a, b], 0, vec![b], None),
        (vec![a, b], 1, vec![b], Some(0)),
        (vec![a, b], 1, vec![b, a], Some(0)),
        (vec![a, b], 1, vec![c, a, b], Some(2)),
        (vec![b], 0, vec![c, b], Some(1)),
        (vec![a, a], 0, vec![a], None),
        (vec![a], 0, vec![a, a], None),
        (vec![a, b, b], 1, vec![c, b, b], None),
        (vec![d1, d2], 1, vec![d2, d1], Some(0)),
        (vec![d1, d2], 1, vec![d2], Some(0)),
        (vec![d1, d2], 0, vec![d2], None),
        (vec![d2], 0, vec![d1, d2], Some(1)),
        (
            vec!["作物（陈禾，2018）。地形（陈禾，2018）。"],
            1,
            vec!["地形（陈禾，2018）。"],
            Some(0),
        ),
        (
            vec!["作物（陈禾，2018）。地形（陈禾，2018）。"],
            0,
            vec!["地形（陈禾，2018）。"],
            None,
        ),
    ] {
        let old = doc(before);
        let mut new = doc(after);
        new.input.clone_from(&old.input);
        let checked = |desk: &Desk| {
            desk.now
                .issues
                .iter()
                .enumerate()
                .filter_map(|(i, r)| r.checked.then_some(i))
                .collect::<Vec<_>>()
        };
        let mut d = Desk::default();
        d.update(&old);
        d.toggle(&[marked]);
        d.update(&new);
        let wanted: Vec<_> = expected.into_iter().collect();
        assert_eq!(checked(&d), wanted, "F5");

        let dir = tempfile::tempdir().unwrap();
        let prefs = dir.path().join("preferences.json");
        let open = |doc| {
            let mut desk = Desk::default();
            desk.update_review(doc, vec![], Some(&prefs));
            assert!(desk.progress_error.is_none());
            desk
        };
        open(&old).toggle(&[marked]);
        assert_eq!(checked(&open(&new)), wanted, "reopen");
        let raw = std::fs::read_to_string(dir.path().join("review-progress.json")).unwrap();
        assert!(!raw.contains("地形") && !raw.contains("温度") && !raw.contains("陈禾"));
    }
}

#[test]
fn recheck_position_stays_in_a_group_when_a_new_citation_precedes_its_old_members() {
    let first = "地形资料（陈禾，2018）。";
    let second = "另一处（李明，2020）。";
    let entry = "陈禾，2019，《作物》。";
    let old = check(&[first, second, "参考文献", entry], CslMode::Off);
    let mut d = Desk::default();
    d.update(&old);
    assert_eq!(d.groups[0].members, [0, 2]);
    let mut new = check(
        &["作物样本（陈禾，2018）。", first, second, "参考文献", entry],
        CslMode::Off,
    );
    new.input.clone_from(&old.input);
    d.update(&new);
    assert_eq!(d.current(), [0, 1, 3]);
}

#[test]
fn recheck_position_follows_current_and_next_visible_format_occurrence() {
    let doc = |text: &str| {
        check(
            &[
                text,
                "参考文献",
                "[1] 甲",
                "[2] 乙",
                "[3] 丙",
                "[4] 丁",
                "[5] 戊",
            ],
            CslMode::parse("gb-numeric").unwrap(),
        )
    };
    let old = doc("资料[1, 2, 3]。另见[2, 3, 4]。还有[3, 4, 5]。");
    let mut d = Desk::default();
    d.update(&old);
    d.select_tab(Tab::Format);
    assert_eq!(d.groups[0].members.len(), 3);
    d.toggle(&[0]);
    d.point = 1;
    d.query = "3".into();
    d.pending = true;
    d.update(&old);
    assert!(d.pending && d.tab == Tab::Format && d.query == "3");
    assert_eq!(d.current(), [1]);
    let mut changed = doc("新加[1, 3, 5]。资料[1, 2, 3]。还有[3, 4, 5]。");
    changed.input.clone_from(&old.input);
    d.update(&changed);
    assert!(d.pending && d.tab == Tab::Format && d.query == "3");
    assert_eq!(d.current(), [2]);
    assert!(d.now.issues[1].checked);
    d.query = "没有此词".into();
    d.update(&changed);
    assert!(d.pending && d.query == "没有此词");
    assert!(d.filtered_list(&changed.result, &d.query, false).is_empty());
}

#[test]
fn review_progress_preserves_occurrence_order_and_discards_changed_evidence() {
    let folder = tempfile::tempdir().unwrap();
    let prefs = folder.path().join("preferences.json");
    let path = folder.path().join("review-progress.json");
    let open = |doc: &CheckedDocument| {
        let mut desk = Desk::default();
        desk.update_review(doc, vec![], Some(&prefs));
        assert!(desk.progress_error.is_none());
        desk
    };
    let marks = |desk: &Desk| {
        desk.now
            .issues
            .iter()
            .map(|row| row.checked)
            .collect::<Vec<_>>()
    };
    let line = "参见（陈禾，2018）。";
    let entry = "陈禾，2019，《虚构书目》。";
    let mut doc = check(&[line, line, "参考文献", entry], CslMode::Off);
    let mut desk = open(&doc);
    assert!(!path.exists());
    assert_eq!(marks(&desk), [false, false, false]);
    desk.toggle(&[1]);
    assert_eq!(marks(&open(&doc)), [false, true, false]);
    desk.toggle(&[0, 1, 2]);
    assert_eq!(marks(&open(&doc)), [true, true, true]);
    desk.restore();
    assert_eq!(marks(&open(&doc)), [false, true, false]);
    let stored = std::fs::read_to_string(&path).unwrap();
    for private in ["陈禾", "虚构书目", doc.input.to_str().unwrap(), ".docx"] {
        assert!(!stored.contains(private));
    }
    doc.options.include_notes = !doc.options.include_notes;
    assert_eq!(marks(&open(&doc)), [false, false, false]);
    doc.options.include_notes = !doc.options.include_notes;
    let mut next = check(&["增加一段。", line, line, "参考文献", entry], CslMode::Off);
    next.input.clone_from(&doc.input);
    let mut resumed = open(&next);
    assert_eq!(marks(&resumed), [false, true, false]);
    assert!(resumed.previous.is_none() && resumed.undo.is_empty());
    let mut changed = check(
        &[line, line, "参考文献", "陈禾，2019，《不同的书》。"],
        CslMode::Off,
    );
    changed.input.clone_from(&doc.input);
    resumed.update_review(&changed, vec![], Some(&prefs));
    assert_eq!(marks(&resumed), [false, false, false]);
    // 旧问题消失后再出现，也要重新复核。
    assert_eq!(marks(&open(&doc)), [false, false, false]);
}

#[test]
fn review_progress_errors_do_not_overwrite_other_records() {
    let folder = tempfile::tempdir().unwrap();
    let prefs = folder.path().join("preferences.json");
    let path = folder.path().join("review-progress.json");
    let doc = check(
        &["陈禾（2018）。", "参考文献", "陈禾，2019，《甲》。"],
        CslMode::Off,
    );
    let open = || {
        let mut desk = Desk::default();
        desk.update_review(&doc, vec![], Some(&prefs));
        desk
    };
    let mut a = open();
    let mut b = open();
    a.toggle(&[1]);
    b.toggle(&[0]);
    assert!(b.progress_error.as_deref().unwrap().contains("重启"));
    let stored = open();
    assert!(!stored.now.issues[0].checked && stored.now.issues[1].checked);
    let lock = std::fs::File::open(path.with_extension("lock")).unwrap();
    lock.lock_shared().unwrap();
    a.toggle(&[0]);
    assert!(a.progress_error.is_some() && a.now.issues[0].checked);
    assert!(!open().now.issues[0].checked);
    drop(lock);
    a.save_progress();
    assert!(a.progress_error.is_none() && open().now.issues[0].checked);
    std::fs::write(&path, b"damaged").unwrap();
    let mut desk = open();
    assert!(desk.progress_error.is_some());
    desk.toggle(&[0]);
    assert!(desk.now.issues[0].checked);
    assert_eq!(std::fs::read(&path).unwrap(), b"damaged");
}

fn recheck(old: &CheckedDocument, mut next: CheckedDocument) -> Desk {
    let mut desk = Desk::default();
    desk.update(old);
    desk.toggle(&(0..desk.now.issues.len()).collect::<Vec<_>>());
    // 用两个独立虚构稿模拟同一路径的前后版本，保留磁盘上两份输入。
    next.input.clone_from(&old.input);
    desk.update(&next);
    assert!(desk.undo.is_empty());
    desk
}

#[test]
fn entry_ids_and_display_edits_do_not_reset_confirmation() {
    let doc = check(
        &["参见（陈禾，2018）。", "参考文献", "陈禾，2019，《甲》。"],
        CslMode::Off,
    );
    let mut next = check(
        &[
            "增加一段。",
            "参见（陈禾，2018）。",
            "参考文献",
            "叶舟，2015，《乙》。",
            "陈禾，2019，《甲》。",
        ],
        CslMode::Off,
    );
    assert_eq!(doc.result.citations[0].candidate_reference_ids, [1]);
    assert_eq!(next.result.citations[0].candidate_reference_ids, [2]);
    for row in &mut next.result.rows {
        row.status = "调整后的名称".into();
        row.message = "更新说明".into();
        row.candidates.clear();
    }
    let desk = recheck(&doc, next);
    assert_eq!(desk.unchanged, [true, false, true]);
    assert!(desk.resolved.is_empty());
    assert_eq!(
        desk.now
            .issues
            .iter()
            .map(|i| i.checked)
            .collect::<Vec<_>>(),
        desk.unchanged
    );
}

#[test]
fn fourth_selected_candidate_changes_the_problem_even_when_the_report_column_is_identical() {
    let manuscript = |last: &str| {
        check(
            &[
                "研究（宁远等，2020）。",
                "参考文献",
                "宁远、周甲，2020，《甲》。",
                "宁远、周乙，2020，《乙》。",
                "宁远、周丙，2020，《丙》。",
                last,
            ],
            CslMode::Off,
        )
    };
    let prior = manuscript("宁远、周丁，2020，《丁》。");
    let mut next = manuscript("宁远、周丁，2020，《改过的题名》。");
    assert!(prior.result.rows[0].candidates.contains("《丁》"));
    assert!(next.result.rows[0].candidates.contains("《改过的题名》"));
    // 刻意让展示列相同，复查仍应察觉第四条入选文献的变化。
    next.result.rows[0]
        .candidates
        .clone_from(&prior.result.rows[0].candidates);
    assert_eq!(prior.result.rows[0].message, next.result.rows[0].message);
    let desk = recheck(&prior, next);
    assert_eq!(desk.unchanged, [false, true, true, true, false]);
    assert_eq!(desk.resolved, [0, 4]);
    assert!(!desk.now.issues[0].checked);
}

#[test]
fn changes_find_new_retained_and_disappeared_issues_by_their_candidate_titles() {
    let build = |body: &str, entry: &str| {
        check(
            &[body, "参考文献", "陈禾，2019，《水稻观测》。", entry],
            CslMode::Off,
        )
    };
    let old = build(
        "参见（陈禾，2018；王越，2020）。",
        "王越，2021，《低温试验》。",
    );
    let next = build(
        "参见（陈禾，2018；宋安，2022）。",
        "宋安，2023，《耕作方法》。",
    );
    let mut desk = recheck(&old, next.clone());
    desk.select_tab(Tab::Changes);
    let result = &next.result;
    assert_eq!(desk.unchanged, [true, false, true, false]);
    assert_eq!(desk.resolved, [1, 3]);
    for (title, status) in [
        ("水稻观测", "仍有"),
        ("耕作方法", "新增"),
        ("低温试验", "不再出现"),
    ] {
        let found = desk.filtered_list(result, title, true);
        assert_eq!(found.len(), 2, "{title} 应包括正文和对应条目");
        assert!(found.iter().all(|(_, label)| label.starts_with(status)));
        assert_eq!(desk.filtered_list(result, status, true), found);
        if status == "不再出现" {
            desk.selected = found[0].0;
            assert!(desk.current().is_empty());
        }
    }
    desk.pending = true;
    assert_eq!(desk.filtered_list(result, "", true).len(), 2);
    assert!(desk.filtered_list(result, "低温试验", true).is_empty());
    assert!(desk.filtered_list(result, "水稻观测", true).is_empty());
}

#[test]
fn journal_layout_recheck_preserves_the_mark_until_italic_is_corrected() {
    let manuscript = |italic: &str, split: bool| {
        let body = test_frame::journal_entry(italic, split);
        check_xml(
            &body,
            CslMode::parse("the-quarterly-journal-of-economics").unwrap(),
        )
    };
    let prior = manuscript("false", false);
    let same = recheck(&prior, manuscript("0", true));
    assert_eq!(same.unchanged, [true]);
    assert!(same.now.issues[0].checked);
    assert!(same.resolved.is_empty());
    let corrected = recheck(&prior, manuscript("1", true));
    assert_eq!(corrected.resolved, [0]);
    assert!(corrected.now.issues.is_empty());
}

#[test]
fn numeric_format_review_tracks_every_number_in_the_same_span() {
    let manuscript = |third: &str| {
        check(
            &["参见[1, 2, 3]。", "参考文献", "[1] 甲", "[2] 乙", third],
            CslMode::parse("gb-numeric").unwrap(),
        )
    };
    let prior = manuscript("[3] 丙");
    assert_eq!(prior.result.rows[0].kind(), Some(AuditKind::CslCitation));
    let same = recheck(&prior, manuscript("[3] 丙"));
    assert!(same.now.issues[0].checked);
    let changed = recheck(&prior, manuscript("[3] 丁"));
    assert!(!changed.now.issues[0].checked);
    assert!(changed.now.issues[1].checked);
    assert!(changed.now.issues[2].checked);
    assert!(!changed.now.issues[3].checked);
}

#[test]
fn classification_and_section_changes_reset_an_otherwise_identical_mark() {
    let manuscript = || {
        check(
            &["参见（陈禾，2018）。", "参考文献", "陈禾，2019，《甲》。"],
            CslMode::Off,
        )
    };
    let prior = manuscript();
    let mut changed = manuscript();
    changed.result.rows[0].section = "另一章".into();
    assert!(!recheck(&prior, changed).now.issues[0].checked);
    let mut changed = manuscript();
    changed.result.rows[0].facts = changed.result.rows[1].facts.clone();
    assert!(!recheck(&prior, changed).now.issues[0].checked);
}

#[test]
fn settings_compare_all_seven_check_options_but_ignore_suggestion_switches() {
    let check_one = || {
        check(
            &["参见（陈禾，2018）。", "参考文献", "陈禾，2019，《甲》。"],
            CslMode::Off,
        )
    };
    let prior = check_one();
    let mut next = check_one();
    next.options.format_references = true;
    next.options.append_optional_doi = true;
    assert!(recheck(&prior, next).now.issues.iter().all(|r| r.checked));

    let edits: [fn(&mut CheckOptions); 7] = [
        |o| o.citation_style = CitationStyle::Numeric,
        |o| o.revision_view = RevisionView::Original,
        |o| o.numeric_delimiter = NumericDelimiter::Both,
        |o| o.include_notes = !o.include_notes,
        |o| o.reference_heading = Some("主要文献".into()),
        |o| o.reference_end_heading = Some("附件".into()),
        |o| o.csl = CslMode::Recommend,
    ];
    for edit in edits {
        let mut next = check_one();
        edit(&mut next.options);
        let desk = recheck(&prior, next);
        assert!(desk.previous.is_none());
        assert!(desk.now.issues.iter().all(|r| !r.checked));
    }
}

#[test]
fn field_review_tracks_metadata_changes_and_excludes_private_identifiers() {
    let make = |year: u16, internal: &str, marker: &str| {
        let xml = format!(
            r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r>
            <w:r><w:instrText xml:space="preserve"> ADDIN {marker}ZOTERO_ITEM CSL_CITATION {{"citationItems":[{{"uris":["{internal}"],"itemData":{{"title":"Alpha","author":[{{"family":"Smith"}}],"issued":{{"date-parts":[[{year}]]}}}}}}]}} </w:instrText></w:r>
            <w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>(Jones, 2021)</w:t></w:r>
            <w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>
            <w:p><w:r><w:t>References</w:t></w:r></w:p>
            <w:p><w:r><w:t>Jones, J. (2021). Beta.</w:t></w:r></w:p>"#
        );
        let mut doc = check_xml(&xml, CslMode::Off);
        let row = &mut doc.result.rows[0];
        assert_eq!(row.engine_kind(), Some(AuditKind::FieldConflict));
        assert!(!format!("{row:?}").contains(internal));
        row.message = "相同的可见提示".into();
        doc
    };
    let prior = make(2020, "private-record-one", "");
    let same = recheck(&prior, make(2020, "private-record-two", "<!--k--><?p x?>"));
    assert_eq!(same.unchanged, [true]);
    assert!(same.resolved.is_empty());
    assert!(same.now.issues[0].checked);
    let changed = recheck(&prior, make(2019, "private-record-one", "<?p x?>"));
    assert!(!changed.now.issues[0].checked);
    assert_eq!(changed.resolved, [0]);
}

fn shared_missing_elements(body: &str, complete: &str, parts: [&str; 2]) {
    let before = check(&[body, "参考文献", complete], CslMode::Off);
    let original = Snapshot::new(&before.result, &before.options);
    assert_eq!(original.issues.len(), 2);
    assert_eq!(original.issues[0].raw, original.issues[1].raw);
    for c in &before.result.citations[..2] {
        assert_eq!(c.status, CitationStatus::Missing);
        assert!(c.candidate_reference_ids.is_empty());
    }

    for (added, part) in parts.into_iter().enumerate() {
        let mut next = check(&[body, "参考文献", part, complete], CslMode::Off);
        next.input.clone_from(&before.input);
        assert_eq!(next.result.citations[added].status, CitationStatus::Matched);
        assert_eq!(
            next.result.citations[1 - added].status,
            CitationStatus::Missing
        );
        for marked in 0..2 {
            let mut desk = Desk::default();
            desk.update(&before);
            desk.toggle(&[marked]);
            desk.update(&next);
            let retained = marked != added;
            assert_eq!(desk.unchanged, [true]);
            assert_eq!(desk.resolved, [added]);
            assert_eq!(desk.now.issues[0].checked, retained);
            desk.pending = true;
            assert_eq!(
                desk.filtered_list(&next.result, "", false).is_empty(),
                retained
            );

            // 撤去补入的条目时，该项重新出现，另一项继续保留自己的标记。
            desk.update(&before);
            assert!(desk.resolved.is_empty());
            assert!(!desk.unchanged[added] && desk.unchanged[1 - added]);
            assert!(!desk.now.issues[added].checked);
            assert_eq!(desk.now.issues[1 - added].checked, retained);
        }
    }
}

#[test]
fn shared_span_numbers_keep_their_own_marks_and_change_records() {
    for body in ["参见[1, 2, 3]。", "参见[1–3]。"] {
        shared_missing_elements(body, "[3] 丙", ["[1] 甲", "[2] 乙"]);
    }
}

#[test]
fn shared_span_years_keep_their_own_marks_and_change_records() {
    for body in [
        "资料（陈禾，2014，2022）。另参见（叶舟，2017）。",
        "陈禾（2014，2022）比较了样方。另参见（叶舟，2017）。",
    ] {
        shared_missing_elements(
            body,
            "叶舟，2017，《乙》。",
            ["陈禾，2014，《甲》。", "陈禾，2022，《丙》。"],
        );
    }
}

#[test]
fn shared_span_year_suffixes_are_distinct_even_without_candidates() {
    let doc = check(
        &[
            "资料（陈禾，2020a，2020b）。另参见（叶舟，2017）。",
            "参考文献",
            "叶舟，2017，《乙》。",
        ],
        CslMode::Off,
    );
    let snapshot = Snapshot::new(&doc.result, &doc.options);
    assert_eq!(snapshot.issues.len(), 2);
    assert_eq!(snapshot.issues[0].raw, snapshot.issues[1].raw);
    assert!(snapshot.issues[0].key() != snapshot.issues[1].key());

    let next = check(
        &[
            "资料（陈禾，2020a，2020b）。另参见（叶舟，2017）。",
            "参考文献",
            "陈禾，2020a，《甲》。",
            "叶舟，2017，《乙》。",
        ],
        CslMode::Off,
    );
    assert_eq!(next.result.citations[0].status, CitationStatus::Matched);
    assert_eq!(next.result.citations[1].status, CitationStatus::Approximate);
    let desk = recheck(&doc, next);
    assert_eq!(desk.resolved, [0, 1]);
    assert_eq!(desk.unchanged, [false]);
    assert!(!desk.now.issues[0].checked);
}

#[test]
fn shared_span_repeated_groups_keep_the_order_within_each_number() {
    let make = |refs: &[&str]| {
        let mut paragraphs = vec!["参见[1, 2, 3]。", "参见[1, 2, 3]。", "参考文献"];
        paragraphs.extend_from_slice(refs);
        check(&paragraphs, CslMode::Off)
    };
    let before = make(&["[3] 丙"]);
    let mut next = make(&["[1] 甲", "[3] 丙"]);
    next.input.clone_from(&before.input);
    let mut desk = Desk::default();
    desk.update(&before);
    assert_eq!(desk.now.issues.len(), 4);
    desk.toggle(&[0, 3]);
    desk.update(&next);
    assert_eq!(desk.unchanged, [true, true]);
    assert_eq!(desk.resolved, [0, 2]);
    assert!(!desk.now.issues[0].checked && desk.now.issues[1].checked);
}
