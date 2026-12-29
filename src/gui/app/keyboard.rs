//! 在 egui 处理焦点前，将选词按键和编辑器内的 Esc 留给当前输入框。
use super::*;
use egui::{Event, ImeEvent, Key};

// raw_input_hook 先于 egui 标记按键重复。输入法和搜索框会吃掉第一次按下，
// 因此在分发按键前跟踪松开事件，避免长按越过当前操作。
fn command_keys(ctx: &egui::Context, input: &mut egui::RawInput) {
    let editing = ctx.text_edit_focused();
    ctx.data_mut(|data| {
        let held = data.get_temp_mut_or_default::<std::collections::HashSet<Key>>(
            egui::Id::unique("held_commands"),
        );
        input.events.retain(|event| match event {
            Event::WindowFocused(false) => {
                held.clear();
                true
            }
            Event::Key {
                key,
                pressed: false,
                ..
            } => {
                held.remove(key);
                true
            }
            Event::Key {
                key,
                modifiers,
                pressed: true,
                ..
            } => {
                let first = held.insert(*key);
                let command = matches!(key, Key::Enter | Key::Escape | Key::F1 | Key::F5)
                    || !editing
                        && (*key == Key::Space
                            || modifiers.ctrl && matches!(key, Key::S | Key::O | Key::Z | Key::F));
                first || !command
            }
            _ => true,
        });
    });
}

