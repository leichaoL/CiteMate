//! 便携版随程序提供许可原文，首次查阅时再解析组件目录。
use super::{egui, widgets};
use std::sync::LazyLock;

#[derive(serde::Deserialize)]
struct Notices {
    embedded: Vec<(String, String)>,
    crates: Vec<(Vec<String>, String)>,
}

static NOTICES: LazyLock<Notices> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../assets/licenses.json")).expect("内嵌组件声明格式错误")
});

#[derive(Default)]
pub(super) struct About {
    licenses: Option<LicenseView>,
}

impl About {
    pub(super) fn show(&mut self, ctx: &egui::Context) -> bool {
        if let Some(licenses) = &mut self.licenses {
            let (close, back) = licenses.show(ctx);
            if back {
                self.licenses = None;
            }
            return close;
        }
        let modal = widgets::dialog(ctx, "about_citemate", |ui| {
            ui.set_width(360.);
            let close = widgets::read_only_title(ui, "关于引文助手");
            ui.separator();
            ui.strong(concat!("CiteMate   ·   v", env!("CARGO_PKG_VERSION")));
            ui.label("核查 Word 正文引文与文末参考文献的对应关系。");
            ui.label("© 2026 CiteMate contributors   ·   MITNC-1.0");
            ui.add_space(6.);
            if ui.add(widgets::button("许可与致谢")).clicked() {
                self.licenses = Some(LicenseView::new());
            }
            close
        });
        modal.inner || modal.should_close()
    }
}

struct LicenseView {
    entries: Vec<(&'static str, &'static str)>,
    selected: Option<usize>,
    query: String,
}

impl LicenseView {
    fn new() -> Self {
        let mut entries = vec![
            ("MITNC-1.0", include_str!("../../LICENSE")),
            ("citeproc-js", concat!(
                "citeproc-js 2.4.63 · © 2009–2019 Frank Bennett\n",
                "引文助手使用 citeproc-js，按所选期刊的样式生成文末参考文献的格式建议。\n\n",
                "CiteMate 选用 CPAL 1.0。未经修改的源码及原始许可位于项目源码包的 assets/csl/processor.zip 中。\n",
                "https://registry.npmjs.org/citeproc/-/citeproc-2.4.63.tgz\n\n",
                include_str!("../../assets/csl/LICENSE-citeproc-js.txt")
            )),
            ("CSL 样式与语言", concat!(
                "Citation Style Language 项目和 Zotero 中文社区的样式、语言文件、改编的目录及期刊样例按 CC BY-SA 3.0 分发。\n",
                "目录提取并合并了样式规则。可在期刊选择界面或通过 --list-csl 查看来源与署名。\n",
                "https://citationstyles.org/\nhttps://github.com/zotero-chinese/styles\n\n",
                include_str!("../../assets/csl/LICENSE-CC-BY-SA-3.0.txt")
            )),
        ];
        for (name, text) in &NOTICES.embedded {
            entries.push((name, text));
        }
        let start = entries.len();
        for (names, text) in &NOTICES.crates {
            for name in names {
                entries.push((name, text));
            }
        }
        entries[start..].sort_unstable_by_key(|&(name, _)| name);
        Self {
            entries,
            selected: Some(0),
            query: String::new(),
        }
    }

    fn contents(&mut self, ui: &mut egui::Ui, height: f32) {
        let row = widgets::CONTROL_HEIGHT;
        ui.set_min_height(height + row + ui.spacing().item_spacing.y);
        let changed = ui
            .add_sized(
                [ui.available_width(), row],
                widgets::search_input(
                    &mut self.query,
                    "搜索组件",
                    egui::Id::unique("license_search"),
                ),
            )
            .accessible_name("搜索组件")
            .changed();
        let query = self.query.trim().to_ascii_lowercase();
        let hits: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, (name, _))| query.is_empty() || name.to_ascii_lowercase().contains(&query))
            .map(|(index, _)| index)
            .collect();
        if changed {
            self.selected = hits.first().copied();
        }
        if hits.is_empty() {
            ui.label("未找到组件");
            return;
        }
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("license_names")
            .auto_shrink([false, false])
            .max_height(height);
        if changed {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        scroll.show_rows(ui, row, hits.len(), |ui, range| {
            for &index in &hits[range] {
                let name = self.entries[index].0;
                if ui
                    .add_sized(
                        [ui.available_width(), row],
                        widgets::choice(name, self.selected == Some(index)),
                    )
                    .on_hover_text(name)
                    .clicked()
                {
                    self.selected = Some(index);
                }
            }
        });
    }

    fn show(&mut self, ctx: &egui::Context) -> (bool, bool) {
        let mut back = false;
        let modal = widgets::dialog(ctx, "citemate_licenses", |ui| {
            ui.set_width(780.);
            let close = ui
                .horizontal(|ui| {
                    widgets::dialog_title(ui, "许可与致谢");
                    widgets::dialog_actions(ui, |ui| {
                        let close = ui.add(widgets::button("关闭")).clicked();
                        back = ui.add(widgets::button("返回关于")).clicked();
                        close
                    })
                })
                .inner;
            ui.separator();
            let height = (ctx.content_rect().height() - 240.).min(480.);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(224.);
                    self.contents(ui, height);
                });
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    let Some(index) = self.selected else {
                        return;
                    };
                    let (name, text) = self.entries[index];
                    ui.horizontal(|ui| {
                        ui.strong(name);
                        if name == "citeproc-js" {
                            ui.hyperlink_to("CSL 官网", "https://citationstyles.org/");
                        }
                    });
                    egui::ScrollArea::vertical()
                        .id_salt(("license_text", name))
                        .max_height(height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(text).wrap().selectable(true))
                        });
                });
            });
            close
        });
        (modal.inner || modal.should_close(), back)
    }
}
