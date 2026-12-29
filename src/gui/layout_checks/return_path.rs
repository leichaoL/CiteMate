//! 往返问题、全文、统计及文献时，核查范围与人工标记应跟随当前文稿。
use super::*;

pub(super) fn review_window() -> Window {
    let doc = replacement_document(concat!(
        "<w:p><w:r><w:t>已有结论（陈禾，2018；周宁，2018；杜琪，2018）。</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>参考文献</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>陈禾. 交通研究[J]. 甲学报, 2019, 16(1):23-30.</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>周宁. 林业研究[J]. 乙学报, 2019, 16(1):23-30.</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>杜琪. 工业研究[J]. 丙学报, 2019, 16(1):23-30.</w:t></w:r></w:p>"
    ));
    let mut window = Window::results(&doc, egui::vec2(1080., 840.), Theme::Light, 14);
    window.key(Modifiers::CTRL, Key::F);
    window.frame(vec![Event::Text("2018".into())]);
    window.click("只看待复核");
    window.key(Modifiers::NONE, Key::ArrowDown);
    assert_eq!(window.app.desk.query, "2018");
    window
}

pub(super) fn counter(window: &Window) -> (usize, usize) {
    window
        .output
        .shapes
        .iter()
        .find_map(|item| {
            let egui::Shape::Text(t) = &item.shape else {
                return None;
            };
            let (a, b) = t.galley.job.text.split_once(" / ")?;
            Some((a.parse().ok()?, b.parse().ok()?))
        })
        .expect("列表进度")
}

#[test]
fn statistics_and_full_text_do_not_move_the_active_group() {
    let mut w = review_window();
    let before = counter(&w);
    assert_eq!(before.0, 2);
    w.click("原文旁注");
    w.click("全文查漏");
    assert!(w.app.desk.full_text);
    w.key(Modifiers::NONE, Key::Escape);
    assert!(w.app.desk.margin && !w.app.desk.full_text);
    w.click("问题清单");
    w.click("更多");
    w.click("核查统计");
    w.label("引文 3 处　文献 3 条");
    let diagnostics = w
        .app
        .session
        .result
        .as_ref()
        .unwrap()
        .document
        .result
        .rows
        .iter()
        .filter(|row| row.category() == Some(RowCategory::Diagnostic))
        .count();
    w.label(&format!("缺失 3　未引用 3　提示 {diagnostics}"));
    w.click("问题清单");
    assert!(w.app.desk.open);
    assert_eq!(w.app.desk.query, "2018");
    assert_eq!(counter(&w), before);
}

#[test]
fn escape_from_reference_writing_returns_to_the_filtered_issue() {
    let mut w = review_window();
    let before = counter(&w);
    assert_eq!(before.0, 2);
    w.click("原文旁注");
    w.click("文献写法");
    assert_eq!(counter(&w), (2, 3));
    assert!(w.app.desk.query.is_empty());
    w.key(Modifiers::NONE, Key::ArrowDown);
    assert_eq!(counter(&w), (3, 3));
    w.key(Modifiers::NONE, Key::Escape);
    assert!(w.app.desk.open && w.app.desk.margin);
    assert_eq!(w.app.desk.query, "2018");
    assert_eq!(counter(&w), before);
}

#[test]
fn undo_restores_the_group_and_filter_that_were_marked() {
    let mut w = review_window();
    let before = counter(&w);
    assert_eq!(before.0, 2);
    w.key(Modifiers::NONE, Key::Space);
    assert_eq!(counter(&w).1, before.1 - 1);
    w.key(Modifiers::CTRL, Key::Z);
    w.frame(vec![]);
    assert_eq!(w.app.desk.query, "2018");
    assert_eq!(counter(&w), before);
    w.key(Modifiers::NONE, Key::Space);
    assert_eq!(counter(&w).1, before.1 - 1);
}

#[test]
fn return_from_a_separate_search_keeps_the_issue_query_and_selection() {
    let mut w = review_window();
    let before = counter(&w);
    w.app.show_audit(DetailFilter::All, "杜琪".into());
    w.frame(vec![]);
    assert!(!w.app.desk.open);
    assert_eq!(w.app.desk.query, "杜琪");
    w.click("返回问题");
    assert!(w.app.desk.open);
    assert_eq!(w.app.desk.query, "2018");
    assert_eq!(counter(&w), before);
}

#[test]
fn filtered_and_marked_review_exports_the_full_csv_and_returns_to_the_same_place() {
    use std::fs;
    let mut w = review_window();
    let doc = Arc::clone(&w.app.session.result.as_ref().unwrap().document);
    let original = fs::read(&doc.input).unwrap();
    let expected = doc.input.with_extension("完整对照.csv");
    citemate::write_report(&doc.result.rows, &expected, &doc.input, false).unwrap();
    let before = counter(&w);
    w.key(Modifiers::NONE, Key::Space);
    let position = counter(&w);
    assert_eq!(position.1, before.1 - 1);
    w.key(Modifiers::CTRL, Key::S);
    w.click("高亮 Word 副本");
    w.click("CSV 明细");
    w.click("导出");
    let started = std::time::Instant::now();
    while w.app.export.running() {
        assert!(started.elapsed() < std::time::Duration::from_secs(30));
        std::thread::sleep(std::time::Duration::from_millis(5));
        w.app.export.poll();
    }
    w.frame(vec![]);
    w.frame(vec![]);
    w.label("导出完成");
    w.click("完成");
    assert!(!w.app.export.is_open());
    assert_eq!(w.app.desk.query, "2018");
    assert_eq!(counter(&w), position);
    let outputs = fs::read_dir(doc.input.parent().unwrap())
        .unwrap()
        .map(|item| item.unwrap().path())
        .filter(|p| p != &doc.input && p != &expected)
        .collect::<Vec<_>>();
    assert_eq!(outputs.len(), 1);
    assert_eq!(outputs[0].extension().unwrap(), "csv");
    let bytes = fs::read(&outputs[0]).unwrap();
    assert_eq!(bytes, fs::read(&expected).unwrap());
    let mut reader = csv::Reader::from_reader(&bytes[..]);
    assert_eq!(reader.records().count(), doc.result.rows.len());
    assert!(doc.result.rows.len() > position.1);
    assert_eq!(fs::read(&doc.input).unwrap(), original);
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
}
