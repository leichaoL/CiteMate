//! 只用虚构稿、临时偏好和内存输入。逐项核对重查后的正式结果。
use super::*;
use citemate::corrections::{Corrections, Rule, Site};
const PAPER:&str="详见林远〔2019：17–19〕。\n另见林远〔2019：35–38〕。\n另见周宁〔2021：12〕。\n参考文献\n林远，2019，《春山》。";
const CHECK: &str = "确认为引文";
mod reference_memory;

fn references(w: &mut Window) {
    let label = w
        .output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.job.text.starts_with("全部问题　") => {
                Some(t.galley.job.text.clone())
            }
            _ => None,
        })
        .unwrap();
    w.click(&label);
    w.click("文献与引用");
}

#[test]
fn reference_corrections_dialog_rechecks_reopens_and_undoes_without_touching_word() {
    for mode in [Theme::Dark, Theme::Light] {
        let path = exercise_manuscript("研究（林远，2019；周宁，2021）。\n参考文献\n林远，2019，《春山》。\n【作者】周宁 【出版】2021，《旧城》。\n徐风，2018，《新街》。");
        let before = crate::job::version(&path).unwrap();
        let prefs = path.with_extension("json");
        let mut w = Window::setup(egui::vec2(920., 700.), mode, 18);
        w.app.preference_path = Some(prefs.clone());
        w.frame(vec![]);
        w.drop_manuscript(&path);
        w.click("开始核查");
        references(&mut w);
        w.click("文献纠错");
        w.click("拆分条目");
        w.label("从第 2 段拆分");
        w.key(Modifiers::NONE, Key::Escape);
        assert!(!w.app.page_blocked());
        assert_eq!(w.checked_document().result.references.len(), 2);
        w.click("文献纠错");
        w.click("拆分条目");
        w.click("拆分并核查");
        w.label("第 2 条　0 次引用");
        w.click("文献纠错");
        w.click("如 林远、周宁 或 Smith、Brown");
        w.frame(vec![Event::Text("周宁".into())]);
        w.click("出版年份，保留后缀，如 2021a");
        w.frame(vec![Event::Text("2021".into())]);
        w.click("应用并核查");
        w.label("第 2 条　1 次引用");
        assert_eq!(w.checked_document().result.stats().matched, 2);
        let mut other = open(&path, &prefs);
        assert_eq!(other.checked_document().result.stats().matched, 2);
        other.key(Modifiers::NONE, Key::F5);
        other.finish_pending();
        assert_eq!(other.checked_document().result.stats().matched, 2);
        w.click("撤销文献纠错");
        w.label("第 2 条　0 次引用");
        w.key(Modifiers::CTRL, Key::Z);
        w.finish_pending();
        assert_eq!(w.checked_document().result.references.len(), 2);
        assert_eq!(crate::job::version(&path).unwrap(), before);
    }
}

#[test]
fn reference_corrections_merge_uses_physical_neighbor_and_keeps_body_edits() {
    let path = exercise_manuscript("详见林远〔2019：17〕。\n参考文献\n林远，2019，《春山》。\n周宁，2021，《旧城》。\n徐风，2018，《春山》。");
    let prefs = path.with_extension("json");
    let mut w = open(&path, &prefs);
    w.click("疑似漏识别 1 处");
    w.click(CHECK);
    w.click("问题清单");
    references(&mut w);
    w.key(Modifiers::CTRL, Key::F);
    w.frame(vec![Event::Text("春山".into())]);
    w.label("1 / 2");
    w.click("文献纠错");
    w.click("合并下条");
    w.label("周宁，2021，《旧城》。");
    w.click("合并并核查");
    let doc = w.checked_document();
    assert_eq!(doc.result.references.len(), 2);
    assert_eq!(doc.result.references[0].paragraph_ids.len(), 2);
    assert_eq!(doc.result.stats().matched, 1);
    assert_eq!(w.app.desk.reader.editor.data.edits.len(), 1);
    w.click("文献纠错");
    w.click("恢复自动识别");
    w.click("恢复并核查");
    assert_eq!(w.checked_document().result.references.len(), 3);
    assert_eq!(w.checked_document().result.stats().matched, 1);
    assert_eq!(w.app.desk.reader.editor.data.edits.len(), 1);
}

