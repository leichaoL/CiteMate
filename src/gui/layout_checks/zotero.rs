use super::*;
use crate::gui::zotero::{Panel, TestRequest};
use citemate::zotero::{Evidence, Fields, Report, Row, Status};

fn sample() -> Arc<CheckedDocument> {
    let doc = replacement_document(concat!(
        "<w:p><w:r><w:t>已有研究（张三，2021；王明，2022）。</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>参考文献</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>张三. 城市交通研究[J]. 甲学报, 2021, 16(1):23-30.</w:t></w:r></w:p>"
    ));
    assert_eq!(doc.result.citations[0].status, CitationStatus::Matched);
    assert_eq!(doc.result.citations[1].status, CitationStatus::Missing);
    doc
}

fn report() -> Report {
    let row = |status, original: &str| Row {
        id: if status == Status::Title { 1 } else { 2 },
        location: "正文段落 3".into(),
        original: original.into(),
        status,
        fields: Fields {
            authors: "张三".into(),
            issue: "1".into(),
            ..Default::default()
        },
        evidence: vec![Evidence {
            item_key: if status == Status::Title {
                "ABC23456"
            } else {
                "WX34BC89"
            }
            .into(),
            reference_id: (status == Status::Title).then_some(1),
            fields: Fields {
                authors: "张三".into(),
                issue: "2".into(),
                title: "城市轨道交通的公共政策与城市发展".repeat(10),
                doi: "10.1234/abc".into(),
                ..Default::default()
            },
            reason: "同题名".into(),
            differences: vec!["期"],
        }],
        doi_available: status == Status::Title,
        note: String::new(),
    };
    Report {
        version: 2,
        library_size: 2,
        references: vec![row(Status::Title, "文末条目原文")],
        questions: vec![row(Status::Suggestion, "一条引文疑点")],
    }
}

const SWITCH: &str = "连接本机 Zotero";
const API_REMINDER: &str = "请确认已在 Zotero 中开启本地 API";
const API_STEPS: &str =
    "在 Zotero 的「设置 → 高级」中勾选「允许此计算机上的其他应用程序与 Zotero 通讯」。";
const LOADING: &str = "正在核验个人库…";
const LINK: &str = "在 Zotero 中查看";
fn toggle(w: &mut Window) {
    w.ctx.enable_accesskit();
    w.click("更多");
    w.click("应用设置");
    w.wheel(egui::vec2(0., -450.));
    w.control(egui::Role::CheckBox, SWITCH);
    assert_eq!(w.shows(API_REMINDER), w.app.zotero_enabled);
    w.click(SWITCH);
    if w.app.zotero_enabled {
        let switch = w.control(egui::Role::CheckBox, SWITCH);
        let reminder = w.label(API_REMINDER);
        assert!(switch.right() < reminder.left() && switch.y_range().contains(reminder.center().y));
        assert!(w.label(API_STEPS).top() > reminder.bottom());
    } else {
        assert!(!w.shows(API_REMINDER) && !w.shows(API_STEPS));
    }
}

fn panel(w: &mut Window) -> &mut Panel {
    &mut w.app.session.result.as_mut().unwrap().zotero
}

fn request(w: &mut Window) -> TestRequest {
    let requests = panel(w).requests.as_mut().unwrap();
    assert_eq!(requests.len(), 1);
    requests.pop().unwrap()
}

fn enable(w: &mut Window) -> TestRequest {
    panel(w).requests = Some(Vec::new());
    toggle(w);
    assert!(w.app.zotero_enabled);
    assert!(panel(w).requests.as_ref().unwrap().is_empty());
    w.click("←  返回核查结果");
    assert!(!w.app.page_blocked());
    request(w)
}

#[test]
fn zotero_evidence_is_inline_without_a_second_window() {
    let mut w = Window::results(&sample(), egui::vec2(1080., 840.), Theme::Light, 14);
    let (tx, _) = enable(&mut w);
    tx.send(Ok(report())).unwrap();
    w.frame(vec![]);
    w.label("库内对应 1 / 1");
    w.click("更多");
    assert!(!w.shows("Zotero 文献库核验…"));
}

#[test]
fn zotero_starts_disabled_and_can_be_enabled_from_home() {
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Light, 14);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preferences.json");
    w.app.preference_path = Some(path.clone());
    let saved =
        || serde_json::from_slice::<serde_json::Value>(&std::fs::read(&path).unwrap()).unwrap();
    w.frame(vec![]);
    assert!(!w.app.zotero_enabled);
    toggle(&mut w);
    assert_eq!(saved()["zotero_enabled"], true);
    w.click("←  返回首页");
    assert!(w.app.session.result.is_none());
    toggle(&mut w);
    assert_eq!(saved()["zotero_enabled"], false);
    assert_eq!(saved()["reading"], 14);
}

