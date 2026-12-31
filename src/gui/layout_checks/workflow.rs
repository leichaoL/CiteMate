//! 从拖入虚构稿开始，观察结果、重试和文件，不调用系统对话框。
mod corrections;
mod current_issue;
mod reader_tables;
mod review_flow;
mod setup_feedback;
mod suspects;
mod word_export;
use super::return_path::{counter, review_window};
use super::*;
use std::fs;

impl Window {
    fn drop_manuscript(&mut self, path: &Path) {
        self.input(egui::RawInput {
            dropped_files: vec![Arc::new(test_frame::TestDrop(path.to_owned()))],
            ..Default::default()
        });
        self.frame(vec![]);
        assert_eq!(Path::new(&self.app.session.path), path);
        assert!(self.app.session.screen == AppScreen::Setup);
        assert!(self.app.session.result.is_none() && self.app.session.error_message.is_none());
    }

    fn checked_document(&self) -> Arc<CheckedDocument> {
        assert!(
            self.app.session.error_message.is_none(),
            "{:?}",
            self.app.session.error_message
        );
        assert!(self.app.session.screen == AppScreen::Results && !self.app.checking());
        self.app.session.result.as_ref().unwrap().document.clone()
    }

    fn urls_for_click(&mut self, pos: egui::Pos2) -> Vec<String> {
        let mut urls = Vec::new();
        for pressed in [true, false] {
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
            for command in &self.output.platform_output.commands {
                if let egui::OutputCommand::OpenUrl(link) = command {
                    urls.push(link.url.clone());
                }
            }
        }
        urls
    }
}

#[test]
fn about_displays_offline_licenses_from_both_menus() {
    let doc = replacement_fixture();
    for theme in [Theme::Light, Theme::Dark] {
        let size = egui::vec2(920., 700.);
        for mut w in [
            Window::setup(size, theme, 14),
            Window::results(&doc, size, theme, 18),
        ] {
            let screen = w.app.session.screen;
            w.frame(vec![]);
            w.click("更多");
            w.click("关于引文助手");
            assert!(w.app.page_blocked());
            w.key(Modifiers::NONE, Key::F1);
            assert!(!w.app.show_help);
            w.label(concat!("CiteMate   ·   v", env!("CARGO_PKG_VERSION")));
            assert!(!w.shows("搜索组件") && !w.shows("citeproc-js"));
            w.click("许可与致谢");
            w.frame(vec![]);
            w.label("许可与致谢");
            w.label("MITNC-1.0");
            w.click("Ubuntu Light");
            w.scroll_text("UBUNTU FONT LICENCE");
            w.click("citeproc-js");
            w.scroll_text("© 2009–2019 Frank Bennett");
            let site = w.label("CSL 官网");
            assert_eq!(
                w.urls_for_click(site.center()),
                ["https://citationstyles.org/"]
            );
            let (text, clip) = w.scroll_text("Common Public Attribution License");
            assert!(text.height() > clip.height());
            w.wheel_at(clip.center(), egui::vec2(0., -260.));
            assert!(w.scroll_text("Common Public Attribution License").0.top() < text.top());
            w.click("CSL 样式与语言");
            assert!(!w.shows("CSL 官网"));
            w.click("返回关于");
            w.frame(vec![]);
            w.label("许可与致谢");
            assert!(!w.shows("搜索组件") && w.app.page_blocked());
            w.key(Modifiers::NONE, Key::Escape);
            w.frame(vec![]);
            assert!(!w.app.page_blocked() && w.app.session.screen == screen);
            w.click("更多");
            w.click("关于引文助手");
            w.click("许可与致谢");
            w.frame(vec![]);
            w.click("搜索组件");
            w.frame(vec![Event::Text("quickjs".into())]);
            w.frame(vec![]);
            w.label("QuickJS");
            w.scroll_text("Fabrice Bellard");
            w.frame(vec![Event::Text("xyz".into())]);
            w.frame(vec![]);
            w.label("未找到组件");
            assert!(!w.shows("QuickJS"));
            w.click("关闭");
            assert!(!w.app.page_blocked());
        }
    }
}

