//! 问题清单与旁注按原文位置显示查漏进度，普通核查结论始终保持不变。
use super::*;

fn manuscript(lead: &str) -> PathBuf {
    let xml: String = [
        lead,
        "详见林远〔2019：17–19〕。",
        "另见林远〔2019：35–38〕。",
        "参考文献",
        "林远，2019，《春山》，《示例学报》第3期。",
    ]
    .into_iter()
    .map(|s| format!("<w:p><w:r><w:t>{s}</w:t></w:r></w:p>"))
    .collect();
    test_frame::manuscript(&xml)
}

const CLEAR: &str = "已有研究（林远，2019）。";
const TWO: &str = "疑似漏识别 2 处";
const ONE: &str = "疑似漏识别 1 处";
const MISSED: &str = "已记漏识别 1 处";
const MIXED: &str = "疑似漏识别 1 处 · 已记 1 处";

#[test]
fn correction_confirms_a_suspect_and_undo_restores_strict_counts() {
    let path = manuscript(CLEAR);
    let before = crate::job::version(&path).unwrap();
    let mut w = check(&path);
    w.finish_pending();
    w.click(TWO);
    w.click("确认为引文");
    w.finish_pending();
    let doc = w.checked_document();
    assert_eq!(doc.result.stats().matched, 2);
    assert_eq!(doc.result.references[0].used_by, [1, 2]);
    assert_eq!(doc.result.missing_citations().len(), 1);
    assert!(w.app.desk.full_text);
    w.key(Modifiers::CTRL, Key::Z);
    w.finish_pending();
    assert_eq!(w.checked_document().result.references[0].used_by, [1]);
    assert_eq!(crate::job::version(&path).unwrap(), before);
}

fn check(path: &Path) -> Window {
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Light, 18);
    w.frame(vec![]);
    w.drop_manuscript(path);
    w.click("开始核查");
    w
}

#[test]
fn joined_years_are_reviewed_in_place_and_disappear_after_the_author_corrects_them() {
    let text = "研究（林远，2011b2011；周宁，2012）。\n参考文献\n林远，2011，《春》。\n周宁，2012，《秋》。";
    let path = exercise_manuscript(text);
    let revision = exercise_manuscript(&text.replace("2011b2011", "2011"));
    let mut w = check(&path);
    w.label("引文已匹配 1 / 1");
    w.label("文献已引用 1 / 2");
    w.click(ONE);
    w.label("林远，2011b2011");
    w.label("年份可能重复或粘连，请核对原文和文末条目。");
    w.label("相关文献 · 请核对");
    w.click("仅做标记");
    w.click("记为漏识别");
    w.key(Modifiers::NONE, Key::Escape);
    w.label(MISSED);
    assert!(w.checked_document().result.references[0].used_by.is_empty());
    fs::rename(&path, path.with_file_name("连写年份改前.docx")).unwrap();
    fs::copy(&revision, &path).unwrap();
    let saved = crate::job::version(&path).unwrap();
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    w.label("引文已匹配 2 / 2");
    w.label("文献已引用 2 / 2");
    assert!(!w.shows(ONE) && !w.shows(MISSED));
    assert_eq!(crate::job::version(&path).unwrap(), saved);
}

#[test]
fn full_text_enter_steps_in_both_directions_without_leaving_the_search() {
    let mut w = check(&manuscript(CLEAR));
    w.click("全文查漏");
    w.key(Modifiers::CTRL, Key::F);
    w.frame(vec![Event::Text("林远".into())]);
    w.label("1/3");
    for (mods, hit) in [
        (Modifiers::NONE, 2),
        (Modifiers::NONE, 3),
        (Modifiers::SHIFT, 2),
        (Modifiers::SHIFT, 1),
        (Modifiers::SHIFT, 3),
        (Modifiers::NONE, 1),
    ] {
        w.key(mods, Key::Enter);
        w.label(&format!("{hit}/3"));
        w.label(&format!("正文段落 {hit}"));
        assert!(w.ctx.text_edit_focused());
    }
    w.key(Modifiers::COMMAND, Key::A);
    w.frame(vec![Event::Text("无此姓名".into())]);
    w.key(Modifiers::NONE, Key::Enter);
    w.label("0/0");
    assert!(w.ctx.text_edit_focused());
    w.key(Modifiers::NONE, Key::Tab);
    w.key(Modifiers::NONE, Key::Enter);
    w.label("拖选补录 · Ctrl+F 查找");
    w.key(Modifiers::NONE, Key::Escape);
    assert!(w.app.desk.full_text);
}