#[test]
fn corrections_confirm_twice_at_same_point_stays_confirmed() {
    for edge in [-1., 0., 1.] {
        let path = exercise_manuscript(PAPER);
        let prefs = path.with_extension("json");
        let mut w = open(&path, &prefs);
        w.click("疑似漏识别 3 处");
        let button = w.label(CHECK);
        let point = button.center() + egui::vec2(edge * 57., 0.);
        w.click_at(point);
        assert_eq!(w.checked_document().result.stats().matched, 1);
        w.click_at(point);
        assert_eq!(w.checked_document().result.stats().matched, 1);
        assert!(w.app.desk.reader.editor.data.rules.is_empty());
        w.key(Modifiers::NONE, Key::F5);
        w.finish_pending();
        assert_eq!(w.checked_document().result.stats().matched, 1);
        let reopened = open(&path, &prefs);
        assert_eq!(reopened.checked_document().result.stats().matched, 1);
        assert!(reopened.app.desk.reader.editor.data.edits[0].include);
    }
}

#[test]
fn corrections_batch_controls_hold_position_and_apply_only_selected_items() {
    let mut body = String::from("访谈报告\n");
    for page in 1..=13 {
        body.push_str(&format!("关于访谈过程，详见林远【2019：{page}】。\n"));
    }
    body.push_str("参考文献\n林远，2019，《实地访谈》。");
    let path = exercise_manuscript(&body);
    let doc = super::super::replacement_source(path);
    for (mode, size) in [(Theme::Dark, 18), (Theme::Light, 14)] {
        let mut w = Window::results(&doc, egui::vec2(920., 700.), mode, size);
        w.click("疑似漏识别 13 处");
        w.click(CHECK);
        w.label("以后自动识别");
        w.click("查看相似写法 12 处");
        let top = w.label("核查所选 0 处").center();
        let back = w.label("返回原文");
        w.click("全选");
        w.label("核查所选 12 处");
        let first = w.label(&doc.result.body[2].location).center();
        w.wheel_at(first, egui::vec2(0., -2400.));
        w.label(&doc.result.body[13].location);
        assert_eq!(w.label("返回原文"), back);
        w.click("取消全选");
        assert_eq!(top, w.label("核查所选 0 处").center());
        w.click("全选");
        w.click("返回原文");
        assert_eq!(w.checked_document().result.stats().matched, 1);
        w.click("查看相似写法 12 处");
        w.wheel_at(first, egui::vec2(0., 2400.));
        w.click(&doc.result.body[2].location);
        w.click(&doc.result.body[4].location);
        w.click("核查所选 2 处");
        let result = w.checked_document();
        assert_eq!(result.result.references[0].used_by, [1, 2, 3]);
        assert_eq!(
            result.result.citations[2].paragraph.block_index,
            doc.result.body[4].block_index
        );
        w.label("查看相似写法 10 处");
        w.scroll_text("本稿预计新增识别 10 处");
        w.click("以后自动识别");
        w.label("已记住这种写法");
        w.scroll_text("本稿新增识别 10 处");
        assert_eq!(w.checked_document().result.stats().matched, 13);
        assert_eq!(w.checked_document().result.references[0].used_by.len(), 13);
        w.click("问题清单");
        w.click("历史纠错 3 · 自动识别 10");
        w.click("撤销");
        assert_eq!(w.checked_document().result.stats().matched, 3);
        w.click("撤销");
        assert_eq!(w.checked_document().result.stats().matched, 1);
    }
}

#[test]
fn corrections_memory_feedback_does_not_move_word_or_trigger_another_action() {
    let raw = "林远〔2019：17–19〕";
    let path = exercise_manuscript(&format!("详见{raw}。\n参考文献\n林远，2019，《春山》。"));
    let prefs = path.with_extension("json");
    let mut w = open(&path, &prefs);
    w.click("疑似漏识别 1 处");
    let word = w.label("定位到 Word");
    w.click(CHECK);
    assert_eq!(word, w.label("定位到 Word"));
    let enable = w.label("以后自动识别").center();
    w.click_at(enable);
    assert_eq!(word, w.label("定位到 Word"));
    w.label("已记住这种写法");
    w.scroll_text("本稿新增识别 0 处");
    w.click_at(enable);
    assert_eq!(w.app.desk.reader.editor.data.rules.len(), 1);
    w.click("撤销");
    assert!(w.app.desk.reader.editor.data.rules.is_empty());
    w.label("以后自动识别");
    assert_eq!(w.checked_document().result.stats().matched, 1);
    w.click("这不是引文");
    assert!(w.checked_document().result.citations.is_empty());
    w.click("撤销");
    assert_eq!(w.checked_document().result.stats().matched, 1);
}

