//! 仅在显式请求时连接桌面 Word，所有 COM 对象留在同一个工作线程。
use super::*;
use crate::job::DocumentVersion;
use anyhow::{ensure, Context, Result};
#[cfg(test)]
mod menu_checks;
#[cfg(windows)]
mod native;

const TEXT_FRAME_STORY: i32 = 5;

#[derive(Default)]
pub(super) struct Target {
    text: String,
    context: String,
    offset: usize,
    story: i32,
}

impl Target {
    pub(super) fn text(s: &str) -> Self {
        Self {
            text: s.trim().to_owned(),
            story: 1,
            ..Self::default()
        }
    }
    pub(super) fn citation(c: &citemate::Citation) -> Self {
        match c.span {
            Some(span) => Self::paragraph_span(&c.paragraph, span),
            None => Self {
                story: Self::story(&c.paragraph),
                ..Self::text(&c.raw)
            },
        }
    }
    pub(super) fn paragraph_span(p: &citemate::Paragraph, (a, b): (usize, usize)) -> Self {
        Self {
            text: p.text[a..b].into(),
            context: p.text.clone(),
            offset: p.text[..a].encode_utf16().count(),
            story: Self::story(p),
        }
    }
    fn story(p: &citemate::Paragraph) -> i32 {
        if p.story == "文本框" || p.location.starts_with("表格 文本框") {
            return TEXT_FRAME_STORY;
        }
        match p.note_type.as_deref() {
            Some("footnote") => 2,
            Some("endnote") => 3,
            _ => 1,
        }
    }
}

#[derive(Default)]
pub(super) struct Bridge {
    request: Option<Target>,
    task: Option<Receiver<Result<String>>>,
    notice: String,
    original: String,
}

impl Bridge {
    pub(super) fn locate(&mut self, ui: &mut egui::Ui, t: Target) {
        self.locate_as(ui, t, "定位到 Word");
    }

    pub(super) fn locate_as(&mut self, ui: &mut egui::Ui, t: Target, label: &str) {
        if t.text.is_empty() {
            return;
        }
        let response = ui
            .add_enabled(self.task.is_none(), widgets::button(label))
            .on_hover_text("在 Word 中选中原文，未打开时只读打开。右键可复制原文。");
        widgets::context_menu(ui, &response, |ui| {
            if ui.add(widgets::button("复制原文")).clicked() {
                ui.ctx().copy_text(t.text.clone());
                ui.close();
            }
        });
        if response.clicked() {
            self.request = Some(t);
        }
    }

    pub(super) fn selection(&mut self, ui: &mut egui::Ui) {
        if ui
            .add_enabled(self.task.is_none(), widgets::button("查找 Word 选区"))
            .on_hover_text("用 Word 原稿中的选中文字查找当前全文，或筛选全部明细")
            .clicked()
        {
            ui.close();
            self.request = Some(Target::default());
        }
    }

    pub(super) fn run(&mut self, ui: &mut egui::Ui, doc: &CheckedDocument) -> Option<String> {
        if let Some(t) = self.request.take() {
            let ctx = ui.ctx().clone();
            let (tx, rx) = std::sync::mpsc::channel();
            let path = doc.input.clone();
            let stamp = doc.version;
            self.original.clone_from(&t.text);
            self.notice = if t.text.is_empty() {
                "正在读取 Word 选区…"
            } else {
                "正在 Word 中定位原稿…"
            }
            .into();
            self.task = Some(rx);
            std::thread::spawn(move || {
                let res = invoke(&path, stamp, t, false);
                let _ = tx.send(res);
                ctx.request_repaint();
            });
        }
        let mut selection = None;
        if let Some(rx) = &self.task {
            match rx.try_recv() {
                Ok(res) => {
                    self.task = None;
                    self.notice = match res {
                        Ok(s) if s.is_empty() => String::new(),
                        Ok(s) => {
                            selection = Some(s);
                            String::new()
                        }
                        Err(e) => format!("Word 定位未完成　{e:#}"),
                    };
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.notice = "Word 连接已中断".into();
                    self.task = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if !self.notice.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.small(&self.notice);
                if self.task.is_none()
                    && !self.original.is_empty()
                    && ui.add(widgets::button("复制原文")).clicked()
                {
                    ui.ctx().copy_text(self.original.clone());
                    self.notice.clear();
                }
                if self.task.is_none()
                    && self.original.is_empty()
                    && ui
                        .add(widgets::button("手动粘贴查找"))
                        .on_hover_text("在全文查漏或全部明细的搜索框按 Ctrl+V 粘贴 Word 原文")
                        .clicked()
                {
                    selection = Some(String::new());
                    self.notice.clear();
                }
                if self.task.is_none() && ui.add(widgets::button("关闭提示")).clicked() {
                    self.notice.clear();
                }
            });
        }
        selection
    }
}

pub(super) fn before_save(doc: &CheckedDocument, target: &Path) -> Result<()> {
    verify_version(&doc.input, doc.version)?;
    #[cfg(windows)]
    native::before_save(&source_path(&doc.input)?, target == doc.input)?;
    Ok(())
}

fn verify_version(path: &Path, stamp: DocumentVersion) -> Result<()> {
    ensure!(
        crate::job::version(path)? == stamp,
        "文稿已更新，请按 F5 重新核查。"
    );
    Ok(())
}

