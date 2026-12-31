use super::*;

fn exercise_window(input: &Path) -> Window {
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Light, 18);
    w.ctx.enable_accesskit();
    w.frame(vec![]);
    w.drop_manuscript(input);
    w.click("开始核查");
    w
}

#[test]
fn progress_counts_records_and_empty_results_offer_the_right_filter() {
    let input = exercise_manuscript(EXERCISE);
    let mut w = exercise_window(&input);
    let before = w.checked_document();
    w.label("全稿已复核 0 / 4 条");
    assert_eq!(counter(&w), (1, 3));
    w.click("整组标为已复核");
    w.label("全稿已复核 2 / 4 条");
    w.click("只看待复核");
    w.key(Modifiers::CTRL, Key::F);
    w.frame(vec![Event::Text("林远".into())]);
    w.frame(vec![]);
    w.label("符合搜索条件的问题已复核");
    w.label("全稿已复核 2 / 4 条");
    assert!(!w.shows("整组标为已复核"));
    w.click("取消待复核筛选");
    assert_eq!(w.app.desk.query, "林远");
    assert_eq!(counter(&w), (1, 1));
    w.click("只看待复核");
    w.app.desk.query = "没有这位作者".into();
    w.frame(vec![]);
    w.click("清除搜索");
    assert!(w.app.desk.query.is_empty());
    assert_eq!(counter(&w).1, 2);
    w.click("原文旁注");
    w.label("全稿已复核 2 / 4 条");
    w.click("标为已复核");
    w.click("标为已复核");
    w.label("全稿已复核 4 / 4 条");
    w.label("当前范围已全部复核");
    w.click("撤销");
    w.label("全稿已复核 3 / 4 条");
    assert_eq!(counter(&w), (1, 1));
    assert_eq!(before.result.stats().matched, 1);
    assert_eq!(before.version, crate::job::version(&input).unwrap());
}

#[test]
fn undo_from_a_filtered_group_keeps_a_way_back_from_changes() {
    for keyboard in [false, true] {
        let file = exercise_manuscript(EXERCISE);
        let mut w = exercise_window(&file);
        let doc = w.checked_document();
        w.key(Modifiers::NONE, Key::F5);
        w.finish_pending();
        w.click("查看变化");
        w.click("标为已复核");
        w.click("返回问题");
        w.label("已复核 1/2");
        w.key(Modifiers::CTRL, Key::F);
        w.frame(vec![Event::Text("2022".into())]);
        w.click("只看待复核");
        w.key(Modifiers::NONE, Key::ArrowDown);
        assert_eq!(counter(&w), (2, 2));
        if keyboard {
            w.key(Modifiers::CTRL, Key::Z);
        } else {
            w.click("撤销");
        }
        w.label("修改对比");
        w.label("返回问题");
        if keyboard {
            w.key(Modifiers::NONE, Key::Escape);
        } else {
            w.click("返回问题");
        }
        assert_eq!(w.app.desk.query, "2022");
        assert_eq!(counter(&w), (2, 2));
        w.label("全稿已复核 0 / 4 条");
        assert!(!w.shows("返回问题"));
        let tree = w.output.platform_output.accesskit_update.as_ref().unwrap();
        assert!(tree.nodes.iter().any(|(_, n)| {
            n.label() == Some("只看待复核") && n.toggled() == Some(egui::accesskit::Toggled::True)
        }));
        assert_eq!(doc.version, crate::job::version(&file).unwrap());
    }
}

#[test]
fn compare_filters_preserve_the_old_draft_and_the_original_selection() {
    let draft = exercise_manuscript(EXERCISE);
    let edited = exercise_manuscript(&EXERCISE.replace("林远，2019", "林远，2020"));
    let mut w = exercise_window(&draft);
    fs::rename(&draft, draft.with_file_name("初稿.docx")).unwrap();
    fs::copy(edited, &draft).unwrap();
    let version = crate::job::version(&draft).unwrap();
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    w.click_at(w.control(egui::Role::Button, "下一项").center());
    let position = counter(&w);
    w.click("查看变化");
    w.label("全部 4");
    w.click("不再出现 2");
    assert_eq!(counter(&w), (1, 2));
    w.label("上次核查 · 只读");
    assert!(!w.shows("标为已复核"));
    w.key(Modifiers::NONE, Key::Space);
    w.click("只看待复核");
    w.label("上次的记录已被隐藏");
    w.click("取消待复核筛选");
    w.click("仍有 2");
    w.label("本次核查");
    w.click("标为已复核");
    w.click("新增 0");
    w.label("本次没有新增问题");
    w.click("撤销");
    assert_eq!(counter(&w).1, 2);
    w.click("返回问题");
    assert_eq!(counter(&w), position);
    w.label("全稿已复核 0 / 2 条");
    w.click("查看变化");
    assert_eq!(counter(&w), (1, 4));
    assert_eq!(version, crate::job::version(&draft).unwrap());
}

