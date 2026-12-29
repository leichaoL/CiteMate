//! 样式检查只由用户发起。预览与写入分开，关闭预览保留现有样式。
use super::*;
use citemate::csl_update::{self, Channel, Library, Preview, Status, Target};
use std::sync::mpsc::{self, TryRecvError};

pub(super) struct Panel {
    #[cfg(test)]
    pub(super) requests: Option<Vec<(Target, Channel)>>,
    channel: Channel,
    channel_error: Option<String>,
    local: Option<Status>,
    active: Option<String>,
    page: Page,
}

impl Default for Panel {
    fn default() -> Self {
        let (channel, channel_error) = match csl_update::channel() {
            Ok(ch) => (ch, None),
            Err(e) => (Channel::Auto, Some(format!("无法读取下载渠道。{e:#}"))),
        };
        Self {
            #[cfg(test)]
            requests: None,
            channel,
            channel_error,
            local: None,
            active: None,
            page: Page::Closed,
        }
    }
}

fn library_label(status: &Status) -> String {
    format!(
        "中文社区 {}　国际 CSL {}　单独更新 {} 项",
        status.versions[0], status.versions[1], status.singles
    )
}

#[derive(Default)]
enum Page {
    #[default]
    Closed,
    EnterKey(String),
    Running(Task, Receiver<anyhow::Result<Option<Preview>>>),
    Preview(Arc<Preview>),
    Confirm(Task),
    Failed(Task, String),
    Done,
}

#[derive(Clone)]
enum Task {
    Check(Target, Channel),
    Install(Arc<Preview>),
    Rollback,
    Restore,
}

impl Task {
    fn run(&self) -> anyhow::Result<Option<Preview>> {
        match self {
            Self::Check(target, channel) => csl_update::check(target, *channel).map(Some),
            Self::Install(package) => package.install().map(|()| None),
            Self::Rollback => csl_update::rollback().map(|()| None),
            Self::Restore => csl_update::restore_builtin().map(|()| None),
        }
    }

    fn label(&self) -> &'static str {
        match self {
            Self::Check(Target::Style(_), _) => "检查此样式更新",
            Self::Check(Target::All, _) => "检查全部样式库",
            Self::Check(Target::Library(Library::Chinese), _) => "检查中文样式库",
            Self::Check(Target::Library(Library::International), _) => "检查国际样式库",
            Self::Install(_) => "安装样式更新",
            Self::Rollback => "回退上一版",
            Self::Restore => "恢复内置库",
        }
    }
}

impl Panel {
    pub(super) fn is_open(&self) -> bool {
        !matches!(self.page, Page::Closed)
    }

    pub(super) fn check_style(&mut self, key: Option<&str>, query: &str) {
        if let Some(key) = key {
            self.start(Task::Check(Target::Style(key.to_owned()), self.channel));
        } else {
            self.page = Page::EnterKey(if csl_update::valid_key(query.trim()) {
                query.trim().to_owned()
            } else {
                String::new()
            });
        }
    }