fn invoke(path: &Path, stamp: DocumentVersion, target: Target, probe: bool) -> Result<String> {
    ensure!(
        path.extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("docx")),
        "请选择 .docx 文稿"
    );
    verify_version(path, stamp)?;
    let source = source_path(path)?;
    #[cfg(windows)]
    {
        native::navigate(&source, stamp, &target, probe)
    }
    #[cfg(not(windows))]
    {
        let _ = (source, stamp, target, probe);
        anyhow::bail!("需要 Windows 桌面版 Word");
    }
}

fn source_path(path: &Path) -> Result<String> {
    let source = std::path::absolute(path)?;
    let source = source.to_str().context("Word 文稿路径包含无效字符")?;
    let source = source
        .strip_prefix(r"\\?\")
        .filter(|p| p.as_bytes().get(1) == Some(&b':'))
        .unwrap_or(source);
    Ok(source.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paragraph_span_keeps_the_whole_context_and_second_occurrence_in_utf16() {
        let mut p = super::super::tests::test_result_with_rows(vec![]).reference_heading;
        p.text = "𠮷（张三，2021；张三，2021）".into();
        let text = "张三，2021";
        let start = p.text.rfind(text).unwrap();
        for (story, note_type, word_story) in [
            ("正文", None, 1),
            ("表格", None, 1),
            ("脚注", Some("footnote"), 2),
            ("表格", Some("footnote"), 2),
            ("尾注", Some("endnote"), 3),
            ("文本框", None, 5),
        ] {
            p.story = story.into();
            p.note_type = note_type.map(str::to_owned);
            let t = Target::paragraph_span(&p, (start, start + text.len()));
            assert_eq!(t.context, p.text);
            assert_eq!(t.text, text);
            assert_eq!(t.offset, 11);
            assert_eq!(t.story, word_story);
        }
    }

    #[test]
    #[ignore = "通过 scripts/verify-word.ps1 的全文查漏虚构稿启动，需桌面 Word"]
    fn word_locates_full_text_across_stories_and_rejects_identical_contexts() {
        let file = PathBuf::from(std::env::var_os("WRC_WORD_TEST").unwrap());
        let stamp = crate::job::version(&file).unwrap();
        let doc = citemate::check_document(&file, &CheckOptions::default()).unwrap();
        let target = |text: &str| {
            let p = doc.body.iter().find(|p| p.text.contains(text)).unwrap();
            let start = p.text.rfind(text).unwrap();
            Target::paragraph_span(p, (start, start + text.len()))
        };
        for (text, story) in [
            ("表内疑点", 1),
            ("第二格疑点", 1),
            ("脚注疑点", 2),
            ("尾注疑点", 3),
            ("甲框疑点", 5),
            ("乙框疑点", 5),
            ("正文疑点", 1),
        ] {
            let t = target(text);
            assert_eq!(t.story, story);
            invoke(&file, stamp, t, true).unwrap_or_else(|e| panic!("{text}: {e:#}"));
            assert_eq!(invoke(&file, stamp, Target::default(), true).unwrap(), text);
        }
        for text in ["重复段落", "重复框段", "跨格重复"] {
            assert!(invoke(&file, stamp, target(text), true)
                .unwrap_err()
                .to_string()
                .contains("多处相同"));
        }
        assert_eq!(crate::job::version(&file).unwrap(), stamp);
    }
    #[test]
    #[ignore = "通过 scripts/verify-word.ps1 启动，需桌面 Word"]
    fn word_selects_duplicate_using_context_and_reads_selection() {
        let file = PathBuf::from(std::env::var_os("WRC_WORD_TEST").unwrap());
        let before = std::fs::read(&file).unwrap();
        let doc = citemate::check_document(&file, &CheckOptions::default()).unwrap();
        assert_eq!(doc.citations.len(), 2);
        let t = Target::citation(&doc.citations[1]);
        assert!(t.context.starts_with("第二段"));
        let expected = t.text.clone();
        assert_eq!(t.offset, 4);
        let stamp = crate::job::version(&file).unwrap();
        let mut expired = stamp;
        expired.len += 1;
        assert!(invoke(&file, expired, Target::text(&expected), true)
            .unwrap_err()
            .to_string()
            .contains("文稿已更新"));
        invoke(&file, stamp, t, true).unwrap();
        assert_eq!(
            invoke(&file, stamp, Target::default(), true).unwrap(),
            expected
        );
        assert!(invoke(&file, stamp, Target::text(&expected), true)
            .unwrap_err()
            .to_string()
            .contains("多处相同"));
        assert_eq!(std::fs::read(file).unwrap(), before);
    }

    #[test]
    fn failed_location_offers_original_and_success_clears_the_notice_without_starting_word() {
        let doc = CheckedDocument {
            input: "test.docx".into(),
            result: super::super::tests::test_result_with_rows(vec![]),
            options: Default::default(),
            version: crate::job::DocumentVersion::FIXTURE,
        };
        let mut bridge = Bridge {
            original: "李四（2025）".into(),
            ..Default::default()
        };
        for (result, failed) in [
            (Err(anyhow::anyhow!("未找到原文")), true),
            (Ok(String::new()), false),
        ] {
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(result).unwrap();
            bridge.task = Some(rx);
            let out =
                crate::gui::test_frame::ui(egui::Context::default(), Default::default(), |root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        assert!(bridge.run(ui, &doc).is_none());
                    });
                });
            assert_eq!(
                out.shapes.iter().any(
                    |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.job.text=="复制原文")
                ),
                failed
            );
            assert_eq!(bridge.notice.contains("未找到原文"), failed);
            assert_eq!(bridge.notice.is_empty(), !failed);
        }
    }
}
