//! 按角色检查真实页面的命中框和绘制结果。内嵌清空键、列表行和标题栏有自己的布局。
use super::*;
use egui::Role::{Button, CheckBox, ComboBox, Slider, TextInput};
use widgets::{CONTROL_HEIGHT, CONTROL_RADIUS};

impl Window {
    pub(super) fn control(&self, role: egui::Role, name: &str) -> Rect {
        let tree = self
            .output
            .platform_output
            .accesskit_update
            .as_ref()
            .unwrap();
        let (_, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.role() == role && n.label() == Some(name) && !n.is_disabled())
            .unwrap_or_else(|| panic!("缺少可用的 {role:?}「{name}」"));
        let r = node.bounds().unwrap();
        let rect = Rect::from_min_max(
            egui::pos2(r.x0 as f32, r.y0 as f32),
            egui::pos2(r.x1 as f32, r.y1 as f32),
        );
        assert_eq!(
            rect.height(),
            CONTROL_HEIGHT,
            "「{name}」高度异常，{rect:?}"
        );
        assert!(self.bounds.contains_rect(rect), "「{name}」越界，{rect:?}");
        rect
    }

    fn pill(&self, role: egui::Role, name: &str) {
        let rect = self.control(role, name);
        assert!(
            self.output.shapes.iter().any(|item| {
                matches!(&item.shape, egui::Shape::Rect(r)
                if r.rect == rect && r.corner_radius == CONTROL_RADIUS.into()
                && item.clip_rect.expand(1.).contains_rect(rect))
            }),
            "「{name}」未完整绘制标准圆角，{rect:?}，可见高度 {:?}",
            self.output
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::Rect(r) if r.rect == rect =>
                        Some(item.clip_rect.intersect(rect).height()),
                    _ => None,
                })
        );
        if role == Button {
            let font = &self.ctx.global_style().text_styles[&egui::TextStyle::Button];
            assert!(
                self.output.shapes.iter().any(|item| {
                    matches!(&item.shape, egui::Shape::Text(t)
                    if t.galley.job.text == name && !t.galley.elided
                    && rect.contains(t.visual_bounding_rect().center())
                    && item.clip_rect.expand(1.).contains_rect(t.visual_bounding_rect())
                    && t.galley.job.sections.iter().all(|s| s.format.font_id == *font))
                }),
                "「{name}」文字不完整或未使用按钮字体"
            );
        }
    }
}

#[test]
fn setup_and_preferences_use_shared_control_metrics() {
    for mode in [Theme::Light, Theme::Dark] {
        let mut w = Window::setup(egui::vec2(1080., 840.), mode, 18);
        w.ctx.enable_accesskit();
        w.frame(vec![]);
        w.pill(Button, "选择文稿");
        w.pill(Button, "更多");
        w.click("更多");
        w.control(Button, "应用设置");
        w.click("核查选项");
        w.frame(vec![]);
        w.pill(Button, "完成");
        w.pill(Button, "取消");
        for name in ["检查范围", "修订文字", "引文格式"] {
            w.pill(ComboBox, name);
        }
        w.pill(TextInput, "参考文献标题");
        w.pill(TextInput, "结束标题");
        w.click("完成");
        w.click("更多");
        w.click("期刊格式…");
        w.frame(vec![]);
        w.pill(TextInput, "搜索期刊名称、简称或 ISSN");
        w.pill(Button, "筛选");
        w.control(CheckBox, "仅收藏");
        w.click("关闭");
        w.click("更多");
        w.click("应用设置");
        w.label("设置、收藏和纠错记录保存在程序旁的 CitMateData 文件夹");
        w.control(Button, "跟随系统");
        w.control(CheckBox, "显示背景图");
        w.control(CheckBox, "透明效果");
        w.control(Slider, "透明度");
        w.control(Slider, "背景模糊程度");
        w.pill(Button, "←  返回首页");
    }
}

#[test]
fn portable_folder_error_is_visible_without_blocking_the_document_picker() {
    let dir = tempfile::tempdir().unwrap();
    let conflict = dir.path().join("CitMateData");
    std::fs::write(&conflict, "保留原文件").unwrap();
    for mode in [Theme::Light, Theme::Dark] {
        let mut w = Window::setup(egui::vec2(920., 700.), mode, 18);
        w.app.load_portable_settings(Ok(conflict.clone()));
        w.frame(vec![]);
        let warning = w.app.preference_error.clone().unwrap();
        assert!(warning.contains("CitMateData"));
        w.label(&warning);
        w.label("选择文稿");
        w.click("更多");
        w.click("应用设置");
        w.label(&warning);
        w.click("←  返回首页");
    }
    assert_eq!(std::fs::read_to_string(conflict).unwrap(), "保留原文件");
}

