//! 用足够长的第四条候选验证明细横滚、表头定位及上下滚动。
use super::*;

fn long_reference_document() -> Arc<CheckedDocument> {
    document_with_repeated_title(155)
}

fn scrolling_candidate_document() -> Arc<CheckedDocument> {
    // 缺少中文字体时字形较窄，最宽的窗口里也要能滚动。
    document_with_repeated_title(360)
}

fn document_with_repeated_title(repeats: usize) -> Arc<CheckedDocument> {
    let title = "不同气候带的连续观测记录及方法说明".repeat(repeats);
    replacement_document(&format!(
        concat!(
            "<w:p><w:r><w:t>参见（宁远等，2020）。</w:t></w:r></w:p>",
            "<w:p><w:r><w:t>参考文献</w:t></w:r></w:p>",
            "<w:p><w:r><w:t>宁远、周甲，2020，《甲》。</w:t></w:r></w:p>",
            "<w:p><w:r><w:t>宁远、周乙，2020，《乙》。</w:t></w:r></w:p>",
            "<w:p><w:r><w:t>宁远、周丙，2020，《丙》。</w:t></w:r></w:p>",
            "<w:p><w:r><w:t>宁远、周丁，2020，《{}&quot;观测,记录&quot;末尾校对词》。</w:t></w:r></w:p>"
        ),
        title
    ))
}

fn content(window: &Window) -> (Rect, Rect) {
    let item = window
        .output
        .shapes
        .iter()
        .find_map(|entry| {
            let egui::Shape::Text(t) = &entry.shape else {
                return None;
            };
            (t.galley.job.text.contains("末尾校对词") && t.galley.job.text.contains("#4: "))
                .then_some((t, entry.clip_rect))
        })
        .expect("应能看到包含第四个候选的完整说明");
    assert!(!item.0.galley.elided);
    (
        item.0.visual_bounding_rect(),
        item.1.intersect(window.bounds),
    )
}

#[test]
fn margin_keeps_a_scrolled_end_visible_when_the_text_reflows() {
    let doc = long_reference_document();
    for theme in [Theme::Light, Theme::Dark] {
        let mut w = Window::results(&doc, egui::vec2(1080., 840.), theme, 14);
        w.click("原文旁注");
        for _ in 0..4 {
            w.key(Modifiers::NONE, Key::ArrowDown);
        }
        let (top, clip) = w.scroll_text("末尾校对词》");
        assert!(
            top.top() >= clip.top() - 1. && top.bottom() > clip.bottom(),
            "{top:?} {clip:?}"
        );
        w.wheel_at(clip.center(), egui::vec2(0., -24000.));
        let bottom = |w: &Window| {
            let (end, clip) = w.scroll_text("末尾校对词》");
            assert!(
                end.bottom() <= clip.bottom() && end.bottom() > clip.top(),
                "{end:?} {clip:?}"
            );
            w.label("定位到 Word");
        };
        bottom(&w);
        w.click("更多");
        w.click("应用设置");
        w.click("18 px");
        w.click("←  返回核查结果");
        w.frame(vec![]);
        bottom(&w);
        w.bounds = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(955., 726.));
        w.frame(vec![]);
        w.frame(vec![]);
        bottom(&w);
        let (_, clip) = w.scroll_text("末尾校对词》");
        w.wheel_at(clip.center(), egui::vec2(0., 180.));
        w.frame(vec![]);
        assert!(w.scroll_text("末尾校对词》").0.bottom() > clip.bottom());
        w.bounds = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(915., 690.));
        w.frame(vec![]);
        w.frame(vec![]);
        let (middle, clip) = w.scroll_text("末尾校对词》");
        assert!(middle.top() < clip.top() && middle.bottom() > clip.bottom());
        w.key(Modifiers::NONE, Key::ArrowUp);
        w.label("定位到 Word");
    }
}

