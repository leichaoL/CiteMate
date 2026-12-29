use super::*;

fn long_table() -> PathBuf {
    let mut xml = String::from(
        r#"
    <w:p><w:r><w:t>表前论证（林远，2019）。</w:t></w:r></w:p>
    <w:tbl>
    <w:tr>
      <w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>两列合计</w:t></w:r></w:p></w:tc>
      <w:tc><w:p><w:r><w:t>第三列</w:t></w:r></w:p></w:tc>
    </w:tr>
    <w:tr>
      <w:tc><w:p><w:r><w:t>指标甲</w:t></w:r></w:p><w:p><w:r><w:t>指标乙</w:t></w:r></w:p></w:tc>
      <w:tc><w:p/></w:tc>
      <w:tc><w:p><w:r><w:t>同列</w:t></w:r></w:p></w:tc>
    </w:tr>
    <w:tr>
      <w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><w:t>纵向合并</w:t></w:r></w:p></w:tc>
      <w:tc><w:p><w:r><w:t>上期</w:t></w:r></w:p></w:tc>
    </w:tr>
    <w:tr>
      <w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc>
      <w:tc><w:p><w:r><w:t>下期</w:t></w:r></w:p></w:tc>
    </w:tr>"#,
    );
    for row in 3..=60 {
        xml.push_str("<w:tr>");
        for col in 1..=8 {
            let data = if (row, col) == (60, 8) {
                "末列命中（林远，2019）。".to_owned()
            } else {
                format!("{row}-{col}")
            };
            xml.push_str(&format!(
                "<w:tc><w:p><w:r><w:t>{data}</w:t></w:r></w:p></w:tc>"
            ));
        }
        xml.push_str("</w:tr>");
    }
    xml.push_str(
        "<w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl>
    <w:tbl><w:tr><w:tc><w:p><w:r><w:t>相邻表</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
    <w:p><w:r><w:t>表后正文</w:t></w:r></w:p>
    <w:p><w:r><w:t>参考文献</w:t></w:r></w:p>
    <w:p><w:r><w:t>林远，2019，《春山》，《示例学报》第3期。</w:t></w:r></w:p>",
    );
    test_frame::manuscript(&xml)
}

#[test]
fn reader_table_collapses_between_paragraphs_and_keeps_cell_positions() {
    let path = long_table();
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Light, 18);
    w.frame(vec![]);
    w.drop_manuscript(&path);
    w.click("开始核查");
    w.click("全文查漏");
    w.label("表前论证（林远，2019）。");
    w.label("表后正文");
    assert!(!w.shows("两列合计"));
    w.click("展开表格 1");
    let a = w.label("指标甲");
    let b = w.label("指标乙");
    assert!(a.bottom() < b.top());
    w.label("第三列");
    w.label("同列");
    // 字形左侧留白因字而异。对齐比较排版原点。

    let orig = |label: &str| {
        w.output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text == label => Some(t.pos),
                _ => None,
            })
            .unwrap()
    };
    assert!(
        (orig("第三列").x - orig("同列").x).abs() < 0.1,
        "{:?} {:?}",
        orig("第三列"),
        orig("同列")
    );
    assert!((orig("指标甲").y - orig("同列").y).abs() < 0.1);
    assert!(orig("下期").x > orig("纵向合并").x);
    assert!((orig("上期").x - orig("下期").x).abs() < 0.1);
    assert!(w.label("上期").bottom() < w.label("下期").top());
    let point = w.label("第三列").center();
    let before = w.label("表前论证（林远，2019）。");
    assert!(!w.shows("3-8"));
    w.wheel_at(point, egui::vec2(-1200., 0.));
    w.label("3-8");
    assert_eq!(w.label("表前论证（林远，2019）。"), before);
    w.click("收起表格 1");
    w.click("展开表格 2");
    w.label("相邻表");
    assert!(!w.shows("两列合计"));
}

#[test]
fn reader_table_search_and_click_reach_the_last_column_and_can_collapse() {
    let path = long_table();
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Dark, 18);
    w.frame(vec![]);
    w.drop_manuscript(&path);
    w.click("开始核查");
    w.click("全文查漏");
    w.key(Modifiers::CTRL, Key::F);
    w.frame(vec![Event::Text("末列命中".into())]);
    w.frame(vec![]);
    w.label("表格 1 第 62 行第 8 列 段落 1");
    w.label("末列命中（林远，2019）。");
    w.label("收起表格 1");
    let fill = palette_ctx(&w.ctx).success_soft;
    let band = w
        .output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.fill == fill && s.clip_rect.contains_rect(r.rect) => {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("最右列的引文应可点击");
    w.click_at(band.center());
    w.label("已匹配");
    w.label("表格 1 第 62 行第 8 列 段落 1");
    w.click("收起表格 1");
    w.frame(vec![]);
    w.label("展开表格 1");
    w.label("表后正文");
    assert!(!w.shows("末列命中（林远，2019）。"));
}

