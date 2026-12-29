//! 单条与批量先在后台核对文稿版本、原文位置和 Word 保护范围。
use super::*;

pub(super) enum Request {
    Single(Item),
    Batch,
}

impl Session {
    pub(super) fn start_preview(
        &mut self,
        ctx: &egui::Context,
        mode: TargetMode,
        doc: &Arc<CheckedDocument>,
        request: Request,
    ) {
        // 打开预览时重新选取空闲的副本名，确认期间固定本次目标。
        self.planned = None;
        let target = self.target(&doc.input, mode);
        let (tx, rx) = std::sync::mpsc::channel();
        self.preparing = Some(rx);
        self.notice = None;
        self.report = None;
        let ctx = ctx.clone();
        let doc = Arc::clone(doc);
        std::thread::spawn(move || {
            let result = match request {
                Request::Single(item) => item
                    .edit(&doc.result)
                    .map_err(anyhow::Error::msg)
                    .and_then(|edit| Preview::single(target, mode, &doc, edit)),
                Request::Batch => Preview::batch(target, mode, &doc),
            };
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    pub(super) fn poll_preview(&mut self, ctx: &egui::Context) {
        use std::sync::mpsc::TryRecvError;
        // 完成与取消同帧时先处理取消，按下按钮后保留原窗口直到松开。
        let modal = widgets::dialog(ctx, "checking_replacements", |ui| {
            ui.horizontal(|ui| {
                widgets::progress_mark(ui, palette(ui).accent);
                ui.label("正在核对替换位置和 Word 保护范围…");
                ui.add(widgets::button("取消"))
            })
            .inner
        });
        if !modal.should_close() && !modal.inner.clicked() {
            if modal.inner.is_pointer_button_down_on() {
                return;
            }
            match self.preparing.as_ref().unwrap().try_recv() {
                Ok(Ok(preview)) => {
                    self.confirmation_frame = ctx.cumulative_frame_nr();
                    self.preview = Some(preview);
                }
                Ok(Err(e)) => self.notice = Some(format!("未替换　{e:#}")),
                Err(TryRecvError::Disconnected) => {
                    self.notice = Some("预览线程已结束，请重新核查。".into())
                }
                Err(TryRecvError::Empty) => return,
            }
        }
        self.preparing = None;
        ctx.request_repaint();
    }

    #[cfg(test)]
    pub(in crate::gui) fn preparing_preview(&self) -> bool {
        self.preparing.is_some()
    }
}

impl Preview {
    pub(super) fn preflight(
        doc: &CheckedDocument,
        edits: &[Replacement],
    ) -> Result<Vec<Result<(), String>>> {
        let checks = if edits.is_empty() {
            Vec::new()
        } else {
            citemate::preflight_replacements(&doc.input, doc.options.revision_view, edits)?
        };
        ensure!(
            crate::job::version(&doc.input)? == doc.version,
            "文稿自核查后已变化，请按 F5 重新核查。"
        );
        Ok(checks)
    }

    pub(super) fn single(
        target: PathBuf,
        mode: TargetMode,
        doc: &CheckedDocument,
        edit: Replacement,
    ) -> Result<Self> {
        Self::preflight(doc, std::slice::from_ref(&edit))?
            .pop()
            .unwrap()
            .map_err(anyhow::Error::msg)?;
        Ok(Self {
            target,
            mode,
            batch: false,
            selected: vec![edit.review.is_empty()],
            edits: vec![edit],
            skipped: vec![],
            scope: Scope::All,
        })
    }
}