#[test]
fn export_explains_the_destination_and_copies_only_the_chosen_path() {
    let input = exercise_manuscript(EXERCISE);
    let mut w = exercise_window(&input);
    let before = w.checked_document();
    w.key(Modifiers::CTRL, Key::S);
    w.click("高亮 Word 副本");
    w.label("请至少选择一种文件格式");
    w.click("CSV 明细");
    w.click("导出");
    w.label("导出完成");
    let csv = fs::read_dir(input.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().unwrap() == "csv")
        .unwrap();
    let pos = w.label("复制路径").center();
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
    assert!(w
        .output
        .platform_output
        .commands
        .iter()
        .any(|cmd| matches!(cmd,egui::OutputCommand::CopyText(p) if Path::new(p)==csv)));
    w.frame(vec![]);
    w.label("已复制");
    w.click("完成");
    assert_eq!(before.version, crate::job::version(&input).unwrap());
}

fn check_export_columns(w: &Window) {
    w.label("导出内容");
    w.label("保存到");
    let destination = w.label("与原稿同一文件夹");
    for (a, b) in [
        ("高亮 Word 副本", "添加问题批注"),
        ("CSV 明细", "仅高亮问题引文"),
    ] {
        let left = w.control(egui::Role::CheckBox, a).left();
        let right = w.control(egui::Role::CheckBox, b).left();
        assert!(
            (left - right).abs() <= 1.,
            "选项未对齐 {a}={left}，{b}={right}"
        );
    }
    let first = w.control(egui::Role::CheckBox, "高亮 Word 副本");
    assert!((first.left() - destination.left()).abs() < 3.);
    assert!(
        (w.control(egui::Role::Button, "更换目录…").right()
            - w.control(egui::Role::Button, "导出").right())
        .abs()
            < 1.
    );
}

#[test]
fn progress_filters_and_export_columns_fit_all_reading_sizes() {
    let doc = exercise_window(&exercise_manuscript(EXERCISE)).checked_document();
    for (width, height) in [(920., 700.), (1080., 840.), (1366., 768.), (1920., 1080.)] {
        for theme in [Theme::Light, Theme::Dark] {
            for reading in [14, 16, 18] {
                let mut w = Window::results(&doc, egui::vec2(width, height), theme, reading);
                w.ctx.enable_accesskit();
                w.app.desk.update(&doc);
                w.frame(vec![]);
                w.label("全稿已复核 0 / 4 条");
                w.click("查看变化");
                for title in ["全部 4", "新增 0", "仍有 4", "不再出现 0", "本次核查"]
                {
                    w.label(title);
                }
                w.check_surfaces();
                w.click("不再出现 0");
                w.label("上次发现的问题仍然存在");
                w.click("返回问题");
                w.key(Modifiers::CTRL, Key::S);
                check_export_columns(&w);
            }
        }
    }
}

#[test]
fn tab_and_enter_copy_each_export_path_without_closing_the_dialog() {
    let input = exercise_manuscript(EXERCISE);
    let mut w = exercise_window(&input);
    let original = w.checked_document().version;
    w.key(Modifiers::CTRL, Key::S);
    w.click("CSV 明细");
    w.click("导出");
    w.label("导出完成");
    for (ext, key) in [("docx", Key::Enter), ("csv", Key::Space)] {
        let file = fs::read_dir(input.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p != &input && p.extension().unwrap() == ext)
            .unwrap();
        let copy = w.control(
            egui::Role::Button,
            &format!("复制路径 {}", file.file_name().unwrap().to_string_lossy()),
        );
        w.key(Modifiers::NONE, Key::Tab);
        let focused = w.ctx.memory(|m| m.focused()).unwrap();
        assert_eq!(w.ctx.read_response(focused).unwrap().rect, copy);
        let mut copied = Vec::new();
        for pressed in [true, false] {
            w.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
            for command in &w.output.platform_output.commands {
                if let egui::OutputCommand::CopyText(text) = command {
                    copied.push(PathBuf::from(text));
                }
            }
        }
        assert_eq!(copied, [file]);
        assert!(w.app.export.is_open());
    }
    w.key(Modifiers::NONE, Key::Escape);
    assert!(!w.app.export.is_open());
    assert_eq!(crate::job::version(&input).unwrap(), original);
}