#[test]
fn reader_table_coordinates_respect_blank_and_nested_cells() {
    let path = test_frame::manuscript(
        r#"
    <w:tbl><w:tr><w:trPr><w:gridBefore w:val="1"/><w:gridAfter w:val="2"/></w:trPr>
    <w:tc><w:p><w:r><w:t>外层</w:t></w:r></w:p>
        <w:tbl><w:tr><w:tc><w:p><w:r><w:t>内层</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
        <w:p><w:r><w:t>后段</w:t></w:r></w:p>
    </w:tc><w:tc><w:p/></w:tc></w:tr></w:tbl>
    <w:p><w:r><w:t>表后正文（林远，2019）。</w:t></w:r></w:p>
    <w:p><w:r><w:t>参考文献</w:t></w:r></w:p>
    <w:p><w:r><w:t>林远，2019，《春山》，《示例学报》第3期。</w:t></w:r></w:p>"#,
    );
    let result = citemate::check_document(&path, &Default::default()).unwrap();
    let cells: Vec<_> = result
        .body
        .iter()
        .map(|p| p.table_cell.map(|c| (c.table, c.row, c.column, c.columns)))
        .collect();
    assert_eq!(
        cells,
        [
            Some((1, 1, 2, 5)),
            Some((2, 1, 1, 1)),
            Some((1, 1, 2, 5)),
            None
        ]
    );
    assert_eq!(result.body[2].location, "表格 1 第 1 行第 1 列 段落 2");
}

#[test]
fn reader_table_suspect_reveals_its_row_and_undo_keeps_the_audit() {
    let path = test_frame::manuscript(
        r#"
    <w:p><w:r><w:t>表前论证（林远，2019）。</w:t></w:r></w:p>
    <w:tbl><w:tr>
        <w:tc><w:p><w:r><w:t>年度 2023</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>详见林远〔2019：17–19〕。</w:t></w:r></w:p></w:tc>
    </w:tr></w:tbl>
    <w:p><w:r><w:t>表后正文</w:t></w:r></w:p>
    <w:p><w:r><w:t>参考文献</w:t></w:r></w:p>
    <w:p><w:r><w:t>林远，2019，《春山》，《示例学报》第3期。</w:t></w:r></w:p>"#,
    );
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Light, 18);
    w.frame(vec![]);
    w.drop_manuscript(&path);
    w.click("开始核查");
    let doc = w.checked_document();
    let stats = doc.result.stats();
    w.click("全文查漏");
    w.label("疑点 1 处");
    w.label("展开表格 1");
    w.click("下一处疑点");
    w.label("详见林远〔2019：17–19〕。");
    w.label("表格 1 第 1 行第 2 列 段落 1");
    w.click("仅做标记");
    w.click("记为漏识别");
    w.click("收起表格 1");
    w.click("撤销");
    w.label("收起表格 1");
    w.click("显示所有年份");
    w.label("年度 2023");
    w.key(Modifiers::NONE, Key::Escape);
    w.label("疑似漏识别 1 处");
    assert_eq!(stats, w.checked_document().result.stats());
    assert_eq!(crate::job::version(&path).unwrap(), doc.version);
}

#[test]
fn reader_table_controls_and_search_fit_all_reader_sizes() {
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Dark, 18);
    w.frame(vec![]);
    w.drop_manuscript(&long_table());
    w.click("开始核查");
    let doc = w.checked_document();
    for (width, height) in [(920., 700.), (1080., 840.), (1366., 768.), (1920., 1080.)] {
        for theme in [Theme::Light, Theme::Dark] {
            let mut w = Window::results(&doc, egui::vec2(width, height), theme, 16);
            w.click("全文查漏");
            for size in [14, 16, 18] {
                w.app.reading = size;
                w.frame(vec![]);
                w.label("展开表格 1");
                w.label("62 行有文字 · 8 列");
                w.label("引文 1 处");
                w.label("表后正文");
                w.key(Modifiers::CTRL, Key::F);
                w.key(Modifiers::COMMAND, Key::A);
                w.frame(vec![Event::Text("林远".into())]);
                w.label("1/2");
                w.key(Modifiers::NONE, Key::Enter);
                w.label("2/2");
                w.label("收起表格 1");
                w.label("末列命中（林远，2019）。");
                w.key(Modifiers::SHIFT, Key::Enter);
                w.label("表前论证（林远，2019）。");
                w.click("收起表格 1");
                w.label("表后正文");
            }
        }
    }
}
