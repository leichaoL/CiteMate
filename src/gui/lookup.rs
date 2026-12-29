//! 检索词和 DOI 只在点击目标站点时交给默认浏览器。
mod ideas;
#[cfg(test)]
mod tests;

use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use citemate::{BibliographicRecord, LookupSource};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Query {
    label: String,
    term: String,
    title: bool,
    chinese: bool,
    doi: Option<String>,
}

fn has_han(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '\u{3400}'..='\u{9fff}' | '\u{20000}'..='\u{2fa1f}'))
}

impl Query {
    fn reference(record: &BibliographicRecord) -> Self {
        let term = record
            .title
            .clone()
            .or_else(|| record.doi.clone())
            .unwrap_or_else(|| {
                record
                    .authors
                    .iter()
                    .chain(&record.year)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" ")
            });
        Self {
            label: format!("文献 {}", record.id),
            term,
            title: record.title.is_some(),
            chinese: record.chinese,
            doi: record.doi_for_lookup(),
        }
    }

    fn keyword(label: String, term: String) -> Self {
        Self {
            label,
            chinese: has_han(&term),
            term,
            title: false,
            doi: None,
        }
    }
}

fn queries(res: &CheckResult, row: &AuditRow) -> Vec<Query> {
    let mut queries = Vec::new();
    let mut ids = Vec::new();
    for (i, source) in row.lookup_sources.iter().enumerate() {
        match source {
            LookupSource::Reference(id) => ids.push(*id),
            LookupSource::Field { title, doi } => {
                let term = title.as_ref().or(doi.as_ref()).unwrap();
                queries.push(Query {
                    label: format!("域条目 {}", i + 1),
                    term: term.clone(),
                    title: title.is_some(),
                    chinese: has_han(term),
                    doi: doi.clone(),
                });
            }
        }
    }
    let citation = row.citation_id.map(|id| &res.citations[id - 1]);
    let row_ids = row.reference_ids();
    let references = row_ids
        .iter()
        .copied()
        .chain(citation.into_iter().flat_map(|c| {
            c.matched_reference_ids
                .iter()
                .chain(&c.candidate_reference_ids)
                .copied()
        }));
    for id in references {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    for id in ids {
        if let Some(b) = id.checked_sub(1).and_then(|i| res.bibliography.get(i)) {
            let q = Query::reference(b);
            if !q.term.is_empty() || q.doi.is_some() {
                queries.push(q);
            }
        }
    }
    if let Some(c) = citation.filter(|c| {
        c.year.is_some()
            && (queries.iter().all(|q| q.term.is_empty()) || !c.candidate_reference_ids.is_empty())
    }) {
        queries.push(Query::keyword(
            "引文".into(),
            c.authors
                .iter()
                .chain(&c.year)
                .cloned()
                .collect::<Vec<_>>()
                .join(" "),
        ));
    }
    if queries.is_empty() {
        queries.push(Query::keyword("检索词".into(), String::new()));
    }
    queries
}

#[derive(Clone, Copy)]
enum Search {
    Cnki,
    Scholar,
    Crossref,
    Ncpssd,
    Ideas,
    Parameter(&'static str),
}

type Site = (&'static str, Search);
const SHORTCUTS: [Site; 2] = [("知网", Search::Cnki), ("谷歌学术", Search::Scholar)];
const CHINESE: (&str, &[Site]) = (
    "中文文献",
    &[
        (
            "万方数据",
            Search::Parameter("https://s.wanfangdata.com.cn/paper?q="),
        ),
        ("维普", Search::Parameter("https://www.cqvip.com/search?k=")),
        (
            "百度学术",
            Search::Parameter("https://xueshu.baidu.com/s?wd="),
        ),
        ("国家哲学社会科学文献中心", Search::Ncpssd),
    ],
);
const INTERNATIONAL: (&str, &[Site]) = (
    "国际文献",
    &[
        ("Crossref", Search::Crossref),
        (
            "Semantic Scholar",
            Search::Parameter("https://www.semanticscholar.org/search?q="),
        ),
    ],
);
const ECONOMICS: (&str, &[Site]) = (
    "经管专业",
    &[
        (
            "SSRN",
            Search::Parameter("https://papers.ssrn.com/sol3/results.cfm?txtKey_Words="),
        ),
        ("IDEAS/RePEc", Search::Ideas),
    ],
);

impl Search {
    fn url(self, term: &str, title: bool) -> std::io::Result<String> {
        let text = term.trim();
        let term = utf8_percent_encode(text, NON_ALPHANUMERIC);
        Ok(match self {
            Self::Cnki => {
                let order = if title { "TI" } else { "SU" };
                format!("https://kns.cnki.net/kns8s/defaultresult/index?korder={order}&kw={term}")
            }
            Self::Scholar if title => {
                format!("https://scholar.google.com/scholar?hl=zh-CN&q=%22{term}%22")
            }
            Self::Scholar => format!("https://scholar.google.com/scholar?hl=zh-CN&q={term}"),
            Self::Ncpssd => ncpssd(text, title),
            Self::Crossref => {
                format!("https://search.crossref.org/search/works?q={term}&from_ui=yes")
            }
            Self::Ideas => return ideas::url(text),
            Self::Parameter(base) => format!("{base}{term}"),
        })
    }

    fn open(self, ui: &mut egui::Ui, term: &str, title: bool) {
        let error_id = ui.make_persistent_id(("search_error", term));
        match self.url(term, title) {
            Ok(url) => {
                ui.data_mut(|d| d.remove::<String>(error_id));
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                egui::Popup::close_all(ui.ctx());
            }
            Err(error) => {
                ui.data_mut(|d| {
                    d.insert_temp(
                        error_id,
                        format!("无法打开 CitMateData 中的 IDEAS 检索页。{error}"),
                    )
                });
            }
        }
    }
}

// 按文献中心首页的 Basicsearch 格式，把表达式、显示名称和关键词分别编码。
fn ncpssd(text: &str, title: bool) -> String {
    let mut keyword = String::new();
    for c in text.chars() {
        if r#"+-!(){}[]^"~*?:\/"#.contains(c) {
            keyword.push('\\');
        }
        keyword.push(c);
    }
    let keyword = keyword.replace("&&", "\\&&").replace("||", "\\||");
    let (fields, label): (&[&str], _) = if title {
        (&["IKTE", "IKPYTE", "IKET"], "题名")
    } else {
        (&["IKTE", "IKPYTE", "IKST", "IKET", "IKSE"], "题名/关键词")
    };
    let expression = fields
        .iter()
        .map(|f| format!("{f}=\"{keyword}\""))
        .collect::<Vec<_>>()
        .join(" OR ");
    let encode = |s: &str| utf8_percent_encode(&STANDARD.encode(s), NON_ALPHANUMERIC).to_string();
    let search = encode(&format!("({expression})"));
    let name = encode(&format!("{label}=\"{text}\""));
    let keys = encode(&keyword);
    format!("https://www.ncpssd.org/Literature/articlelist?sType=0&search={search}&searchname={name}&nav=0&ajaxKeys={keys}")
}

fn doi_url(doi: &str) -> Option<String> {
    let (prefix, suffix) = doi.strip_prefix("10.")?.split_once('/')?;
    if !(4..=9).contains(&prefix.len())
        || !prefix.bytes().all(|b| b.is_ascii_digit())
        || suffix.is_empty()
        || suffix.chars().any(|c| c.is_whitespace() || c.is_control())
        || suffix.split('/').any(|part| matches!(part, "." | ".."))
    {
        return None;
    }
    const ENCODE: &percent_encoding::AsciiSet = &NON_ALPHANUMERIC
        .remove(b'/')
        .remove(b'.')
        .remove(b'-')
        .remove(b'_');
    let path = utf8_percent_encode(doi, ENCODE);
    Some(format!("https://doi.org/{path}"))
}

pub(super) fn row(ui: &mut egui::Ui, res: &CheckResult, row: &AuditRow) {
    show(ui, &queries(res, row));
}

pub(super) fn reference(ui: &mut egui::Ui, record: &BibliographicRecord) {
    show(ui, &[Query::reference(record)]);
}

pub(super) const HEIGHT: f32 = widgets::CONTROL_HEIGHT;

fn actions(ui: &mut egui::Ui, query: &Query, term: &str) {
    let title = query.title && term == query.term;
    let enabled = !term.trim().is_empty();
    for (name, site) in SHORTCUTS {
        if ui
            .add_enabled(enabled, widgets::button(name))
            .on_hover_text(format!("用{name}检索「{term}」"))
            .clicked()
        {
            site.open(ui, term, title);
        }
    }
    widgets::popup_button(ui, "更多网站", false, egui::PopupKind::Menu, |ui| {
        ui.set_width(230.);
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
            if let Some(url) = query.doi.as_deref().and_then(doi_url) {
                if ui
                    .add(widgets::button("打开原文"))
                    .on_hover_text(&url)
                    .clicked()
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                    egui::Popup::close_all(ui.ctx());
                }
                ui.separator();
            }
            let chinese = if query.term.is_empty() {
                has_han(term)
            } else {
                query.chinese
            };
            let groups = if chinese {
                [CHINESE, INTERNATIONAL, ECONOMICS]
            } else {
                [INTERNATIONAL, ECONOMICS, CHINESE]
            };
            for (heading, sites) in groups {
                ui.label(
                    egui::RichText::new(heading)
                        .size(12.)
                        .color(palette(ui).text_dim),
                );
                for &(name, site) in sites {
                    if ui
                        .add_enabled(enabled, widgets::button(name))
                        .on_hover_text(format!("用{name}检索「{term}」"))
                        .clicked()
                    {
                        site.open(ui, term, title);
                    }
                }
            }
            let error_id = ui.make_persistent_id(("search_error", term));
            if let Some(error) = ui.data_mut(|d| d.get_temp::<String>(error_id)) {
                let p = palette(ui);
                ui.colored_label(p.status_ink(p.error), error);
            }
        });
    });
}