#[test]
fn citeproc_attribution_stays_out_of_startup_and_results() {
    fn check_page(w: &Window, action: &str) -> Rect {
        for item in &w.output.shapes {
            if let egui::Shape::Text(t) = &item.shape {
                let text = &t.galley.job.text;
                for credit in ["Frank Bennett", "citeproc-js", "citationstyles.org"] {
                    assert!(!text.contains(credit), "{action} 页出现启动署名：{text}");
                }
            }
        }
        assert!(!w
            .output
            .platform_output
            .commands
            .iter()
            .any(|c| matches!(c, egui::OutputCommand::OpenUrl(_))));
        w.label(action)
    }

    let source = clean_manuscript();
    let doc = replacement_fixture();
    for mode in [Theme::Light, Theme::Dark] {
        for size in [egui::vec2(920., 700.), egui::vec2(1080., 840.)] {
            let mut w = Window::setup(size, mode, 18);
            w.frame(vec![]);
            let choose = check_page(&w, "选择文稿");
            w.drop_manuscript(&source);
            let start = check_page(&w, "开始核查");
            for time in [5.9, 6.1] {
                w.input(egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                });
                assert_eq!(check_page(&w, "开始核查"), start);
                let (_tx, rx) = std::sync::mpsc::channel();
                w.app.session.receiver = Some(rx);
                w.frame(vec![]);
                check_page(&w, "核查中…");
                w.app.session.receiver = None;
            }
            w.app.session.path.clear();
            w.frame(vec![]);
            assert_eq!(check_page(&w, "选择文稿"), choose);

            let mut w = Window::results(&doc, size, mode, 16);
            let export = check_page(&w, "导出…");
            let body = w.scroll_text("林远");
            w.app.auto_started = true;
            for time in [0.1, 5.9, 6.1] {
                w.input(egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                });
                assert_eq!(check_page(&w, "导出…"), export);
                assert_eq!(w.scroll_text("林远"), body);
            }
        }
    }
}

#[test]
fn choose_the_manuscript_first_and_keep_journal_settings_optional() {
    let source = clean_manuscript();
    let before = crate::job::version(&source).unwrap();
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Light, 18);
    w.frame(vec![]);
    w.label("选择文稿");
    assert!(!w.shows("开始核查"));
    w.click("更多");
    w.click("期刊格式…");
    w.click("自动推荐");
    assert!(w.app.form.csl == CslMode::Recommend && !w.app.checking());
    w.drop_manuscript(&source);
    w.label("自动推荐");
    w.click("自动推荐");
    w.click("不限定期刊");
    assert!(w.app.form.csl == CslMode::Off && !w.app.checking());
    let journal = w.label("期刊格式（可选）");
    assert!(journal.right() < w.label("核查选项").left());
    assert!(w.label("核查选项").right() < w.label("开始核查").left());
    w.click("核查选项");
    w.click("取消");
    assert!(!w.app.settings_open && !w.app.checking() && w.app.session.result.is_none());
    w.key(Modifiers::CTRL, Key::Enter);
    w.finish_pending();
    let doc = w.checked_document();
    assert!(doc.options.csl == CslMode::Off);
    assert_eq!(doc.version, before);
    assert_eq!(files(&source), 1);
}

fn clean_manuscript() -> PathBuf {
    test_frame::manuscript(concat!(
        "<w:p><w:r><w:t>已有研究（林远，2022）。</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>参考文献</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>林远. 市场研究[J]. 示例学报, 2022, 16(1):23-30.</w:t></w:r></w:p>"
    ))
}

fn files(path: &Path) -> usize {
    fs::read_dir(path.parent().unwrap()).unwrap().count()
}

#[test]
fn returning_reselecting_and_switching_keep_distinct_session_state() {
    let first = clean_manuscript();
    let mut w = Window::setup(egui::vec2(1080., 840.), Theme::Light, 16);
    w.app.display.transparency = 39;
    w.app.form.include_notes = false;
    w.app.form.reference_heading = "参考文献".into();
    w.frame(vec![]);
    w.drop_manuscript(&first);
    assert_eq!(w.app.form.reference_heading, "参考文献");
    assert!(w.app.session.preview.is_some());
    w.click("开始核查");
    w.finish_pending();
    let doc = w.checked_document();
    w.click("更多");
    w.click("应用设置");
    w.click("杏茶色");
    w.click("实时背景模糊");
    w.click("←  返回核查结果");
    assert!(Arc::ptr_eq(&w.checked_document(), &doc));
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    let rechecked = w.checked_document();
    assert!(!Arc::ptr_eq(&rechecked, &doc));
    assert_eq!(rechecked.version, doc.version);
    assert_eq!(rechecked.result.stats(), doc.result.stats());
    assert_eq!(
        rechecked.options.reference_heading,
        doc.options.reference_heading
    );
    assert!(!rechecked.options.include_notes);
    w.app.return_to_setup();
    assert!(w.app.session.preview.is_none());
    assert!(Arc::ptr_eq(
        &w.app.session.result.as_ref().unwrap().document,
        &rechecked
    ));
    w.frame(vec![]);
    assert!(w.app.session.preview.is_some());
    w.app.return_to_results();
    assert!(Arc::ptr_eq(&w.checked_document(), &rechecked));

    w.app.desk.query = "林远".into();
    w.app.form.reference_end_heading = "附录".into();
    w.app.session.error_message = Some("上次错误".into());
    w.app.export.open();
    w.app.set_document_path(first);
    assert!(w.app.session.screen == AppScreen::Setup);
    assert!(w.app.session.preview.is_none() && w.app.session.result.is_none());
    assert!(w.app.session.error_message.is_none());
    assert_eq!(w.app.desk.query, "林远");
    assert!(w.app.export.is_open());
    assert_eq!(w.app.form.reference_heading, "参考文献");
    assert_eq!(w.app.form.reference_end_heading, "附录");

    w.app.set_document_path(clean_manuscript());
    assert!(w.app.desk.query.is_empty() && !w.app.export.is_open());
    assert!(w.app.form.reference_heading.is_empty() && w.app.form.reference_end_heading.is_empty());
    assert!(!w.app.form.include_notes);
    assert_eq!(w.app.display.transparency, 39);
    assert!(!w.app.display.blur);
    assert_eq!(
        w.app.display.background_palette,
        glass::BackgroundPalette::Apricot
    );
}