#[test]
fn corrections_page_clues_preserve_complete_author_after_cue() {
    let path = exercise_manuscript(concat!(
        "详见周宁〔2021：12〕。\n资料来源详见周宁〔2021：12〕。\n",
        "另见见周宁〔2021：12〕。\n详见林远〔2019：2021〕。\n",
        "读者可另见周宁等〔2021：12〕。\n",
        "读者可另见周宁【2021：12】。\n参考文献\n",
        "林远，2019，《甲》。\n林远，2019，《乙》。"
    ));
    let mut data = Corrections::default();
    data.rules
        .push(Rule::from_text("李云〔2018：20〕").unwrap());
    let result = citemate::check_with_corrections(&path, &Default::default(), &mut data)
        .unwrap()
        .0;
    let hints = data.suspects(&result);
    let raw: Vec<_> = hints.iter().map(|h| Site::from(h).text(&result)).collect();
    assert_eq!(
        raw,
        [
            "周宁〔2021：12〕",
            "周宁〔2021：12〕",
            "见周宁〔2021：12〕",
            "周宁等〔2021：12〕"
        ]
    );
    assert_eq!((result.stats().matched, result.citations.len()), (0, 1));
    assert_eq!(result.citations[0].status, CitationStatus::Ambiguous);
    for h in &hints {
        data.change(&result, &[Site::from(h)], true).unwrap();
    }
}

#[test]
fn corrections_missing_byline_review_only_for_enabled_rule() {
    let path=exercise_manuscript("资料来源详见刘云〔2018：23〕。\n读者可另见周宁〔2021：12〕。\n测量区间〔2018：2021〕。\n详见见周宁〔2021：12〕。\n参考文献\n刘云，2018，《社区访谈》。");
    let mut data = Corrections::default();
    let original = citemate::check_document(&path, &Default::default()).unwrap();
    assert_eq!(data.suspects(&original), original.missing_citations());
    let before = original.missing_citations();
    assert!(before
        .iter()
        .all(|h| Site::from(h).text(&original) != "周宁〔2021：12〕"));
    data.rules
        .push(Rule::from_text("林远〔2019：17–19〕").unwrap());
    data.paused = true;
    assert_eq!(data.suspects(&original), before);
    data.paused = false;
    let numbered = exercise_manuscript(
        "参见文献[1]。\n读者可另见周宁〔2021：12〕。\n参考文献\n[1] 刘云，2018，《社区访谈》。",
    );
    let numeric = citemate::check_with_corrections(
        &numbered,
        &CheckOptions {
            citation_style: CitationStyle::Numeric,
            ..Default::default()
        },
        &mut data,
    )
    .unwrap()
    .0;
    assert_eq!(numeric.stats().matched, 1);
    assert_eq!(data.suspects(&numeric), numeric.missing_citations());
    let mixed = citemate::check_with_corrections(&numbered, &Default::default(), &mut data)
        .unwrap()
        .0;
    assert_eq!(mixed.citation_style, CitationStyle::Numeric);
    let pending = data.suspects(&mixed);
    assert_eq!(pending.len(), 1);
    assert_eq!(Site::from(&pending[0]).text(&mixed), "周宁〔2021：12〕");
    assert_eq!((mixed.stats().matched, mixed.citations.len()), (1, 1));
    let result = citemate::check_with_corrections(&path, &Default::default(), &mut data)
        .unwrap()
        .0;
    let hints = data.suspects(&result);
    let raw: Vec<_> = hints.iter().map(|h| Site::from(h).text(&result)).collect();
    assert_eq!(raw, ["周宁〔2021：12〕", "见周宁〔2021：12〕"]);
    assert!(hints.iter().all(|h| h.candidate_ids.is_empty()));
    assert_eq!((result.stats().matched, result.citations.len()), (1, 1));
    let site = Site::from(&hints[0]);
    let mut edits = data.change(&result, &[site], true).unwrap();
    let updated = citemate::check_with_corrections(&path, &Default::default(), &mut edits)
        .unwrap()
        .0;
    assert_eq!((updated.stats().matched, updated.citations.len()), (1, 2));
    assert_eq!(updated.citations[1].status, CitationStatus::Missing);
    assert_eq!(updated.references[0].used_by, [1]);
    let mut exclude = data.change(&result, &[site], false).unwrap();
    let excluded = citemate::check_with_corrections(&path, &Default::default(), &mut exclude)
        .unwrap()
        .0;
    assert_eq!(exclude.suspects(&excluded).len(), 1);
}

