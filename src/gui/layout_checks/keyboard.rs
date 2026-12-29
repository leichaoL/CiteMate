//! 用实际输入事件验证搜索、复核和对话框各自接收的按键。
use super::*;

fn key(key: Key, modifiers: Modifiers, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    }
}

fn verify_opening(held: bool) {
    let doc = replacement_fixture();
    let mut w = Window::results(&doc, egui::vec2(1080., 840.), Theme::Light, 16);
    let enter = || key(Key::Enter, Modifiers::NONE, true);
    let count = || {
        std::fs::read_dir(doc.input.parent().unwrap())
            .unwrap()
            .count()
    };
    assert_eq!(count(), 1);
    if held {
        w.frame(vec![enter()]);
        w.key(Modifiers::CTRL, Key::S);
        w.frame(vec![enter()]);
    } else {
        w.frame(vec![
            key(Key::S, Modifiers::CTRL, true),
            key(Key::S, Modifiers::CTRL, false),
            enter(),
        ]);
    }
    w.finish_pending();
    assert_eq!(count(), 1, "导出框刚开启或回车仍按住时发生了写入");
    assert!(w.app.export.is_open());
    w.label("导出核查结果");
    w.label("导出");
    w.frame(vec![key(Key::Enter, Modifiers::NONE, false)]);
    w.frame(vec![enter()]);
    w.finish_pending();
    w.label("导出完成");
    assert_eq!(count(), 2);
    w.frame(vec![enter()]);
    assert!(w.app.export.is_open(), "长按回车关闭了刚完成的提示");
    w.frame(vec![key(Key::Enter, Modifiers::NONE, false)]);
    w.key(Modifiers::NONE, Key::Enter);
    assert!(!w.app.export.is_open());
    assert_eq!(count(), 2);
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
}

#[test]
fn export_does_not_treat_the_opening_enter_as_confirmation() {
    verify_opening(false)
}

#[test]
fn export_does_not_treat_held_enter_as_confirmation() {
    verify_opening(true)
}

fn composition(text: &str) -> Event {
    Event::Ime(egui::ImeEvent::Preedit {
        text: text.into(),
        active_range_chars: None,
    })
}

fn cancel_over_selection(w: &mut Window, original: &str) {
    w.frame(vec![composition("z")]);
    w.frame(vec![composition("zhong")]);
    w.label("zhong");
    w.frame(vec![
        key(Key::Escape, Modifiers::NONE, true),
        composition(""),
    ]);
    w.frame(vec![key(Key::Escape, Modifiers::NONE, false)]);
    assert!(w.ctx.text_edit_focused());
    w.label(original);
}

#[test]
fn cancelling_preedit_restores_both_headings_and_their_selection() {
    for mode in [Theme::Light, Theme::Dark] {
        let mut w = Window::setup(egui::vec2(920., 700.), mode, 18);
        w.ctx.enable_accesskit();
        w.frame(vec![]);
        w.click("更多");
        w.click("核查选项");
        w.frame(vec![]);
        if mode == Theme::Light {
            w.click("作者-年份 / 数字（自动）");
            w.click("数字编号制");
        }
        for (name, pinyin, text, replacement) in [
            ("参考文献标题", "can'kao", "参考", "参考书目"),
            ("结束标题", "fu'lu", "附录", "附表"),
        ] {
            w.click_at(w.control(egui::Role::TextInput, name).center());
            w.frame(vec![composition(pinyin)]);
            w.frame(vec![Event::Ime(egui::ImeEvent::Commit(text.into()))]);
            w.frame(vec![]);
            w.label(text);
            w.key(Modifiers::COMMAND, Key::A);
            cancel_over_selection(&mut w, text);
            w.frame(vec![composition(pinyin)]);
            w.frame(vec![
                composition(""),
                Event::Ime(egui::ImeEvent::Commit(replacement.into())),
                key(Key::Enter, Modifiers::NONE, true),
            ]);
            w.frame(vec![key(Key::Enter, Modifiers::NONE, false)]);
            w.label(replacement);
            assert!(w.app.settings_open);
        }
        w.key(Modifiers::COMMAND, Key::A);
        w.frame(vec![composition("wei")]);
        w.click_at(w.control(egui::Role::TextInput, "参考文献标题").center());
        w.click("完成");
        assert_eq!(w.app.form.reference_heading, "参考书目");
        assert_eq!(w.app.form.reference_end_heading, "附表");
        w.click("更多");
        w.click("核查选项");
        w.frame(vec![]);
        w.label("参考书目");
        w.label("附表");
    }
}

