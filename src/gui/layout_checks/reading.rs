//! 在长表中间展开一条参考文献，再改变字号或窗口，阅读位置应留在同一条附近。
use super::*;

fn records() -> Arc<CheckedDocument> {
    let list = (1..=150)
        .map(|i| format!(
            "<w:p><w:r><w:t>[{i}] 林远、周宁、吴颖、李杰、陈言（2024）。条目{i:03} 市场流动性与风险定价的区域比较研究——基于不同市场交易成本、机构持仓结构和宏观政策变化的纵向观察。示例经济与统计研究学报（社会科学版），18(2)，21–45。https://doi.org/10.1234/record.{i}</w:t></w:r></w:p>"
        ))
        .collect::<String>();
    let body = format!(
        "<w:p><w:r><w:t>见[1]。</w:t></w:r></w:p><w:p><w:r><w:t>参考文献</w:t></w:r></w:p>{list}"
    );
    let input = test_frame::manuscript(&body);
    let options = CheckOptions {
        citation_style: CitationStyle::Numeric,
        ..Default::default()
    };
    let result = citemate::check_document(&input, &options).unwrap();
    assert_eq!(result.references.len(), 150);
    Arc::new(CheckedDocument {
        result,
        version: crate::job::version(&input).unwrap(),
        input,
        options,
    })
}

fn visible(window: &Window, fully: bool) -> Vec<usize> {
    window
        .output
        .shapes
        .iter()
        .filter_map(|s| {
            let egui::Shape::Text(t) = &s.shape else {
                return None;
            };
            let text = &t.galley.job.text;
            let rect = t.visual_bounding_rect();
            let clip = s.clip_rect.intersect(window.bounds);
            let shown = if fully {
                clip.expand(1.).contains_rect(rect)
            } else {
                clip.intersects(rect)
            };
            if !shown || !text.contains("区域比较") {
                return None;
            }
            window
                .app
                .session
                .result
                .as_ref()
                .unwrap()
                .document
                .result
                .rows
                .iter()
                .position(|r| &r.raw_text == text)
        })
        .collect()
}

fn expand_middle() -> (Window, usize) {
    let doc = records();
    let mut w = Window::results(&doc, egui::vec2(1366., 768.), Theme::Light, 14);
    w.app.show_audit(DetailFilter::All, "区域比较".into());
    w.frame(vec![]);
    w.wheel(egui::vec2(0., -3000.));
    for _ in 0..24 {
        w.frame(vec![]);
    }
    let i = visible(&w, true)[0];
    assert!(i > 10 && i < 140, "应位于长表中段，实际 {i}");
    w.click(&doc.result.rows[i].raw_text);
    assert!(w
        .app
        .session
        .result
        .as_ref()
        .unwrap()
        .cache
        .expanded
        .contains(&i));
    (w, i)
}

fn check_position(w: &mut Window, index: usize) {
    w.frame(vec![]);
    w.frame(vec![]);
    let shown = visible(w, false);
    assert_eq!(w.app.desk.query, "区域比较");
    assert!(w
        .app
        .session
        .result
        .as_ref()
        .unwrap()
        .cache
        .expanded
        .contains(&index));
    assert!(
        shown.contains(&index),
        "窗口 {:?}，字号 {}，展开条目 {index}，显示 {shown:?}",
        w.bounds.size(),
        w.app.reading
    );
}

#[test]
fn reading_size_change_keeps_the_expanded_reference_visible() {
    let (mut w, index) = expand_middle();
    for size in [18, 16, 14] {
        w.click("更多");
        w.click("应用设置");
        w.click(&format!("{size} px"));
        w.click("←  返回核查结果");
        assert_eq!(w.app.reading, size);
        check_position(&mut w, index);
    }
}

#[test]
fn resize_keeps_the_expanded_reference_visible() {
    let (mut w, index) = expand_middle();
    for (width, height) in [(1920., 1080.), (920., 700.), (1080., 840.), (1366., 768.)] {
        w.bounds = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
        check_position(&mut w, index);
    }
}

#[test]
fn changing_appearance_in_settings_preserves_the_expanded_reference() {
    let (mut w, index) = expand_middle();
    for (label, theme) in [("深色", Theme::Dark), ("浅色", Theme::Light)] {
        w.click("更多");
        w.click("应用设置");
        w.click(label);
        w.click("←  返回核查结果");
        assert_eq!(w.app.display.active_theme, theme);
        assert_eq!(w.ctx.global_style().visuals.dark_mode, theme == Theme::Dark);
        check_position(&mut w, index);
    }
}

fn search_table(w: &mut Window, text: &str) {
    w.key(Modifiers::CTRL, Key::F);
    w.key(Modifiers::COMMAND, Key::A);
    w.frame(vec![Event::Text(text.into())]);
    assert_eq!(w.app.desk.query, text);
}

