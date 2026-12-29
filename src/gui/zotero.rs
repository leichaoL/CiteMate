//! 结果页持有本次核验任务。文献和引文证据只在原复核位置显示。
use super::{widgets::*, *};
use citemate::zotero::{Evidence, Report, Row, Status};
use std::sync::mpsc::{self, TryRecvError};

type Reply = Result<Report, String>;

#[cfg(test)]
pub(super) type TestRequest = (mpsc::Sender<Reply>, std::sync::Weak<()>);

#[derive(Default)]
pub(super) struct Panel {
    state: State,
    #[cfg(test)]
    pub(super) requests: Option<Vec<TestRequest>>,
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Loading {
        rx: Receiver<Reply>,
        _active: Arc<()>,
    },
    Ready(Report),
    Failed(String),
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Filter {
    #[default]
    All,
    Review,
    Candidates,
    Doi,
    Missing,
}

impl Filter {
    pub(super) fn accepts(self, row: &Row) -> bool {
        match self {
            Self::All => true,
            Self::Review => row.attention(),
            Self::Candidates => row.status == Status::Candidate,
            Self::Doi => row.doi_available,
            Self::Missing => row.status == Status::NotFound,
        }
    }
    fn label(self, refs: &[Row]) -> String {
        let name = match self {
            Self::All => "全部文献",
            Self::Review => "待核对文献",
            Self::Candidates => "仅候选",
            Self::Doi => "库有 DOI",
            Self::Missing => "库内未找到",
        };
        format!("{name} {}", refs.iter().filter(|r| self.accepts(r)).count())
    }
}

pub(super) enum Action {
    Show(Filter),
    Refresh,
}

impl Panel {
    pub(super) fn report(&self) -> Option<&Report> {
        match &self.state {
            State::Ready(r) => Some(r),
            _ => None,
        }
    }

    fn start(&mut self, ctx: &egui::Context, doc: &Arc<CheckedDocument>) {
        let (tx, rx) = mpsc::channel();
        let token = Arc::new(());
        let active = Arc::downgrade(&token);
        self.state = State::Loading { rx, _active: token };
        #[cfg(test)]
        if let Some(requests) = &mut self.requests {
            requests.push((tx, active));
            return;
        }
        let doc = doc.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = citemate::zotero::verify_while(&doc.result, || active.strong_count() != 0)
                .map_err(|e| format!("{e:#}"));
            if tx.send(result).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    pub(super) fn poll(&mut self, ctx: &egui::Context, doc: &Arc<CheckedDocument>) -> bool {
        if matches!(self.state, State::Idle) {
            self.start(ctx, doc);
        }
        let State::Loading { rx, .. } = &self.state else {
            return false;
        };
        self.state = match rx.try_recv() {
            Ok(Ok(report)) => State::Ready(report),
            Ok(Err(msg)) => State::Failed(msg),
            Err(TryRecvError::Disconnected) => State::Failed("核验任务意外结束，请重试。".into()),
            Err(TryRecvError::Empty) => return false,
        };
        true
    }

    pub(super) fn bar(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Arc<CheckedDocument>,
        scope: Option<Filter>,
    ) -> Option<Action> {
        let p = palette(ui);
        let mut action = None;
        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL_HEIGHT);
            ui.colored_label(p.text_dim, "Zotero");
            match &self.state {
                State::Idle => unreachable!(),
                State::Loading { .. } => {
                    progress_mark(ui, p.accent);
                    ui.colored_label(p.text_dim, "正在核验个人库…");
                }
                State::Failed(message) => {
                    if ui.add(button("重试")).clicked() {
                        action = Some(Action::Refresh);
                    }
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(message).color(p.status_ink(p.warning)),
                        )
                        .truncate(),
                    )
                    .on_hover_text(message);
                }
                State::Ready(report) => {
                    let refs = &report.references;
                    let count = refs.iter().filter(|r| r.status.identified()).count();
                    ui.label(format!("库内对应 {count} / {}", refs.len()))
                        .on_hover_text(format!(
                            "个人库 {} 条。仅提供核对依据，不计入稿内匹配。",
                            report.library_size
                        ));
                    if report.library_size == 0 {
                        ui.colored_label(p.text_dim, "个人库中暂无可核验的文献");
                    } else if let Some(current) = scope {
                        combo("zotero_scope", "文献库筛选")
                            .width(170.)
                            .selected_text(current.label(refs))
                            .show_ui(ui, |ui| {
                                for filter in [
                                    Filter::All,
                                    Filter::Review,
                                    Filter::Candidates,
                                    Filter::Doi,
                                    Filter::Missing,
                                ] {
                                    if ui
                                        .add(menu_choice(filter.label(refs), current == filter))
                                        .clicked()
                                    {
                                        action = Some(Action::Show(filter));
                                        ui.close();
                                    }
                                }
                            });
                    } else {
                        let filter = if refs.iter().any(Row::attention) {
                            Filter::Review
                        } else {
                            Filter::All
                        };
                        if ui
                            .add(button(filter.label(refs)))
                            .on_hover_text("在文献与引用中查看，差异和候选由你核对")
                            .clicked()
                        {
                            action = Some(Action::Show(filter));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(button("重新核验")).clicked() {
                            action = Some(Action::Refresh);
                        }
                    });
                }
            }
        });
        if matches!(action, Some(Action::Refresh)) {
            self.start(ui.ctx(), doc);
        }
        action
    }
}