#[cfg(windows)]
#[test]
fn cancelling_preedit_restores_a_style_key_without_starting_a_query() {
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Dark, 16);
    w.ctx.enable_accesskit();
    w.app.updates.check_style(None, "zh:管理世界");
    w.frame(vec![]);
    w.frame(vec![]);
    w.click_at(w.control(egui::Role::TextInput, "样式键").center());
    w.key(Modifiers::COMMAND, Key::A);
    cancel_over_selection(&mut w, "zh:管理世界");
    w.control(egui::Role::Button, "检查此样式更新");
}

#[test]
fn cancelled_heading_preedit_preserves_the_partial_selection_for_undo() {
    let mut w = Window::setup(egui::vec2(1080., 840.), Theme::Light, 14);
    w.app.form.reference_heading = "甲参考乙".into();
    w.ctx.enable_accesskit();
    w.frame(vec![]);
    w.click("更多");
    w.click("核查选项");
    w.frame(vec![]);
    w.click_at(w.control(egui::Role::TextInput, "参考文献标题").center());
    w.key(Modifiers::NONE, Key::End);
    w.key(Modifiers::NONE, Key::ArrowLeft);
    w.key(Modifiers::SHIFT, Key::ArrowLeft);
    w.key(Modifiers::SHIFT, Key::ArrowLeft);
    w.frame(vec![composition("wen")]);
    w.label("甲wen乙");
    w.frame(vec![composition("")]);
    w.label("甲参考乙");
    w.frame(vec![
        composition("z"),
        key(Key::Escape, Modifiers::NONE, true),
        composition(""),
    ]);
    w.frame(vec![key(Key::Escape, Modifiers::NONE, false)]);
    assert_eq!(w.app.form.reference_heading, "甲参考乙");
    assert!(w.ctx.text_edit_focused());
    w.frame(vec![
        composition("wen"),
        composition(""),
        Event::Ime(egui::ImeEvent::Commit("文献".into())),
    ]);
    assert_eq!(w.app.form.reference_heading, "甲文献乙");
    w.key(Modifiers::COMMAND, Key::Z);
    assert_eq!(w.app.form.reference_heading, "甲参考乙");
}