fn open(path: &Path, prefs: &Path) -> Window {
    let mut w = Window::setup(egui::vec2(1080., 840.), Theme::Dark, 16);
    w.app.preference_path = Some(prefs.to_owned());
    w.app.correction_store.load(prefs);
    w.frame(vec![]);
    w.drop_manuscript(path);
    w.click("开始核查");
    w
}

#[test]
fn corrections_batch_reload_movement_and_unresolved_locations() {
    let path = exercise_manuscript(PAPER);
    let prefs = path.with_extension("json");
    let mut w = open(&path, &prefs);
    let before = crate::job::version(&path).unwrap();
    let second = w.checked_document().result.body[1].location.clone();
    w.click("疑似漏识别 3 处");
    w.click(CHECK);
    w.click("查看相似写法 2 处");
    w.click(&second);
    w.click("返回原文");
    assert_eq!(w.checked_document().result.stats().matched, 1);
    w.click("查看相似写法 2 处");
    w.click(&second);
    w.click("核查所选 1 处");
    assert_eq!(w.checked_document().result.references[0].used_by, [1, 2]);
    assert_eq!(w.checked_document().result.citations.len(), 2);
    w.key(Modifiers::CTRL, Key::Z);
    w.finish_pending();
    assert_eq!(w.checked_document().result.references[0].used_by, [1]);
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    assert_eq!(w.checked_document().result.references[0].used_by, [1]);
    assert_eq!(crate::job::version(&path).unwrap(), before);
    let db = fs::read_to_string(path.with_file_name("corrections.json")).unwrap();
    assert!(!db.contains("春山") && !db.contains("docx") && db.contains("17–19"));
    let moved = exercise_manuscript(&format!("新增的段落。\n{PAPER}"));
    fs::copy(moved, &path).unwrap();
    let mut w = open(&path, &prefs);
    assert_eq!(
        w.checked_document().result.citations[0]
            .paragraph
            .block_index,
        w.checked_document().result.body[1].block_index
    );
    w.click("历史纠错 1 处");
    w.click("暂停正文纠错");
    assert_eq!(w.checked_document().result.citations.len(), 0);
    w.click("恢复纠错");
    assert_eq!(w.checked_document().result.stats().matched, 1);
    let duplicate = exercise_manuscript(&format!("详见林远〔2019：17–19〕。\n{PAPER}"));
    fs::copy(duplicate, &path).unwrap();
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    assert_eq!(w.checked_document().result.citations.len(), 0);
    w.click("纠错待核 1");
    w.label("待核对 · 位置或核查条件已变化，请重新选取。");
    w.click("删除这条记忆");
    assert!(w.app.desk.reader.editor.data.edits.is_empty());
}

#[test]
fn corrections_personal_rule_requires_opt_in_and_local_exclusion_wins() {
    let path = exercise_manuscript(PAPER);
    let prefs = path.with_extension("json");
    let other = exercise_manuscript(
        "详见刘云〔2018：23〕。\n测量区间〔2018：2021〕。\n参考文献\n刘云，2018，《甲》。",
    );
    let mut w = open(&path, &prefs);
    w.click("疑似漏识别 3 处");
    w.click(CHECK);
    assert_eq!(
        open(&other, &prefs)
            .checked_document()
            .result
            .stats()
            .matched,
        0
    );
    w.scroll_text("本稿预计新增识别 1 处");
    w.click("以后自动识别");
    w.label("已记住这种写法");
    assert_eq!(w.checked_document().result.stats().matched, 2);
    w.scroll_text("本稿新增识别 1 处");
    let restored = open(&path, &prefs);
    restored.label("历史纠错 1 · 自动识别 1");
    assert_eq!(
        restored.checked_document().result.references[0].used_by,
        [1, 2]
    );
    let mut second = open(&other, &prefs);
    assert_eq!(second.checked_document().result.references[0].used_by, [1]);
    second.click("自动识别 1 处");
    second.label("个人规则自动识别 1 处");
    second.click("返回原文");
    second.key(Modifiers::CTRL, Key::F);
    second.frame(vec![Event::Text("刘云".into())]);
    second.frame(vec![]);
    second.label("依据个人规则 · 作者〔年份：页码〕");
    second.click("这不是引文");
    assert!(second.checked_document().result.citations.is_empty());
    second.key(Modifiers::NONE, Key::F5);
    second.finish_pending();
    assert!(second.checked_document().result.citations.is_empty());
    second.click("历史纠错 1 处");
    second.click("删除这条记忆");
    assert_eq!(second.checked_document().result.stats().matched, 1);
    second.click("停用此规则");
    assert!(second.checked_document().result.citations.is_empty());
    assert_eq!(
        open(&path, &prefs)
            .checked_document()
            .result
            .stats()
            .matched,
        1
    );
}