    pub(super) fn settings(&mut self, ui: &mut egui::Ui) {
        let p = palette(ui);
        let local = self.local.get_or_insert_with(csl_update::status);
        ui.label(library_label(local));
        if local.pending {
            ui.colored_label(p.accent, "已有更改，重启引文助手后生效。");
        }
        if let Some(warning) = &local.warning {
            ui.colored_label(p.status_ink(p.warning), warning);
        }
        let rollback = local.rollback;
        let restore = local.updated || local.warning.is_some();
        ui.horizontal_wrapped(|ui| {
            ui.label("单刊下载渠道");
            if widgets::segmented(
                ui,
                "csl_channel",
                &mut self.channel,
                &[
                    (Channel::Auto, "自动选择"),
                    (Channel::GitHub, "GitHub"),
                    (Channel::JsDelivr, "jsDelivr"),
                ],
                318.,
            ) {
                #[cfg(test)]
                if self.requests.is_some() {
                    return;
                }
                self.channel_error = csl_update::save_channel(self.channel)
                    .err()
                    .map(|e| format!("下载渠道仅本次生效。{e:#}"));
            }
        });
        if let Some(error) = &self.channel_error {
            ui.colored_label(p.status_ink(p.warning), error);
        }
        ui.horizontal_wrapped(|ui| {
            for (label, target) in [
                ("检查中文库", Target::Library(Library::Chinese)),
                ("检查国际库", Target::Library(Library::International)),
                ("全部检查", Target::All),
            ] {
                if ui.add(widgets::button(label)).clicked() {
                    self.start(Task::Check(target, self.channel));
                }
            }
            if ui.add(widgets::button("按样式键检查…")).clicked() {
                self.page = Page::EnterKey(String::new());
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (task, enabled) in [(Task::Rollback, rollback), (Task::Restore, restore)] {
                if ui
                    .add_enabled(enabled, widgets::button(task.label()))
                    .clicked()
                {
                    self.page = Page::Confirm(task);
                }
            }
        });
        ui.colored_label(
            p.text_dim,
            "整库从 GitHub 获取。检查时下载有变化的库或指定样式，确认后安装。文稿留在本机。",
        );
    }

    fn start(&mut self, task: Task) {
        #[cfg(test)]
        if let (Some(log), Task::Check(target, channel)) = (&mut self.requests, &task) {
            log.push((target.clone(), *channel));
            return;
        }
        if self.active.is_none()
            && matches!(task, Task::Install(_) | Task::Rollback | Task::Restore)
        {
            // 同一进程可连续更新多次，保留首次写入前实际在用的版本。
            let local = self.local.get_or_insert_with(csl_update::status);
            if !local.pending && local.warning.is_none() {
                self.active = Some(library_label(local));
            }
        }
        let (tx, rx) = mpsc::channel();
        self.page = Page::Running(task.clone(), rx);
        std::thread::spawn(move || {
            let _ = tx.send(task.run());
        });
    }

    fn poll(&mut self) {
        let Page::Running(task, rx) = &self.page else {
            return;
        };
        let result = match rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("更新任务意外结束。")),
            Ok(result) => result,
        };
        self.page = match result {
            Ok(Some(info)) => Page::Preview(Arc::new(info)),
            Ok(None) => {
                self.local = Some(csl_update::status());
                Page::Done
            }
            Err(error) => Page::Failed(task.clone(), format!("{error:#}")),
        };
    }

    pub(super) fn show(&mut self, ctx: &egui::Context) {
        if !self.is_open() {
            return;
        }
        self.poll();
        if matches!(self.page, Page::Running(..)) {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        let mut close = false;
        let mut submit = None;
        let writing = matches!(
            self.page,
            Page::Running(Task::Install(_) | Task::Rollback | Task::Restore, _)
        );
        let modal = widgets::dialog(ctx, "style_updates", |ui| {
            ui.set_width(530.);
            widgets::apply_control_spacing(ui.spacing_mut());
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            let p = palette(ui);
            let action = match &mut self.page {
                Page::Closed => unreachable!(),
                Page::EnterKey(value) => {
                    widgets::dialog_title(ui, "按样式键检查");
                    ui.label("输入完整样式键。中文社区以 zh: 开头，国际 CSL 以 intl: 开头。");
                    ui.add_sized(
                        [ui.available_width(), widgets::CONTROL_HEIGHT],
                        widgets::text_input(
                            value,
                            "例如 zh:管理世界 或 intl:journal-of-finance",
                            egui::Id::unique("style_key"),
                        ),
                    )
                    .accessible_name("样式键");
                    ui.colored_label(p.text_dim, "点击检查后联网查询这个样式。");
                    Some((
                        "检查此样式更新",
                        Task::Check(Target::Style(value.trim().to_owned()), self.channel),
                        csl_update::valid_key(value.trim()),
                    ))
                }
                Page::Running(task, _) => {
                    ui.horizontal(|ui| {
                        widgets::progress_mark(ui, p.accent);
                        widgets::dialog_title(ui, &format!("正在{}…", task.label()));
                    });
                    if let Task::Check(Target::Style(key), _) = task {
                        ui.add(egui::Label::new(key.as_str()).truncate())
                            .on_hover_text(key.as_str());
                    }
                    if writing {
                        return;
                    }
                    None
                }
                Page::Preview(info) => {
                    let changed = info.changed();
                    widgets::dialog_title(
                        ui,
                        if changed {
                            "确认样式更新"
                        } else {
                            "样式检查完成"
                        },
                    );
                    egui::ScrollArea::vertical()
                        .max_height(260.)
                        .show(ui, |ui| {
                            ui.label(&info.summary);
                            if info.cached_branch {
                                ui.colored_label(
                                    p.status_ink(p.warning),
                                    "本次使用 jsDelivr 分支缓存，可能滞后。请确认差异后再安装。",
                                );
                            }
                            if info.bytes > 0 {
                                ui.colored_label(
                                    p.text_dim,
                                    format!("已下载 {:.1} KiB", info.bytes as f64 / 1024.),
                                );
                            }
                        });
                    if changed {
                        ui.label("安装后重启引文助手生效，当前核查继续使用原版本。");
                    }
                    changed.then(|| ("安装更新", Task::Install(info.clone()), true))
                }
                Page::Confirm(task) => {
                    widgets::dialog_title(ui, task.label());
                    let message = if matches!(task, Task::Rollback) {
                        "将样式库回退到上一个保存的版本。"
                    } else {
                        "将停用已安装的整库和单个样式，恢复程序内置的样式库。"
                    };
                    ui.label(message);
                    ui.colored_label(p.text_dim, "重启引文助手后生效。");
                    Some((task.label(), task.clone(), true))
                }
                Page::Failed(task, message) => {
                    widgets::dialog_title(ui, &format!("{}失败", task.label()));
                    egui::ScrollArea::vertical()
                        .max_height(240.)
                        .show(ui, |ui| {
                            ui.colored_label(p.status_ink(p.error), message.as_str());
                        });
                    if matches!(task, Task::Check(..)) {
                        ui.colored_label(p.text_dim, "本机样式库未更改。请检查网络或稍后重试。");
                    }
                    Some(("重试", task.clone(), true))
                }
                Page::Done => {
                    widgets::dialog_title(ui, "已保存样式库更改");
                    let local = self.local.as_ref().unwrap();
                    if let Some(warning) = &local.warning {
                        ui.colored_label(p.status_ink(p.warning), warning);
                    } else if local.pending {
                        let active = self.active.as_deref().unwrap_or("本次启动时载入的样式库");
                        ui.label(format!("当前使用　{active}"));
                        ui.label(format!("重启引文助手后使用　{}", library_label(local)));
                    } else {
                        ui.label(format!("当前使用　{}", library_label(local)));
                        ui.colored_label(p.text_dim, "当前样式与已保存的版本一致，无需重启。");
                    }
                    None
                }
            };
            ui.separator();
            widgets::dialog_actions(ui, |ui| {
                if let Some((label, task, enabled)) = action {
                    if widgets::primary_action(ui, label, enabled).clicked() {
                        submit = Some(task);
                    }
                    close = ui.add(widgets::button("取消")).clicked();
                } else {
                    close = ui.add(widgets::button("关闭")).clicked();
                }
            });
        });
        if !writing && (close || modal.should_close()) {
            self.page = Page::Closed;
            ctx.request_repaint();
        } else if let Some(task) = submit {
            self.start(task);
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_check_keeps_the_key_for_retry_and_does_not_apply_anything() {
        let (tx, rx) = mpsc::channel();
        let key = "intl:journal-of-finance";
        let mut panel = Panel {
            page: Page::Running(
                Task::Check(Target::Style(key.to_owned()), Channel::Auto),
                rx,
            ),
            ..Default::default()
        };
        panel.poll();
        assert!(matches!(panel.page, Page::Running(_, _)));
        tx.send(Err(anyhow::anyhow!("网络不可用"))).unwrap();
        panel.poll();
        assert!(
            matches!(&panel.page, Page::Failed(Task::Check(Target::Style(k),Channel::Auto), detail)
            if k == key && detail.contains("网络不可用"))
        );
    }

    #[test]
    fn long_errors_and_confirmation_actions_fit_small_windows() {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            ctx.set_theme(theme);
            ctx.set_fonts(theme::configure_fonts(&ctx));
            apply_style(&ctx, theme);
            for (page, button) in [
                (
                    Page::Failed(
                        Task::Check(Target::All, Channel::Auto),
                        "模拟连接失败。".repeat(300),
                    ),
                    "重试",
                ),
                (Page::Confirm(Task::Rollback), "回退上一版"),
                (Page::Confirm(Task::Restore), "恢复内置库"),
                (Page::Done, "关闭"),
            ] {
                let mut panel = Panel {
                    page,
                    local: Some(Status {
                        rollback: true,
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(920., 700.));
                let mut frame = || {
                    test_frame::pass(
                        ctx.clone(),
                        egui::RawInput {
                            screen_rect: Some(screen),
                            ..Default::default()
                        },
                        |ctx| panel.show(ctx),
                    )
                };
                let _ = frame();
                let _ = frame();
                assert!(frame().shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t)
                    if t.galley.job.text == button
                        && s.clip_rect.intersect(screen).expand(1.).contains_rect(t.visual_bounding_rect()))),
                    "{theme:?} 下「{button}」应完整可见");
            }
        }
    }
}