pub(super) fn matches(row: &Row, q: &str) -> bool {
    let has = |text: &str| text.to_lowercase().contains(q);
    q == format!("#{}", row.id)
        || has(&row.note)
        || row
            .evidence
            .iter()
            .any(|e| has(&e.reason) || e.fields.rows().iter().any(|(_, v)| has(v)))
}

fn field_name(field: &str) -> &str {
    match field {
        "期" => "期号",
        "卷" => "卷号",
        "页码 / 文章号" => "页码或文章号",
        other => other,
    }
}

pub(super) fn hint(row: &Row) -> String {
    if row.status == Status::Candidate {
        return format!("{} 条候选", row.evidence.len());
    }
    if let Some(field) = row.evidence.first().and_then(|e| e.differences.first()) {
        return format!("{}不同", field_name(field));
    }
    if !row.note.is_empty() {
        return "核对版本或卷页".into();
    }
    if row.doi_available {
        return "库有 DOI".into();
    }
    String::new()
}

// egui 的网页入口在 Windows 上调用浏览器。条目链接直接交给系统协议处理器。
#[cfg(all(windows, not(test)))]
fn launch(_ctx: &egui::Context, uri: &str) -> std::io::Result<()> {
    use winapi::um::{
        shellapi::{ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SHELLEXECUTEINFOW},
        winuser::SW_SHOWNORMAL,
    };
    let file: Vec<u16> = uri.encode_utf16().chain([0]).collect();
    // 可选参数均为空，lpFile 在同步调用期间有效。
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI,
        lpFile: file.as_ptr(),
        nShow: SW_SHOWNORMAL,
        ..unsafe { std::mem::zeroed() }
    };
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(any(test, not(windows)))]
fn launch(ctx: &egui::Context, uri: &str) -> std::io::Result<()> {
    ctx.open_url(egui::OpenUrl::new_tab(uri));
    Ok(())
}

fn item_link(ui: &mut egui::Ui, evidence: &Evidence) {
    let Some(uri) = evidence.select_uri() else {
        ui.colored_label(palette(ui).text_dim, "条目标识无效");
        return;
    };
    let id = ui.make_persistent_id(("zotero_open_error", &evidence.item_key));
    if ui.add(button("在 Zotero 中查看")).clicked() {
        let error = launch(ui.ctx(), &uri)
            .err()
            .map(|e| format!("无法打开 Zotero 条目。{e}"));
        ui.data_mut(|data| data.insert_temp(id, error));
    }
    if let Some(Some(error)) = ui.data(|data| data.get_temp::<Option<String>>(id)) {
        ui.colored_label(palette(ui).status_ink(palette(ui).warning), error);
    }
}

fn candidate(ui: &mut egui::Ui, e: &Evidence, show_doi: bool) {
    let f = &e.fields;
    let mut parts = vec![
        f.authors.as_str(),
        f.year.as_str(),
        f.title.as_str(),
        f.journal.as_str(),
    ];
    if show_doi {
        parts.push(&f.doi);
    }
    parts.retain(|s| !s.is_empty());
    ui.add(egui::Label::new(parts.join(" · ")).wrap().selectable(true));
}

