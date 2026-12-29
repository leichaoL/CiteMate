//! 仅在本机按需运行。每个目标用独立目录里的新建虚构稿，保存前检查 Word 实例。
use super::*;
use editing::TargetMode::{Copy, Original};
use std::fs;
use std::io::{Cursor, Read};

#[test]
#[ignore = "用新建虚构稿走正式保存入口，会检查已运行的 Word 实例"]
fn reviewed_batch_saves_only_six_seven_eight_and_undo_rechecks_both_targets() {
    for mode in [Copy, Original] {
        exercise(mode);
    }
}

fn xml(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut text = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn details(w: &mut Window, target: &Path, previous: &[u8]) {
    w.click("查看明细");
    w.frame(vec![]);
    w.label(&format!("目标文件（已写入）　{}", target.display()));
    let path = w.output.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) => t.galley.job.text.strip_prefix("修改前备份　"),
        _ => None,
    });
    if w.app.target_mode == Original {
        let backup = Path::new(path.unwrap());
        assert_eq!(backup.parent(), target.parent());
        assert_ne!(backup, target);
        w.label(&format!("修改前备份　{}", backup.display()));
        assert_eq!(fs::read(backup).unwrap(), previous);
    } else {
        assert!(path.is_none());
    }
}

fn exercise(mode: editing::TargetMode) {
    let doc = selection_document();
    let before = fs::read(&doc.input).unwrap();
    let (target, confirm) = match mode {
        Copy => (
            doc.input.with_file_name("虚构稿-修订副本.docx"),
            "确认替换 3 处",
        ),
        Original => (doc.input.clone(), "确认修改原稿 3 处"),
    };
    let mut w = Window::results(&doc, egui::vec2(1080., 840.), Theme::Light, 16);
    w.app.target_mode = mode;
    w.ctx.enable_accesskit();
    w.click("批量替换");
    w.frame(vec![]);
    w.label(&format!("{}　{}", mode.label(), target.display()));
    choose_three(&mut w);
    w.click("正文引文");
    check_confirmation(&w, 3, false);
    original_only(&w);
    w.click("返回全部核对");
    check_confirmation(&w, 3, true);
    w.click(confirm);
    confirmation::finish_edit(&mut w);
    w.finish_pending();
    let revised = &w.app.session.result.as_ref().unwrap().document;
    assert_eq!(revised.input, target);
    assert_eq!(revised.result.stats().matched, 7);
    assert_eq!(
        revised.result.bibliography[3].raw,
        doc.result.bibliography[3].raw
    );
    assert!(revised.result.bibliography[3]
        .raw
        .contains("10.1234/sample"));
    assert!(!revised.result.bibliography[2].raw.contains("10.1234/test"));

    // 三条文末各占独立段落。与对相同位置逐条执行的 XML 对照，包含字形样式。
    let mut single = before.clone();
    for record in &doc.result.bibliography[..3] {
        let edit = citemate::Replacement::reference(&doc.result, record).unwrap();
        let result = citemate::replace_docx(&single, doc.options.revision_view, &[edit]).unwrap();
        assert_eq!(result.outcomes, [Ok(())]);
        single = result.bytes;
    }
    let written = fs::read(&target).unwrap();
    assert_eq!(xml(&written), xml(&single));
    w.label("已替换 3 处　跳过 6 处　失败 0 处");
    details(&mut w, &target, &before);
    // 原稿模式多一行备份路径。滚动核实九条编号、状态和每条文字都能完整读到。
    let mut seen = [false; 9];
    for _ in 0..4 {
        for shape in &w.output.shapes {
            let egui::Shape::Text(t) = &shape.shape else {
                continue;
            };
            if !shape.clip_rect.contains_rect(t.visual_bounding_rect()) || t.galley.elided {
                continue;
            }
            let line = &t.galley.job.text;
            for (i, visible) in seen.iter_mut().enumerate() {
                let n = i + 1;
                if line.starts_with(&format!("第 {n} 处　")) {
                    assert_eq!(line.contains(" → "), (6..=8).contains(&n), "{line}");
                    *visible = true;
                }
            }
        }
        if seen.iter().all(|v| *v) {
            break;
        }
        w.wheel(egui::vec2(0., -160.));
    }
    assert_eq!(seen, [true; 9]);
    w.click("关闭");
    w.click("撤销上次替换");
    w.frame(vec![]);
    if mode == Original {
        w.label("将修改原稿，并保留撤销前的备份。");
    }
    w.click("确认撤销");
    confirmation::finish_edit(&mut w);
    w.finish_pending();
    w.label("已撤销上次替换。");
    let current = &w.app.session.result.as_ref().unwrap().document;
    assert_eq!(current.input, target);
    assert_eq!(current.result.rows.len(), doc.result.rows.len());
    assert_eq!(current.version, crate::job::version(&target).unwrap());
    assert_eq!(fs::read(&target).unwrap(), before);
    details(&mut w, &target, &written);
    let count = fs::read_dir(target.parent().unwrap()).unwrap().count();
    if mode == Copy {
        assert_eq!(count, 2);
        assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
    } else {
        assert_eq!(count, 3);
    }
    println!("已核实第 6、7、8 处及撤销复查 {}", target.display());
}
