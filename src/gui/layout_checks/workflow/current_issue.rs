//! 用实际窗口帧和内存事件核对筛选后的提示、原句与定位菜单。
use super::*;

fn source_text(w: &mut Window, button: &str, expected: &str) {
    for (name, key) in [
        (button, egui::PointerButton::Secondary),
        ("复制原文", egui::PointerButton::Primary),
    ] {
        let pos = w.label(name).center();
        for pressed in [true, false] {
            w.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: key,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
        if key == egui::PointerButton::Secondary {
            w.frame(vec![]);
            w.frame(vec![]);
        }
    }
    assert!(
        matches!(w.output.platform_output.commands.as_slice(),
        [egui::OutputCommand::CopyText(s)] if s==expected),
        "{:?}",
        w.output.platform_output.commands
    );
    w.frame(vec![]);
}

#[test]
fn filtered_member_controls_the_prompt_and_both_word_targets() {
    let input = test_frame::manuscript(concat!(
        "<w:p><w:r><w:t>先看（林远，2019）。</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>林远（2019）另有说明。</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>参考文献</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>林远，2020，《海岸》。</w:t></w:r></w:p>"
    ));
    let mut w = Window::setup(egui::vec2(1080., 840.), Theme::Light, 16);
    w.frame(vec![]);
    w.drop_manuscript(&input);
    w.click("开始核查");
    let doc = w.checked_document();
    assert_eq!(doc.result.stats().matched, 0);
    w.label("正文写 2019，候选写 2020。请核对所引版本。");
    assert!(w.label("先看（林远，2019）。").top() < w.label("林远（2019）另有说明。").top());
    w.key(Modifiers::CTRL, Key::F);
    w.frame(vec![Event::Text("段落 2".into())]);
    w.frame(vec![]);
    let second = w.label("林远（2019）另有说明。");
    assert!(second.top() < w.label("先看（林远，2019）。").top());
    source_text(&mut w, "定位到 Word", "林远（2019）");
    source_text(&mut w, "定位文献", "林远,2020,《海岸》。");
    w.click("原文旁注");
    assert!(w.label("林远（2019）另有说明。").top() < w.label("先看（林远，2019）。").top());
    w.click("问题清单");
    w.key(Modifiers::CTRL, Key::F);
    w.key(Modifiers::COMMAND, Key::A);
    w.frame(vec![Event::Text("段落 4".into())]);
    w.frame(vec![]);
    assert_eq!(w.app.desk.query, "段落 4");
    w.label("这条文献仍是候选，请和同组引文核对出处。");
    source_text(&mut w, "定位到 Word", "林远,2020,《海岸》。");
    source_text(&mut w, "定位引文", "林远，2019");
    w.key(Modifiers::CTRL, Key::F);
    w.key(Modifiers::COMMAND, Key::A);
    w.key(Modifiers::NONE, Key::Backspace);
    w.frame(vec![]);
    assert!(w.app.desk.query.is_empty());
    source_text(&mut w, "定位到 Word", "林远，2019");
    assert_eq!(crate::job::version(&input).unwrap(), doc.version);
    assert_eq!(doc.result.stats().cited, 0);
}