#[test]
fn zotero_toggle_preserves_the_review_position_and_marks() {
    use super::return_path::{counter, review_window};
    let mut w = review_window();
    let before = counter(&w);
    w.key(Modifiers::NONE, Key::Space);
    let marked = counter(&w);
    assert_eq!(marked.1, before.1 - 1);
    let (_tx, _) = enable(&mut w);
    assert_eq!(counter(&w), marked);
    toggle(&mut w);
    w.click("←  返回核查结果");
    assert_eq!(counter(&w), marked);
    assert_eq!(w.app.desk.query, "2018");
    w.key(Modifiers::CTRL, Key::Z);
    w.frame(vec![]);
    assert_eq!(counter(&w), before);
}

#[test]
fn zotero_disabling_discards_the_active_task_and_cached_result() {
    let doc = sample();
    let mut w = Window::results(&doc, egui::vec2(920., 700.), Theme::Light, 14);
    assert!(!w.shows("Zotero") && !w.shows(LINK));
    let (late, old) = enable(&mut w);
    w.label(LOADING);
    assert_eq!(old.strong_count(), 1);
    toggle(&mut w);
    assert_eq!(old.strong_count(), 0);
    w.click("←  返回核查结果");
    w.app.desk.show_references(&doc.result);
    w.frame(vec![]);
    assert!(!w.shows("Zotero") && !w.shows(LINK));
    let (tx, _) = enable(&mut w);
    assert!(late.send(Ok(report())).is_err());
    tx.send(Ok(report())).unwrap();
    w.frame(vec![]);
    w.label(LINK);
    w.click("全部文献 1");
    w.click("库内未找到 0");
    w.label("没有符合条件的记录");
    w.click("核查设置");
    toggle(&mut w);
    w.click("←  返回首页");
    w.click("返回结果");
    assert!(panel(&mut w).report().is_none() && !w.shows(LINK));
    w.label("第 1 条　1 次引用");
    let (_new, _) = enable(&mut w);
    w.label(LOADING);
    assert!(!w.shows(LINK));
}

fn command(w: &mut Window, pos: egui::Pos2) -> egui::OutputCommand {
    for pressed in [true, false] {
        w.frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }
    w.output.platform_output.commands.pop().unwrap()
}

fn click_link(w: &mut Window, key: &str) {
    let pos = w.label(LINK).center();
    let egui::OutputCommand::OpenUrl(link) = command(w, pos) else {
        panic!("未发送条目链接")
    };
    assert_eq!(link.url, format!("zotero://select/library/items/{key}"));
}

#[test]
fn zotero_inline_evidence_fits_and_keeps_review_navigation() {
    let doc = sample();
    for (x, y) in [(920., 700.), (1080., 840.), (1366., 768.), (1920., 1080.)] {
        for theme in [Theme::Light, Theme::Dark] {
            for size in [14, 16, 18] {
                let mut w = Window::results(&doc, egui::vec2(x, y), theme, size);
                let (tx, _) = enable(&mut w);
                w.label(LOADING);
                tx.send(Ok(report())).unwrap();
                w.frame(vec![]);
                w.label("Zotero 候选 · 署名和年份相符");
                w.label(LINK);
                assert!(w.app.can_export() && !w.app.page_blocked());
                w.click("待核对文献 1");
                for label in [
                    "库内对应 1 / 1",
                    "返回问题",
                    "重新核验",
                    "Zotero · 题名等对应",
                    "期号不同",
                    "原稿 1",
                    "Zotero 2",
                    "库有 DOI　10.1234/abc",
                    "复制 DOI",
                    LINK,
                ] {
                    w.label(label);
                }
                assert!(!w.shows("原稿提取") && !w.shows("展开书目"));
                w.click("返回问题");
                w.click("原文旁注");
                w.label("Zotero 候选 · 署名和年份相符");
                w.label(LINK);
                w.click("问题清单");
                w.key(Modifiers::CTRL, Key::S);
                assert!(w.app.export.is_open());
                w.key(Modifiers::NONE, Key::Escape);
                assert!(!w.app.export.is_open());
            }
        }
    }
}