fn comparison(ui: &mut egui::Ui, row: &Row, e: &Evidence) {
    let p = palette(ui);
    for ((field, original), (_, other)) in row.fields.rows().into_iter().zip(e.fields.rows()) {
        if e.differences.contains(&field) {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    p.status_ink(p.warning),
                    format!("{}不同", field_name(field)),
                );
                ui.label(format!("原稿 {original}"));
                ui.label(format!("Zotero {other}"));
            });
        }
    }
    if row.status.identified() && !row.note.is_empty() {
        ui.label(&row.note);
        if row.fields.pages.is_empty() && !e.fields.pages.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if row.fields.volume.is_empty() && !e.fields.volume.is_empty() {
                    ui.label(format!("Zotero 卷号　{}", e.fields.volume));
                }
                ui.label(format!("Zotero 页码或文章号　{}", e.fields.pages));
            });
        }
    }
    if row.doi_available {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("库有 DOI　{}", e.fields.doi));
            if ui.add(button("复制 DOI")).clicked() {
                ui.ctx().copy_text(e.fields.doi.clone());
            }
        });
    }
}

pub(super) fn reference(ui: &mut egui::Ui, row: &Row) {
    if row.status == Status::Candidate && !row.note.is_empty() {
        ui.label(&row.note);
    }
    for (n, e) in row.evidence.iter().enumerate() {
        ui.push_id(("zotero_ref", row.id, n), |ui| {
            ui.horizontal_wrapped(|ui| {
                let label = if row.status == Status::Candidate {
                    format!("Zotero 候选 {} / {}", n + 1, row.evidence.len())
                } else {
                    format!("Zotero · {}", row.status.label())
                };
                ui.colored_label(palette(ui).text_dim, label)
                    .on_hover_text(&e.reason);
                item_link(ui, e);
            });
            if row.status == Status::Candidate {
                ui.label(&e.reason);
                candidate(ui, e, !e.differences.contains(&"DOI"));
            }
            comparison(ui, row, e);
        });
    }
}

pub(super) fn issues<'a>(
    ui: &mut egui::Ui,
    report: &Report,
    rows: impl Iterator<Item = &'a AuditRow>,
) {
    let mut refs = Vec::new();
    let mut shown = Vec::new();
    for row in rows {
        for id in row.reference_ids().iter() {
            if !refs.contains(id) {
                refs.push(*id);
            }
        }
        let Some(id) = row.citation_id else { continue };
        let Some(question) = report.questions.iter().find(|q| q.id == id) else {
            continue;
        };
        for (n, e) in question.evidence.iter().enumerate() {
            // 同组多处引文可指向同一条目。按条目和正文年份合并重复依据。
            let key = (&e.item_key, &question.fields.year, e.reference_id);
            if shown.contains(&key) {
                continue;
            }
            shown.push(key);
            ui.push_id(("zotero_cite", id, n), |ui| {
                if let Some(rid) = e.reference_id {
                    let reference = &report.references[rid - 1];
                    let text = if !question.fields.year.is_empty()
                        && !reference.fields.year.is_empty()
                        && !e.fields.year.is_empty()
                    {
                        format!(
                            "正文 {}　文末 #{rid} {}　Zotero {}",
                            question.fields.year, reference.fields.year, e.fields.year
                        )
                    } else {
                        format!("文末 #{rid} · Zotero {}", reference.status.label())
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(text);
                        item_link(ui, e);
                    });
                    comparison(ui, reference, e);
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(palette(ui).text_dim, "Zotero 候选 · 署名和年份相符");
                        item_link(ui, e);
                    });
                    candidate(ui, e, true);
                }
            });
        }
    }
    let multiple = refs.len() > 1;
    for id in refs {
        if !shown.iter().any(|(_, _, r)| *r == Some(id)) {
            let row = &report.references[id - 1];
            if multiple && !row.evidence.is_empty() {
                ui.small(format!("文末 #{id}"));
            }
            reference(ui, row);
        }
    }
}