#[test]
fn perfect_matches_can_still_need_reading_and_decisions_do_not_change_the_audit() {
    let path = manuscript(CLEAR);
    let before = crate::job::version(&path).unwrap();
    let mut w = check(&path);
    let doc = w.checked_document();
    let stats = doc.result.stats();
    assert_eq!(
        (
            stats.matched,
            stats.total_citations,
            stats.cited,
            stats.total_references,
            stats.needs_review
        ),
        (1, 1, 1, 1, 0)
    );
    assert_eq!(doc.result.missing_citations().len(), 2);
    w.label("引文已匹配 1 / 1");
    w.label("文献已引用 1 / 1");
    assert!(!w.shows("未发现需核对的问题"));
    w.label("还有疑似漏识别的引文");
    w.click(TWO);
    w.label("林远〔2019：17–19〕");
    w.click("仅做标记");
    w.click("记为漏识别");
    w.key(Modifiers::NONE, Key::Escape);
    w.click(MIXED);
    w.label("林远〔2019：35–38〕");
    w.click("仅做标记");
    w.click("非引文");
    w.click("问题清单");
    w.label("已记录漏识别的引文");
    w.click(MISSED);
    w.label("林远〔2019：17–19〕");
    w.key(Modifiers::CTRL, Key::Z);
    w.click("原文旁注");
    w.click(MIXED);
    w.click("仅做标记");
    w.click("非引文");
    w.click("原文旁注");
    w.click(MISSED);
    w.click("仅做标记");
    w.click("记为漏识别");
    w.click("问题清单");
    w.click(ONE);
    w.click("仅做标记");
    w.click("非引文");
    w.click("问题清单");
    w.label("未发现需核对的问题");
    assert!(!w.shows(ONE) && !w.shows(MISSED));
    w.click("全文查漏");
    w.click("撤销");
    w.key(Modifiers::NONE, Key::Escape);
    w.label(ONE);
    assert!(Arc::ptr_eq(&doc, &w.checked_document()));
    assert_eq!(w.checked_document().result.stats(), stats);
    assert_eq!(doc.result.references[0].used_by.len(), 1);
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    w.label(ONE);
    w.label("两次问题清单均为空");
    w.click("查看变化");
    w.label("两次问题清单均为空");
    w.key(Modifiers::NONE, Key::Escape);
    w.label(ONE);
    assert_eq!(crate::job::version(&path).unwrap(), before);
    assert_eq!(files(&path), 1);
}

#[test]
fn changing_the_year_after_see_only_links_the_reference_after_f5() {
    let original = manuscript("销售、成本、利润（2020）均为正。测量口径见林远（2018）。");
    let revised = manuscript("销售、成本、利润（2020）均为正。测量口径见林远（2019）。");
    let work = original.with_file_name("年份核对副本.docx");
    fs::copy(&original, &work).unwrap();
    let mut w = check(&work);
    let before = &w.checked_document().result;
    assert_eq!(before.citations.len(), 1);
    assert_eq!(before.citations[0].candidate_reference_ids, [1]);
    assert!(before.references[0].used_by.is_empty());
    w.label(TWO);
    fs::copy(&revised, &work).unwrap();
    let saved = crate::job::version(&work).unwrap();
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    w.label("新增 0　仍有 0　不再出现 2");
    w.label(TWO);
    let after = &w.checked_document().result;
    assert_eq!(after.citations.len(), 1);
    assert_eq!(after.references[0].used_by, [1]);
    assert_eq!(crate::job::version(&work).unwrap(), saved);
}