#[test]
fn first_drop_clean_results_and_a_paper_with_uncited_references_are_distinct() {
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Dark, 18);
    w.frame(vec![]);
    w.label("选择文稿");
    assert!(w.app.session.path.is_empty() && !w.app.can_export());
    let first = clean_manuscript();
    let version = crate::job::version(&first).unwrap();
    w.drop_manuscript(&first);
    w.click("开始核查");
    let checked = w.checked_document();
    assert_eq!(checked.input, first);
    assert_eq!(checked.result.stats().matched, 1);
    assert!(w.app.desk.empty_checklist());
    w.label("未发现需核对的问题");
    w.label("引文已匹配 1 / 1");
    w.label("文献已引用 1 / 1");
    w.click("查看全部明细");
    assert!(!w.shows("引文已匹配 1 / 1"));
    assert!(!w.app.desk.open);
    w.click("核查设置");
    w.click("返回结果");
    assert!(Arc::ptr_eq(&checked, &w.checked_document()) && !w.app.desk.open);
    w.click("核查设置");
    let second = test_frame::manuscript(concat!(
        "<w:p><w:r><w:t>这里没有作者年份引用。</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>参考文献</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>林远. 市场研究[J]. 示例学报, 2022, 16(1):23-30.</w:t></w:r></w:p>"
    ));
    let before = crate::job::version(&second).unwrap();
    w.drop_manuscript(&second);
    w.key(Modifiers::CTRL, Key::Enter);
    w.finish_pending();
    let doc = w.checked_document();
    assert_eq!(doc.input, second);
    assert_eq!(doc.result.stats().total_citations, 0);
    w.label("未识别到引文");
    w.label("文献已引用 0 / 1");
    assert!(!w.shows("查看变化"));
    assert_eq!(doc.result.stats().uncited, 1);
    assert!(w.app.desk.open && !w.app.desk.empty_checklist());
    assert_eq!(crate::job::version(&first).unwrap(), version);
    assert_eq!(crate::job::version(&second).unwrap(), before);
    assert_eq!((files(&first), files(&second)), (1, 1));
}

#[test]
fn returning_preserves_the_filtered_mark_but_another_copy_starts_fresh() {
    let mut w = review_window();
    let old = w.checked_document();
    w.key(Modifiers::NONE, Key::Space);
    let progress = counter(&w);
    assert_eq!(progress.1, 2);
    w.click("核查设置");
    w.click("返回结果");
    assert!(Arc::ptr_eq(&old, &w.checked_document()));
    assert_eq!(counter(&w), progress);
    assert_eq!(w.app.desk.query, "2018");
    w.label("撤销");
    w.click("核查设置");
    let copy = old.input.with_file_name("第二份虚构稿.docx");
    std::io::copy(
        &mut fs::File::open(&old.input).unwrap(),
        &mut fs::File::create_new(&copy).unwrap(),
    )
    .unwrap();
    let copied = crate::job::version(&copy).unwrap();
    w.drop_manuscript(&copy);
    w.app.apply_check_options(old.options.clone());
    w.click("开始核查");
    assert_eq!(w.checked_document().result.stats(), old.result.stats());
    assert!(w.app.desk.query.is_empty() && !w.app.edits.modal() && !w.app.export.is_open());
    w.key(Modifiers::CTRL, Key::F);
    w.frame(vec![Event::Text("2018".into())]);
    w.click("只看待复核");
    assert_eq!(counter(&w), (1, 3));
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(counter(&w), (1, 3));
    assert_eq!(crate::job::version(&old.input).unwrap(), old.version);
    assert_eq!(crate::job::version(&copy).unwrap(), copied);
    assert_eq!(files(&copy), 2);
}

#[cfg(windows)]
fn occupy(path: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    fs::File::options()
        .read(true)
        .share_mode(0)
        .open(path)
        .unwrap()
}

