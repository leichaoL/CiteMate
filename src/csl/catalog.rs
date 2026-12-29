use super::definition::{CatalogData, Profile, StyleEntry};
use anyhow::{bail, ensure, Result};
use std::io::{Cursor, Read};
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

fn normalize(text: &str) -> String {
    text.nfkc()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .collect()
}

struct Index {
    title: String,
    key: String,
    aliases: Vec<String>,
}

impl Index {
    fn new(s: &StyleEntry) -> Self {
        let key = normalize(s.key.split_once(':').unwrap().1);
        let mut aliases = vec![normalize(&s.short)];
        aliases.extend(s.issn.iter().map(|n| normalize(n)));
        Self {
            title: normalize(&s.title),
            key,
            aliases,
        }
    }
    fn relevance(&self, q: &str, words: &[String]) -> Option<u8> {
        if q.is_empty() {
            return Some(4);
        }
        if self.title == q || self.key == q {
            return Some(0);
        }
        if self.aliases.iter().any(|a| a == q) {
            return Some(1);
        }
        if self.title.starts_with(q) || self.key.starts_with(q) {
            return Some(2);
        }
        if self.title.contains(q) || self.key.contains(q) {
            return Some(3);
        }
        words
            .iter()
            .all(|w| {
                self.title.contains(w)
                    || self.key.contains(w)
                    || self.aliases.iter().any(|a| a.contains(w))
            })
            .then_some(4)
    }
}

pub struct CslCatalog {
    pub(super) data: CatalogData,
    index: OnceLock<Vec<Index>>,
}

/// 本次进程固定使用同一份目录，已打开的核查和复核始终执行同一套规则。
pub fn csl_catalog() -> &'static CslCatalog {
    #[cfg(windows)]
    if let Some(catalog) = super::update::catalog() {
        return catalog;
    }
    static CATALOG: OnceLock<CslCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| CslCatalog::new(embedded()))
}

pub(super) fn embedded() -> CatalogData {
    let mut archive = zip::ZipArchive::new(Cursor::new(
        include_bytes!("../../assets/csl/catalog.zip").as_slice(),
    ))
    .expect("内置 CSL 目录有效");
    let mut json = Vec::new();
    archive
        .by_name("catalog.json")
        .unwrap()
        .read_to_end(&mut json)
        .unwrap();
    serde_json::from_slice(&json).expect("内置 CSL 目录与当前版本一致")
}

impl CslCatalog {
    pub(super) fn new(data: CatalogData) -> Self {
        Self {
            data,
            index: OnceLock::new(),
        }
    }
}

impl StyleEntry {
    pub fn display_name(&self) -> &str {
        match self.key.as_str() {
            "intl:apa" => "APA 第 7 版",
            "intl:ieee" => "IEEE",
            "intl:china-national-standard-gb-t-7714-2015-author-date" => "GB/T 7714-2015 著者年份",
            "intl:china-national-standard-gb-t-7714-2015-numeric" => "GB/T 7714-2015 顺序编码",
            _ => &self.title,
        }
    }
    pub fn is_chinese(&self) -> bool {
        self.key.starts_with("zh:")
    }
    pub fn journal_example(&self) -> Option<&'static str> {
        csl_catalog()
            .data
            .bibliographies
            .get(self.bib?)
            .and_then(|b| b.example.as_deref())
    }
    pub fn source(&self) -> &'static str {
        if self.is_chinese() {
            "中文社区"
        } else {
            "国际 CSL"
        }
    }
    pub fn source_url(&self) -> String {
        let i = usize::from(!self.is_chinese());
        let owner = ["zotero-chinese", "citation-style-language"][i];
        let revision = &csl_catalog().data.sources[i];
        #[cfg(windows)]
        let revision = super::update::revision(&self.key).unwrap_or(revision);
        format!(
            "https://github.com/{owner}/styles/blob/{revision}/{}",
            self.path
        )
    }
    pub fn family_label(&self) -> &'static str {
        match self.profile {
            None => "仅索引",
            Some(i) if csl_catalog().data.profiles[i].numeric => "数字编号",
            Some(_) => "著者年份",
        }
    }
    pub fn available(&self) -> bool {
        self.profile.is_some()
    }
    pub(super) fn rules(&self) -> Result<&'static Profile> {
        match self.profile {
            Some(i) => Ok(&csl_catalog().data.profiles[i]),
            None => bail!("《{}》目前仅供检索，{}。", self.title, self.reason),
        }
    }
}