#[test]
fn f5_corrects_only_the_author_after_paginated_years_and_keeps_the_separate_hint() {
    let draft = "据（林远，2019：17–19，2020：21–23，陶然，2021）。\n详见林远〔2020：35–38〕。\n参考文献\n林远，2019，《春山》。\n林远，2020，《秋叶》。\n陶然，2020，《冬雪》。";
    let original = exercise_manuscript(draft);
    let revised = exercise_manuscript(&draft.replace("陶然，2021", "陶然，2020"));
    let work = original.with_file_name("页码复查虚构稿.docx");
    fs::copy(&original, &work).unwrap();
    let mut w = check(&work);
    w.label("引文已匹配 2 / 3");
    w.label("文献已引用 2 / 3");
    w.label(ONE);
    let first = w.checked_document();
    assert_eq!(first.result.citations[2].candidate_reference_ids, [3]);
    assert!(first.result.references[2].used_by.is_empty());
    fs::copy(&revised, &work).unwrap();
    let saved = crate::job::version(&work).unwrap();
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    w.label("引文已匹配 3 / 3");
    w.label("文献已引用 3 / 3");
    w.label(ONE);
    let after = &w.checked_document().result;
    for (i, entry) in after.references.iter().enumerate() {
        assert_eq!(entry.used_by, [i + 1]);
    }
    assert_eq!(after.missing_citations()[0].candidate_ids, [2]);
    assert_eq!(crate::job::version(&work).unwrap(), saved);
}

#[test]
fn same_f5_keeps_marks_but_a_revised_working_copy_gets_a_fresh_review() {
    let original = manuscript("已有研究（林远，2018）。");
    let revised = manuscript(CLEAR);
    let work = original.with_file_name("查漏测试工作副本.docx");
    fs::copy(&original, &work).unwrap();
    let mut w = check(&work);
    assert_eq!(w.checked_document().result.stats().needs_review, 2);
    w.click("原文旁注");
    w.key(Modifiers::CTRL, Key::F);
    w.frame(vec![Event::Text("2018".into())]);
    w.click("只看待复核");
    let pos = counter(&w);
    w.click(TWO);
    w.click("仅做标记");
    w.click("非引文");
    w.key(Modifiers::NONE, Key::Escape);
    assert!(w.app.desk.margin);
    assert_eq!(w.app.desk.query, "2018");
    assert_eq!(counter(&w), pos);
    w.label(ONE);
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    w.label("查看变化");
    w.click(ONE);
    w.label("林远〔2019：35–38〕");
    w.click("原文旁注");
    fs::copy(&revised, &work).unwrap();
    let after = crate::job::version(&work).unwrap();
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    w.label("新增 0　仍有 0　不再出现 2");
    w.label(TWO);
    assert!(!w.shows("未发现需核对的问题"));
    w.click("查看变化");
    w.key(Modifiers::NONE, Key::Escape);
    w.click(TWO);
    w.label("林远〔2019：17–19〕");
    assert_eq!(crate::job::version(&work).unwrap(), after);
}

#[test]
fn several_candidates_for_one_position_count_once_and_ordinals_stay_out() {
    let path = test_frame::manuscript(
        &[
            "见文献〔1–2〕。研函〔2018〕第4号。另见表2。",
            "参考文献",
            "[1] 赵西，2019，《方法》，示例出版社。",
            "[2] 孙东，2020，《原理》，示例出版社。",
        ]
        .map(|s| format!("<w:p><w:r><w:t>{s}</w:t></w:r></w:p>"))
        .concat(),
    );
    let mut w = check(&path);
    let doc = w.checked_document();
    let clues = doc.result.missing_citations();
    assert_eq!(clues.len(), 1, "{clues:?}");
    assert_eq!(clues[0].candidate_ids, [1, 2]);
    assert!(doc.result.citations.is_empty());
    w.label("未识别到引文");
    w.click(ONE);
    w.label("〔1–2〕");
    w.click("仅做标记");
    w.click("记为漏识别");
    w.key(Modifiers::NONE, Key::Escape);
    w.label(MISSED);
    assert!(doc.result.references.iter().all(|r| r.used_by.is_empty()));
}