#[test]
#[cfg(windows)]
fn reading_retries_the_selected_file_after_a_lock_is_released() {
    let path = clean_manuscript();
    let before = crate::job::version(&path).unwrap();
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Light, 14);
    w.frame(vec![]);
    let lock = occupy(&path);
    w.drop_manuscript(&path);
    w.click("开始核查");
    assert!(w.app.session.screen == AppScreen::Setup && w.app.session.error_message.is_some());
    assert!(w.app.session.result.is_none() && !w.app.can_export());
    w.label("重试核查");
    assert_eq!(files(&path), 1);
    drop(lock);
    w.click("重试核查");
    let checked = w.checked_document();
    assert_eq!(checked.input, path);
    assert_eq!(checked.result.stats().matched, 1);
    w.label("未发现需核对的问题");
    assert_eq!(crate::job::version(&path).unwrap(), before);
    assert_eq!(files(&path), 1);
}

#[test]
#[cfg(windows)]
fn cancelling_export_then_retrying_restores_all_rows_without_changing_review_progress() {
    let mut w = review_window();
    let doc = w.checked_document();
    w.key(Modifiers::NONE, Key::Space);
    let marked = counter(&w);
    assert_eq!(marked.1, 2);
    w.key(Modifiers::CTRL, Key::S);
    w.click("高亮 Word 副本");
    w.label("请至少选择一种文件格式");
    w.key(Modifiers::NONE, Key::Enter);
    w.click("取消");
    assert!(!w.app.export.is_open());
    assert_eq!(files(&doc.input), 1);
    assert_eq!(counter(&w), marked);
    w.click("导出…");
    w.click("CSV 明细");
    let lock = occupy(&doc.input);
    w.click("导出");
    w.label("重试导出");
    assert_eq!(files(&doc.input), 1);
    drop(lock);
    w.click("重试导出");
    w.label("导出完成");
    w.click("完成");
    // 重试可能跨过整秒，读取实际写出的新文件。
    let outputs: Vec<_> = fs::read_dir(doc.input.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|p| *p != doc.input)
        .collect();
    assert_eq!(outputs.len(), 2);
    let output = |ext: &str| {
        outputs
            .iter()
            .find(|p| p.extension() == Some(std::ffi::OsStr::new(ext)))
            .unwrap()
    };
    let readback = citemate::check_document(output("docx"), &doc.options).unwrap();
    assert_eq!(readback.stats(), doc.result.stats());
    let bytes = fs::read(output("csv")).unwrap();
    assert!(bytes.starts_with(b"\xef\xbb\xbf"));
    let mut csv = csv::Reader::from_reader(bytes.as_slice());
    assert_eq!(csv.headers().unwrap().len(), 13);
    let rows = csv.records().collect::<Result<Vec<_>, _>>().unwrap();
    assert_eq!(rows.len(), doc.result.rows.len());
    for (record, row) in rows.iter().zip(&doc.result.rows) {
        assert_eq!(record[2], row.status);
        assert_eq!(record[4], row.raw_text);
    }
    assert!(Arc::ptr_eq(&doc, &w.checked_document()));
    assert_eq!(counter(&w), marked);
    assert_eq!(w.app.desk.query, "2018");
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(counter(&w), (2, 3));
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
}

#[test]
fn comparison_preserves_the_filter_and_position_in_the_margin() {
    let mut w = review_window();
    let doc = w.checked_document();
    w.click("原文旁注");
    assert_eq!(counter(&w), (2, 3));
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    assert!(w.app.desk.margin);
    assert_eq!(w.app.desk.query, "2018");
    assert_eq!(counter(&w), (2, 3));
    w.label("引文已匹配 0 / 3");
    w.label("文献已引用 0 / 3");
    let unchanged = format!(
        "新增 0　仍有 {}　不再出现 0",
        doc.result.stats().needs_review
    );
    w.label(&unchanged);
    w.click("查看变化");
    w.label("修改对比");
    assert!(!w.shows("引文已匹配 0 / 3"));
    w.key(Modifiers::NONE, Key::Escape);
    assert!(w.app.desk.margin);
    assert_eq!(w.app.desk.query, "2018");
    assert_eq!(counter(&w), (2, 3));
    w.key(Modifiers::NONE, Key::Space);
    assert_eq!(counter(&w).1, 2);
    w.label("引文已匹配 0 / 3");
    w.label(&unchanged);
    w.click("全文查漏");
    assert!(!w.shows("查看变化"));
}

const EXERCISE: &str = include_str!("../../../tests/fixture/author-review.txt");

fn exercise_manuscript(text: &str) -> PathBuf {
    let body: String = text
        .lines()
        .map(|s| format!("<w:p><w:r><w:t>{s}</w:t></w:r></w:p>"))
        .collect();
    test_frame::manuscript(&body)
}