#[test]
fn margin_starts_at_the_top_when_a_short_passage_first_overflows_or_the_document_changes() {
    let doc = long_reference_document();
    let mut w = Window::results(&doc, egui::vec2(2200., 1700.), Theme::Light, 14);
    let last_reference = |w: &mut Window| {
        w.click("原文旁注");
        for _ in 0..4 {
            w.key(Modifiers::NONE, Key::ArrowDown);
        }
    };
    last_reference(&mut w);
    let (whole, clip) = w.scroll_text("末尾校对词》");
    assert!(clip.expand(1.).contains_rect(whole));
    w.bounds = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(955., 726.));
    w.frame(vec![]);
    w.frame(vec![]);
    let (start, clip) = w.scroll_text("末尾校对词》");
    assert!(start.top() >= clip.top() - 1. && start.bottom() > clip.bottom());
    w.wheel_at(clip.center(), egui::vec2(0., -24000.));
    w.label("定位到 Word");
    let other = long_reference_document();
    w.app.session.path = other.input.display().to_string();
    w.app.session.result = Some(ResultPage::new(other.clone()));
    w.app.desk.update(&other);
    w.frame(vec![]);
    last_reference(&mut w);
    assert_eq!(w.scroll_text("末尾校对词》").0.top(), start.top());
}

#[test]
fn long_candidate_remains_readable_while_scrolling_the_audit_table() {
    let doc = scrolling_candidate_document();
    assert_eq!(
        doc.result.citations[0].candidate_reference_ids,
        [1, 2, 3, 4]
    );
    for (width, height) in [(920., 700.), (1080., 840.), (1366., 768.), (1920., 1080.)] {
        for mode in [Theme::Light, Theme::Dark] {
            for reading in [14, 16, 18] {
                let mut w = Window::results(&doc, egui::vec2(width, height), mode, reading);
                w.app.show_audit(DetailFilter::Pending, "末尾校对词".into());
                w.frame(vec![]);
                w.frame(vec![]);
                let header = w.label("说明");
                let (before, clip) = content(&w);
                assert!(before.top() >= clip.top() - 1. && before.bottom() > clip.bottom());
                if width == 920. {
                    w.wheel(egui::vec2(-1000., 0.));
                    let dx = header.left() - w.label("说明").left();
                    let body_dx = before.left() - content(&w).0.left();
                    assert!(
                        dx > 0. && (dx - body_dx).abs() < 1.5,
                        "表头和内容位移 {dx} {body_dx}"
                    );
                    w.label("操作");
                }
                let pinned = w.label("说明");
                w.wheel(egui::vec2(0., -24000.));
                let (after, clip) = content(&w);
                assert_eq!(pinned, w.label("说明"));
                assert!(
                    after.bottom() <= clip.bottom() + 1. && after.bottom() > clip.top(),
                    "窗口 {width} {mode:?} {reading} 末行 {after:?} 可见范围 {clip:?}"
                );
                w.wheel(egui::vec2(0., 24000.));
                let (top, clip) = content(&w);
                assert!(top.top() >= clip.top() - 1. && top.top() < clip.bottom());
                w.label("返回问题");
            }
        }
    }
}

#[test]
fn the_checklist_shows_the_action_before_all_four_candidates_and_the_last_line_is_reachable() {
    let doc = long_reference_document();
    for (width, height) in [(920., 700.), (1080., 840.), (1366., 768.), (1920., 1080.)] {
        for mode in [Theme::Light, Theme::Dark] {
            for reading in [14, 16, 18] {
                let mut w = Window::results(&doc, egui::vec2(width, height), mode, reading);
                w.frame(vec![]);
                w.label("有多条候选。请逐条核对题名和署名，确认实际出处。");
                let (top, clip) = content(&w);
                assert!(
                    top.right() <= clip.right() + 1.
                        && top.left() >= clip.left() - 1.
                        && top.top() < clip.bottom(),
                    "{width} {reading} 候选起点或宽度超出可见范围 {top:?} {clip:?}"
                );
                w.wheel_at(clip.center(), egui::vec2(0., -24000.));
                let (end, clip) = content(&w);
                assert!(
                    end.bottom() <= clip.bottom() + 1. && end.bottom() > clip.top(),
                    "{width} {reading}, {end:?} {clip:?}"
                );
                w.key(Modifiers::NONE, Key::ArrowDown);
                w.label("未找到严格对应的引文。请在全文查找作者、题名或编号，确认是否引用。");
            }
        }
    }
}