#[test]
fn cancelling_composition_does_not_leave_the_current_review_position() {
    use super::return_path::{counter, review_window};
    let mut w = review_window();
    let position = counter(&w);
    assert!(position.0 > 1);
    let doc = w.app.session.result.as_ref().unwrap().document.clone();
    w.key(Modifiers::CTRL, Key::F);
    assert!(w.ctx.text_edit_focused());
    w.key(Modifiers::NONE, Key::End);
    w.frame(vec![composition("baoliu")]);
    w.label("2018baoliu");
    assert_eq!(w.app.desk.query, "2018");
    assert_eq!(counter(&w), position);
    for (modifiers, k) in [
        (Modifiers::NONE, Key::ArrowDown),
        (Modifiers::NONE, Key::Space),
        (Modifiers::NONE, Key::Tab),
        (Modifiers::CTRL, Key::S),
        (Modifiers::NONE, Key::F5),
    ] {
        w.key(modifiers, k);
        assert!(w.ctx.text_edit_focused() && w.app.desk.open);
        assert!(!w.app.checking() && !w.app.export.is_open());
    }
    w.frame(vec![
        key(Key::Escape, Modifiers::NONE, true),
        composition(""),
    ]);
    w.frame(vec![key(Key::Escape, Modifiers::NONE, false)]);
    assert!(w.ctx.text_edit_focused() && w.app.desk.open);
    assert_eq!(w.app.desk.query, "2018");
    assert_eq!(counter(&w), position);
    w.key(Modifiers::NONE, Key::Escape);
    assert!(!w.ctx.text_edit_focused() && w.app.desk.open);
    assert_eq!(counter(&w), position);
    assert!(Arc::ptr_eq(
        &doc,
        &w.app.session.result.as_ref().unwrap().document
    ));
    assert_eq!(
        std::fs::read_dir(doc.input.parent().unwrap())
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn search_commit_tab_and_shift_tab_keep_keyboard_actions_inside_the_search() {
    let doc = replacement_fixture();
    let mut w = Window::results(&doc, egui::vec2(920., 700.), Theme::Dark, 18);
    w.app.show_audit(DetailFilter::All, String::new());
    w.frame(vec![]);
    w.key(Modifiers::CTRL, Key::F);
    let search = egui::Id::unique("audit_search");
    assert!(w.ctx.memory(|m| m.has_focus(search)));
    w.frame(vec![composition("linyuan")]);
    w.frame(vec![
        Event::Ime(egui::ImeEvent::Commit("林远".into())),
        key(Key::Enter, Modifiers::NONE, true),
    ]);
    w.frame(vec![key(Key::Enter, Modifiers::NONE, false)]);
    assert!(w.ctx.text_edit_focused());
    assert_eq!(w.app.desk.query, "林远");
    w.key(Modifiers::NONE, Key::Tab);
    assert!(w.ctx.memory(|m| m.has_focus(search.with("clear"))));
    w.key(Modifiers::SHIFT, Key::Tab);
    assert!(w.ctx.memory(|m| m.has_focus(search)));
    w.key(Modifiers::NONE, Key::End);
    w.key(Modifiers::NONE, Key::Backspace);
    assert_eq!(w.app.desk.query, "林");
    w.key(Modifiers::NONE, Key::Tab);
    assert!(w.ctx.memory(|m| m.has_focus(search.with("clear"))));
    w.key(Modifiers::NONE, Key::Enter);
    assert!(w.ctx.text_edit_focused());
    assert!(w.app.desk.query.is_empty());
    assert_eq!(
        w.app
            .session
            .result
            .as_ref()
            .unwrap()
            .cache
            .visible_indices
            .len(),
        doc.result.rows.len()
    );
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
}

#[test]
fn preedit_over_selection_preserves_search_until_the_word_is_committed() {
    use super::return_path::{counter, review_window};
    let mut w = review_window();
    let position = counter(&w);
    w.key(Modifiers::CTRL, Key::F);
    // 让原关键词超过 egui 合并连续键入的 1 秒窗口。
    w.ctx.input_mut(|i| i.time += 2.);
    w.frame(vec![]);
    w.key(Modifiers::COMMAND, Key::A);
    for text in ["z", "zhou", "zhouning"] {
        w.frame(vec![composition(text)]);
        w.label(text);
        assert_eq!(w.app.desk.query, "2018");
        assert_eq!(counter(&w), position);
    }
    w.frame(vec![
        composition("zh"),
        composition(""),
        Event::Ime(egui::ImeEvent::Commit(String::new())),
    ]);
    assert_eq!(w.app.desk.query, "2018");
    assert!(w.ctx.text_edit_focused());
    assert_eq!(counter(&w), position);
    w.frame(vec![composition("zhou")]);
    w.frame(vec![
        composition(""),
        Event::Ime(egui::ImeEvent::Commit("周宁".into())),
    ]);
    w.frame(vec![]);
    assert_eq!(w.app.desk.query, "周宁");
    let mut direct = review_window();
    direct.key(Modifiers::CTRL, Key::F);
    direct.key(Modifiers::COMMAND, Key::A);
    direct.frame(vec![Event::Text("周宁".into())]);
    direct.frame(vec![]);
    assert_ne!(counter(&w), position);
    assert_eq!(counter(&w), counter(&direct));
    w.key(Modifiers::COMMAND, Key::Z);
    assert_eq!(w.app.desk.query, "2018");
}

#[test]
fn consecutive_words_keep_each_committed_character_while_the_next_is_composed() {
    let mut w = super::return_path::review_window();
    w.key(Modifiers::CTRL, Key::F);
    w.key(Modifiers::COMMAND, Key::A);
    w.frame(vec![composition("zhou")]);
    w.frame(vec![
        composition(""),
        Event::Ime(egui::ImeEvent::Commit("周".into())),
        composition("ni"),
    ]);
    w.label("周ni");
    assert_eq!(w.app.desk.query, "周");
    w.frame(vec![composition("ning")]);
    w.label("周ning");
    w.frame(vec![Event::Ime(egui::ImeEvent::Commit("宁".into()))]);
    assert_eq!(w.app.desk.query, "周宁");
    w.key(Modifiers::NONE, Key::Home);
    w.frame(vec![Event::Text("甲".into()), composition("yi")]);
    w.label("甲yi周宁");
    assert_eq!(w.app.desk.query, "甲周宁");
    w.frame(vec![composition("")]);
    assert_eq!(w.app.desk.query, "甲周宁");
}

#[test]
fn leaving_search_during_composition_keeps_the_committed_word() {
    use super::return_path::{counter, review_window};
    let mut w = review_window();
    let before = counter(&w);
    w.key(Modifiers::CTRL, Key::F);
    w.key(Modifiers::NONE, Key::End);
    w.frame(vec![composition("cai")]);
    w.frame(vec![composition("caiyong"), Event::WindowFocused(false)]);
    w.frame(vec![Event::WindowFocused(true)]);
    assert_eq!(w.app.desk.query, "2018");
    w.label("2018");
    assert_eq!(counter(&w), before);
    w.key(Modifiers::CTRL, Key::F);
    w.key(Modifiers::NONE, Key::End);
    w.frame(vec![composition("ba")]);
    w.frame(vec![Event::Ime(egui::ImeEvent::Commit("八".into()))]);
    assert_eq!(w.app.desk.query, "2018八");
}

fn held(w: &mut Window, key_code: Key, mods: Modifiers) {
    w.frame(vec![key(key_code, mods, true)]);
    w.frame(vec![]);
}

fn release(w: &mut Window, key_code: Key, mods: Modifiers) {
    w.frame(vec![key(key_code, mods, false)]);
}

#[test]
fn opening_export_and_pressing_enter_together_keeps_the_search_position() {
    let mut w = super::return_path::review_window();
    w.ctx.enable_accesskit();
    w.click("全文查漏");
    w.key(Modifiers::CTRL, Key::F);
    w.frame(vec![Event::Text("2018".into())]);
    w.label("1/3");
    assert!(w.ctx.text_edit_focused());
    w.frame(vec![
        selection::request(&w, "导出…"),
        key(Key::Enter, Modifiers::NONE, true),
    ]);
    release(&mut w, Key::Enter, Modifiers::NONE);
    assert!(w.app.export.is_open() && !w.app.export.running());
    w.label("导出核查结果");
    w.label("1/3");
}

#[test]
fn full_text_enter_waits_for_ime_and_key_release_at_repeated_matches() {
    let mut w = super::return_path::review_window();
    w.click("全文查漏");
    w.key(Modifiers::CTRL, Key::F);
    w.key(Modifiers::COMMAND, Key::A);
    w.frame(vec![composition("er")]);
    w.frame(vec![
        composition(""),
        Event::Ime(egui::ImeEvent::Commit("2018".into())),
        key(Key::Enter, Modifiers::NONE, true),
    ]);
    release(&mut w, Key::Enter, Modifiers::NONE);
    w.label("1/3");
    held(&mut w, Key::Enter, Modifiers::NONE);
    held(&mut w, Key::Enter, Modifiers::NONE);
    release(&mut w, Key::Enter, Modifiers::NONE);
    w.label("2/3");
    w.key(Modifiers::SHIFT, Key::Enter);
    w.label("1/3");
    w.key(Modifiers::COMMAND, Key::A);
    w.frame(vec![Event::Text("周宁".into())]);
    w.key(Modifiers::SHIFT, Key::Enter);
    w.label("1/1");
    assert!(w.ctx.text_edit_focused());
}

#[test]
fn holding_space_marks_one_group_and_holding_ctrl_z_undoes_one_action() {
    use super::return_path::{counter, review_window};
    let mut w = review_window();
    let before = counter(&w);
    held(&mut w, Key::Space, Modifiers::NONE);
    let marked = counter(&w);
    assert_eq!(marked.1, before.1 - 1);
    held(&mut w, Key::Space, Modifiers::NONE);
    assert_eq!(counter(&w), marked, "空格仍按住时标记了另一组");
    release(&mut w, Key::Space, Modifiers::NONE);
    w.key(Modifiers::NONE, Key::Space);
    assert_eq!(counter(&w).1, 1);
    held(&mut w, Key::Z, Modifiers::CTRL);
    assert_eq!(counter(&w), marked);
    held(&mut w, Key::Z, Modifiers::CTRL);
    assert_eq!(counter(&w), marked, "长按撤销跨过了一次人工复核");
    release(&mut w, Key::Z, Modifiers::CTRL);
    w.key(Modifiers::CTRL, Key::Z);
    assert_eq!(counter(&w), before);
}

#[test]
fn holding_arrows_or_backspace_can_still_navigate_and_edit() {
    use super::return_path::{counter, review_window};
    let mut w = review_window();
    w.key(Modifiers::NONE, Key::ArrowUp);
    assert_eq!(counter(&w), (1, 3));
    for n in [2, 3] {
        held(&mut w, Key::ArrowDown, Modifiers::NONE);
        assert_eq!(counter(&w), (n, 3));
    }
    release(&mut w, Key::ArrowDown, Modifiers::NONE);
    w.key(Modifiers::CTRL, Key::F);
    w.key(Modifiers::NONE, Key::End);
    for expected in ["201", "20"] {
        held(&mut w, Key::Backspace, Modifiers::NONE);
        assert_eq!(w.app.desk.query, expected);
    }
    release(&mut w, Key::Backspace, Modifiers::NONE);
}

fn finish_check(w: &mut Window) -> Arc<CheckedDocument> {
    w.finish_pending();
    assert!(
        w.app.session.error_message.is_none(),
        "{:?}",
        w.app.session.error_message
    );
    w.app.session.result.as_ref().unwrap().document.clone()
}

#[test]
fn holding_recheck_does_not_launch_a_second_check_until_keyup() {
    for (k, mods) in [(Key::F5, Modifiers::NONE), (Key::Enter, Modifiers::CTRL)] {
        let mut w = super::return_path::review_window();
        let initial = w.app.session.result.as_ref().unwrap().document.clone();
        held(&mut w, k, mods);
        let checked = finish_check(&mut w);
        assert!(!Arc::ptr_eq(&initial, &checked));
        held(&mut w, k, mods);
        assert!(
            Arc::ptr_eq(&checked, &finish_check(&mut w)),
            "长按 {k:?} 触发了二次核查"
        );
        release(&mut w, k, mods);
        w.key(mods, k);
        assert!(!Arc::ptr_eq(&checked, &finish_check(&mut w)));
        assert_eq!(
            crate::job::version(&initial.input).unwrap(),
            initial.version
        );
    }
}

#[test]
fn holding_escape_stops_after_leaving_the_search_field() {
    let mut w = super::return_path::review_window();
    w.key(Modifiers::CTRL, Key::F);
    held(&mut w, Key::Escape, Modifiers::NONE);
    assert!(!w.ctx.text_edit_focused() && w.app.desk.open);
    held(&mut w, Key::Escape, Modifiers::NONE);
    assert!(w.app.desk.open);
    release(&mut w, Key::Escape, Modifiers::NONE);
    w.key(Modifiers::NONE, Key::Escape);
    assert!(!w.app.desk.open);
    assert!(w.app.session.screen == AppScreen::Results);
}

#[test]
fn holding_export_after_cancelling_waits_for_a_new_press() {
    let mut w = super::return_path::review_window();
    let doc = w.app.session.result.as_ref().unwrap().document.clone();
    held(&mut w, Key::S, Modifiers::CTRL);
    assert!(w.app.export.is_open());
    w.key(Modifiers::NONE, Key::Escape);
    assert!(!w.app.export.is_open());
    held(&mut w, Key::S, Modifiers::CTRL);
    assert!(!w.app.export.is_open());
    release(&mut w, Key::S, Modifiers::CTRL);
    w.key(Modifiers::CTRL, Key::S);
    w.label("导出核查结果");
    w.key(Modifiers::NONE, Key::Escape);
    assert!(!w.app.export.is_open());
    assert_eq!(
        std::fs::read_dir(doc.input.parent().unwrap())
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn losing_window_focus_ends_a_held_command_even_without_keyup() {
    use super::return_path::{counter, review_window};
    let mut w = review_window();
    held(&mut w, Key::Space, Modifiers::NONE);
    assert_eq!(counter(&w).1, 2);
    w.frame(vec![Event::WindowFocused(false)]);
    w.frame(vec![Event::WindowFocused(true)]);
    w.key(Modifiers::NONE, Key::Space);
    assert_eq!(counter(&w).1, 1);
}