#[test]
fn f5_rechecks_later_authors_and_counts_only_confirmed_links() {
    let draft = "研究（林远、周宁、程海、夏安，2010；朱云、王敏等，2011）。\n参考文献\n林远、周宁、程海、徐风，2010，《甲》。\n朱云、王敏，2011，《乙》。";
    let edited = draft.replace("夏安", "徐风").replace("王敏等", "王敏");
    recheck_authors(draft, &edited, Theme::Dark, ["作者不同", "人数不同"]);
}

#[test]
fn f5_rechecks_initials_after_marking_and_exporting() {
    let draft = "J. B. Miller (2010) and T. C. Han (2014) report.\n参考文献\nMiller, J. D. (2010). One.\nHan, T. (2014). Two.";
    let edited = draft.replace("J. B.", "J. D.").replace("T. C.", "T.");
    for theme in [Theme::Light, Theme::Dark] {
        recheck_authors(draft, &edited, theme, ["首字母不同", "核对署名"]);
    }
}

fn recheck_authors(draft: &str, edited: &str, theme: Theme, labels: [&str; 2]) {
    let source = exercise_manuscript(draft);
    let corrected = exercise_manuscript(edited);
    let work = source.with_file_name("作者校对副本.docx");
    fs::copy(&source, &work).unwrap();
    let original = crate::job::version(&work).unwrap();
    let mut w = Window::setup(egui::vec2(1080., 840.), theme, 16);
    w.frame(vec![]);
    w.drop_manuscript(&work);
    w.click("开始核查");
    let first = w.checked_document();
    assert_eq!(
        (first.result.stats().matched, first.result.stats().cited),
        (0, 0)
    );
    for (i, c) in first.result.citations.iter().enumerate() {
        assert_eq!(c.candidate_reference_ids, [i + 1]);
        assert!(first.result.references[i].used_by.is_empty());
    }
    w.label("引文已匹配 0 / 2");
    w.label("文献已引用 0 / 2");
    for label in labels {
        w.label(label);
    }
    let report = |doc: &CheckedDocument, name: &str| {
        let path = work.with_extension(name);
        citemate::write_report(&doc.result.rows, &path, &work, false).unwrap();
        fs::read(path).unwrap()
    };
    let pending = report(&first, "待复核.csv");
    w.click("只看待复核");
    assert_eq!(counter(&w).1, 2);
    w.key(Modifiers::NONE, Key::Space);
    assert_eq!(counter(&w).1, 1);
    assert_eq!(pending, report(&w.checked_document(), "已标记.csv"));
    assert_eq!(crate::job::version(&work).unwrap(), original);
    fs::rename(&work, work.with_file_name("作者校对前.docx")).unwrap();
    fs::copy(&corrected, &work).unwrap();
    let saved = crate::job::version(&work).unwrap();
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    let second = w.checked_document();
    assert_eq!(second.input, first.input);
    assert_eq!(second.version, saved);
    assert_eq!(second.result.stats().needs_review, 0);
    assert!(w.app.desk.empty_checklist());
    assert_ne!(pending, report(&second, "复查后.csv"));
    for (i, c) in second.result.citations.iter().enumerate() {
        assert_eq!(c.matched_reference_ids, [i + 1]);
        assert!(c.candidate_reference_ids.is_empty());
        assert_eq!(second.result.references[i].used_by, [i + 1]);
    }
    w.label("引文已匹配 2 / 2");
    w.label("文献已引用 2 / 2");
    w.label("新增 0　仍有 0　不再出现 4");
    assert_eq!(crate::job::version(&work).unwrap(), saved);
}