#[test]
fn changing_width_reflows_the_same_part_of_a_tall_candidate() {
    let doc = scrolling_candidate_document();
    let mut w = Window::results(&doc, egui::vec2(1080., 840.), Theme::Dark, 16);
    w.app.show_audit(DetailFilter::Pending, "末尾校对词".into());
    w.frame(vec![]);
    w.frame(vec![]);
    let progress = |w: &Window| {
        let (text, clip) = content(w);
        (clip.top() - text.top()) / text.height()
    };
    let distance = content(&w).0.height() * 0.3;
    w.wheel(egui::vec2(0., -distance));
    for _ in 0..24 {
        w.frame(vec![]);
    }
    let before = progress(&w);
    assert!((0.15..0.6).contains(&before), "{before}");
    for (width, height) in [(1920., 1080.), (1080., 840.), (920., 700.), (1366., 768.)] {
        w.bounds = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
        w.frame(vec![]);
        w.frame(vec![]);
        let after = progress(&w);
        assert!(
            (before - after).abs() < 0.03,
            "{width}×{height} 行内位置 {before} -> {after}"
        );
        assert_eq!(w.app.desk.filter, DetailFilter::Pending);
        assert_eq!(w.app.desk.query, "末尾校对词");
    }
}

#[test]
fn partial_export_keeps_the_failed_choice_and_retries_once_after_resize() {
    use std::fs;
    let doc = long_reference_document();
    let dir = doc.input.parent().unwrap();
    let path = long_test_folder(&doc);
    let saved = path.join("高亮副本.docx");
    let taken = path.join("已有报告.csv");
    fs::write(&taken, b"reserved").unwrap();
    let stamp = crate::job::version(&taken).unwrap();
    let mut w = Window::results(&doc, egui::vec2(920., 700.), Theme::Dark, 18);
    w.ctx.enable_accesskit();
    w.app.show_audit(DetailFilter::Pending, "末尾校对词".into());
    w.frame(vec![]);
    w.wheel(egui::vec2(0., -24000.));
    let before = content(&w);
    w.click("导出…");
    w.click("CSV 明细");
    w.app.export.run_test_pair(&doc, &saved, &taken);
    w.finish_pending();
    assert!(w.ctx.input(|i| i.is_scrolling()));
    let saved_version = crate::job::version(&saved).unwrap();
    for height in [700., 540., 420.] {
        w.bounds.max.y = height;
        for _ in 0..3 {
            w.frame(vec![]);
        }
        for label in ["导出核查结果", "重试导出", "取消", "更换目录…"] {
            w.label(label);
        }
        w.control(egui::Role::Button, "更换目录…");
    }
    let retry = w.control(egui::Role::Button, "重试导出");
    for _ in 0..8 {
        let (start, clip) = w.scroll_text("高亮副本.docx");
        assert!(
            start.top() >= clip.top() - 1. && clip.bottom() < retry.top(),
            "首项 {start:?} 可见区域 {clip:?} 重试 {retry:?}，滚动 {:?}，帧号 {}",
            w.ctx.input(|i| (
                i.is_scrolling(),
                i.time_since_last_scroll(),
                i.smooth_scroll_delta()
            )),
            w.ctx.cumulative_frame_nr()
        );
        w.frame(vec![]);
    }
    let (_, clip) = w.scroll_text("高亮副本.docx");
    w.wheel_at(clip.center(), egui::vec2(0., -2400.));
    let (end, after) = w.scroll_text("已有报告.csv");
    assert!(end.bottom() <= after.bottom() + 1. && end.bottom() > after.top());
    for _ in 0..24 {
        w.frame(vec![]);
    }
    assert_eq!(w.scroll_text("已有报告.csv"), (end, after));
    assert_eq!(retry, w.control(egui::Role::Button, "重试导出"));
    let nodes = &w
        .output
        .platform_output
        .accesskit_update
        .as_ref()
        .unwrap()
        .nodes;
    use egui::accesskit::Toggled;
    for (name, state) in [
        ("CSV 明细", Toggled::True),
        ("高亮 Word 副本", Toggled::False),
    ] {
        let node = nodes.iter().find(|(_, n)| n.label() == Some(name)).unwrap();
        assert_eq!(node.1.toggled(), Some(state));
    }
    w.click("重试导出");
    w.frame(vec![]);
    let (first, clip) = w.scroll_text("高亮副本.docx");
    assert!(first.top() >= clip.top() - 1.);
    w.click("完成");
    w.bounds.max.y = 700.;
    w.frame(vec![]);
    assert_eq!(w.app.desk.query, "末尾校对词");
    assert_eq!(content(&w), before);
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
    assert_eq!(crate::job::version(&saved).unwrap(), saved_version);
    assert_eq!(crate::job::version(&taken).unwrap(), stamp);
    let outputs = fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p != &doc.input && p != &path)
        .collect::<Vec<_>>();
    assert_eq!(outputs.len(), 1);
    let mut csv = csv::Reader::from_path(&outputs[0]).unwrap();
    assert_eq!(csv.headers().unwrap().len(), 13);
    let rows = csv.records().collect::<Result<Vec<_>, _>>().unwrap();
    assert_eq!(rows.len(), doc.result.rows.len());
    let line = rows.iter().find(|r| &r[1] == "文内引文").unwrap();
    let candidates = line[5].split(" | ").collect::<Vec<_>>();
    assert_eq!(candidates.len(), 4);
    for (i, candidate) in candidates.iter().enumerate() {
        assert_eq!(
            *candidate,
            format!("#{}: {}", i + 1, doc.result.references[i].text)
        );
    }
    assert!(line[5].contains("\"观测,记录\""));
    assert!(line[5].chars().count() > 2500);
    assert_eq!(doc.result.stats().matched, 0);
}