fn assert_first_marker(w: &Window, reviewed: bool) {
    let label = w.label("年份不同");
    let marker = Rect::from_center_size(
        label.left_center() - egui::vec2(12., 0.),
        egui::vec2(18., 24.),
    );
    let has_check = w.output.shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Path(p) if p.points.len() == 3
            && p.points.iter().all(|pos| marker.contains(*pos))
            && p.points[1].y > p.points[0].y && p.points[1].y > p.points[2].y)
    });
    let has_dot = w.output.shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Circle(c) if c.radius == 4. && marker.contains(c.center))
    });
    assert_eq!((has_check, has_dot), (reviewed, !reviewed));
    let tree = w.output.platform_output.accesskit_update.as_ref().unwrap();
    let name = tree
        .nodes
        .iter()
        .find_map(|(_, node)| {
            node.label().filter(|s| {
                node.role() == egui::Role::Button
                    && s.contains("候选对照")
                    && s.contains("年份不同")
            })
        })
        .unwrap();
    assert_eq!(name.starts_with("已复核"), reviewed);
}

#[test]
fn compact_list_keeps_the_candidate_year_visible_above_the_full_reference() {
    let doc = exercise_window(&exercise_manuscript(EXERCISE)).checked_document();
    let entry = &doc.result.references[1];
    for theme in [Theme::Light, Theme::Dark] {
        let w = Window::results(&doc, egui::vec2(920., 700.), theme, 18);
        let cell = w
            .output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text.starts_with("候选　") => Some(t),
                _ => None,
            })
            .unwrap();
        let visible: String = cell.galley.rows[0].glyphs.iter().map(|g| g.chr).collect();
        assert!(visible.starts_with("候选　林远（2020）"), "{visible}");
        assert!(cell
            .galley
            .job
            .text
            .contains("图书借阅与到访人次的分别统计"));
        w.label(&entry.text);
        assert_eq!(w.checked_document().result.stats(), doc.result.stats());
    }
}

#[test]
fn format_progress_counts_every_occurrence_when_pending_only() {
    let file = exercise_manuscript(
        "研究[1, 2, 3]。另见[2, 3, 4]。还有[2]。\n参考文献\n[1] 甲\n[2] 乙\n[3] 丙\n[4] 丁",
    );
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Light, 18);
    w.app.form.csl = CslMode::parse("gb-numeric").unwrap();
    w.drop_manuscript(&file);
    w.click("开始核查");
    let doc = w.checked_document();
    w.label("0/2 处");
    w.label("0/4 处");
    w.key(Modifiers::NONE, Key::Space);
    w.label("1/2 处");
    w.click("只看待复核");
    w.label("1/2 处");
    w.label("0/4 处");
    w.click("撤销");
    w.label("0/2 处");
    assert_eq!(doc.version, crate::job::version(&file).unwrap());
}

#[test]
fn only_a_fully_reviewed_group_gets_a_drawn_checkmark() {
    let doc = exercise_window(&exercise_manuscript(EXERCISE)).checked_document();
    for theme in [Theme::Light, Theme::Dark] {
        let mut w = Window::results(&doc, egui::vec2(920., 700.), theme, 18);
        w.ctx.enable_accesskit();
        w.app.desk.update(&doc);
        w.frame(vec![]);
        assert_first_marker(&w, false);
        assert!(w.label("年份不同").right() < w.label("2 条").left());
        assert!(!w.shows("这条文献仍是候选，请和同组引文核对出处。"));
        w.label("文末候选");
        w.click("查看变化");
        w.click("标为已复核");
        let (row, visible) = w.scroll_text("已复核 · 缺失条目");
        assert!(visible.expand(1.).contains_rect(row));
        w.app.desk.query = "已复核".into();
        w.frame(vec![]);
        w.label("没有符合条件的记录");
        w.app.desk.query = "✓".into();
        w.frame(vec![]);
        assert_eq!(counter(&w).1, 1);
        w.app.desk.query = "仍有".into();
        w.frame(vec![]);
        assert_eq!(counter(&w).1, 4);
        w.click("返回问题");
        w.label("全稿已复核 1 / 4 条");
        w.label("已复核 1/2");
        let p = theme::for_theme(theme);
        assert!(w.output.shapes.iter().any(|s| {
            matches!(&s.shape, egui::Shape::Text(t)
                if t.galley.job.text == "已复核 1/2"
                && t.galley.job.sections[0].format.color == p.status_ink(p.accent))
        }));
        let tree = w.output.platform_output.accesskit_update.as_ref().unwrap();
        assert!(tree
            .nodes
            .iter()
            .any(|(_, node)| node.role() == egui::Role::Button
                && node.label().is_some_and(
                    |name| name.starts_with("候选对照") && name.contains("已复核 1/2")
                )));
        assert_first_marker(&w, false);
        w.click("整组标为已复核");
        w.label("全稿已复核 2 / 4 条");
        assert!(!w.shows("已复核 1/2"));
        assert_first_marker(&w, true);
        w.click("撤销");
        w.label("全稿已复核 1 / 4 条");
        w.label("已复核 1/2");
        assert_first_marker(&w, false);
        w.click("只看待复核");
        w.label("已复核 1/2");
        w.label("这条文献仍是候选，请和同组引文核对出处。");
        assert_eq!(w.checked_document().result.stats(), doc.result.stats());
    }
}