fn drag(w: &mut Window, paragraph: &str, raw: &str, reverse: bool) {
    let t = w
        .output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.job.text == paragraph => Some(t),
            _ => None,
        })
        .unwrap();
    let glyphs: Vec<_> = t
        .galley
        .rows
        .iter()
        .flat_map(|row| {
            row.glyphs.iter().map(|g| {
                let origin = t.pos + row.pos.to_vec2();
                (
                    origin + egui::vec2(g.pos.x + 0.5, row.size.y / 2.),
                    origin + egui::vec2(g.max_x() - 0.5, row.size.y / 2.),
                )
            })
        })
        .collect();
    let first = paragraph[..paragraph.find(raw).unwrap()].chars().count();
    let mut a = glyphs[first].0;
    let mut b = glyphs[first + raw.chars().count() - 1].1;
    if reverse {
        std::mem::swap(&mut a, &mut b)
    }
    let pointer = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: Modifiers::NONE,
    };
    w.frame(vec![Event::PointerMoved(a), pointer(a, true)]);
    w.frame(vec![Event::PointerMoved(b)]);
    w.frame(vec![pointer(b, false)]);
    w.frame(vec![]);
    w.label(raw);
}

#[test]
fn corrections_drag_forward_and_reverse_over_marks_in_actual_reader() {
    let raw = "林远（2019年）";
    let line = format!("🙂{}见{raw}。", "说明".repeat(13));
    let draft = format!("{line}\n参考文献\n林远，2019，《春山》。");
    let path = exercise_manuscript(&draft);
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Light, 18);
    w.frame(vec![]);
    w.drop_manuscript(&path);
    w.click("开始核查");
    w.click("全文查漏");
    w.click("引文纠错");
    drag(&mut w, &line, raw, true);
    let confirm = w.label("设为引文").center();
    w.click_at(confirm);
    w.click_at(confirm);
    assert_eq!(w.checked_document().result.stats().matched, 1);
    let longer = format!("见{raw}");
    drag(&mut w, &line, &longer, false);
    let adjust = w.label("修正识别范围").center();
    w.click_at(adjust);
    w.click_at(adjust);
    let doc = w.checked_document();
    assert_eq!(doc.result.citations.len(), 1);
    assert_eq!(doc.result.citations[0].authors, ["见林远"]);
    assert_eq!(doc.result.stats().matched, 0);
    drag(&mut w, &line, raw, true);
    w.click("修正识别范围");
    assert_eq!(w.checked_document().result.references[0].used_by, [1]);
}

#[test]
fn corrections_reader_table_undo_reveals_unmarked_selection_after_collapse() {
    let raw = "林远（2019年）";
    let line = format!("🙂说明见{raw}。");
    let cell = |text: &str| format!("<w:tc><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>");
    let cells = cell("观察起点") + &cell("中间列").repeat(6) + &cell(&line);
    let path = test_frame::manuscript(&format!(
        "<w:tbl><w:tr>{cells}</w:tr></w:tbl>
        <w:p><w:r><w:t>表后正文</w:t></w:r></w:p>
        <w:p><w:r><w:t>参考文献</w:t></w:r></w:p>
        <w:p><w:r><w:t>林远，2019，《春山》。</w:t></w:r></w:p>"
    ));
    let before = crate::job::version(&path).unwrap();
    let mut w = open(&path, &path.with_extension("json"));
    w.click("全文查漏");
    w.click("展开表格 1");
    let point = w.label("观察起点").center();
    w.wheel_at(point, egui::vec2(-1200., 0.));
    w.label(&line);
    drag(&mut w, &line, raw, true);
    w.click("设为引文");
    let doc = w.checked_document();
    assert_eq!(doc.result.stats().matched, 1);
    assert_eq!(
        doc.result.citations[0].paragraph.location,
        "表格 1 第 1 行第 8 列 段落 1"
    );
    w.click("收起表格 1");
    w.label("展开表格 1");
    w.click("撤销");
    w.finish_pending();
    assert!(w.checked_document().result.citations.is_empty());
    w.label("收起表格 1");
    w.label(&line);
    w.label(raw);
    w.click("收起表格 1");
    w.label("展开表格 1");
    w.label("表后正文");
    assert_eq!(crate::job::version(&path).unwrap(), before);
}

