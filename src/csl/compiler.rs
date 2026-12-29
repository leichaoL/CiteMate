//! 内置目录和在线更新共用同一套期刊元数据、规则与父样式解析。
use super::definition::{self, child, compile, parent_id, CatalogData, StyleEntry};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};
use zip::ZipArchive;

pub const MAX_XML: usize = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Library {
    Chinese,
    International,
}

impl Library {
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn tag(self) -> &'static str {
        match self {
            Self::Chinese => "zh",
            Self::International => "intl",
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Collection {
    pub data: CatalogData,
    pub originals: HashMap<String, String>,
    pub languages: HashMap<String, String>,
}

#[derive(Default)]
pub struct Builder<'a> {
    previous: Option<&'a [StyleEntry]>,
    data: CatalogData,
    originals: HashMap<String, String>,
    languages: HashMap<String, String>,
    keys: HashSet<String>,
    unique: HashMap<definition::Profile, usize>,
    bibs: HashMap<definition::BibStyle, usize>,
}

impl<'a> Builder<'a> {
    pub fn new(previous: Option<&'a [StyleEntry]>) -> Self {
        Self {
            previous,
            ..Self::default()
        }
    }

    pub fn archive(&mut self, lib: Library, rev: &str, input: impl Read + Seek) -> Result<()> {
        let mut zip = ZipArchive::new(input).context("无法读取上游样式库 ZIP")?;
        ensure!(zip.len() <= 40_000, "存档条目过多");
        let folder = format!("styles-{rev}/");
        let mut paths = Vec::new();
        for name in zip.file_names() {
            let name = name.context("无法读取样式库 ZIP 中的文件名")?;
            if name.ends_with(".csl") {
                paths.push(name.into_owned());
            }
        }
        paths.sort();
        let before = self.keys.len();
        let mut total = 0;
        for path in paths {
            let rel = path
                .strip_prefix(&folder)
                .context("存档与请求的版本不一致")?;
            if lib == Library::Chinese && !rel.starts_with("src/") {
                continue;
            }
            let mut xml = String::new();
            zip.by_name(&path)?
                .take((MAX_XML + 1) as u64)
                .read_to_string(&mut xml)?;
            total += xml.len();
            ensure!(
                xml.len() <= MAX_XML && total <= 128 << 20,
                "样式解压大小超出限制"
            );
            self.add(lib, rev, rel, xml)
                .with_context(|| format!("无法读取 {rel}"))?;
        }
        ensure!(self.keys.len() > before, "存档未包含期刊样式");
        Ok(())
    }

