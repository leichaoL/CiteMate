//! 选稿、预览和再次核查。拖入时只更新输入，不能顺带执行前一帧的命令。
use super::super::selection::request;
use super::*;

fn drop_files(w: &mut Window, paths: &[&Path], events: Vec<Event>) {
    w.input(egui::RawInput {
        dropped_files: paths
            .iter()
            .map(|p| Arc::new(test_frame::TestDrop(p.to_path_buf())) as _)
            .collect(),
        events,
        ..Default::default()
    });
    w.frame(vec![]);
}

const ONE: &str = "请一次拖入一份 Word 文稿。";
const DOCX: &str = "只支持 .docx 格式的 Word 文稿。";

#[test]
fn hovering_multiple_files_does_not_replace_a_previous_notice_or_manuscript() {
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Dark, 18);
    let paper = clean_manuscript();
    w.app.history = Some(vec![paper.clone()]);
    w.drop_manuscript(&paper);
    drop_files(&mut w, &[Path::new("文稿.pdf")], vec![]);
    let hover = |paths: &[&str]| egui::RawInput {
        hovered_files: paths
            .iter()
            .map(|p| egui::HoveredFile {
                path: Some(PathBuf::from(p)),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    w.input(hover(&["另一份.DOCX"]));
    w.label("松开鼠标，载入文稿");
    assert!(!w.shows(DOCX));
    w.input(hover(&["另一份.DOCX", "旧版.doc"]));
    w.label(ONE);
    assert!(!w.shows("松开鼠标，载入文稿"));
    w.input(hover(&["旧版.doc"]));
    let warning = w.label("请将 .doc 文稿另存为 .docx 后再拖入。");
    assert!(w.label("最近文稿").right() < warning.left());
    assert!(warning.right() < w.label("更多").left());
    w.frame(vec![]);
    w.label(DOCX);
    assert_eq!(Path::new(&w.app.session.path), paper);
}

#[test]
fn preview_and_summary_follow_the_revision_selection() {
    let paper = test_frame::manuscript(concat!(
        "<w:p><w:del><w:r><w:delText>原题</w:delText></w:r></w:del>",
        "<w:ins><w:r><w:t>新题</w:t></w:r></w:ins></w:p>"
    ));
    let before = crate::job::version(&paper).unwrap();
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Light, 16);
    w.drop_manuscript(&paper);
    let wait_for = |w: &mut Window, text: &str| {
        let start = std::time::Instant::now();
        while !w.shows(text) {
            assert!(start.elapsed().as_secs() < 10, "未看到预览 {text}");
            w.frame(vec![]);
        }
        w.label(text);
    };
    wait_for(&mut w, "新题");
    w.click("核查选项");
    w.click("最终稿（接受修订）");
    w.click("原稿");
    w.click("完成");
    w.label("自动识别引文 · 原稿 · 核查正文与脚注、尾注");
    wait_for(&mut w, "原题");
    assert!(!w.shows("新题"));
    assert_eq!(crate::job::version(&paper).unwrap(), before);
}

#[test]
fn summary_and_rerun_actions_fit_with_optional_journal_settings() {
    let doc = replacement_fixture();
    for theme in [Theme::Light, Theme::Dark] {
        for reading in [14, 16, 18] {
            let mut w = Window::results(&doc, egui::vec2(920., 700.), theme, reading);
            w.click("核查设置");
            w.app.form.citation_style = CitationStyle::Numeric;
            w.app.form.numeric_delimiter = NumericDelimiter::Both;
            w.frame(vec![]);
            w.label("按期刊样式核查 · 最终稿 · 核查正文与脚注、尾注");
            w.label("返回结果");
            for (width, height) in [(1920., 1080.), (1366., 768.), (1080., 840.), (920., 700.)] {
                w.bounds = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
                w.app.form.csl = CslMode::Recommend;
                w.frame(vec![]);
                w.label("自动推荐期刊 · 最终稿 · 核查正文与脚注、尾注");
                assert!(w.label("自动推荐").right() < w.label("核查选项").left());
                assert!(w.label("核查选项").right() < w.label("返回上次结果").left());
                assert!(w.label("返回上次结果").right() < w.label("按新设置核查").left());
                w.app.form.csl = CslMode::Off;
                w.app.form.revision_view = RevisionView::All;
                w.frame(vec![]);
                let summary =
                    w.label("数字编号制 · 方括号、圆括号和上标 · 全部修订 · 核查正文与脚注、尾注");
                assert!(w.label("正文开头预览").right() < summary.left());
                assert!(summary.right() < w.label("更换文稿…").left());
                w.app.form.revision_view = RevisionView::Final;
            }
        }
    }
}

#[test]
fn rejected_drop_preserves_the_previous_manuscript_and_review() {
    let mut w = review_window();
    w.ctx.enable_accesskit();
    let old = w.checked_document();
    w.key(Modifiers::NONE, Key::Space);
    let position = counter(&w);
    w.click("核查设置");
    let new = clean_manuscript();
    let pdf = Path::new("其他格式.pdf");
    for (paths, notice) in [
        (vec![new.as_path(), &old.input], ONE),
        (vec![pdf, &new], ONE),
        (
            vec![Path::new("论文.DOC")],
            "请将 .doc 文稿另存为 .docx 后再拖入。",
        ),
        (vec![pdf], DOCX),
        (vec![Path::new("")], DOCX),
    ] {
        drop_files(&mut w, &paths, vec![]);
        assert_eq!(Path::new(&w.app.session.path), old.input);
        w.label(notice);
        assert!(!w.shows("重试核查"));
        assert!(Arc::ptr_eq(
            &w.app.session.result.as_ref().unwrap().document,
            &old
        ));
    }
    w.click_at(w.control(egui::Role::Button, "关闭拖放提示").center());
    assert!(!w.shows(DOCX));
    w.click("返回结果");
    assert_eq!(counter(&w), position);
    assert_eq!(w.app.desk.query, "2018");
    w.click("核查设置");
    w.app.session.error_message = Some("上次核查失败".into());
    drop_files(&mut w, &[pdf], vec![]);
    w.label(DOCX);
    w.label("上次核查失败");
    w.label("重试核查");
    w.drop_manuscript(&new);
    assert!(!w.shows(DOCX) && !w.shows("返回结果"));
    assert_eq!(crate::job::version(&old.input).unwrap(), old.version);
}

#[test]
fn a_drop_cannot_start_a_check_or_activate_stale_controls() {
    let file = exercise_manuscript(EXERCISE);
    for name in ["开始核查", "移除文稿", "返回结果"] {
        let mut w = Window::setup(egui::vec2(920., 700.), Theme::Dark, 18);
        w.ctx.enable_accesskit();
        w.drop_manuscript(&file);
        w.click("开始核查");
        w.click("核查设置");
        let old = request(&w, name);
        drop_files(&mut w, &[Path::new("无效.pdf")], vec![old]);
        assert!(!w.app.checking() && w.app.session.screen == AppScreen::Setup);
        assert!(w.app.session.result.is_some());
        w.label(DOCX);
        let old = request(&w, name);
        drop_files(&mut w, &[&file], vec![old]);
        assert!(!w.app.checking() && w.app.session.result.is_none());
        assert_eq!(Path::new(&w.app.session.path), file);
        assert!(!w.shows(DOCX));
        let event = Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::CTRL,
        };
        drop_files(&mut w, &[&file], vec![event]);
        assert!(!w.app.checking() && w.app.session.result.is_none());
        w.label("开始核查");
    }
}