fn show(ui: &mut egui::Ui, queries: &[Query]) {
    let id = ui.make_persistent_id(("lookup", queries));
    let mut selected = ui.data_mut(|d| d.get_temp::<usize>(id)).unwrap_or(0);
    ui.scope(|ui| {
        widgets::apply_control_spacing(ui.spacing_mut());
        let buttons_width = 252.;
        // 检索框要给首尾图标和 18px 的中文提示留出空间。
        let picker_width = if queries.len() > 1 {
            102. + widgets::CONTROL_GAP
        } else {
            0.
        };
        let narrow = ui.available_width() < buttons_width + picker_width + 198.;
        let term = ui
            .horizontal(|ui| {
                if queries.len() > 1 {
                    widgets::combo(id, "检索对象")
                        .width(102.)
                        .selected_text(&queries[selected].label)
                        .show_ui(ui, |ui| {
                            ui.set_width(420.);
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                            for (index, q) in queries.iter().enumerate() {
                                let mut detail = format!("{}　{}", q.label, q.term);
                                if let Some(doi) = &q.doi {
                                    detail.push_str(&format!("　DOI {doi}"));
                                }
                                if widgets::select_value(ui, &mut selected, index, &detail)
                                    .on_hover_text(&detail)
                                    .clicked()
                                {
                                    ui.data_mut(|d| d.insert_temp(id, index));
                                }
                            }
                        });
                }
                let q = &queries[selected];
                let key = id.with(selected);
                let mut term = ui
                    .data_mut(|d| d.get_temp::<String>(key))
                    .unwrap_or_else(|| q.term.clone());
                let width = ui.available_width() - if narrow { 0. } else { buttons_width };
                let edit = ui
                    .add_sized(
                        [width.min(560.), HEIGHT],
                        widgets::search_input(&mut term, "输入题名或作者", key.with("input")),
                    )
                    .accessible_name("检索题名或作者");
                if edit.changed() {
                    ui.data_mut(|d| d.insert_temp(key, term.clone()));
                }
                edit.on_hover_text(format!("点击站点时仅发送检索词。可直接修改。\n{term}"));
                if !narrow {
                    actions(ui, q, &term);
                }
                term
            })
            .inner;
        if narrow {
            ui.horizontal(|ui| actions(ui, &queries[selected], &term));
        }
    });
}
