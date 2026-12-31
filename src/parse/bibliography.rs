//! 结构化字段与原文并存。保留原始标点供期刊规则比较，匹配仍使用原有作者键。
mod metadata;
mod periodical;
use super::normalize::{first_year, is_han, year_key};
use super::reference::{latin_byline, parse_author_year_reference, reference_kind};
use super::regexes::{YEAR_DIGITS, YEAR_SUFFIX};
use crate::model::{Paragraph, ReferenceEntry, ReferenceKind, ReviewHint};
pub(crate) use metadata::bibliography_label;
pub(super) use periodical::before_links;
pub(super) use periodical::marked_publication_year;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::LazyLock;

#[derive(Clone, Debug)]
pub struct BibliographicRecord {
    pub id: usize,
    pub raw: String,
    pub suggestion: Option<Result<crate::FormattedReference, String>>,
    pub authors: Vec<String>,
    pub year: Option<String>,
    pub kind: ReferenceKind,
    pub title: Option<String>,
    pub container: Option<String>,
    pub volume: Option<String>,
    pub issue: Option<String>,
    pub pages: Option<String>,
    pub doi: Option<String>,
    /// 本条按指定期刊排版时是否需要 DOI。未能确定时不提供可选补写。
    pub doi_required: Option<bool>,
    pub chinese: bool,
    pub automatic_number: bool,
    pub hanging: Option<bool>,
    pub italic: Option<bool>,
}

static PAGES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:第|[,:：，]\s*)([0-9０-９]{1,6}\s*[-－–—~～至]\s*[0-9０-９]{1,6})").unwrap()
});
static ISSUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:(?:第|卷)\s*([0-9０-９]+)\s*期|(?:^|[,\s，])([0-9０-９]{1,3})\s*[(（]([0-9０-９]{1,3})[）)]|[,，]\s*([0-9０-９]{1,3})\s*[:：]|[0-9０-９]{4}[(（]([0-9０-９]{1,3})[)）])").unwrap()
});
static QUOTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"《([^》]+)》|“([^”]+)”").unwrap());
static PLAIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?i)^(?:\[[0-9０-９]+\]|[0-9０-９]+[.])?\s*\p{{Han}}[^.．。]{{1,44}}[.．。]\s*([^.．。]+)[.．。]\s*([^,，.．。]+)[,，]\s*{YEAR_DIGITS}")).unwrap()
});
static DATED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i){YEAR_DIGITS}{YEAR_SUFFIX}[)）]?[.．。]\s*([^.．。]+)[.．。]\s*([^,，.．。]+)[,，]"
    ))
    .unwrap()
});
static SPLIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)^[（(]?{YEAR_DIGITS}{YEAR_SUFFIX}[)）]?[,，:：.．。]"
    ))
    .unwrap()
});

// 只剥去包住整个题名的一对引号。“甲”与“乙”、以引语开头或结尾的题名保留原样。
fn unquote_title(title: &str) -> &str {
    for (open, close) in [('《', '》'), ('“', '”'), ('"', '"')] {
        if let Some(inner) = title.strip_prefix(open).and_then(|s| s.strip_suffix(close)) {
            if !inner.contains([open, close]) {
                return inner;
            }
        }
    }
    title
}

// 链接中的同名文字不提供排版证据。原文保持不变，附注仍参与定位。
static WEB_ADDRESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)https?://[^\s，。；、！？）】》”’"]+"#).unwrap());

fn journal_offset(raw: &str, title: Option<&str>, name: &str) -> Option<usize> {
    let mut links: Vec<_> = WEB_ADDRESS.find_iter(raw).map(|m| m.range()).collect();
    if let Some(doi) = super::doi::printed_token(raw) {
        links.push(doi.span);
    }
    let locate = |field: &str, from: usize| {
        let mut hits = raw[from..]
            .match_indices(field)
            .map(|(pos, _)| from + pos)
            .filter(|&pos| {
                !links
                    .iter()
                    .any(|link| pos < link.end && pos + field.len() > link.start)
            });
        let first = hits.next()?;
        Some((first, hits.next().is_none()))
    };

    let (first, unique) = locate(name, 0)?;
    if unique {
        return Some(first);
    }
    // 题名与刊名相同时，两次出现分别对应两个字段。其他重名只取确切题名之后唯一的一处。
    let title = title.filter(|s| !s.is_empty())?;
    let (at, unique_title) = locate(title, 0)?;
    if !unique_title && title != name {
        return None;
    }
    let (start, unique) = locate(name, at + title.len())?;
    unique.then_some(start)
}