#[test]
fn corrections_exact_repetition_and_number_group_and_ambiguous_evidence() {
    let line = "详见林远（2019，第17页），另见林远（2019，第17页）。";
    let src = exercise_manuscript(&format!(
        "{line}\n参见文献〔1–2〕。\n参考文献\n[1] 林远，2019，《甲》。\n[2] 林远，2019，《乙》。"
    ));
    let check = |data: &mut Corrections| {
        citemate::check_with_corrections(&src, &CheckOptions::default(), data)
            .unwrap()
            .0
    };
    let mut data = Corrections::default();
    let first = check(&mut data);
    let hints = first.missing_citations();
    assert_eq!(hints.len(), 3);
    let sites: Vec<_> = hints.iter().map(Site::from).collect();
    data = data.change(&first, &sites[..1], false).unwrap();
    let result = check(&mut data);
    assert_eq!(data.suspects(&result), hints[1..]);
    assert_eq!(
        result
            .rows
            .iter()
            .filter(|r| r.raw_text == "林远（2019，第17页）")
            .count(),
        1
    );
    data = data.change(&result, &sites[1..], true).unwrap();
    let result = check(&mut data);
    assert_eq!(result.citations.len(), 3);
    assert_eq!(result.citations[0].status, CitationStatus::Ambiguous);
    assert_eq!(result.references[0].used_by, [2]);
    assert_eq!(result.references[1].used_by, [3]);
    assert!(data.suspects(&result).is_empty());
    assert!(data.change(&result, &sites[2..], true).is_err());
    let all = Site {
        block: sites[0].block,
        span: (sites[0].span.0, sites[1].span.1),
    };
    assert!(data.change(&result, &[all], true).is_err());
    assert!(Rule::from_text("林远〔2019：17〕").is_some());
    assert!(Rule::from_text("调查年度（2020）").is_none());
}

#[test]
fn corrections_keep_title_evidence_and_follow_note_reading_order() {
    let src=exercise_manuscript("据《城市观察报告》（２０１８）。\n另见周宁〔2021：13〕。\n参考文献\n郑星（2018）《城市观察报告》。\n周宁，2021，《甲》。");
    let mut result = citemate::check_document(&src, &Default::default()).unwrap();
    let data = Corrections {
        reminders: vec!["未出现的原文".into()],
        ..Default::default()
    };
    let hints = result.missing_citations();
    assert_eq!(hints[0].candidate_ids, [1]);
    assert!(data
        .change(&result, &[Site::from(&hints[0])], true)
        .unwrap_err()
        .to_string()
        .contains("报告题名"));
    result.body[0].block_index = 90;
    result.body[0].story = "脚注".into();
    assert_eq!(data.suspects(&result), result.missing_citations());
    assert_eq!(data.suspects(&result)[0].block_index, 90);
}

#[test]
fn corrections_reminder_respects_year_suffix_and_glued_numbers() {
    let src = exercise_manuscript(
        "林远，2019a。\n林远，2019b2011。\n林远，2019ａ。\n参考文献\n林远，2019，《甲》。",
    );
    let result = citemate::check_document(&src, &Default::default()).unwrap();
    let raw = "林远，2019";
    let data = Corrections {
        reminders: vec![raw.into()],
        ..Default::default()
    };
    for p in &result.body {
        assert!(data
            .change(
                &result,
                &[Site {
                    block: p.block_index,
                    span: (0, raw.len())
                }],
                true
            )
            .is_err());
    }
    assert_eq!(data.suspects(&result), result.missing_citations());
}

