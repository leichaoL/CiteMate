//! 用内存任务通道验证主界面核查中的布局和不可用状态。
use super::*;

#[test]
fn checked_result_does_not_end_the_job_before_completion() {
    let doc = replacement_fixture();
    let mut app = ReferenceCheckerApp::default();
    app.set_document_path(doc.input.clone());
    let (tx, rx) = std::sync::mpsc::channel();
    app.session.receiver = Some(rx);
    app.session.error_message = Some("上次错误".into());
    tx.send(JobMessage::Checked(doc.clone(), Default::default()))
        .unwrap();
    app.poll_job();
    assert!(app.checking() && app.session.screen == AppScreen::Results);
    assert!(app.session.error_message.is_none());
    assert!(Arc::ptr_eq(
        &app.session.result.as_ref().unwrap().document,
        &doc
    ));
    tx.send(JobMessage::Completed(crate::job::JobTiming {
        check: Default::default(),
        highlight_ms: 0.,
        report_ms: 0.,
        total_ms: 0.,
    }))
    .unwrap();
    app.poll_job();
    assert!(!app.checking() && app.session.result.is_some());

    let (tx, rx) = std::sync::mpsc::channel();
    app.session.receiver = Some(rx);
    drop(tx);
    app.poll_job();
    assert!(!app.checking() && app.session.screen == AppScreen::Setup);
    assert!(app.session.result.is_none());
    assert_eq!(
        app.session.error_message.as_deref(),
        Some("核查任务意外结束。")
    );
}

pub(super) fn disabled(w: &Window, label: &str) -> bool {
    let tree = w.output.platform_output.accesskit_update.as_ref().unwrap();
    let (_, node) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some(label) && n.role() == egui::Role::Button)
        .unwrap_or_else(|| panic!("缺少按钮 {label}"));
    node.is_disabled()
}

#[test]
fn progress_and_disabled_actions_remain_readable_with_long_filenames() {
    let doc = replacement_fixture();
    // 用宽字母触发文件名截断，同时给临时目录留出路径长度。
    let name = format!("区域市场与跨境交易研究-{}（定稿）.docx", "W".repeat(144));
    let path = doc.input.with_file_name(&name);
    std::fs::copy(&doc.input, &path).unwrap();
    let version = crate::job::version(&path).unwrap();
    for mode in [Theme::Light, Theme::Dark] {
        let mut w = Window::results(&doc, egui::vec2(920., 700.), mode, 14);
        w.ctx.enable_accesskit();
        w.app.set_document_path(path.clone());
        w.frame(vec![]);
        w.label("更换文稿…");
        assert!(!disabled(&w, "开始核查"));
        let (tx, rx) = std::sync::mpsc::channel();
        w.app.session.receiver = Some(rx);
        for (width, height) in [(920., 700.), (1080., 840.), (1366., 768.), (1920., 1080.)] {
            w.bounds = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
            for reading in [14, 16, 18] {
                w.app.reading = reading;
                w.frame(vec![]);
                w.frame(vec![]);
                let action = w.label("核查中…");
                let progress = w.label("正在核对正文引文与参考文献…");
                assert!(progress.bottom() < action.top());
                let change = w.label("更换文稿…");
                for label in ["更换文稿…", "核查中…", "核查选项"] {
                    assert!(disabled(&w, label), "核查时仍可用 {label}");
                }
                let title = w
                    .output
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.job.text == name => Some(t),
                        _ => None,
                    })
                    .unwrap();
                assert!(title.visual_bounding_rect().right() < change.left());
                assert!(title.galley.elided);
            }
        }
        tx.send(JobMessage::Failed(anyhow::anyhow!("虚构稿测试中断")))
            .unwrap();
        w.frame(vec![]);
        w.frame(vec![]);
        w.label("无法开始核查");
        w.label("重试核查");
        assert!(!disabled(&w, "重试核查"));
        assert!(!disabled(&w, "更换文稿…"));
    }
    assert_eq!(crate::job::version(&path).unwrap(), version);
}