#[test]
fn background_adjustments_preview_then_save_in_preferences() {
    for mode in [Theme::Light, Theme::Dark] {
        let mut w = Window::setup(egui::vec2(920., 700.), mode, 18);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.json");
        let saved = || {
            let data = std::fs::read(&path).unwrap();
            serde_json::from_slice::<serde_json::Value>(&data).unwrap()
        };
        w.app.preference_path = Some(path.clone());
        w.app.history = Some(vec!["示例文稿.docx".into()]);
        w.ctx.enable_accesskit();
        w.frame(vec![]);
        assert!(!w.shows("透明度"));
        assert!(w.label("最近文稿").right() < w.label("更多").left());
        w.click("更多");
        w.click("应用设置");
        w.label("设置、收藏和纠错记录保存在程序旁的 CitMateData 文件夹");
        w.control(CheckBox, "透明效果");
        w.control(CheckBox, "实时背景模糊");
        w.label("背景配色");
        for (label, value) in [
            ("暖银灰", "silver"),
            ("杏茶色", "apricot"),
            ("青瓷与浅金", "jade"),
        ] {
            w.control(Button, label);
            w.click(label);
            assert_eq!(saved()["background_palette"], value);
        }
        w.click("低 8%");
        assert_eq!(saved()["transparency"], 8);
        let presets = w.control(Button, "默认 26%");
        let track = w.control(Slider, "透明度");
        let pointer = |pos, pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let start = track.left_center() + egui::vec2(12., 0.);
        w.frame(vec![Event::PointerMoved(start), pointer(start, true)]);
        w.frame(vec![Event::PointerMoved(track.center())]);
        assert_eq!(w.app.display.transparency, 39);
        assert_eq!(saved()["transparency"], 8);
        w.frame(vec![pointer(track.center(), false)]);
        assert_eq!(saved()["transparency"], 39);
        assert_eq!(w.control(Button, "默认 26%"), presets);
        let blur = w.control(Slider, "背景模糊程度");
        let tip = "0 关闭，数值越大，窗后越模糊";
        let tip_start = w.label(tip).left();
        assert_eq!(track.left(), blur.left());
        let left = blur.left_center() + egui::vec2(2., 0.);
        let right = blur.right_center() - egui::vec2(2., 0.);
        w.frame(vec![Event::PointerMoved(right), pointer(right, true)]);
        assert_eq!(w.app.display.blur_amount, preferences::MAX_BLUR);
        assert_eq!(w.label(tip).left(), tip_start);
        w.frame(vec![Event::PointerMoved(blur.center())]);
        assert_eq!(w.app.display.blur_amount, 9.);
        assert_eq!(saved()["blur_amount"], preferences::initial_blur_amount());
        w.frame(vec![pointer(blur.center(), false)]);
        assert_eq!(saved()["blur_amount"], 9.);
        assert_eq!(w.label(tip).left(), tip_start);
        assert_eq!(saved()["transparency"], 39);
        w.click("杏茶色");
        let mut plain = saved();
        assert_eq!(plain["background_palette"], "apricot");
        assert_eq!(plain["background_image"], true);
        plain["background_image"] = false.into();
        w.click("显示背景图");
        assert_eq!(saved(), plain);
        w.click("暖银灰");
        assert_eq!(saved(), plain);
        assert_eq!(
            w.app.display.background_palette,
            glass::BackgroundPalette::Apricot
        );
        w.frame(vec![Event::PointerMoved(left), pointer(left, true)]);
        w.frame(vec![pointer(left, false)]);
        assert!(!w.app.display.blur);
        assert_eq!(saved()["blur"], false);
        assert_eq!(saved()["blur_amount"], 9.);
        assert_eq!(w.control(Slider, "背景模糊程度"), blur);
        w.frame(vec![Event::PointerMoved(left), pointer(left, true)]);
        w.frame(vec![Event::PointerMoved(blur.center())]);
        assert!(w.app.display.blur);
        w.frame(vec![pointer(blur.center(), false)]);
        assert_eq!(saved()["blur"], true);
        w.click("实时背景模糊");
        assert!(!w.app.display.blur);
        w.click("实时背景模糊");
        assert!(w.app.display.blur);
        assert_eq!(w.app.display.blur_amount, 9.);
        w.click("高 70%");
        w.click("透明效果");
        assert!(!w.shows("默认 26%"));
        assert_eq!(saved()["opaque"], true);
        assert_eq!(saved()["background_image"], false);
        w.control(CheckBox, "显示背景图");
        w.click("显示背景图");
        assert_eq!(saved()["background_image"], true);
        assert_eq!(saved()["opaque"], true);
        assert_eq!(saved()["background_palette"], "apricot");
        w.click("暖银灰");
        assert_eq!(saved()["background_palette"], "silver");
        assert_eq!(saved()["opaque"], true);
        w.click("透明效果");
        assert_eq!(w.app.display.transparency, 70);
        assert!(w.app.display.blur && w.app.display.blur_amount == 9.);
        w.click("←  返回首页");
        assert!(!w.app.app_settings);
        w.click("更多");
        w.click("应用设置");
        assert_eq!(
            w.app.display.background_palette,
            glass::BackgroundPalette::Silver
        );
        w.click("默认 26%");
        assert_eq!(
            w.app.display.transparency,
            preferences::initial_transparency()
        );
        assert_eq!(saved()["transparency"], 26);
        w.click("←  返回首页");
        assert!(!w.shows("透明度"));
        assert_eq!(w.app.display.transparency, 26);
    }
}