#[test]
fn zotero_real_buttons_emit_only_the_selected_item_or_doi() {
    let mut w = Window::results(&sample(), egui::vec2(1080., 840.), Theme::Dark, 16);
    let (tx, _) = enable(&mut w);
    tx.send(Ok(report())).unwrap();
    w.frame(vec![]);
    click_link(&mut w, "WX34BC89");
    w.click("原文旁注");
    click_link(&mut w, "WX34BC89");
    w.click("待核对文献 1");
    click_link(&mut w, "ABC23456");
    let pos = w.label("复制 DOI").center();
    assert!(matches!(command(&mut w,pos),egui::OutputCommand::CopyText(s) if s=="10.1234/abc"));
    w.click("待核对文献 1");
    w.click("库有 DOI 1");
    w.key(Modifiers::CTRL, Key::F);
    w.frame(vec![Event::Text("10.1234/abc".into())]);
    w.label(LINK);
    w.frame(vec![Event::Text("x".into())]);
    w.label("没有符合条件的记录");
    w.click("返回问题");
    assert!(w.app.desk.query.is_empty() && w.app.desk.margin);
}

#[test]
fn zotero_missing_volume_and_article_number_show_together() {
    let mut w = Window::results(&sample(), egui::vec2(1080., 840.), Theme::Light, 14);
    let (tx, _) = enable(&mut w);
    let mut r = report();
    let row = &mut r.references[0];
    row.note = "未提取到页码或文章号，请对照原文和库内卷页。".into();
    row.evidence[0].fields.volume = "42".into();
    row.evidence[0].fields.pages = "123456".into();
    tx.send(Ok(r)).unwrap();
    w.frame(vec![]);
    w.click("待核对文献 1");
    w.label("Zotero 卷号　42");
    w.label("Zotero 页码或文章号　123456");
}

#[test]
fn zotero_versions_keep_distinct_targets_and_invalid_keys_are_inert() {
    let mut w = Window::results(&sample(), egui::vec2(1366., 1050.), Theme::Light, 14);
    let (tx, _) = enable(&mut w);
    let mut r = report();
    let row = &mut r.references[0];
    row.status = Status::Candidate;
    row.doi_available = false;
    let e = &mut row.evidence[0];
    e.fields.title = "同一文献的预印本".into();
    e.fields.year = "2021".into();
    let mut second = e.clone();
    second.item_key = "PK82ER42".into();
    second.fields.year = "2024".into();
    row.evidence.push(second);
    tx.send(Ok(r)).unwrap();
    w.frame(vec![]);
    w.click("待核对文献 1");
    w.label("Zotero 候选 1 / 2");
    w.label("Zotero 候选 2 / 2");
    let positions = link_positions(&w);
    assert_eq!(positions.len(), 2);
    for (pos, key) in positions.into_iter().zip(["ABC23456", "PK82ER42"]) {
        assert!(
            matches!(command(&mut w,pos),egui::OutputCommand::OpenUrl(l) if l.url==format!("zotero://select/library/items/{key}"))
        );
    }
    w.click("重新核验");
    let (tx, _) = request(&mut w);
    let mut invalid = report();
    invalid.references[0].evidence[0].item_key = "AB?DE234".into();
    tx.send(Ok(invalid)).unwrap();
    w.frame(vec![]);
    w.label("条目标识无效");
    assert!(!w.shows(LINK));
}

#[test]
fn zotero_retry_refresh_and_stale_reply_are_local_to_the_page() {
    let doc = sample();
    let mut w = Window::results(&doc, egui::vec2(920., 700.), Theme::Light, 16);
    let (tx, _) = enable(&mut w);
    let failure = "Zotero 8.0.1 返回 API v4，核验需要本地 API v3。";
    tx.send(Err(failure.into())).unwrap();
    w.frame(vec![]);
    w.label(failure);
    assert!(w.app.can_export() && !w.shows(LINK));
    w.click("重试");
    let (tx, _) = request(&mut w);
    tx.send(Ok(report())).unwrap();
    w.frame(vec![]);
    w.label(LINK);
    w.click("重新核验");
    let (late, old) = request(&mut w);
    w.app.session.checked(doc);
    assert_eq!(old.strong_count(), 0);
    assert!(late.send(Ok(report())).is_err());
    panel(&mut w).requests = Some(Vec::new());
    w.frame(vec![]);
    let (next, _) = request(&mut w);
    let mut empty = report();
    empty.library_size = 0;
    empty.questions.clear();
    empty.references[0].status = Status::NotFound;
    empty.references[0].evidence.clear();
    next.send(Ok(empty)).unwrap();
    w.frame(vec![]);
    w.label("个人库中暂无可核验的文献");
    assert!(!w.shows(LINK));
    toggle(&mut w);
    w.click("←  返回核查结果");
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    assert!(w.app.session.result.is_some() && !w.shows("Zotero"));
}

fn link_positions(w: &Window) -> Vec<egui::Pos2> {
    w.output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.job.text == LINK => {
                let bounds = t.visual_bounding_rect();
                assert!(s.clip_rect.expand(1.).contains_rect(bounds));
                Some(bounds.center())
            }
            _ => None,
        })
        .collect()
}