#[test]
fn same_path_f5_shows_the_four_resolved_records_after_two_edits() {
    let revised = EXERCISE
        .replace("林远，2019", "林远，2020")
        .replace("赵嘉，2022", "夏岚，2022");
    let before = exercise_manuscript(EXERCISE);
    let after = exercise_manuscript(&revised);
    let old = crate::job::version(&before).unwrap();
    let new = crate::job::version(&after).unwrap();
    let work = before.with_file_name("工作副本.docx");
    fs::copy(&before, &work).unwrap();

    let mut w = Window::setup(egui::vec2(1080., 840.), Theme::Light, 14);
    w.frame(vec![]);
    w.drop_manuscript(&work);
    w.click("开始核查");
    let a = w.checked_document();
    let stats = a.result.stats();
    assert_eq!(
        (stats.total_citations, stats.matched, stats.missing),
        (3, 1, 2)
    );
    assert_eq!(
        (stats.total_references, stats.cited, stats.uncited),
        (3, 1, 2)
    );
    assert_eq!(stats.needs_review, 4);
    assert_eq!(
        a.result
            .rows
            .iter()
            .filter(|r| r.pending_confirmation())
            .count(),
        1
    );
    assert_eq!(a.result.citations[1].candidate_reference_ids, [2]);
    assert!(a.result.citations[2].candidate_reference_ids.is_empty());
    assert!(a.result.references[1..]
        .iter()
        .all(|r| r.used_by.is_empty()));
    assert_eq!(a.input, work);
    assert_eq!(a.version, crate::job::version(&work).unwrap());
    w.label("全部问题　3 组");
    w.label("引文已匹配 1 / 3");
    w.label("文献已引用 1 / 3");
    w.label("在 Word 保存修改后，按 F5 复查");
    assert!(!w.shows("查看变化"));

    // 仅在专用临时目录中换入虚构修订稿，保留先前的工作副本。
    fs::rename(&work, work.with_file_name("上次核查.docx")).unwrap();
    fs::copy(&after, &work).unwrap();
    let changed = crate::job::version(&work).unwrap();
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    let b = w.checked_document();
    assert_eq!(b.input, a.input);
    assert_ne!(a.version, b.version);
    assert_eq!(b.version, changed);
    for options in [&a.options, &b.options] {
        assert!(matches!(options.csl, CslMode::Off));
    }
    let settings = |o: &CheckOptions| {
        (
            o.citation_style,
            o.revision_view,
            o.numeric_delimiter,
            o.include_notes,
            o.reference_heading.clone(),
            o.reference_end_heading.clone(),
            o.format_references,
            o.append_optional_doi,
        )
    };
    assert_eq!(settings(&a.options), settings(&b.options));
    let stats = b.result.stats();
    assert_eq!((stats.matched, stats.cited, stats.needs_review), (3, 3, 0));
    assert!(b.result.references.iter().all(|r| r.used_by.len() == 1));
    assert!(w.app.desk.empty_checklist());
    w.label("未发现需核对的问题");
    w.label("引文已匹配 3 / 3");
    w.label("文献已引用 3 / 3");
    w.label("新增 0　仍有 0　不再出现 4");
    w.click("查看变化");
    w.label("修改对比");
    for label in ["全部 4", "新增 0", "仍有 0", "不再出现 4"] {
        w.label(label);
    }
    w.click("返回问题");
    assert!(w.app.desk.empty_checklist());
    w.click("全部问题　0 组");
    w.click("修改对比");
    w.label("不再出现 4");
    w.label("上次核查 · 只读");
    w.key(Modifiers::NONE, Key::Escape);
    assert!(w.app.desk.empty_checklist());
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    w.label("两次问题清单均为空");
    w.click("查看变化");
    w.label("两次问题清单均为空");
    assert!(!w.shows("没有符合条件的记录"));
    assert_eq!(crate::job::version(&before).unwrap(), old);
    assert_eq!(crate::job::version(&after).unwrap(), new);
    assert_eq!(crate::job::version(&work).unwrap(), changed);
    assert_eq!((files(&work), files(&after)), (3, 1));
}

#[test]
fn each_f5_compares_the_practice_copy_with_the_previous_save() {
    let year = EXERCISE.replace("林远，2019", "林远，2020");
    let both = year.replace("赵嘉，2022", "夏岚，2022");
    check_saved_edits([EXERCISE, &year, &both].map(exercise_manuscript));
}

#[test]
fn review_progress_reset_includes_hidden_marks_and_can_be_undone() {
    let folder = tempfile::tempdir().unwrap();
    let path = exercise_manuscript(EXERCISE);
    let prefs = folder.path().join("preferences.json");
    let open = || {
        let mut w = Window::setup(egui::vec2(920., 700.), Theme::Dark, 18);
        w.app.preference_path = Some(prefs.clone());
        w.frame(vec![]);
        w.drop_manuscript(&path);
        w.click("开始核查");
        w
    };
    let mut w = open();
    let version = crate::job::version(&path).unwrap();
    let stats = w.checked_document().result.stats().matched;
    w.key(Modifiers::CTRL, Key::F);
    w.frame(vec![Event::Text("林远".into())]);
    w.click("整组标为已复核");
    let progress = folder.path().join("review-progress.json");
    let saved = fs::read(&progress).unwrap();
    w.click("只看待复核");
    w.click("更多");
    w.click("重置复核进度");
    w.click("取消");
    assert_eq!(fs::read(&progress).unwrap(), saved);
    w.click("更多");
    w.click("重置复核进度");
    w.click("确认重置");
    assert_eq!(fs::read(&progress).unwrap(), b"{}");
    w.label("整组标为已复核");
    assert_eq!(stats, w.checked_document().result.stats().matched);
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(fs::read(&progress).unwrap(), saved);
    assert_eq!(crate::job::version(&path).unwrap(), version);
}

#[test]
fn review_progress_unavailable_directory_shows_a_result_warning() {
    let mut w = Window::setup(egui::vec2(1080., 840.), Theme::Light, 16);
    w.app
        .load_portable_settings(Err(std::io::Error::other("无法创建便携目录")));
    w.frame(vec![]);
    w.drop_manuscript(&exercise_manuscript(EXERCISE));
    w.click("开始核查");
    w.checked_document();
    w.label("复核进度未保存");
}