#[test]
fn corrections_reject_partial_numbers_joined_years_and_conflicting_style() {
    let src=exercise_manuscript("文献[12]，抽样时间2020。\nLi, 2011n2011\n参见文献〔2〕。\n参考文献\n[1] Lin, J. (2011). Study.\n[2] 周宁，2018，《乙》。\n[12] 林远，2019，《甲》。");
    let result = citemate::check_document(&src, &CheckOptions::default()).unwrap();
    let data = Corrections::default();
    for (i, raw) in [(0, "2"), (0, "20"), (1, "Li, 2011n2011")] {
        let p = &result.body[i];
        let a = p.text.find(raw).unwrap();
        let site = Site {
            block: p.block_index,
            span: (a, a + raw.len()),
        };
        assert!(data.change(&result, &[site], true).is_err());
    }
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Light, 16);
    w.frame(vec![]);
    w.drop_manuscript(&src);
    w.app.form.citation_style = CitationStyle::AuthorYear;
    w.click("开始核查");
    let before = w.checked_document();
    w.click("全文查漏");
    w.key(Modifiers::CTRL, Key::F);
    w.frame(vec![Event::Text("〔2〕".into())]);
    w.frame(vec![]);
    w.click(CHECK);
    assert!(w
        .app
        .desk
        .reader
        .editor
        .error
        .as_ref()
        .unwrap()
        .contains("核查条件冲突"));
    assert!(Arc::ptr_eq(&before, &w.checked_document()));
    assert!(w.app.desk.reader.editor.data.edits.is_empty());
}

#[test]
fn corrections_range_then_exclude_and_export_missing_or_strict() {
    let src = exercise_manuscript(
        "详见林远（2019）。\n另见夏安〔2017：13〕。\n参考文献\n林远，2019，《甲》。",
    );
    let before = crate::job::version(&src).unwrap();
    let check = |data: &mut Corrections| {
        citemate::check_with_corrections(&src, &Default::default(), data)
            .unwrap()
            .0
    };
    let mut edits = Corrections::default();
    let first = check(&mut edits);
    let p = &first.body[0];
    let site = Site {
        block: p.block_index,
        span: ("详".len(), p.text.len() - "。".len()),
    };
    let missing = Site::from(&first.missing_citations()[0]);
    edits = edits.change(&first, &[site, missing], true).unwrap();
    let corrected = check(&mut edits);
    assert_eq!(corrected.citations[0].authors, ["见林远"]);
    assert!(corrected.references[0].used_by.is_empty());
    edits = edits.change(&corrected, &[site], false).unwrap();
    let excluded = check(&mut edits);
    assert_eq!(excluded.citations.len(), 1);
    assert_eq!(excluded.citations[0].authors, ["夏安"]);
    assert!(excluded.citations[0].matched_reference_ids.is_empty());
    assert_eq!(edits.applied.len(), 2);
    let csv = src.with_extension("csv");
    citemate::write_report(&excluded.rows, &csv, &src, false).unwrap();
    let report = fs::read_to_string(csv).unwrap();
    assert!(report.contains("夏安〔2017：13〕") && report.contains("缺失条目"));
    let out = src.with_extension("标记.docx");
    let highlighted = citemate::write_highlighted_docx(
        &src,
        &out,
        &excluded.citations,
        &excluded.references,
        RevisionView::Final,
    )
    .unwrap();
    assert_eq!((highlighted.highlighted, highlighted.skipped), (1, 0));
    let read_back = citemate::check_with_corrections(&out, &Default::default(), &mut edits)
        .unwrap()
        .0;
    let again = src.with_extension("回读.csv");
    citemate::write_report(&read_back.rows, &again, &out, false).unwrap();
    assert_eq!(fs::read_to_string(again).unwrap(), report);
    assert_eq!(crate::job::version(&src).unwrap(), before);
}

#[test]
fn corrections_stale_document_keeps_previous_results_and_disk_state() {
    let path = exercise_manuscript(PAPER);
    let mut w = open(&path, &path.with_extension("json"));
    w.click("疑似漏识别 3 处");
    let previous = w.checked_document();
    fs::copy(exercise_manuscript(&format!("新段。\n{PAPER}")), &path).unwrap();
    let before = crate::job::version(&path).unwrap();
    w.click(CHECK);
    assert!(Arc::ptr_eq(&previous, &w.checked_document()));
    assert!(w
        .app
        .desk
        .reader
        .editor
        .error
        .as_ref()
        .unwrap()
        .contains("F5"));
    assert!(!path.with_file_name("corrections.json").exists());
    assert_eq!(crate::job::version(&path).unwrap(), before);
}