    pub fn add(
        &mut self,
        lib: Library,
        rev: &str,
        rel: &str,
        xml: String,
    ) -> Result<Option<String>> {
        let tag = lib.tag();
        let slug = rel
            .rsplit('/')
            .next()
            .and_then(|s| s.strip_suffix(".csl"))
            .context("样式路径无效")?;
        ensure!(
            valid_slug(slug)
                && match lib {
                    Library::Chinese => rel == format!("src/{slug}/{slug}.csl"),
                    Library::International =>
                        rel == format!("{slug}.csl") || rel == format!("dependent/{slug}.csl"),
                },
            "样式路径无效"
        );
        self.data.sources[lib.index()] = rev.to_owned();
        let catalog = &mut self.data;
        let Self {
            keys, unique, bibs, ..
        } = self;
        let doc = roxmltree::Document::parse(xml.trim_start_matches('\u{feff}'))?;
        let root = doc.root_element();
        ensure!(
            root.has_tag_name(("http://purl.org/net/xbiblio/csl", "style")),
            "无效的 CSL 样式"
        );
        ensure!(
            doc.descendants()
                .all(|n| n.ancestors().take(96).count() < 96),
            "样式嵌套过深"
        );
        let info = child(root, "info").context("缺少 CSL 样式信息")?;
        let key = format!("{tag}:{slug}");
        ensure!(keys.insert(key.clone()), "重复键 {key}");
        ensure!(
            child(info, "rights")
                .and_then(|r| r.attribute("license"))
                .is_some_and(|url| matches!(
                    url,
                    "http://creativecommons.org/licenses/by-sa/3.0/"
                        | "https://creativecommons.org/licenses/by-sa/3.0/"
                )),
            "请检查许可 {rel}"
        );
        let value = |name: &str| {
            child(info, name)
                .and_then(|n| n.text())
                .unwrap_or_default()
                .trim()
                .to_owned()
        };
        let title = value("title");
        ensure!(!title.is_empty(), "标题缺失 {rel}");
        let id = value("id");
        let matches_id = if let Some(name) = id
            .strip_prefix("http://www.zotero.org/styles/")
            .or_else(|| id.strip_prefix("https://www.zotero.org/styles/"))
        {
            name == slug
        } else if let Some(name) = id.strip_prefix("https://zotero-chinese.com/styles") {
            // 部分社区文件的标识使用期刊全称。在线更新只认可本机同键已有的全称。
            let name = name.strip_prefix('/').unwrap_or(name);
            lib == Library::Chinese
                && (name.eq_ignore_ascii_case(slug)
                    || (name == title
                        && self.previous.is_none_or(|entries| {
                            entries.iter().any(|e| e.key == key && e.title == name)
                        })))
        } else {
            false
        };
        ensure!(matches_id, "样式标识与期刊不符 {key}（{id}）");
        let parent = if let Some(href) = parent_id(info) {
            let id = href
                .strip_prefix("http://www.zotero.org/styles/")
                .or_else(|| href.strip_prefix("https://www.zotero.org/styles/"))
                .context("无效的父样式来源")?;
            ensure!(
                lib == Library::International && valid_slug(id),
                "无效的父样式键"
            );
            Some(format!("intl:{id}"))
        } else {
            None
        };
        let mut entry = StyleEntry {
            key,
            title,
            short: value("title-short"),
            issn: info
                .children()
                .filter(|n| {
                    n.has_tag_name("issn") || n.has_tag_name("eissn") || n.has_tag_name("issn-l")
                })
                .filter_map(|n| n.text().map(str::to_owned))
                .collect(),
            authors: info
                .children()
                .filter(|n| n.has_tag_name("author") || n.has_tag_name("contributor"))
                .filter_map(|n| child(n, "name")?.text())
                .collect::<Vec<_>>()
                .join("、"),
            path: rel.into(),
            parent: parent.clone(),
            profile: None,
            bib: None,
            reason: String::new(),
        };
        if entry.parent.is_none() {
            match compile(root) {
                Ok(profile) => {
                    let idx = unique.entry(profile.clone()).or_insert_with(|| {
                        catalog.profiles.push(profile);
                        catalog.profiles.len() - 1
                    });
                    entry.profile = Some(*idx);
                    if let Some(bib) = definition::bibliography(root) {
                        entry.bib = Some(*bibs.entry(bib.clone()).or_insert_with(|| {
                            catalog.bibliographies.push(bib);
                            catalog.bibliographies.len() - 1
                        }));
                    }
                }
                Err(e) => entry.reason = e.to_string(),
            }
        }

        if parent.is_some() {
            if let Some(lang) = root.attribute("default-locale") {
                self.languages.insert(entry.key.clone(), lang.to_owned());
            }
        } else {
            ensure!(child(root, "citation").is_some(), "独立样式缺少引文定义");
            self.originals.insert(entry.key.clone(), xml);
        }
        catalog.entries.push(entry);
        Ok(parent)
    }

    pub fn finish(mut self) -> Result<Collection> {
        let catalog = &mut self.data;
        let independent: HashMap<_, _> = catalog
            .entries
            .iter()
            .filter(|e| e.parent.is_none())
            .map(|e| (e.key.clone(), (e.profile, e.bib, e.reason.clone())))
            .collect();
        for e in &mut catalog.entries {
            if let Some(key) = &e.parent {
                (e.profile, e.bib, e.reason) = independent
                    .get(key)
                    .with_context(|| format!("{} 找不到父样式 {key}", e.key))?
                    .clone();
            }
        }

        Ok(Collection {
            data: self.data,
            originals: self.originals,
            languages: self.languages,
        })
    }
}

pub fn valid_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 240
        && s.chars()
            .all(|c| c.is_alphanumeric() || "-_@()—、（），：".contains(c))
}