#[test]
fn damaged_correction_memory_warns_in_results_and_preserves_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("corrections.json");
    fs::write(&path, b"broken").unwrap();
    let saved = fs::metadata(&path).unwrap().modified().unwrap();
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Dark, 18);
    w.app.load_portable_settings(Ok(dir.path().to_owned()));
    w.frame(vec![]);
    w.drop_manuscript(&exercise_manuscript(EXERCISE));
    w.click("开始核查");
    let doc = w.checked_document();
    w.label("本次核查未沿用纠错记忆");
    w.key(Modifiers::NONE, Key::Space);
    assert!(dir.path().join("review-progress.json").is_file());
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    w.label("本次核查未沿用纠错记忆");
    assert_eq!(w.checked_document().version, doc.version);
    assert_eq!(fs::read(&path).unwrap(), b"broken");
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), saved);
}

#[test]
fn f5_and_recheck_button_retain_the_filtered_problem_list() {
    let mut w = review_window();
    let before = counter(&w);
    assert_eq!(before, (2, 3));
    for button in [false, true] {
        if button {
            w.click("重新核查");
        } else {
            w.key(Modifiers::NONE, Key::F5);
        }
        w.finish_pending();
        assert_eq!(w.app.desk.query, "2018");
        assert_eq!(counter(&w), before);
    }
}

#[test]
fn review_progress_works_when_preferences_are_damaged() {
    let folder = tempfile::tempdir().unwrap();
    let prefs = folder.path().join("preferences.json");
    fs::write(&prefs, b"broken").unwrap();
    let path = exercise_manuscript(EXERCISE);
    let open = || {
        let mut w = Window::setup(egui::vec2(1080., 840.), Theme::Light, 16);
        w.app.load_portable_settings(Ok(folder.path().to_owned()));
        assert!(w.app.preference_error.is_some());
        w.frame(vec![]);
        w.drop_manuscript(&path);
        w.click("开始核查");
        w.key(Modifiers::CTRL, Key::F);
        w.frame(vec![Event::Text("林远".into())]);
        w
    };
    open().click("整组标为已复核");
    assert!(folder.path().join("review-progress.json").is_file());
    open().label("取消复核标记");
    assert_eq!(fs::read(&prefs).unwrap(), b"broken");
}

#[test]
fn review_progress_survives_reopening_only_for_the_same_manuscript() {
    let dir = tempfile::tempdir().unwrap();
    let prefs = dir.path().join("preferences.json");
    let path = exercise_manuscript(EXERCISE);
    let other = exercise_manuscript(EXERCISE);
    let original = crate::job::version(&path).unwrap();
    let open = |source: &Path| {
        let mut w = Window::setup(egui::vec2(1080., 840.), Theme::Light, 16);
        w.app.preference_path = Some(prefs.clone());
        w.frame(vec![]);
        w.drop_manuscript(source);
        w.click("开始核查");
        w.checked_document();
        w.key(Modifiers::CTRL, Key::F);
        w.frame(vec![Event::Text("林远".into())]);
        w
    };
    let mut w = open(&path);
    w.click("整组标为已复核");
    drop(w);
    open(&other).label("整组标为已复核");
    let mut w = open(&path);
    w.label("取消复核标记");
    w.click("取消复核标记");
    drop(w);
    open(&path).label("整组标为已复核");
    assert_eq!(original, crate::job::version(&path).unwrap());
}

