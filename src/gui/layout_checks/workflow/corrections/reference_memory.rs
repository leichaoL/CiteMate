use super::*;

#[test]
fn memory_manager_from_home_removes_only_the_filtered_body_record() {
    let path = exercise_manuscript(PAPER);
    let prefs = path.with_extension("json");
    let result =
        citemate::check_with_corrections(&path, &Default::default(), &mut Corrections::default())
            .unwrap()
            .0;
    let sites: Vec<_> = result.missing_citations().iter().map(Site::from).collect();
    let mut data = Corrections::default()
        .change(&result, &sites, true)
        .unwrap();
    data.reminders.push("原有提醒".into());
    let mut home = Window::setup(egui::vec2(920., 700.), Theme::Light, 18);
    home.app.preference_path = Some(prefs.clone());
    home.app.correction_store.save(Some(&prefs), &data).unwrap();
    home.frame(vec![]);
    home.click("更多");
    home.click("纠错记忆");
    home.click("搜索原文、作者或操作");
    home.frame(vec![Event::Text("周宁".into())]);
    home.click("删除");
    home.key(Modifiers::NONE, Key::Escape);
    home.click("删除");
    home.click("确认删除");
    home.label("没有符合条件的记忆");
    home.click("←  返回首页");
    let mut loaded = crate::gui::corrections::Store::default();
    loaded.load(&prefs);
    let reread = loaded.current();
    let kept: Vec<_> = data
        .edits
        .into_iter()
        .filter(|e| !e.text.contains("周宁"))
        .collect();
    assert!(!kept.is_empty());
    assert_eq!(reread.edits, kept);
    assert_eq!(reread.reminders, data.reminders);
}

#[test]
fn memory_manager_search_and_remove_rechecks_the_open_document() {
    let path = exercise_manuscript(
        "详见林远〔2019：17〕。\n参考文献\n林远，2019，《春山》。\n周宁，2021，《旧城》。",
    );
    let original = crate::job::version(&path).unwrap();
    let prefs = path.with_extension("json");
    let store = path.with_file_name("corrections.json");
    let mut w = open(&path, &prefs);
    w.click("疑似漏识别 1 处");
    w.click(CHECK);
    w.click("问题清单");
    references(&mut w);
    w.click("文献纠错");
    w.click("合并下条");
    w.click("合并并核查");
    let saved = fs::read(&store).unwrap();
    w.click("更多");
    w.click("纠错记忆");
    w.click("搜索原文、作者或操作");
    w.frame(vec![Event::Text("旧城".into())]);
    w.label("导出清单");
    w.click("删除");
    w.click("取消");
    assert_eq!(saved, fs::read(&store).unwrap());
    w.click("删除");
    w.click("确认删除");
    w.label("没有符合条件的记忆");
    w.click("←  返回核查结果");
    assert_eq!(w.checked_document().result.references.len(), 2);
    let w = open(&path, &prefs);
    assert_eq!(w.checked_document().result.stats().matched, 1);
    assert_eq!(w.checked_document().result.references.len(), 2);
    assert_eq!(crate::job::version(&path).unwrap(), original);
}

#[test]
fn global_memory_settings_clear_all_only_after_confirmation_and_keep_rules() {
    let paper = "详见林远〔2019：17〕。\n参考文献\n林远，2019，《春山》。\n周宁，2021，《旧城》。";
    let first = exercise_manuscript(paper);
    let prefs = first.with_extension("json");
    let store = first.with_file_name("corrections.json");
    let mut w = open(&first, &prefs);
    w.click("疑似漏识别 1 处");
    w.click(CHECK);
    w.click("以后自动识别");
    w.click("问题清单");
    references(&mut w);
    w.click("文献纠错");
    w.click("合并下条");
    w.click("合并并核查");
    let saved = fs::read(&store).unwrap();
    for loaded in [true, false] {
        let mut w = if loaded {
            open(&first, &prefs)
        } else {
            let mut home = Window::setup(egui::vec2(1080., 840.), Theme::Light, 16);
            home.app.preference_path = Some(prefs.clone());
            home.app.correction_store.load(&prefs);
            home.frame(vec![]);
            home
        };
        w.click("更多");
        w.click("应用设置");
        w.wheel(egui::vec2(0., -650.));
        if !loaded {
            w.ctx.enable_accesskit();
            let (_tx, rx) = std::sync::mpsc::channel();
            w.app.session.receiver = Some(rx);
            w.frame(vec![]);
            for label in [
                "管理纠错记忆",
                "清空手动纠错记忆",
                "停用",
                "停用全部个人规则",
            ] {
                assert!(checking::disabled(&w, label), "核查中仍能操作{label}");
            }
            w.app.session.receiver = None;
            w.frame(vec![]);
        }
        w.click("管理纠错记忆");
        w.label("显示 2 / 2 条");
        w.click("←  返回应用设置");
        w.click("清空手动纠错记忆");
        w.click("取消");
        assert_eq!(fs::read(&store).unwrap(), saved);
        w.click("清空手动纠错记忆");
        w.click("确认清空");
        let reopened = open(&first, &prefs);
        assert_eq!(reopened.checked_document().result.references.len(), 2);
        assert_eq!(reopened.checked_document().result.stats().matched, 1);
        assert!(reopened.app.desk.reader.editor.data.edits.is_empty());
        assert_eq!(reopened.app.desk.reader.editor.data.rules.len(), 1);
        if loaded {
            w.click("←  返回核查结果");
            w.click("全文查漏");
            w.click("撤销");
            assert_eq!(w.checked_document().result.references.len(), 1);
            assert_eq!(fs::read(&store).unwrap(), saved);
        }
    }
}

