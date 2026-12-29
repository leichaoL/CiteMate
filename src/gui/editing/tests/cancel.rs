//! 在预检结果到达的同一帧取消，覆盖键盘和按下、松开鼠标两个时刻。
use super::*;
use egui::{Event, Key, Modifiers, PointerButton, RawInput};

fn race(escape: bool, ready_on_press: bool) {
    let doc = Arc::new(mixed_batch());
    let before = fs::read(&doc.input).unwrap();
    let target = copy_path(&doc.input);
    let prepared = || Preview::batch(target.clone(), TargetMode::Copy, &doc);
    let (tx, rx) = std::sync::mpsc::channel();
    let mut session = Session {
        preparing: Some(rx),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let mut frame = |events| {
        let input = RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1080., 840.),
            )),
            ..Default::default()
        };
        test_frame::pass(ctx.clone(), input, |ctx| session.show_preview(ctx, &doc))
    };
    frame(vec![]);
    let shown = frame(vec![]);
    if escape {
        tx.send(prepared()).unwrap();
        frame(vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
    } else {
        let pos = shown
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text == "取消" => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap();
        frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            if pressed == ready_on_press {
                tx.send(prepared()).unwrap();
            }
            frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
    }
    frame(vec![]);
    assert!(!session.modal(), "取消后仍然进入了替换确认框");
    assert!(!session.busy() && session.notice.is_none());
    assert!(!target.exists());
    assert_eq!(fs::read(&doc.input).unwrap(), before);
}

#[test]
fn escape_and_ready_in_the_same_frame() {
    race(true, false)
}

#[test]
fn pointer_press_and_ready_in_the_same_frame() {
    race(false, true)
}

#[test]
fn pointer_release_and_ready_in_the_same_frame() {
    race(false, false)
}

#[test]
fn changing_document_discards_the_old_preview_receiver() {
    let doc = mixed_batch();
    let old_target = copy_path(&doc.input);
    let (tx, rx) = std::sync::mpsc::channel();
    let mut app = ReferenceCheckerApp {
        session: DocumentSession {
            path: doc.input.display().to_string(),
            ..Default::default()
        },
        ..Default::default()
    };
    app.edits.preparing = Some(rx);
    let other = mixed_batch();
    app.set_document_path(other.input.clone());
    assert!(!app.edits.modal());
    assert!(tx
        .send(Preview::batch(old_target.clone(), TargetMode::Copy, &doc))
        .is_err());
    assert_eq!(
        app.edits.target(&other.input, TargetMode::Original),
        other.input
    );
    assert!(!old_target.exists());
}