#[test]
fn cancelling_after_a_word_conflict_keeps_the_report_and_does_not_retry() {
    let doc = long_reference_document();
    let folder = long_test_folder(&doc);
    let word = folder.join("已有副本.docx");
    let csv = folder.join("已完成明细.csv");
    std::fs::write(&word, b"reserved").unwrap();
    let mut w = Window::results(&doc, egui::vec2(1080., 840.), Theme::Light, 14);
    w.app.show_audit(DetailFilter::Pending, "末尾校对词".into());
    w.frame(vec![]);
    w.wheel(egui::vec2(0., -24000.));
    w.key(Modifiers::CTRL, Key::S);
    w.click("CSV 明细");
    w.app.export.run_test_pair(&doc, &word, &csv);
    w.finish_pending();
    let saved = crate::job::version(&csv).unwrap();
    w.bounds.max.y = 420.;
    for _ in 0..3 {
        w.frame(vec![]);
    }
    w.label("重试导出");
    let (first, clip) = w.scroll_text("已完成明细.csv");
    assert!(first.top() >= clip.top() - 1. && w.ctx.input(|i| i.is_scrolling()));
    w.wheel_at(clip.center(), egui::vec2(0., -2400.));
    let (last, clip) = w.scroll_text("已有副本.docx");
    assert!(last.bottom() <= clip.bottom() + 1. && last.bottom() > clip.top());
    w.click("取消");
    assert!(!w.app.export.is_open() && !w.app.export.running());
    assert_eq!(w.app.desk.query, "末尾校对词");
    assert_eq!(std::fs::read(&word).unwrap(), b"reserved");
    assert_eq!(crate::job::version(&csv).unwrap(), saved);
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
    assert_eq!(
        std::fs::read_dir(doc.input.parent().unwrap())
            .unwrap()
            .count(),
        2
    );
}