#[test]
fn background_adjustments_are_available_from_results_settings() {
    let mut doc = replacement_fixture();
    let page = Arc::get_mut(&mut doc).unwrap();
    page.options.csl = CslMode::Recommend;
    page.result = citemate::check_document(&page.input, &page.options).unwrap();
    page.input = "很长的文稿标题及其参考文献核对与修改对照测试文稿.docx".into();
    for mode in [Theme::Light, Theme::Dark] {
        let mut w = Window::results(&doc, egui::vec2(920., 700.), mode, 18);
        w.ctx.enable_accesskit();
        w.frame(vec![]);
        let mut right = 0.;
        for name in [
            "核查设置",
            "重新核查",
            "查看推荐",
            "导出…",
            "更多",
            "帮助与快捷键",
            "切换主题",
        ] {
            let rect = w.control(Button, name);
            assert!(rect.left() >= right, "工具栏重叠「{name}」");
            right = rect.right();
        }
        assert!(!w.shows("透明度"));
        w.click("更多");
        w.click("应用设置");
        w.control(Slider, "背景模糊程度");
        w.control(CheckBox, "显示背景图");
        w.click("杏茶色");
        w.click("显示背景图");
        w.click("高 70%");
        assert_eq!(w.app.display.transparency, 70);
        w.key(Modifiers::NONE, Key::Escape);
        assert!(w.app.session.screen == AppScreen::Results && !w.app.app_settings);
        assert_eq!(
            w.app.display.background_palette,
            glass::BackgroundPalette::Apricot
        );
        assert!(!w.app.display.background_image);
        assert!(!egui::Popup::is_any_open(&w.ctx));
    }
}

#[test]
fn switching_to_numbers_keeps_the_extra_field_and_footer_reachable() {
    let path = test_frame::manuscript("<w:p><w:r><w:t>示例[1]。</w:t></w:r></w:p>");
    for mode in [Theme::Light, Theme::Dark] {
        for (width, height) in [(920., 700.), (1080., 840.), (1366., 768.), (1920., 1080.)] {
            for preview in [false, true] {
                let mut w = Window::setup(egui::vec2(width, height), mode, 18);
                w.ctx.enable_accesskit();
                w.frame(vec![]);
                if preview {
                    w.app.set_document_path(path.clone());
                    w.frame(vec![]);
                } else {
                    w.click("更多");
                }
                w.click("核查选项");
                w.frame(vec![]);
                w.pill(TextInput, "结束标题");
                let done = w.control(Button, "完成");
                w.click("作者-年份 / 数字（自动）");
                w.click("数字编号制");
                for _ in 0..2 {
                    w.pill(ComboBox, "数字引文形式");
                    w.pill(TextInput, "参考文献标题");
                    w.pill(TextInput, "结束标题");
                    w.pill(Button, "重置核查选项");
                    w.pill(Button, "完成");
                    assert_eq!(w.control(Button, "完成"), done);
                    w.frame(vec![]);
                }
                w.wheel(egui::vec2(0., -168.));
                w.pill(TextInput, "参考文献标题");
                w.pill(TextInput, "结束标题");
                w.pill(Button, "重置核查选项");
                w.pill(Button, "完成");
                w.click("取消");
                assert_eq!(w.app.form.citation_style, CitationStyle::Auto);
            }
        }
    }
}