#[test]
fn help_settings_and_pending_jobs_ignore_drops() {
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Light, 14);
    let file = clean_manuscript();
    let other = clean_manuscript();
    w.drop_manuscript(&file);
    for button in ["帮助与快捷键", "核查选项"] {
        w.click(button);
        drop_files(&mut w, &[&other], vec![]);
        drop_files(&mut w, &[Path::new("无效.pdf")], vec![]);
        w.key(Modifiers::NONE, Key::Escape);
        w.frame(vec![]);
        assert_eq!(Path::new(&w.app.session.path), file);
        assert!(!w.shows(DOCX));
    }
    let (_tx, rx) = std::sync::mpsc::channel();
    w.app.session.receiver = Some(rx);
    drop_files(&mut w, &[&other], vec![]);
    drop_files(&mut w, &[Path::new("无效.pdf")], vec![]);
    w.label("核查中…");
    assert!(!w.shows(DOCX));
    assert_eq!(Path::new(&w.app.session.path), file);
}

#[test]
fn settings_distinguish_rerun_from_opening_the_last_result() {
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Light, 18);
    w.drop_manuscript(&exercise_manuscript(EXERCISE));
    w.click("开始核查");
    let first = w.checked_document();
    w.click("核查设置");
    w.label("正文开头预览");
    w.label("自动识别引文 · 最终稿 · 核查正文与脚注、尾注");
    w.app.form.reference_heading = "  ".into();
    w.app.form.numeric_delimiter = NumericDelimiter::Both;
    w.frame(vec![]);
    w.label("返回结果");
    w.label("开始核查");
    w.click("核查选项");
    w.click("正文与脚注、尾注");
    w.click("仅正文");
    w.click("取消");
    w.label("返回结果");
    w.click("核查选项");
    w.click("正文与脚注、尾注");
    w.click("仅正文");
    w.click("完成");
    w.label("自动识别引文 · 最终稿 · 仅核查正文");
    w.label("按新设置核查");
    w.click("返回上次结果");
    assert!(Arc::ptr_eq(&w.checked_document(), &first));
    w.key(Modifiers::NONE, Key::F5);
    w.finish_pending();
    assert!(w.checked_document().options.include_notes);
    w.click("核查设置");
    w.app.form.reference_heading = "书目".into();
    w.frame(vec![]);
    w.label("按新设置核查");
    w.app.form.reference_heading.clear();
    w.frame(vec![]);
    w.label("开始核查");
    w.app.form.include_notes = false;
    w.frame(vec![]);
    w.click("按新设置核查");
    assert!(!w.checked_document().options.include_notes);
    let next = w.checked_document();
    assert!(next
        .result
        .warnings
        .iter()
        .any(|s| s == "已排除脚注和尾注。"));
    let mut expected = first.result.stats();
    expected.tips += 1;
    assert_eq!(next.result.stats(), expected);
    assert_eq!(first.version, crate::job::version(&first.input).unwrap());
}