#[test]
fn global_memory_upgrades_legacy_records_without_saving_on_open() {
    let paper = "详见林远〔2019：17〕。\n参考文献\n林远，2019，《春山》。\n周宁，2021，《旧城》。";
    let first = exercise_manuscript(paper);
    let prefs = first.with_extension("json");
    let store = first.with_file_name("corrections.json");
    let mut data = Corrections::default();
    let result = citemate::check_with_corrections(&first, &Default::default(), &mut data)
        .unwrap()
        .0;
    data = data
        .change(&result, &[Site::from(&result.missing_citations()[0])], true)
        .unwrap();
    data = data
        .correct_reference(0, citemate::corrections::ReferenceChange::MergeNext)
        .unwrap();
    citemate::check_with_corrections(&first, &Default::default(), &mut data).unwrap();
    let legacy = serde_json::to_vec(&serde_json::json!({
        "documents":{"one":data.edits,"copy":data.edits},"references":{"one":data.references.saved},
        "rules":[],"reminders":[]
    }))
    .unwrap();
    fs::write(&store, &legacy).unwrap();
    let mut old = open(&first, &prefs);
    assert_eq!(old.checked_document().result.references.len(), 1);
    assert_eq!(old.checked_document().result.stats().matched, 1);
    assert_eq!(old.app.desk.reader.editor.data.edits.len(), 1);
    assert_eq!(fs::read(&store).unwrap(), legacy);
    old.click("历史纠错 1 处");
    old.click("删除这条记忆");
    let other = exercise_manuscript(&paper.replace("参考文献", "参考文献\n李云，2020，《新增》。"));
    let mut w = open(&other, &prefs);
    assert_eq!(w.checked_document().result.references.len(), 2);
    assert_eq!(w.checked_document().result.stats().matched, 0);
    w.click("文末历史纠错");
    w.label("已应用历史纠错");
    w.label("第 2 条　0 次引用");
}

#[test]
fn global_memory_exclusion_updates_across_papers_and_conflicts_do_not_match() {
    let first = exercise_manuscript(PAPER);
    let prefs = first.with_extension("json");
    let another = exercise_manuscript(&format!("新增文字。\n{PAPER}"));
    let mut w = open(&first, &prefs);
    w.click("疑似漏识别 3 处");
    w.click(CHECK);
    let mut second = open(&another, &prefs);
    second.click("历史纠错 1 处");
    let location = second.checked_document().result.body[1].location.clone();
    second.click(&location);
    second.click("这不是引文");
    let after = open(&first, &prefs);
    assert_eq!(after.checked_document().result.stats().matched, 0);
    assert_eq!(after.app.desk.reader.editor.data.edits.len(), 1);
    let mut data = after.app.desk.reader.editor.data.clone();
    data.edits
        .push(w.app.desk.reader.editor.data.edits[0].clone());
    let result = citemate::check_with_corrections(&another, &Default::default(), &mut data)
        .unwrap()
        .0;
    assert!(data.applied.is_empty());
    assert_eq!(data.pending.len(), 2);
    assert_eq!(data.suspects(&result).len(), 3);
    let unrelated = exercise_manuscript("不相关正文。\n参考文献\n周宁，2017，《旅途》。");
    citemate::check_with_corrections(&unrelated, &Default::default(), &mut data).unwrap();
    assert!(data.pending.is_empty());
}

#[test]
fn global_memory_reuses_body_across_files_without_copying_and_supports_undo() {
    let first = exercise_manuscript(PAPER);
    let prefs = first.with_extension("json");
    let store = first.with_file_name("corrections.json");
    let mut w = open(&first, &prefs);
    w.click("疑似漏识别 3 处");
    w.click(CHECK);
    let bytes = fs::read(&store).unwrap();
    let other = exercise_manuscript("另一篇文章。\n详见林远〔2019：17–19〕。\n另见林远〔2019：17–19〕。\n参考文献\n林远，2019，《别册》。");
    let mut w = open(&other, &prefs);
    assert_eq!(w.checked_document().result.stats().matched, 1);
    assert_eq!(fs::read(&store).unwrap(), bytes);
    w.click("历史纠错 1 处");
    w.click("删除这条记忆");
    assert_eq!(w.checked_document().result.stats().matched, 0);
    assert_eq!(
        open(&first, &prefs)
            .checked_document()
            .result
            .stats()
            .matched,
        0
    );
    w.click("撤销");
    assert_eq!(
        open(&first, &prefs)
            .checked_document()
            .result
            .stats()
            .matched,
        1
    );
    assert_eq!(w.checked_document().result.stats().matched, 1);
}