#[test]
fn numeric_selection_edits_both_headings_and_cancel_restores_the_saved_form() {
    let input = test_frame::manuscript(concat!(
        "<w:p><w:r><w:t>研究[1]与另一项研究(2)。</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>参考书目</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>[1] 林远. 借阅[J]. 书屋, 2020, 1: 1-3.</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>[2] 夏岚. 归还[J]. 书屋, 2022, 2: 4-5.</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>附录</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>[3] 登记细目</w:t></w:r></w:p>"
    ));
    let before = crate::job::version(&input).unwrap();
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Light, 18);
    w.ctx.enable_accesskit();
    w.app.set_document_path(input.clone());
    w.frame(vec![]);
    w.click("核查选项");
    w.frame(vec![]);
    w.click("作者-年份 / 数字（自动）");
    w.click("数字编号制");
    w.click("方括号 [1]");
    w.key(Modifiers::NONE, Key::Escape);
    assert!(w.app.settings_open && !egui::Popup::is_any_open(&w.ctx));
    w.click("方括号 [1]");
    w.key(Modifiers::NONE, Key::Enter);
    assert!(w.app.settings_open);
    if egui::Popup::is_any_open(&w.ctx) {
        w.key(Modifiers::NONE, Key::Escape);
    }
    w.click("方括号 [1]");
    let both = "方括号、圆括号和上标";
    w.click(both);
    let field = w.control(ComboBox, "数字引文形式");
    assert!(field.contains_rect(w.label(both)));
    for (name, text) in [("参考文献标题", "参考书目"), ("结束标题", "附录")] {
        let pos = w.control(TextInput, name).center();
        w.click_at(pos);
        w.frame(vec![Event::Text(text.into())]);
        w.frame(vec![]);
        w.label(text);
    }
    w.click("完成");
    assert!(!w.app.settings_open);
    w.click("核查选项");
    w.frame(vec![]);
    w.label(both);
    w.label("参考书目");
    w.label("附录");
    w.click("数字编号制");
    w.click("作者-年份 / 数字（自动）");
    assert!(!w.shows("数字引文形式"));
    w.pill(TextInput, "结束标题");
    w.click("重置核查选项");
    assert_eq!(w.app.form.citation_style, CitationStyle::Auto);
    assert!(w.app.form.reference_heading.is_empty());
    assert!(!w.shows("数字引文形式"));
    w.click("取消");
    assert_eq!(w.app.form.citation_style, CitationStyle::Numeric);
    assert_eq!(w.app.form.numeric_delimiter, NumericDelimiter::Both);
    assert_eq!(w.app.form.reference_heading, "参考书目");
    assert_eq!(w.app.form.reference_end_heading, "附录");
    w.click("开始核查");
    w.label("引文已匹配 2 / 2");
    w.label("文献已引用 2 / 2");
    assert_eq!(before, crate::job::version(&input).unwrap());
}

#[test]
fn short_option_dialog_keeps_the_actions_visible_as_the_body_scrolls() {
    let mut w = Window::setup(egui::vec2(920., 700.), Theme::Dark, 18);
    w.ctx.enable_accesskit();
    w.frame(vec![]);
    w.click("更多");
    w.click("核查选项");
    w.frame(vec![]);
    w.click("作者-年份 / 数字（自动）");
    w.click("数字编号制");
    assert!(!w.shows("滚动查看更多"));
    w.bounds.max.y = 420.;
    for _ in 0..3 {
        w.frame(vec![]);
    }
    w.label("滚动查看更多");
    let buttons = ["重置核查选项", "取消", "完成"];
    let before = buttons.map(|label| w.control(Button, label));
    w.wheel(egui::vec2(0., -340.));
    for name in ["参考文献标题", "结束标题"] {
        w.pill(TextInput, name);
    }
    assert_eq!(before, buttons.map(|label| w.control(Button, label)));
    w.click("取消");
    assert_eq!(w.app.form.citation_style, CitationStyle::Auto);
}