fn check_saved_edits(saves: [PathBuf; 3]) {
    let versions = saves.each_ref().map(|p| crate::job::version(p).unwrap());
    let work = tempfile::tempdir().unwrap().keep().join("工作副本.docx");
    fs::copy(&saves[0], &work).unwrap();
    let mut w = Window::setup(egui::vec2(1080., 840.), Theme::Dark, 16);
    w.frame(vec![]);
    w.drop_manuscript(&work);
    w.click("开始核查");
    let first = w.checked_document();
    assert_eq!(first.result.stats().needs_review, 4);
    w.label("全部问题　3 组");
    w.label("引文已匹配 1 / 3");
    w.label("文献已引用 1 / 3");
    assert_eq!(first.result.citations[1].candidate_reference_ids, [2]);
    assert!(first.result.references[1].used_by.is_empty());
    w.key(Modifiers::CTRL, Key::F);
    w.frame(vec![Event::Text("林远".into())]);
    w.click("原文旁注");
    assert_eq!(counter(&w), (1, 1));
    w.label("文末候选　未被引用");
    w.click("全文查漏");
    w.key(Modifiers::NONE, Key::Escape);
    assert!(w.app.desk.margin && !w.app.desk.full_text);
    assert_eq!(w.app.desk.query, "林远");
    w.label("文末候选　未被引用");
    w.click("问题清单");

    for (i, expected, remaining, groups) in [(1, 2, 2, 2), (2, 3, 0, 0)] {
        let prior = w.checked_document();
        assert_eq!(prior.version, crate::job::version(&work).unwrap());
        fs::rename(&work, work.with_file_name(format!("第{i}次核查.docx"))).unwrap();
        fs::copy(&saves[i], &work).unwrap();
        let saved = crate::job::version(&work).unwrap();
        w.key(Modifiers::NONE, Key::F5);
        w.finish_pending();
        let doc = w.checked_document();
        assert_eq!(doc.input, work);
        assert_eq!(doc.version, saved);
        assert_ne!(doc.version, prior.version);
        let stats = doc.result.stats();
        assert_eq!(
            (stats.matched, stats.cited, stats.needs_review),
            (expected, expected, remaining)
        );
        assert_eq!(doc.result.references[1].used_by.len(), 1);
        assert!(doc.result.citations[1].candidate_reference_ids.is_empty());
        assert_eq!(doc.result.references[2].used_by.len(), i - 1);
        w.label(&format!("引文已匹配 {expected} / 3"));
        w.label(&format!("文献已引用 {expected} / 3"));
        w.label(&format!("全部问题　{groups} 组"));
        let change = format!("新增 0　仍有 {remaining}　不再出现 2");
        w.label(&change);
        w.click("查看变化");
        w.label(&format!("全部 {}", remaining + 2));
        w.label("新增 0");
        w.label(&format!("仍有 {remaining}"));
        w.label("不再出现 2");
        w.key(Modifiers::NONE, Key::Escape);
        w.label(&format!("全部问题　{groups} 组"));
        assert_eq!(crate::job::version(&work).unwrap(), saved);
    }
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    w.label("两次问题清单均为空");
    assert_eq!(files(&work), 3);
    assert_eq!(
        versions,
        saves.each_ref().map(|p| crate::job::version(p).unwrap())
    );
}

#[test]
fn recording_a_page_range_beside_a_matched_citation_does_not_count_it_twice() {
    let text = EXERCISE.replace(
        "（周宁，2021）。",
        "（周宁，2021）。详见周宁〔2021：17–19〕。",
    );
    let input = exercise_manuscript(&text);
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Light, 18);
    w.frame(vec![]);
    w.drop_manuscript(&input);
    w.click("开始核查");
    let doc = w.checked_document();
    w.click("疑似漏识别 1 处");
    w.label("周宁〔2021：17–19〕");
    w.click("仅做标记");
    w.click("记为漏识别");
    w.key(Modifiers::NONE, Key::Escape);
    w.label("已记漏识别 1 处");
    w.label("全部问题　3 组");
    w.label("引文已匹配 1 / 3");
    w.label("文献已引用 1 / 3");
    assert!(Arc::ptr_eq(&doc, &w.checked_document()));
    assert_eq!(doc.result.references[0].used_by.len(), 1);
    assert_eq!(crate::job::version(&input).unwrap(), doc.version);
    assert_eq!(files(&input), 1);
}

#[test]
fn shared_span_f5_keeps_only_the_unreviewed_number_in_the_pending_list() {
    let make = |added: &str| {
        test_frame::manuscript(&format!(
            "<w:p><w:r><w:t>参见[1, 2, 3]。</w:t></w:r></w:p>\
         <w:p><w:r><w:t>参考文献</w:t></w:r></w:p>{added}\
         <w:p><w:r><w:t>[3] 丙</w:t></w:r></w:p>"
        ))
    };
    let before = make("");
    let after = make("<w:p><w:r><w:t>[1] 甲</w:t></w:r></w:p>");
    let work = before.with_file_name("工作副本.docx");
    fs::copy(&before, &work).unwrap();
    let mut w = Window::setup(egui::vec2(1080., 840.), Theme::Light, 14);
    w.frame(vec![]);
    w.drop_manuscript(&work);
    w.click("开始核查");
    assert_eq!(counter(&w), (1, 2));
    w.key(Modifiers::NONE, Key::Space);
    w.click("只看待复核");
    assert_eq!(counter(&w), (1, 1));

    fs::rename(&work, work.with_file_name("上次核查.docx")).unwrap();
    fs::copy(&after, &work).unwrap();
    let saved = crate::job::version(&work).unwrap();
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    let doc = w.checked_document();
    assert_eq!(doc.result.stats().needs_review, 1);
    w.label("新增 0　仍有 1　不再出现 1");
    assert_eq!(doc.result.rows[0].normalized_key, "2");
    w.click("只看待复核");
    assert_eq!(counter(&w), (1, 1));
    assert_eq!(crate::job::version(&work).unwrap(), saved);
    assert_eq!((files(&work), files(&after)), (3, 1));
}