#[test]
fn changing_options_or_the_source_clears_marks_and_an_old_search_cannot_steal_the_jump() {
    let path = manuscript(CLEAR);
    let mut w = check(&path);
    w.click(TWO);
    w.click("仅做标记");
    w.click("非引文");
    w.key(Modifiers::CTRL, Key::F);
    w.frame(vec![Event::Text("虚构无结果词".into())]);
    w.label("未找到相符文字");
    w.click("问题清单");
    w.click(ONE);
    w.label("林远〔2019：35–38〕");
    w.click("问题清单");
    let mut options = w.checked_document().options.clone();
    options.include_notes = !options.include_notes;
    w.click("核查设置");
    w.app.apply_check_options(options);
    w.click("开始核查");
    w.click(TWO);
    w.click("仅做标记");
    w.click("非引文");
    w.click("问题清单");
    w.label(ONE);
    w.click("核查设置");
    let next = manuscript(CLEAR);
    w.drop_manuscript(&next);
    w.click("开始核查");
    w.label(TWO);
    assert!(!w.shows("查看变化"));
    w.click("核查设置");
    w.drop_manuscript(&clean_manuscript());
    w.click("开始核查");
    assert!(!w.shows(TWO) && !w.shows(ONE));
    w.label("未发现需核对的问题");
    w.click("全文查漏");
    assert!(w.app.desk.full_text);
}

#[test]
fn the_shortcut_fits_beside_comparison_and_returns_to_the_requested_view() {
    let doc = check(&manuscript("已有研究（林远，2018）。")).checked_document();
    for theme in [Theme::Dark, Theme::Light] {
        for (width, height) in [(920., 700.), (1080., 840.), (1366., 768.), (1920., 1080.)] {
            for size in [14, 16, 18] {
                let mut w = Window::results(&doc, egui::vec2(width, height), theme, size);
                w.app.desk.update(&doc);
                w.frame(vec![]);
                w.click(TWO);
                w.click("仅做标记");
                w.click("记为漏识别");
                w.click("原文旁注");
                let left = w.label("文献已引用 0 / 1");
                let jump = w.label(MIXED);
                let diff = w.label("新增 0　仍有 2　不再出现 0");
                let details = w.label("查看变化");
                assert!(
                    left.right() < jump.left()
                        && jump.right() < diff.left()
                        && diff.right() < details.left()
                );
                w.click(MIXED);
                w.label("林远〔2019：35–38〕");
                w.key(Modifiers::NONE, Key::Escape);
                assert!(w.app.desk.margin && !w.app.desk.full_text);
            }
        }
    }
}

#[test]
fn a_failed_recheck_does_not_expose_a_stale_reader() {
    let original = manuscript(CLEAR);
    let work = original.with_file_name("复查路径.docx");
    fs::copy(&original, &work).unwrap();
    let mut w = check(&work);
    w.click(TWO);
    let moved = original.with_file_name("暂移的虚构副本.docx");
    fs::rename(&work, &moved).unwrap();
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    w.label("重试核查");
    assert!(w.app.session.result.is_none() && !w.app.can_export());
    assert!(!w.shows("返回结果") && !w.shows(TWO));
    fs::rename(&moved, &work).unwrap();
    w.click("重试核查");
    w.label(TWO);
    assert!(!w.app.desk.full_text);
}

#[test]
fn a_report_or_export_dialog_takes_precedence_over_the_shortcut() {
    use super::super::selection::request;
    let doc = replacement_document(concat!(
        "<w:p><w:r><w:t>见（林远, 2022）。另见林远〔2022：17–19〕。</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>参考文献</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>林远. 市场研究[J]. 示例学报, 2022, 16(1):23-30.</w:t></w:r></w:p>"
    ));
    for first in ["查看明细", "导出…"] {
        let mut w = Window::results(&doc, egui::vec2(1080., 840.), Theme::Light, 16);
        w.ctx.enable_accesskit();
        w.app.edits.set_test_report();
        w.frame(vec![]);
        w.frame(vec![]);
        w.frame(vec![request(&w, first), request(&w, ONE)]);
        w.frame(vec![]);
        assert!(w.app.page_blocked());
        assert!(!w.app.desk.full_text, "打开{first}时还进入了全文查漏");
    }
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
    assert_eq!(files(&doc.input), 1);
}

