//! 按需核验本机文献库。结果仅属于当前文稿，不回填核查和排版数据。
mod compare;
mod local;

use crate::parse::{base_year, doi, first_year, normalize_surname};
use crate::{BibliographicRecord, CheckResult, CitationStatus};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Creator {
    creator_type: String,
    name: String,
    first_name: String,
    last_name: String,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    #[serde(skip)]
    key: String,
    #[serde(rename = "itemType")]
    kind: String,
    #[serde(default)]
    creators: Vec<Creator>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    publication_title: String,
    #[serde(default)]
    publisher: String,
    #[serde(default)]
    date: String,
    #[serde(default)]
    issue: String,
    #[serde(default)]
    volume: String,
    #[serde(default)]
    pages: String,
    #[serde(default, rename = "DOI")]
    doi: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct Fields {
    pub authors: String,
    pub year: String,
    pub title: String,
    pub journal: String,
    pub volume: String,
    pub issue: String,
    pub pages: String,
    pub doi: String,
}

impl Fields {
    pub fn rows(&self) -> [(&'static str, &str); 8] {
        [
            ("作者", &self.authors),
            ("年份", &self.year),
            ("题名", &self.title),
            ("刊名 / 出版社", &self.journal),
            ("卷", &self.volume),
            ("期", &self.issue),
            ("页码 / 文章号", &self.pages),
            ("DOI", &self.doi),
        ]
    }

    fn original(b: &BibliographicRecord) -> Self {
        let value = |s: &Option<String>| s.clone().unwrap_or_default();
        Self {
            authors: b.authors.join("、"),
            year: value(&b.year),
            title: value(&b.title),
            journal: value(&b.container),
            volume: value(&b.volume),
            issue: value(&b.issue),
            pages: value(&b.pages),
            doi: b.doi_for_lookup().unwrap_or_default(),
        }
    }
}

struct Work {
    item_key: String,
    kind: String,
    authors: Vec<String>,
    initials: Vec<String>,
    title: String,
    fields: Fields,
}

impl From<Item> for Work {
    fn from(item: Item) -> Self {
        let mut authors = Vec::new();
        let mut initials = Vec::new();
        let mut names = Vec::new();
        for a in item
            .creators
            .into_iter()
            .filter(|a| a.creator_type == "author")
        {
            if !a.last_name.is_empty()
                && !a.first_name.is_empty()
                && a.last_name
                    .chars()
                    .chain(a.first_name.chars())
                    .all(|c| matches!(c, '一'..='鿿'))
            {
                let full = format!("{}{}", a.last_name, a.first_name);
                authors.push(normalize_surname(&full));
                initials.push(String::new());
                names.push(full);
                continue;
            }
            let family = if a.last_name.is_empty() {
                a.name
            } else {
                a.last_name
            };
            authors.push(normalize_surname(&family));
            let letters: String = a
                .first_name
                .split([' ', '.', '-'])
                .filter_map(|s| s.chars().find(|c| c.is_alphabetic()))
                .collect();
            initials.push(normalize_surname(&letters));
            names.push(if a.first_name.is_empty() {
                family
            } else {
                format!("{family}, {}", a.first_name)
            });
        }
        let title = compare::key(&item.title);
        let year = first_year(&item.date)
            .map(|m| m.as_str().to_owned())
            .unwrap_or_default();
        Self {
            item_key: item.key,
            kind: item.kind,
            authors,
            initials,
            title,
            fields: Fields {
                authors: names.join("；"),
                year,
                title: item.title,
                journal: if item.publication_title.is_empty() {
                    item.publisher
                } else {
                    item.publication_title
                },
                volume: item.volume,
                issue: item.issue,
                pages: item.pages,
                doi: doi::field(&item.doi).unwrap_or(item.doi),
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Status {
    Doi,
    Title,
    Candidate,
    NotFound,
    Corroboration,
    Suggestion,
    Unresolved,
}
impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Doi => "DOI 对应",
            Self::Title => "题名等对应",
            Self::Candidate => "仅候选",
            Self::NotFound => "未找到",
            Self::Corroboration => "文末有佐证",
            Self::Suggestion => "库内候选",
            Self::Unresolved => "待核对",
        }
    }
    pub fn identified(self) -> bool {
        matches!(self, Self::Doi | Self::Title)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Evidence {
    /// 仅供桌面端定位个人库的文献条目，导出时省略。
    #[serde(skip)]
    pub item_key: String,
    #[serde(skip)]
    pub reference_id: Option<usize>,
    pub fields: Fields,
    pub reason: String,
    pub differences: Vec<&'static str>,
}

impl Evidence {
    pub fn select_uri(&self) -> Option<String> {
        let key = &self.item_key;
        (key.len() == 8
            && key
                .bytes()
                .all(|b| matches!(b, b'2'..=b'9' | b'A'..=b'N' | b'P'..=b'Z')))
        .then(|| format!("zotero://select/library/items/{key}"))
    }
}

#[derive(Debug, Serialize)]
pub struct Row {
    pub id: usize,
    pub location: String,
    pub original: String,
    pub fields: Fields,
    pub status: Status,
    pub evidence: Vec<Evidence>,
    pub note: String,
    pub doi_available: bool,
}
impl Row {
    pub fn attention(&self) -> bool {
        self.status == Status::Candidate
            || !self.note.is_empty()
            || self.evidence.iter().any(|e| !e.differences.is_empty())
    }
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub version: u64,
    pub library_size: usize,
    pub references: Vec<Row>,
    pub questions: Vec<Row>,
}

/// 显式核验一次。个人库快照只在比对期间驻留内存。
pub fn verify(result: &CheckResult) -> anyhow::Result<Report> {
    verify_while(result, || true)
}

/// 桌面端在每页请求前检查当前任务是否仍有效。
pub fn verify_while(result: &CheckResult, active: impl Fn() -> bool) -> anyhow::Result<Report> {
    let (version, items) = local::read(&active)?;
    anyhow::ensure!(active(), "已停止核验");
    Ok(compare_library(result, version, items))
}

fn compare_library(result: &CheckResult, version: u64, items: Vec<Item>) -> Report {
    let works: Vec<_> = items.into_iter().map(Work::from).collect();
    let references: Vec<_> = result
        .bibliography
        .iter()
        .zip(&result.references)
        .map(|(b, r)| compare::reference(b, r, &works))
        .collect();
    let by_id: HashMap<_, _> = references.iter().map(|r| (r.id, r)).collect();
    let questions = result
        .citations
        .iter()
        .filter(|c| c.status != CitationStatus::Matched)
        .map(|c| {
            let mut evidence = Vec::new();
            let mut note = format!("{}　{}", c.status.as_str(), c.message);
            let mut status = Status::Unresolved;
            for id in c
                .candidate_reference_ids
                .iter()
                .filter(|_| c.number.is_none())
            {
                let r = by_id[id];
                if r.status.identified() {
                    let mut e = r.evidence[0].clone();
                    e.reason = format!("文末 #{id} · {}　{}", r.status.label(), r.original);
                    if !e.fields.authors.is_empty()
                        && !e.fields.year.is_empty()
                        && !r.fields.authors.is_empty()
                        && !r.fields.year.is_empty()
                        && !e.differences.iter().any(|f| matches!(*f, "作者" | "年份"))
                    {
                        status = Status::Corroboration;
                    }
                    evidence.push(e);
                }
            }
            let year = c.year.as_deref().map(base_year).unwrap_or_default();
            if c.number.is_none() && !c.authors.is_empty() && !year.is_empty() {
                for w in &works {
                    let ok = if c.et_al {
                        w.authors.len() > c.authors.len() && w.authors.starts_with(&c.authors)
                    } else {
                        c.authors == w.authors
                    };
                    let conflict = c.initials.iter().any(|(i, given)| {
                        given
                            .as_ref()
                            .zip(w.initials.get(*i))
                            .is_some_and(|(g, z)| !z.starts_with(g) && !g.starts_with(z))
                    });
                    if !ok || conflict || w.fields.year != year || w.title.is_empty() {
                        continue;
                    }
                    if let Some(e) = evidence
                        .iter_mut()
                        .find(|e| e.item_key == w.item_key && e.fields == w.fields)
                    {
                        if e.differences.iter().any(|f| matches!(*f, "作者" | "年份")) {
                            e.reason.push_str(
                                "　库内署名或年份与文末有差异，按正文检索也找到这条候选。",
                            );
                            status = Status::Suggestion;
                        }
                        continue;
                    }
                    evidence.push(Evidence {
                        item_key: w.item_key.clone(),
                        reference_id: None,
                        fields: w.fields.clone(),
                        reason: "按署名和年份找到的候选，请确认作者全名、文献及版本".into(),
                        differences: vec![],
                    });
                    status = Status::Suggestion;
                }
            }
            if c.number.is_some() {
                note.push_str("　库内记录无法确定本稿编号顺序。");
            } else if evidence.is_empty() {
                note.push_str("　库内暂未找到更多依据。");
            } else if status == Status::Unresolved {
                note.push_str("　库内与文末的作者或年份尚待核实。");
            }
            Row {
                id: c.citation_id,
                location: c.paragraph.location.clone(),
                original: c.raw.clone(),
                fields: Fields {
                    authors: c.authors.join("、"),
                    year: c.year.clone().unwrap_or_default(),
                    ..Default::default()
                },
                status,
                evidence,
                note,
                doi_available: false,
            }
        })
        .collect();
    Report {
        version,
        library_size: works.len(),
        references,
        questions,
    }
}

#[cfg(test)]
mod tests;