#[test]
fn corrections_exact_reminder_never_auto_matches_and_settings_can_disable_it() {
    let raw = "Li（2019年）";
    let source = exercise_manuscript(&format!("例文{raw}。\n参考文献\nLi, A. (2019). One."));
    let prefs = source.with_extension("json");
    let mut w = open(&source, &prefs);
    w.click("全文查漏");
    drag(&mut w, &format!("例文{raw}。"), raw, false);
    w.click("设为引文");
    let word = w.label("定位到 Word");
    w.click("以后提示相同原文");
    assert_eq!(word, w.label("定位到 Word"));
    w.label("已开启同文提醒");
    let other = exercise_manuscript(&format!(
        "另见{raw}。\nA{raw}。\n参考文献\nLi, A. (2019). One."
    ));
    let mut second = open(&other, &prefs);
    let doc = second.checked_document();
    assert!(doc.result.citations.is_empty());
    assert!(doc.result.missing_citations().is_empty());
    assert_eq!(
        second
            .app
            .desk
            .reader
            .editor
            .data
            .suspects(&doc.result)
            .len(),
        1
    );
    second.click("疑似漏识别 1 处");
    second.label("与个人记录的引文写法相同，请核对。");
    second.click("这不是引文");
    assert!(second
        .app
        .desk
        .reader
        .editor
        .data
        .suspects(&doc.result)
        .is_empty());
    second.click("撤销");
    second.click("更多");
    second.click("应用设置");
    second.wheel(egui::vec2(0., -650.));
    second.click("停止提示");
    second.click("←  返回核查结果");
    assert!(second
        .app
        .desk
        .reader
        .editor
        .data
        .suspects(&doc.result)
        .is_empty());
    assert!(open(&other, &prefs)
        .app
        .desk
        .reader
        .editor
        .data
        .reminders
        .is_empty());
}

#[test]
fn corrections_recheck_journal_example_without_writing_it() {
    let path = test_frame::journal_example();
    let before = crate::job::version(&path).unwrap();
    let original = citemate::check_document(&path, &Default::default()).unwrap();
    assert_eq!(original.stats().matched, 77);
    let c = original
        .citations
        .iter()
        .find(|c| {
            c.status == CitationStatus::Matched
                && original
                    .citations
                    .iter()
                    .filter(|o| {
                        o.paragraph.block_index == c.paragraph.block_index && o.span == c.span
                    })
                    .count()
                    == 1
        })
        .unwrap();
    let site = Site {
        block: c.paragraph.block_index,
        span: c.span.unwrap(),
    };
    let entry = c.matched_reference_ids[0] - 1;
    let mut data = Corrections::default()
        .change(&original, &[site], false)
        .unwrap();
    let after = citemate::check_with_corrections(&path, &Default::default(), &mut data)
        .unwrap()
        .0;
    assert_eq!((after.stats().matched, after.citations.len()), (76, 80));
    assert_eq!(
        after.references[entry].used_by.len() + 1,
        original.references[entry].used_by.len()
    );
    assert_eq!(crate::job::version(&path).unwrap(), before);
}

#[test]
fn corrections_preserve_legacy_marks_and_match_totals_in_all_reader_sizes() {
    let path = exercise_manuscript(PAPER);
    let doc = super::super::replacement_source(path);
    for mode in [Theme::Light, Theme::Dark] {
        for (width, height) in [(920., 700.), (1080., 840.), (1366., 768.), (1920., 1080.)] {
            for reading in [14, 16, 18] {
                let mut w = Window::results(&doc, egui::vec2(width, height), mode, reading);
                w.click("疑似漏识别 3 处");
                w.label(CHECK);
                w.label("这不是引文");
                w.label("引文纠错");
                w.click("仅做标记");
                w.click("记为漏识别");
                assert!(w.checked_document().result.citations.is_empty());
                w.click("下一处疑点");
                w.click(CHECK);
                assert_eq!(w.checked_document().result.stats().matched, 1);
                w.label("已确认为引文");
                w.label("以后自动识别");
                w.click("查看相似写法 2 处");
                w.click("全选");
                w.label("核查所选 2 处");
                w.click("取消全选");
                w.click("返回原文");
                w.click("撤销");
                assert!(w.checked_document().result.citations.is_empty());
                w.click("问题清单");
                w.label("疑似漏识别 2 处 · 已记 1 处");
            }
        }
    }
}