impl CslCatalog {
    fn index(&self) -> &[Index] {
        self.index
            .get_or_init(|| self.entries().iter().map(Index::new).collect())
    }
    pub fn entries(&self) -> &[StyleEntry] {
        &self.data.entries
    }
    pub fn search(&self, query: &str) -> Vec<&StyleEntry> {
        let (source, query) = match query.trim().split_once([':', '：']) {
            Some((prefix, rest)) if prefix.eq_ignore_ascii_case("zh") => (Some(true), rest),
            Some((prefix, rest)) if prefix.eq_ignore_ascii_case("intl") => (Some(false), rest),
            _ => (None, query),
        };
        if query.is_empty() {
            let mut all: Vec<_> = self
                .entries()
                .iter()
                .filter(|s| source.is_none_or(|zh| s.is_chinese() == zh))
                .collect();
            all.sort_by_key(|s| (!s.available(), !s.is_chinese(), s.parent.is_some()));
            return all;
        }
        let q = normalize(query);
        let words: Vec<_> = query
            .split_whitespace()
            .map(normalize)
            .filter(|s| !s.is_empty())
            .collect();
        let mut hits: Vec<_> = self
            .entries()
            .iter()
            .zip(self.index())
            .filter(|(s, _)| source.is_none_or(|zh| s.is_chinese() == zh))
            .filter_map(|(s, idx)| idx.relevance(&q, &words).map(|score| (score, s)))
            .collect();
        hits.sort_by_key(|(score, s)| {
            (*score, !s.available(), !s.is_chinese(), s.parent.is_some())
        });
        hits.into_iter().map(|(_, s)| s).collect()
    }
    pub fn resolve(&self, value: &str) -> Result<&StyleEntry> {
        let value = value.trim();
        if let Some(s) = self
            .entries()
            .iter()
            .find(|s| s.key.eq_ignore_ascii_case(value))
        {
            return Ok(s);
        }
        let q = normalize(value);
        ensure!(!q.is_empty(), "请输入期刊名、ISSN 或样式键。");
        let mut exact = self
            .entries()
            .iter()
            .zip(self.index())
            .filter_map(|(s, k)| {
                (k.title == q || k.key == q || k.aliases.contains(&q)).then_some(s)
            });
        let Some(first) = exact.next() else {
            bail!("没有找到样式 {value}，请先用 --search-csl 搜索。")
        };
        if let Some(second) = exact.next() {
            bail!(
                "名称存在多个匹配，请使用样式键，例如 {} 或 {}。",
                first.key,
                second.key
            )
        }
        Ok(first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_sources_and_dependent_styles_are_indexed() {
        let c = csl_catalog();
        assert_eq!(c.entries().len(), 11246);
        assert_eq!(c.entries().iter().filter(|s| s.is_chinese()).count(), 365);
        assert!(
            c.entries()
                .iter()
                .filter(|s| s.available() && s.is_chinese())
                .count()
                >= 307
        );
        assert!(c.entries().iter().filter(|s| s.available()).count() > 10400);
        let by_key: std::collections::HashMap<_, _> =
            c.entries().iter().map(|s| (&s.key, s)).collect();
        assert_eq!(by_key.len(), c.entries().len());
        for entry in c.entries() {
            assert_eq!(entry.available(), entry.reason.is_empty());
            if let Some(i) = entry.profile {
                assert!(i < c.data.profiles.len());
            }
            if let Some(parent) = &entry.parent {
                assert_eq!(entry.profile, by_key[parent].profile);
                assert_eq!(entry.bib, by_key[parent].bib);
            }
        }
    }
    #[test]
    fn titles_aliases_and_issn_are_searchable_offline() {
        let c = csl_catalog();
        for (q, key) in [
            ("金融研究", "zh:金融研究"),
            ("zh:金融研究", "zh:金融研究"),
            ("INTL：journal-of-finance", "intl:journal-of-finance"),
            ("经济学(季刊)", "zh:经济学（季刊）"),
            ("10027264", "zh:金融研究"),
            ("QJE", "intl:the-quarterly-journal-of-economics"),
            ("0022-1082", "intl:journal-of-finance"),
            ("NATURE", "intl:nature"),
        ] {
            assert_eq!(c.search(q)[0].key, key, "{q}");
        }
        assert_eq!(c.search("zh:").len(), 365);
        assert!(c.search("intl:金融研究").is_empty());
        assert!(c.search("不存在的刊名ABCXYZ").is_empty());
        assert!(c.resolve("zh:导出题名").unwrap().rules().is_err());
    }
}