pub(super) fn editor_keys(ctx: &egui::Context, input: &mut egui::RawInput) {
    if input.events.is_empty() {
        return;
    }
    command_keys(ctx, input);
    let composition = widgets::ime_owner();
    if !ctx.text_edit_focused() {
        ctx.data_mut(|data| data.remove::<egui::Id>(composition));
        return;
    }
    let field = ctx.memory(|m| m.focused()).unwrap();
    let mut composing = ctx.data(|d| d.get_temp::<egui::Id>(composition)) == Some(field);
    let mut ime_frame = composing;
    // Windows 可将选词键与最终文字分帧送达，提交帧也属于输入法。
    for event in &input.events {
        match event {
            Event::Ime(ImeEvent::Preedit { text, .. }) => {
                composing = !text.is_empty();
                ime_frame = true;
            }
            Event::Ime(ImeEvent::Commit(_)) => {
                composing = false;
                ime_frame = true;
            }
            Event::WindowFocused(false) => composing = false,
            _ => {}
        }
    }
    ctx.data_mut(|d| {
        if composing {
            d.insert_temp(composition, field);
        } else {
            d.remove::<egui::Id>(composition);
        }
    });
    if ime_frame {
        input.events.retain(|event| {
            // 一帧内可能同时开始并结束选词。只将上屏文字交给原值，避免中间拼音删掉选区。
            if matches!(event, Event::Ime(ImeEvent::Preedit { .. })) {
                return composing;
            }
            !matches!(
                event,
                Event::Key {
                    key: Key::Escape
                        | Key::Enter
                        | Key::Tab
                        | Key::Space
                        | Key::ArrowUp
                        | Key::ArrowDown
                        | Key::ArrowLeft
                        | Key::ArrowRight,
                    pressed: true,
                    ..
                }
            )
        });
    } else if !egui::Popup::is_any_open(ctx) && ctx.memory(|m| m.top_modal_layer().is_none()) {
        // egui 在 begin_pass 内先释放焦点，同一按键不能再退出复核或应用设置。
        input.events.retain(|event| {
            if matches!(event, Event::Key {key: Key::Escape, pressed: true, modifiers, ..} if !modifiers.any()) {
                ctx.memory_mut(|m| m.surrender_focus(field));
                false
            } else {
                true
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Id, Modifiers};

    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn preedit(text: &str) -> Event {
        Event::Ime(ImeEvent::Preedit {
            text: text.into(),
            active_range_chars: None,
        })
    }

    fn frame(
        ctx: &Context,
        app: &mut ReferenceCheckerApp,
        events: Vec<Event>,
        mut draw: impl FnMut(&mut ReferenceCheckerApp, &mut egui::Ui),
    ) {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(920., 700.),
            )),
            events,
            ..Default::default()
        };
        // 本组每个按键表示一次点按。跨帧长按由 layout_checks::keyboard 单独重放。
        for event in input.events.clone() {
            if let Event::Key { key, modifiers, .. } = event {
                input.events.push(Event::Key {
                    key,
                    modifiers,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                });
            }
        }
        editor_keys(ctx, &mut input);
        let _ = crate::gui::test_frame::ui(ctx.clone(), input, |ui| {
            app.shortcuts(ui.ctx());
            draw(app, ui);
        });
    }

    #[test]
    fn editing_keeps_shortcuts_local_and_escape_leaves_only_the_field() {
        let ctx = Context::default();
        let id = Id::unique("audit_search");
        let doc = CheckedDocument {
            input: "测试.docx".into(),
            result: crate::gui::tests::test_result_with_rows(vec![]),
            options: Default::default(),
            version: crate::job::DocumentVersion::FIXTURE,
        };
        let mut app = ReferenceCheckerApp {
            session: DocumentSession {
                screen: AppScreen::Results,
                result: Some(ResultPage::new(Arc::new(doc))),
                ..Default::default()
            },
            ..Default::default()
        };
        app.desk.open = true;
        let draw = |app: &mut ReferenceCheckerApp, ui: &mut egui::Ui| {
            ui.add(widgets::search_input(&mut app.desk.query, "检索", id));
        };
        ctx.memory_mut(|m| m.request_focus(id));
        frame(&ctx, &mut app, vec![], draw);
        for event in [
            key(Key::F1, Modifiers::NONE),
            key(Key::F5, Modifiers::NONE),
            key(Key::Enter, Modifiers::CTRL),
            key(Key::S, Modifiers::CTRL),
        ] {
            frame(&ctx, &mut app, vec![event], draw);
            assert!(ctx.text_edit_focused() && !app.checking() && !app.show_help);
            assert!(!app.export.is_open() && app.session.result.is_some());
        }
        frame(&ctx, &mut app, vec![Event::Text("张三".into())], draw);
        frame(
            &ctx,
            &mut app,
            vec![key(Key::Escape, Modifiers::NONE)],
            draw,
        );
        assert!(!ctx.text_edit_focused() && app.desk.open);
        assert_eq!(app.desk.query, "张三");
        frame(&ctx, &mut app, vec![key(Key::S, Modifiers::CTRL)], draw);
        assert!(app.export.is_open());
        frame(&ctx, &mut app, vec![key(Key::F1, Modifiers::NONE)], draw);
        assert!(!app.show_help);
    }

    #[test]
    fn tab_moves_between_search_and_clear_and_enter_returns_to_search() {
        let ctx = Context::default();
        let mut app = ReferenceCheckerApp::default();
        app.desk.query = "示例".into();
        let id = Id::unique("tab_search");
        let draw = |app: &mut ReferenceCheckerApp, ui: &mut egui::Ui| {
            ui.add(widgets::search_input(&mut app.desk.query, "检索", id));
        };
        ctx.memory_mut(|m| m.request_focus(id));
        frame(&ctx, &mut app, vec![], draw);
        frame(&ctx, &mut app, vec![key(Key::Tab, Modifiers::NONE)], draw);
        assert!(ctx.memory(|m| m.has_focus(id.with("clear"))));
        frame(&ctx, &mut app, vec![key(Key::Tab, Modifiers::SHIFT)], draw);
        frame(&ctx, &mut app, vec![], draw);
        assert!(ctx.memory(|m| m.has_focus(id)));
        frame(&ctx, &mut app, vec![key(Key::Tab, Modifiers::NONE)], draw);
        frame(&ctx, &mut app, vec![key(Key::Enter, Modifiers::NONE)], draw);
        assert!(app.desk.query.is_empty() && ctx.memory(|m| m.has_focus(id)));
    }

    #[test]
    fn ime_choice_does_not_confirm_or_dismiss_the_journal_picker() {
        let ctx = Context::default();
        ctx.set_fonts(theme::configure_fonts(&ctx));
        let mut app = ReferenceCheckerApp {
            style_picker: Some(StylePicker::new(None, &[])),
            ..Default::default()
        };
        let draw = |app: &mut ReferenceCheckerApp, ui: &mut egui::Ui| app.draw_library(ui.ctx());
        frame(&ctx, &mut app, vec![], draw);
        frame(&ctx, &mut app, vec![], draw);
        assert!(ctx.text_edit_focused());
        frame(&ctx, &mut app, vec![preedit("jin")], draw);
        frame(
            &ctx,
            &mut app,
            vec![key(Key::Escape, Modifiers::NONE), preedit("")],
            draw,
        );
        assert!(app.style_picker.is_some() && ctx.text_edit_focused());
        frame(&ctx, &mut app, vec![preedit("jinrong")], draw);
        frame(&ctx, &mut app, vec![key(Key::Space, Modifiers::NONE)], draw);
        frame(
            &ctx,
            &mut app,
            vec![
                key(Key::Enter, Modifiers::NONE),
                Event::Ime(ImeEvent::Commit("金融研究".into())),
            ],
            draw,
        );
        assert!(app.style_picker.is_some() && ctx.text_edit_focused());
        frame(&ctx, &mut app, vec![key(Key::Enter, Modifiers::NONE)], draw);
        assert_eq!(app.form.csl.label(), "金融研究");
        assert!(app.style_picker.is_none());
    }

    #[test]
    fn check_options_escape_restores_hidden_choices_and_enter_accepts() {
        let ctx = Context::default();
        let mut app = ReferenceCheckerApp {
            settings_open: true,
            form: CheckForm {
                citation_style: CitationStyle::AuthorYear,
                csl: CslMode::Recommend,
                revision_view: RevisionView::Original,
                numeric_delimiter: NumericDelimiter::Superscript,
                reference_heading: " 书目 ".into(),
                reference_end_heading: "  ".into(),
                include_notes: false,
            },
            ..Default::default()
        };
        let draw = |app: &mut ReferenceCheckerApp, ui: &mut egui::Ui| app.draw_setup_view(ui);
        frame(&ctx, &mut app, vec![], draw);
        frame(&ctx, &mut app, vec![], draw);
        app.reset_settings();
        frame(
            &ctx,
            &mut app,
            vec![key(Key::Escape, Modifiers::NONE)],
            draw,
        );
        assert!(!app.settings_open && !app.form.include_notes);
        assert_eq!(app.form.reference_heading, " 书目 ");
        assert_eq!(app.form.reference_end_heading, "  ");
        assert_eq!(app.form.csl, CslMode::Recommend);
        assert_eq!(app.form.revision_view, RevisionView::Original);
        assert_eq!(app.form.citation_style, CitationStyle::AuthorYear);
        assert_eq!(app.form.numeric_delimiter, NumericDelimiter::Superscript);
        app.settings_open = true;
        frame(&ctx, &mut app, vec![], draw);
        app.reset_settings();
        frame(&ctx, &mut app, vec![key(Key::Enter, Modifiers::NONE)], draw);
        assert!(!app.settings_open && app.form.include_notes);
        assert!(app.form.reference_heading.is_empty());
        assert!(app.form.reference_end_heading.is_empty());
        assert_eq!(app.form.csl, CslMode::Off);
        assert_eq!(app.form.revision_view, RevisionView::Final);
        assert_eq!(app.form.citation_style, CitationStyle::Auto);
        assert_eq!(app.form.numeric_delimiter, NumericDelimiter::Bracket);
    }
}