#[test]
fn a_shortcut_from_an_old_version_cannot_select_a_different_position() {
    use super::super::selection::request;
    let original = manuscript(CLEAR);
    let revised = manuscript("改写后的正文（林远，2019）。");
    let work = original.with_file_name("查漏版本切换.docx");
    fs::copy(&original, &work).unwrap();
    let mut w = check(&work);
    w.ctx.enable_accesskit();
    w.frame(vec![]);
    let old = request(&w, TWO);
    fs::copy(&revised, &work).unwrap();
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    w.label(TWO);
    w.frame(vec![old]);
    w.frame(vec![]);
    assert!(!w.app.desk.full_text);
    w.frame(vec![request(&w, TWO)]);
    assert!(w.app.desk.full_text);
}

#[test]
fn four_digit_totals_leave_room_for_the_shortcut_and_changes() {
    let mut w = check(&manuscript("已有研究（林远，2018）。"));
    w.click(TWO);
    w.click("仅做标记");
    w.click("记为漏识别");
    w.click("问题清单");
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    // 只替换显示计数，固定最窄客户区的字宽，不需要生成上千条引文。
    let stats = &mut w.app.session.result.as_mut().unwrap().cache.stats;
    stats.matched = 1086;
    stats.total_citations = 1218;
    stats.cited = 1001;
    stats.total_references = 1018;
    w.frame(vec![]);
    w.frame(vec![]);
    w.label("引文已匹配 1086 / 1218");
    w.label("文献已引用 1001 / 1018");
    let right = if w.shows("复核记录") {
        w.label("复核记录")
    } else {
        w.label("新增 0　仍有 2　不再出现 0")
    };
    assert!(w.label(MIXED).right() + 12. <= right.left());
    w.label("查看变化");
    w.click(MIXED);
    w.label("林远〔2019：35–38〕");
}

#[test]
fn fifth_mention_links_to_the_whole_byline_without_changing_counts_until_f5() {
    check_fifth_mention("2010", "2010：17–19");
}

#[test]
fn fullwidth_years_and_pages_keep_the_fifth_mention_separate_until_f5() {
    check_fifth_mention("２０１０", "２０1０：１７–１９");
}

fn check_fifth_mention(year: &str, pages: &str) {
    let name = "林远、周宁、程海、夏安";
    let regular = format!("{name}（{year}）");
    let fifth = format!("{name}〔{pages}〕");
    let draft = format!(
        "{}详见{fifth}。\n参考文献\n{name}，2010，《云层观测》。",
        format!("{regular}。\n").repeat(4)
    );
    let source = exercise_manuscript(&draft);
    let saved = exercise_manuscript(&draft.replace(&fifth, &regular));
    let work = source.with_file_name("第五次引用工作稿.docx");
    fs::copy(&source, &work).unwrap();
    let before = crate::job::version(&work).unwrap();
    let mut w = check(&work);
    let first = w.checked_document();
    assert_eq!(first.result.stats().needs_review, 0);
    w.label("引文已匹配 4 / 4");
    w.click(ONE);
    w.label(&fifth);
    w.label("相关文献 · 请核对");
    let entry = &first.result.references[0];
    w.label(&entry.text);
    w.label(&format!("{}　已引用 4 次", entry.location));
    w.click("仅做标记");
    w.click("记为漏识别");
    w.key(Modifiers::NONE, Key::Escape);
    w.label(MISSED);
    assert!(Arc::ptr_eq(&first, &w.checked_document()));
    assert_eq!(entry.used_by, [1, 2, 3, 4]);
    assert_eq!(crate::job::version(&work).unwrap(), before);

    fs::rename(&work, work.with_file_name("第五次引用改前.docx")).unwrap();
    fs::copy(&saved, &work).unwrap();
    let after = crate::job::version(&work).unwrap();
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    let second = w.checked_document();
    assert_eq!(second.input, first.input);
    assert!(second.result.missing_citations().is_empty());
    assert_eq!(second.result.references[0].used_by, [1, 2, 3, 4, 5]);
    w.label("引文已匹配 5 / 5");
    w.label("文献已引用 1 / 1");
    assert!(!w.shows(ONE) && !w.shows(MISSED));
    assert_eq!(crate::job::version(&work).unwrap(), after);
}