// 核查键可能只有四个字节。定位原文时取实际年份的完整范围，排除编号和题名。
fn printed_year(raw: &str, year: &str, title: Option<&str>) -> Option<Range<usize>> {
    let start = bibliography_label(raw).map_or(0, str::len);
    let title = title.and_then(|t| raw.find(t).map(|i| i..i + t.len()));
    let mut years = periodical::entry_years(periodical::before_links(raw)).filter(|m| {
        m.start() >= start
            && !title.as_ref().is_some_and(|t| t.contains(&m.start()))
            && year_key(m.as_str()) == year
    });
    let found = years.next()?;
    // 会议日期、页码可能重复同一串数字。多种写法并存时保留人工核对。
    years
        .all(|m| m.as_str() == found.as_str())
        .then(|| found.range())
}

/// 手填出版年须有出版信息佐证。排除已标明的题名、页码和访问日期。
pub(super) fn has_publication_year(text: &str, year: &str) -> bool {
    static OTHER_QUOTES: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""[^"]+"|「[^」]+」|『[^』]+』|‘[^’]+’"#).unwrap());
    let title = super::reference::TITLE_MARKER
        .find(text)
        .and_then(|marker| {
            let prefix = text[..marker.start()].trim_end();
            let title = super::reference::chinese_dated_title(prefix)
                .map(|(_, _, title)| title)
                .or_else(|| {
                    prefix
                        .split_once(['.', '。'])
                        .filter(|(names, _)| names.chars().any(is_han))
                        .map(|(_, title)| title)
                })?;
            Some(prefix.len() - title.len()..marker.start())
        });
    periodical::entry_years(text).any(|m| {
        year_key(m.as_str()) == year
            && !title.as_ref().is_some_and(|span| span.contains(&m.start()))
            && !QUOTED
                .find_iter(text)
                .chain(OTHER_QUOTES.find_iter(text))
                .chain(PAGES.find_iter(text))
                .any(|part| part.range().contains(&m.start()))
    })
}

impl BibliographicRecord {
    pub(crate) fn year_span(&self) -> Option<Range<usize>> {
        printed_year(&self.raw, self.year.as_deref()?, self.title.as_deref())
    }

    /// 仅供「打开原文」。检索入口可识别完整的长编号，格式与替换仍以原 DOI 字段为准。
    pub fn doi_for_lookup(&self) -> Option<String> {
        self.doi
            .clone()
            .or_else(|| super::doi::long_identifier(&self.raw))
    }

    pub fn missing_required_doi(&self) -> bool {
        self.doi_required == Some(true) && self.doi.is_none()
    }

    fn extract(entry: &ReferenceEntry, raw: String, automatic_number: bool) -> Self {
        let kind = reference_kind(&entry.text);
        let chinese = raw.chars().find(|c| c.is_alphabetic()).is_some_and(is_han);
        let mut quotes = QUOTED
            .captures_iter(&raw)
            .map(|c| c.extract::<1>().1[0].to_owned());
        let mut title = quotes.next();
        let mut container = quotes.next();
        if container.is_none() {
            if let Some(c) = DATED.captures(&raw).or_else(|| PLAIN.captures(&raw)) {
                title = Some(c[1].trim().into());
                container = Some(c[2].trim().into());
            }
        }
        let (authors, year) = (entry.year.is_none())
            .then(|| parse_author_year_reference(&entry.text))
            .flatten()
            .map(|(a, y)| (a, Some(y)))
            .unwrap_or_else(|| (entry.authors.clone(), entry.year.clone()));
        let year = year.or_else(|| first_year(&entry.text).map(|m| year_key(m.as_str())));
        if chinese && container.is_none() && raw.matches('《').count() == 1 && !raw.contains('“')
        {
            if let (Some((prefix, _)), Some(y)) = (raw.split_once('《'), &year) {
                if let Some(after) = printed_year(prefix, y, None)
                    .map(|span| &prefix[span.end..])
                    .or_else(|| prefix.split_once(['：', ':']).map(|(_, s)| s))
                {
                    let value = after
                        .trim_matches(|c: char| c.is_whitespace() || "：:，,。.)）".contains(c));
                    if !value.is_empty() && !value.contains('《') {
                        container = title.take();
                        title = Some(value.into());
                    }
                }
            }
        }
        if let Some(value) = title.as_mut() {
            *value = unquote_title(value).to_owned();
        }
        let doi = super::doi::printed(&raw);
        let mut record = Self {
            id: entry.entry_id,
            raw,
            suggestion: None,
            doi_required: None,
            authors,
            year,
            kind,
            title,
            container,
            volume: None,
            issue: None,
            pages: None,
            doi,
            chinese,
            automatic_number,
            italic: None,
            hanging: None,
        };
        periodical::parse(&mut record);
        record
    }

    fn journal_range(&self, first: &str) -> Option<Range<usize>> {
        let name = self.container.as_deref().filter(|s| !s.is_empty())?;
        let offset = journal_offset(&self.raw, self.title.as_deref(), name)?;
        // raw 由逐段 trim 后的文字拼接。版式只在首段取证，坐标包含段首空白。
        let leading = first.len() - first.trim_start().len();
        let start = leading + offset;
        let end = start + name.len();
        (end <= first.trim_end().len()).then_some(start..end)
    }

    pub(crate) fn infer_journal_kind(&mut self) {
        if self.kind == ReferenceKind::Unknown
            && self.container.is_some()
            && (self.issue.is_some() || self.pages.is_some())
        {
            self.kind = ReferenceKind::Journal;
        }
    }

    pub fn csl_json(&self) -> Value {
        let kind = match self.kind {
            ReferenceKind::Journal => "article-journal",
            ReferenceKind::Book => "book",
            ReferenceKind::Thesis => "thesis",
            ReferenceKind::Report => "report",
            ReferenceKind::Conference => "paper-conference",
            ReferenceKind::Electronic => "webpage",
            ReferenceKind::Newspaper => "article-newspaper",
            ReferenceKind::Patent => "patent",
            ReferenceKind::Standard => "standard",
            ReferenceKind::Analytic => "chapter",
            _ => "document",
        };
        let mut v = json!({"id":self.id, "type":kind});
        if !self.authors.is_empty() {
            v["author"] = Value::Array(
                self.authors
                    .iter()
                    .map(|name| {
                        if name.chars().any(is_han) {
                            json!({"literal":name})
                        } else {
                            json!({"family":name})
                        }
                    })
                    .collect(),
            );
        }
        if let Some(y) = self
            .year
            .as_deref()
            .and_then(|s| s.get(..4))
            .and_then(|s| s.parse::<u32>().ok())
        {
            v["issued"] = json!({"date-parts":[[y]]});
        }
        for (k, val) in [
            ("title", &self.title),
            ("container-title", &self.container),
            ("volume", &self.volume),
            ("issue", &self.issue),
            ("page", &self.pages),
            ("DOI", &self.doi),
        ] {
            if let Some(value) = val {
                v[k] = json!(value)
            }
        }
        v
    }
}

pub(super) fn collect(
    paragraphs: &[&Paragraph],
    entries: &mut [ReferenceEntry],
    hints: &mut Vec<ReviewHint>,
    layouts: &HashMap<usize, crate::model::ParagraphLayout>,
    edits: &super::corrections::ReferenceEdits,
) -> Vec<BibliographicRecord> {
    let by_id: HashMap<_, _> = paragraphs
        .iter()
        .map(|p| (p.paragraph_id.as_str(), *p))
        .collect();
    let mut records: Vec<_> = entries
        .iter_mut()
        .map(|entry| {
            let first = by_id[entry.paragraph_ids[0].as_str()];
            let mut raw = first.text.trim().to_owned();
            for id in &entry.paragraph_ids[1..] {
                let p = by_id[id.as_str()];
                let text = p.text.trim();
                let reason = if super::reference::undated_byline(text).is_some() {
                    Some("此段像一条缺少年份的独立文献，暂列在上一条内。请核对条目边界。")
                } else if entry.year.is_none() && SPLIT.is_match(text) && first_year(&raw).is_none()
                {
                    Some("作者与年份可能跨段，请核对参考文献分段。")
                } else {
                    None
                };
                if let Some(reason) = reason {
                    hints.push(ReviewHint {
                        paragraph: p.clone(),
                        text: text.to_owned(),
                        reason,
                        candidate_ids: vec![entry.entry_id],
                    });
                }
                raw.push(' ');
                raw.push_str(text);
            }
            let mut r = BibliographicRecord::extract(entry, raw, first.auto_number.is_some());
            // 排版提取可能另选出版年，保留本稿核定的署名与年份。纯编号条目仍提取期刊字段。
            if edits.has_fields(entry.entry_id - 1)
                && (entry.number.is_none() || !entry.authors.is_empty() || entry.year.is_some())
            {
                r.authors.clone_from(&entry.authors);
                r.year.clone_from(&entry.year);
            } else if entry.year.as_deref().is_some_and(|y| y < "1800") {
                // 卷期解析只找常规年份，不能覆盖从完整署名后直接读出的早期出版年。
                r.year.clone_from(&entry.year);
            } else if entry.year.is_some() && r.year != entry.year {
                entry.year.clone_from(&r.year);
            }
            r
        })
        .collect();
    periodical::complete_consistent_layout(&mut records);
    for (r, entry) in records.iter_mut().zip(entries) {
        let first = by_id[entry.paragraph_ids[0].as_str()];
        if let Some(layout) = layouts.get(&first.block_index) {
            r.hanging = layout.hanging;
            if layout.italic.is_empty() {
                continue;
            }
            if let Some(range) = r.journal_range(&first.text) {
                r.italic = layout
                    .italic
                    .iter()
                    .find(|(a, b, _)| *a <= range.start && *b >= range.end)
                    .map(|s| s.2);
            }
        }
    }
    records
}

#[cfg(test)]
mod tests {
    use super::{journal_offset, printed_year};

    #[test]
    fn fullwidth_access_note_does_not_hide_the_same_printed_year() {
        let raw = "林远（２０１９），调查[J]. 乙刊, 3: 17-19. [cited 2019 May 1].";
        let span = printed_year(raw, "2019", Some("调查")).unwrap();
        assert_eq!(&raw[span], "２０１９");
    }

    #[test]
    fn fullwidth_reference_year_location_skips_labels_title_and_doi() {
        let raw = "[2020] 林远. 2020年研究[J]. 学刊, ２０２０, 3: 1-7. DOI:10.1234/demo.2020";
        let span = printed_year(raw, "2020", Some("2020年研究")).unwrap();
        assert_eq!(&raw[span], "２０２０");
        assert!(
            printed_year("林远（２０２０）. 研究. 期刊, 2020.", "2020", Some("研究")).is_none()
        );
    }

    #[test]
    fn journal_layout_ignores_links_but_keeps_following_notes() {
        let title = Some("News about eLife");
        let stem = "Smith. News about eLife. eLife, 14(2), 11-18. ";
        for link in ["https://example.org/eLife", "DOI:10.7554/eLife.12345"] {
            let raw = format!("{stem}{link}");
            assert_eq!(journal_offset(&raw, title, "eLife"), stem.rfind("eLife"));
            let note = format!("{raw}。附注：eLife");
            assert_eq!(journal_offset(&note, title, "eLife"), None);
        }
        let stem = "Jones. Alpha-eLife. eLife, 14(2), 11-18. ";
        let raw = format!("{stem}https://example.org/Alpha-eLife");
        assert_eq!(
            journal_offset(&raw, Some("Alpha-eLife"), "eLife"),
            stem.rfind("eLife")
        );
    }

    #[test]
    fn journal_layout_requires_a_clear_title_boundary_for_repeated_names() {
        let entry = "Jones. Jones on Nature. Nature.";
        assert_eq!(journal_offset(entry, None, "Nature"), None);
        assert_eq!(journal_offset(entry, Some("Jones"), "Nature"), None);
        assert_eq!(
            journal_offset(entry, Some("Jones on Nature"), "Nature"),
            entry.rfind("Nature")
        );
        assert_eq!(
            journal_offset("Nature. Nature. Nature.", Some("Nature"), "Nature"),
            None
        );
    }
}