#[test]
fn global_memory_rebuilds_reference_boundaries_among_unrelated_entries() {
    let paper = "研究（林远，2019；周宁，2021）。\n参考文献\n林远，2019，《春山》。\n周宁，2021，《旧城》。";
    let first = exercise_manuscript(paper);
    let prefs = first.with_extension("json");
    let mut w = open(&first, &prefs);
    references(&mut w);
    w.click("文献纠错");
    w.click("合并下条");
    w.click("合并并核查");
    let other = exercise_manuscript(&paper.replace("参考文献", "参考文献\n徐风，2018，《原野》。"));
    let mut w = open(&other, &prefs);
    let doc = w.checked_document();
    assert_eq!(doc.result.references.len(), 2);
    assert_eq!(doc.result.references[1].paragraph_ids.len(), 2);
    references(&mut w);
    w.key(Modifiers::NONE, Key::ArrowDown);
    w.label("已应用历史纠错");
    w.click("文献纠错");
    w.click("恢复自动识别");
    w.click("恢复并核查");
    assert_eq!(
        open(&first, &prefs)
            .checked_document()
            .result
            .references
            .len(),
        2
    );
    w.click("撤销文献纠错");
    assert_eq!(
        open(&first, &prefs)
            .checked_document()
            .result
            .references
            .len(),
        1
    );
}

#[test]
fn reference_corrections_follow_unchanged_neighbors_after_rename() {
    let paper = "研究（林远，2019；周宁，2021）。\n参考文献\n林远，2019，《春山》。\n周宁，2021，《旧城》。";
    let path = exercise_manuscript(paper);
    let prefs = path.with_extension("json");
    let store = path.with_file_name("corrections.json");
    fs::write(&store, r#"{"documents":{},"rules":[],"reminders":[]}"#).unwrap();
    let mut w = open(&path, &prefs);
    assert!(w.app.desk.empty_checklist());
    references(&mut w);
    w.click("文献纠错");
    w.click("合并下条");
    w.click("合并并核查");
    assert_eq!(w.checked_document().result.references.len(), 1);
    let saved = fs::read_to_string(&store).unwrap();
    assert!(!saved.contains("春山") && !saved.contains("旧城"));
    let renamed = path.with_file_name("新稿名.docx");
    fs::copy(&path, &renamed).unwrap();
    assert_eq!(
        open(&renamed, &prefs)
            .checked_document()
            .result
            .references
            .len(),
        1
    );
    let body_change = exercise_manuscript(&format!("补充一段正文。\n{paper}"));
    fs::copy(body_change, &path).unwrap();
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    assert_eq!(w.checked_document().result.references.len(), 1);
    let ref_change = exercise_manuscript(&paper.replace("旧城", "新题名"));
    fs::copy(ref_change, &path).unwrap();
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    assert_eq!(w.checked_document().result.references.len(), 2);
    assert!(w.app.desk.reader.editor.data.references.saved.is_none());
    assert_eq!(fs::read_to_string(&store).unwrap(), saved);
    let mut w = open(&renamed, &prefs);
    references(&mut w);
    w.click("文献纠错");
    w.click("恢复自动识别");
    w.click("恢复并核查");
    assert!(w.app.desk.reader.editor.data.references.saved.is_none());
    let cleared: serde_json::Value = serde_json::from_slice(&fs::read(store).unwrap()).unwrap();
    assert_eq!(cleared, serde_json::json!({"rules":[],"reminders":[]}));
}

#[test]
fn reference_corrections_reject_changed_doc_and_conflicting_store() {
    for changed_paper in [true, false] {
        let path = exercise_manuscript(
            "研究（林远，2019）。\n参考文献\n林远，2019，《春山》。\n周宁，2021，《旧城》。",
        );
        let prefs = path.with_extension("json");
        let store = path.with_file_name("corrections.json");
        let mut w = open(&path, &prefs);
        references(&mut w);
        w.click("文献纠错");
        w.click("合并下条");
        if changed_paper {
            fs::copy(exercise_manuscript(PAPER), &path).unwrap();
        } else {
            fs::write(
                &store,
                r#"{"documents":{},"rules":[],"reminders":["别的记录"]}"#,
            )
            .unwrap();
        }
        w.click("合并并核查");
        w.scroll_text("未应用纠错");
        assert_eq!(w.checked_document().result.references.len(), 2);
        assert!(w.app.desk.reader.editor.data.references.saved.is_none());
        if changed_paper {
            assert!(!store.exists());
        } else {
            assert!(fs::read_to_string(store).unwrap().contains("别的记录"));
        }
        w.click("取消");
    }
}