#[test]
fn icon_buttons_fit_the_same_square_as_review_arrows() {
    for theme in [Theme::Light, Theme::Dark] {
        let mut w = super::return_path::review_window();
        w.ctx.set_theme(theme);
        w.ctx.enable_accesskit();
        w.frame(vec![]);
        let square = |w: &Window, label: &str, glyph: Option<&str>| {
            let rect = w.control(Button, label);
            assert_eq!(rect.width(), CONTROL_HEIGHT, "{label} {rect:?}");
            let model = w
                .output
                .shapes
                .iter()
                .find_map(|item| {
                    let bounds = match (&item.shape, glyph) {
                        (egui::Shape::Text(t), Some(g)) if t.galley.job.text == g => {
                            t.visual_bounding_rect()
                        }
                        (egui::Shape::Mesh(m), None) => m.calc_bounds(),
                        (egui::Shape::Rect(r), None) if r.brush.is_some() => r.rect,
                        _ => return None,
                    };
                    (rect.contains_rect(bounds) && item.clip_rect.expand(1.).contains_rect(bounds))
                        .then_some(bounds)
                })
                .unwrap_or_else(|| panic!("找不到{label}的图标"));
            assert!(
                model.center().distance(rect.center()) < 2.,
                "{label} {model:?} {rect:?}"
            );
        };
        square(&w, "切换主题", None);
        square(&w, "上一项", Some("↑"));
        square(&w, "下一项", Some("↓"));
        w.click("全文查漏");
        w.key(Modifiers::CTRL, Key::F);
        w.frame(vec![Event::Text("陈禾".into())]);
        w.frame(vec![]);
        square(&w, "上一条搜索结果", Some("↑"));
        square(&w, "下一条搜索结果", Some("↓"));
        w.key(Modifiers::NONE, Key::Escape);
        w.click("核查设置");
        square(&w, "移除文稿", None);
    }
}

#[test]
fn review_and_dialogs_use_shared_control_metrics() {
    let doc = replacement_fixture();
    for mode in [Theme::Light, Theme::Dark] {
        let mut w = Window::results(&doc, egui::vec2(920., 700.), mode, 14);
        w.ctx.enable_accesskit();
        w.frame(vec![]);
        w.pill(Button, "重新核查");
        w.pill(Button, "导出…");
        w.control(Button, "问题清单");
        w.control(CheckBox, "只看待复核");
        w.pill(ComboBox, "复核视图与筛选");
        w.pill(TextInput, "查找作者、年份或题名");
        w.click("导出…");
        w.frame(vec![]);
        w.control(CheckBox, "高亮 Word 副本");
        w.control(CheckBox, "添加问题批注");
        w.control(CheckBox, "仅高亮问题引文");
        w.control(CheckBox, "CSV 明细");
        w.pill(Button, "更换目录…");
        w.pill(Button, "导出");
        w.click("取消");
        w.click("批量替换");
        w.frame(vec![]);
        w.control(CheckBox, "全选纯格式项");
        w.pill(Button, "反选纯格式项");
        w.pill(Button, "取消");
    }
}

#[cfg(windows)]
#[test]
fn csl_settings_route_updates_from_the_visible_buttons() {
    use citemate::csl_update::{Channel, Library, Target};
    for size in [(920., 700.), (1080., 840.), (1366., 768.), (1920., 1080.)] {
        for mode in [Theme::Light, Theme::Dark] {
            let mut w = Window::setup(egui::vec2(size.0, size.1), mode, 18);
            w.app.updates.requests = Some(vec![]);
            w.ctx.enable_accesskit();
            w.frame(vec![]);
            w.click("更多");
            w.click("应用设置");
            w.wheel(egui::vec2(0., -1300.));
            for label in [
                "单刊下载渠道",
                "自动选择",
                "GitHub",
                "jsDelivr",
                "回退上一版",
                "恢复内置库",
            ] {
                w.label(label);
            }
            assert!(!w.shows("导入离线包…"));
            for (label, action) in [
                ("自动选择", "检查中文库"),
                ("GitHub", "检查国际库"),
                ("jsDelivr", "全部检查"),
            ] {
                w.click(label);
                w.frame(vec![]);
                let button = w.control(Button, action);
                let label_bounds = w.label(action);
                assert!(button.contains_rect(label_bounds));
                assert!(w.output.shapes.iter().any(|item| matches!(&item.shape,
                    egui::Shape::Rect(r) if (r.rect.min-button.min).length()<0.1 && (r.rect.max-button.max).length()<0.1 &&
                    r.corner_radius==CONTROL_RADIUS.into() && item.clip_rect.expand(1.).contains_rect(r.rect)
                )));
                w.click(action);
            }
            w.click("按样式键检查…");
            w.frame(vec![]);
            w.click_at(w.control(TextInput, "样式键").center());
            w.frame(vec![Event::Text("zh:管理世界".into())]);
            w.frame(vec![]);
            w.click("检查此样式更新");
            assert!(matches!(w.app.updates.requests.as_deref(),Some([
                (Target::Library(Library::Chinese),Channel::Auto),
                (Target::Library(Library::International),Channel::GitHub),
                (Target::All,Channel::JsDelivr),
                (Target::Style(key),Channel::JsDelivr)
            ]) if key=="zh:管理世界"));
        }
    }
}