#[test]
fn a_new_query_starts_at_its_first_result_even_from_deep_in_the_table() {
    let (mut w, index) = expand_middle();
    w.click("导出…");
    w.key(Modifiers::NONE, Key::Escape);
    check_position(&mut w, index);
    search_table(&mut w, "条目1");
    let first = &w.app.session.result.as_ref().unwrap().cache.visible_indices;
    assert_eq!(first.len(), 51);
    let expected = first[0];
    assert_eq!(
        visible(&w, true).first(),
        Some(&expected),
        "搜索当帧应出现第一条"
    );
    w.frame(vec![]);
    assert_eq!(visible(&w, true).first(), Some(&expected));
}

#[test]
fn a_single_hit_or_empty_query_does_not_keep_a_previous_scroll_offset() {
    let (mut w, _) = expand_middle();
    search_table(&mut w, "条目120");
    assert_eq!(visible(&w, true).len(), 1, "首帧未显示唯一结果");
    w.frame(vec![]);
    assert_eq!(visible(&w, true).len(), 1);
    search_table(&mut w, "条目999");
    w.label("当前筛选无记录");
    w.key(Modifiers::COMMAND, Key::A);
    w.key(Modifiers::NONE, Key::Backspace);
    assert!(w.app.desk.query.is_empty());
    assert_eq!(
        w.app.session.result.as_ref().unwrap().cache.scroll_y,
        Some(0.)
    );
}

#[test]
fn collapsing_and_reopening_a_row_keeps_the_same_reading_position() {
    let (mut w, index) = expand_middle();
    let doc = w.app.session.result.as_ref().unwrap().document.clone();
    for expanded in [false, true] {
        w.click(&doc.result.rows[index].raw_text);
        for _ in 0..2 {
            let cache = &w.app.session.result.as_ref().unwrap().cache;
            assert_eq!(cache.expanded.contains(&index), expanded);
            assert!(visible(&w, false).contains(&index));
            w.frame(vec![]);
        }
    }
    search_table(&mut w, " 区域比较 ");
    assert!(visible(&w, false).contains(&index));
}

#[test]
fn rechecking_the_same_path_drops_old_expansion_and_scroll() {
    let (mut w, _) = expand_middle();
    let old = w.app.session.result.as_ref().unwrap().document.clone();
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    assert!(w.app.desk.open);
    w.app.show_audit(DetailFilter::All, "区域比较".into());
    w.frame(vec![]);
    let page = w.app.session.result.as_ref().unwrap();
    assert_eq!(page.document.input, old.input);
    assert!(!Arc::ptr_eq(&page.document, &old));
    assert_eq!(page.document.version, old.version);
    assert!(page.cache.expanded.is_empty());
    assert_eq!(page.cache.scroll_y, Some(0.));
    let initial = page.cache.visible_indices[0];
    assert_eq!(visible(&w, true).first(), Some(&initial));
}

#[test]
fn choosing_another_category_or_status_resets_only_the_table_position() {
    let (mut w, _) = expand_middle();
    w.click("全部类别");
    w.click("参考文献");
    assert_eq!(w.app.desk.category, Some(RowCategory::Reference));
    let check_top = |w: &mut Window| {
        assert_eq!(w.app.desk.query, "区域比较");
        for _ in 0..24 {
            let cache = &w.app.session.result.as_ref().unwrap().cache;
            assert_eq!(
                visible(w, true).first(),
                cache.visible_indices.first(),
                "滚轮余量使新筛选的第一条离开视口"
            );
            if !w.ctx.input(|i| i.is_scrolling()) {
                break;
            }
            w.frame(vec![]);
        }
        let cache = &w.app.session.result.as_ref().unwrap().cache;
        assert_eq!(cache.scroll_y, Some(0.));
    };
    check_top(&mut w);
    w.wheel(egui::vec2(0., -3000.));
    w.click("全部明细");
    w.click("未引用　149");
    assert_eq!(w.app.desk.filter, DetailFilter::Uncited);
    check_top(&mut w);
    w.wheel(egui::vec2(0., -24000.));
    search_table(&mut w, "条目999");
    w.label("当前筛选无记录");
    search_table(&mut w, "区域比较");
    check_top(&mut w);
}

#[test]
fn a_new_wheel_event_can_scroll_the_new_query_immediately() {
    let (mut w, _) = expand_middle();
    w.wheel(egui::vec2(0., -24000.));
    search_table(&mut w, "条目1");
    let first = w.app.session.result.as_ref().unwrap().cache.visible_indices[0];
    assert_eq!(visible(&w, true).first(), Some(&first));
    w.wheel(egui::vec2(0., -500.));
    assert!(!visible(&w, false).contains(&first));
}
