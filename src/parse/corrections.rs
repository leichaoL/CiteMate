//! 本机纠错仅改变识别输入。文献编号、候选及匹配状态由本轮核查重建。
mod references;
use super::{
    citation::{narrative_names, order_citations},
    normalize::{normalize_text, year_digit, year_key, year_matches},
    regexes::{page_suffix, paired, year_re},
};
use crate::{
    CheckResult, Citation, CitationFormat, CitationStatus, CitationStyle, MissingCitation,
    Paragraph, ReferenceEntry,
};
use anyhow::{ensure, Context, Result};
pub use references::{
    ReferenceChange, ReferenceEdits, ReferenceFields, ReferenceMemory, ReferencePlan,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct Site {
    pub block: usize,
    pub span: (usize, usize),
}

impl Site {
    pub fn overlaps(self, other: Self) -> bool {
        self.block == other.block && self.span.0 < other.span.1 && self.span.1 > other.span.0
    }
    pub fn paragraph(self, result: &CheckResult) -> &Paragraph {
        result
            .body
            .iter()
            .find(|p| p.block_index == self.block)
            .unwrap()
    }
    pub fn text(self, result: &CheckResult) -> &str {
        &self.paragraph(result).text[self.span.0..self.span.1]
    }
    fn of(c: &Citation) -> Self {
        Self {
            block: c.paragraph.block_index,
            span: c.span.unwrap(),
        }
    }
}

impl From<&MissingCitation> for Site {
    fn from(h: &MissingCitation) -> Self {
        Self {
            block: h.block_index,
            span: h.span,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Edit {
    pub text: String,
    pub include: bool,
    story: String,
    body: [u8; 32],
    block: usize,
    start: usize,
    context: [u8; 32],
    unique: bool,
}

// 只保留短选区和定位摘要。相同段落重复时，不按出现次序猜测新位置。
fn fingerprint(body: &[&Paragraph]) -> [u8; 32] {
    let mut hash = Sha256::new();
    for p in body {
        hash.update(p.block_index.to_le_bytes());
        hash.update(p.story.as_bytes());
        hash.update([0]);
        hash.update(p.text.as_bytes());
        hash.update([0]);
    }
    hash.finalize().into()
}
fn context(p: &Paragraph, (a, b): (usize, usize)) -> [u8; 32] {
    let mut hash = Sha256::new();
    let left = &p.text[..a];
    let right = &p.text[b..];
    let start = left.char_indices().rev().nth(19).map_or(0, |(i, _)| i);
    let end = right.char_indices().nth(20).map_or(right.len(), |(i, _)| i);
    hash.update(&left.as_bytes()[start..]);
    hash.update([0]);
    hash.update(&right.as_bytes()[..end]);
    hash.finalize().into()
}
impl Edit {
    pub fn same_anchor(&self, other: &Self) -> bool {
        self.story == other.story
            && self.text == other.text
            && self.context == other.context
            && (self.unique && other.unique
                || (self.body, self.block, self.start) == (other.body, other.block, other.start))
    }
    fn locate(&self, body: &[&Paragraph], digest: &[u8; 32]) -> Vec<Site> {
        if &self.body == digest {
            return body
                .iter()
                .filter(|p| p.block_index == self.block && p.story == self.story)
                .filter(|p| {
                    p.text
                        .get(self.start..)
                        .is_some_and(|s| s.starts_with(&self.text))
                })
                .map(|_| Site {
                    block: self.block,
                    span: (self.start, self.start + self.text.len()),
                })
                .collect();
        }
        self.by_context(body)
    }
    fn by_context(&self, body: &[&Paragraph]) -> Vec<Site> {
        body.iter()
            .filter(|p| p.story == self.story)
            .flat_map(|p| {
                p.text
                    .match_indices(&self.text)
                    .map(|(start, _)| (start, start + self.text.len()))
                    .filter(|&span| context(p, span) == self.context)
                    .map(|span| Site {
                        block: p.block_index,
                        span,
                    })
            })
            .take(2)
            .collect()
    }
}

/// 个人规则只复用查漏能独立识别、且文末有署名年份依据的特殊括号写法。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Rule {
    open: char,
    pages: bool,
}
impl Rule {
    pub fn from_text(text: &str) -> Option<Self> {
        let raw = normalize_text(text);
        let year = year_matches(&raw).first().copied()?;
        let prefix = raw[..year.start()].trim_end();
        let open = prefix.chars().last()?;
        if !matches!(open, '〔' | '【' | '[')
            || prefix == open.to_string()
            || !paired(open, raw.chars().last()?)
        {
            return None;
        }
        let suffix = raw[year.end()..raw.char_indices().next_back()?.0].trim();
        let pages = !suffix.is_empty();
        if pages && (!suffix.starts_with(':') || page_suffix(suffix)?.len != suffix.len()) {
            return None;
        }
        Some(Self { open, pages })
    }
    pub fn label(self) -> String {
        self.render("作者", "年份", "页码")
    }
    pub fn example(self) -> String {
        self.render("刘云", "2018", "23")
    }
    fn render(self, author: &str, year: &str, page: &str) -> String {
        let close = match self.open {
            '〔' => '〕',
            '【' => '】',
            _ => ']',
        };
        if self.pages {
            format!("{author}{}{year}：{page}{close}", self.open)
        } else {
            format!("{author}{}{year}{close}", self.open)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Local(usize),
    Personal(Rule),
}

#[derive(Default, Clone, Debug)]
pub struct Corrections {
    pub references: ReferenceEdits,
    pub edits: Vec<Edit>,
    pub rules: Vec<Rule>,
    pub reminders: Vec<String>,
    pub paused: bool,
    /// 本轮是否手动指定数字制。自动核查可能根据已识别项推断为数字制。
    pub numeric_only: bool,
    pub applied: Vec<(Site, Origin)>,
    /// 仅列出在本次文稿中出现、但无法唯一采用的手动纠错。
    pub pending: Vec<usize>,
}

impl Corrections {
    pub fn local(&self, index: usize) -> Option<Site> {
        self.applied
            .iter()
            .find_map(|&(s, o)| (o == Origin::Local(index)).then_some(s))
    }
    pub fn excluded(&self, block: usize, span: (usize, usize)) -> bool {
        self.applied.iter().any(|&(s, o)| {
            matches!(o,Origin::Local(i) if !self.edits[i].include)
                && s.overlaps(Site { block, span })
        })
    }
    pub fn suspects(&self, result: &CheckResult) -> Vec<MissingCitation> {
        let rules = if self.paused || self.numeric_only {
            &[][..]
        } else {
            self.rules.as_slice()
        };
        let mut hints = super::review::missing::scan(
            result.body.iter(),
            &result.citations,
            &result.references,
            rules,
        );
        hints.retain(|h| !self.excluded(h.block_index, h.span));
        if !self.paused && !self.reminders.is_empty() {
            for p in &result.body {
                for text in &self.reminders {
                    for site in occurrences(p, text) {
                        if self.excluded(site.block, site.span)
                            || hints.iter().any(|h| site.overlaps(Site::from(h)))
                            || result.citations.iter().any(|c| site.overlaps(Site::of(c)))
                        {
                            continue;
                        }
                        hints.push(MissingCitation {
                            block_index: site.block,
                            span: site.span,
                            candidate_ids: vec![],
                            reason: "与个人记录的引文写法相同，请核对。",
                        });
                    }
                }
            }
            let rows: std::collections::HashMap<_, _> = result
                .body
                .iter()
                .enumerate()
                .map(|(i, p)| (p.block_index, i))
                .collect();
            hints.sort_by_key(|h| (rows[&h.block_index], h.span));
        }
        hints
    }
    pub fn change(&self, result: &CheckResult, sites: &[Site], include: bool) -> Result<Self> {
        let body: Vec<_> = result.body.iter().collect();
        let digest = fingerprint(&body);
        let mut next = self.clone();
        let mut index = 0;
        next.edits.retain(|_| {
            let keep = !self
                .local(index)
                .is_some_and(|s| sites.iter().any(|site| site.overlaps(s)));
            index += 1;
            keep
        });
        next.applied.clear();
        for (n, &site) in sites.iter().enumerate() {
            ensure!(
                !sites[..n].iter().any(|s| site.overlaps(*s)),
                "所选范围有重叠，请分别核查。"
            );
            let p = site.paragraph(result);
            let text = site.text(result);
            ensure!(!text.trim().is_empty(), "请选中完整引文。");
            let found = if include {
                read(p, site.span, &result.references)?
            } else {
                vec![]
            };
            check_overlap(site, &result.citations, &found, false)?;
            let mut edit = Edit {
                text: text.to_owned(),
                include,
                story: p.story.clone(),
                body: digest,
                block: site.block,
                start: site.span.0,
                context: context(p, site.span),
                unique: false,
            };
            edit.unique = edit.by_context(&body).len() == 1;
            next.edits.retain(|old| !old.same_anchor(&edit));
            next.edits.push(edit);
        }
        Ok(next)
    }

    pub fn similar(
        &self,
        source: Site,
        result: &CheckResult,
        hints: &[MissingCitation],
        include: bool,
    ) -> Vec<Site> {
        let raw = source.text(result);
        let rule = Rule::from_text(raw);
        let mut sites = vec![];
        for p in &result.body {
            sites.extend(occurrences(p, raw));
        }
        if let Some(rule) = rule {
            sites.extend(
                hints
                    .iter()
                    .map(Site::from)
                    .filter(|s| Rule::from_text(s.text(result)) == Some(rule)),
            );
        }
        sites.sort_by_key(|s| (s.block, s.span));
        sites.dedup();
        sites.retain(|s| {
            !self.applied.iter().any(|(t, _)| s.overlaps(*t))
                && if include {
                    !result.citations.iter().any(|c| s.overlaps(Site::of(c)))
                        && read(s.paragraph(result), s.span, &result.references).is_ok()
                } else {
                    result.citations.iter().any(|c| Site::of(c) == *s)
                        || hints.iter().any(|h| Site::from(h) == *s)
                }
        });
        sites
    }

    pub(super) fn apply<'a>(
        &mut self,
        body: impl Iterator<Item = &'a Paragraph>,
        citations: &mut Vec<Citation>,
        references: &[ReferenceEntry],
        style: CitationStyle,
    ) {
        self.applied.clear();
        self.pending.clear();
        self.numeric_only = style == CitationStyle::Numeric;
        if self.paused || self.edits.is_empty() && self.rules.is_empty() {
            return;
        }
        let body: Vec<_> = body.filter(|p| !p.text.trim().is_empty()).collect();
        let mut ordered = body.clone();
        ordered.sort_by_key(|p| p.root_order);
        let digest = fingerprint(&ordered);
        let located: Vec<_> = self
            .edits
            .iter()
            .map(|e| e.locate(&body, &digest))
            .collect();
        for (i, edit) in self.edits.iter().enumerate() {
            let sites = &located[i];
            if sites.is_empty() {
                continue;
            }
            self.pending.push(i);
            let [site] = sites.as_slice() else { continue };
            let site = *site;
            if (!edit.unique && edit.body != digest)
                || located.iter().enumerate().any(|(j, other)| {
                    i != j
                        && other.len() == 1
                        && site.overlaps(other[0])
                        && (self.edits[j].unique || self.edits[j].body == digest)
                })
            {
                continue;
            }
            let p = body.iter().find(|p| p.block_index == site.block).unwrap();
            let additions = if edit.include {
                let Ok(items) = read(p, site.span, references) else {
                    continue;
                };
                if style != CitationStyle::Auto && style != items[0].source_format.citation_style()
                {
                    continue;
                }
                items
            } else {
                vec![]
            };
            if check_overlap(site, citations, &additions, true).is_err() {
                continue;
            }
            citations.retain(|c| !site.overlaps(Site::of(c)));
            citations.extend(additions);
            self.applied.push((site, Origin::Local(i)));
            self.pending.pop();
        }
        if !self.rules.is_empty() && !self.numeric_only {
            let hints =
                super::review::missing::scan(body.iter().copied(), citations, references, &[]);
            for h in &hints {
                let site = Site::from(h);
                if h.candidate_ids.is_empty() || self.applied.iter().any(|(s, _)| site.overlaps(*s))
                {
                    continue;
                }
                let p = body.iter().find(|p| p.block_index == site.block).unwrap();
                let raw = &p.text[site.span.0..site.span.1];
                let Some(rule) = Rule::from_text(raw).filter(|r| self.rules.contains(r)) else {
                    continue;
                };
                let Ok(items) = read(p, site.span, references) else {
                    continue;
                };
                citations.extend(items);
                self.applied.push((site, Origin::Personal(rule)));
            }
        }
        order_citations(citations);
    }
}

fn word_character(c: char) -> bool {
    year_digit(c) || c.is_ascii_alphabetic() || matches!(c,'Ａ'..='Ｚ'|'ａ'..='ｚ')
}

// 同文提示只找完整的数字和英文姓名。中文引述语可能直接连着作者。
fn occurrences<'a>(p: &'a Paragraph, raw: &'a str) -> impl Iterator<Item = Site> + 'a {
    p.text.match_indices(raw).filter_map(move |(a, _)| {
        let b = a + raw.len();
        if raw.is_empty()
            || p.text[..a].ends_with(word_character) && raw.starts_with(word_character)
            || p.text[b..].starts_with(word_character) && raw.ends_with(word_character)
        {
            return None;
        }
        Some(Site {
            block: p.block_index,
            span: (a, b),
        })
    })
}

fn check_overlap(
    site: Site,
    citations: &[Citation],
    items: &[Citation],
    replay: bool,
) -> Result<()> {
    let mut hits = citations.iter().filter(|c| site.overlaps(Site::of(c)));
    if let Some(first) = hits.next() {
        if let Some(item) = items.first() {
            ensure!(hits.next().is_none(), "选区包含多条引文，请分别选取。");
            ensure!(
                item.year.is_some() && first.year == item.year,
                "请保留原引文的完整年份。编号请按整组核查。"
            );
        } else if replay && first.year.is_some() && Site::of(first) != site {
            // 曾手动缩短或延长署名，重查时先遇到内置规则的原范围。
            let raw = &first.paragraph.text[site.span.0..site.span.1];
            ensure!(
                hits.next().is_none()
                    && year_matches(raw)
                        .iter()
                        .any(|m| Some(year_key(m.as_str())) == first.year),
                "原引文范围已变化。"
            );
        } else {
            ensure!(
                Site::of(first) == site && hits.all(|c| Site::of(c) == site),
                "请点击原引文标记，完整排除这一处。"
            );
        }
    }
    Ok(())
}

// 以用户圈定的完整署名为边界，不再剥离可能是姓名一部分的引述词。
fn read(
    p: &Paragraph,
    span: (usize, usize),
    references: &[ReferenceEntry],
) -> Result<Vec<Citation>> {
    let raw = &p.text[span.0..span.1];
    ensure!(
        !(raw.ends_with(word_character) && p.text[span.1..].starts_with(word_character)
            || raw.starts_with(word_character) && p.text[..span.0].ends_with(word_character)),
        "请选中完整的姓名、年份后缀或编号。"
    );
    let text = normalize_text(raw);
    ensure!(
        !text.starts_with('《') && super::regexes::english_reports(raw).next().is_none(),
        "报告题名不能确定作者，请保留候选并核对文末署名。"
    );
    let mut item = Citation {
        citation_id: 0,
        paragraph: Arc::new(p.clone()),
        raw: raw.to_owned(),
        kind: "叙述式".into(),
        source_format: CitationFormat::AuthorYear,
        authors: vec![],
        initials: vec![],
        alternative_first: None,
        year: None,
        number: None,
        et_al: false,
        status: CitationStatus::Unmatched,
        matched_reference_ids: vec![],
        candidate_reference_ids: vec![],
        message: String::new(),
        span: Some(span),
        evidence: None,
        format_issue: false,
    };
    let error = "请只选一组完整的作者和年份，或一组文献编号。连写年份请先在 Word 中核实。";
    let first = text.chars().next().context(error)?;
    let last = text.chars().next_back().unwrap();
    let inner = if paired(first, last) {
        text[first.len_utf8()..text.len() - last.len_utf8()].trim()
    } else {
        &text
    };
    let years = year_matches(inner);
    if years.is_empty() {
        ensure!(
            inner
                .chars()
                .all(|c| c.is_ascii_digit() || c.is_whitespace() || ",;、-–—".contains(c)),
            error
        );
        let numbers = super::expand_numeric_content(&inner.replace('、', ","))
            .map_err(|_| anyhow::anyhow!(error))?;
        ensure!(
            numbers.iter().all(|n| *n > 0 && !(1800..=2099).contains(n)),
            error
        );
        item.source_format = match first {
            '(' => CitationFormat::NumericParen,
            '[' | '【' | '〔' => CitationFormat::NumericBracket,
            _ => CitationFormat::NumericSuperscript,
        };
        item.kind = item.source_format.label().into();
        return Ok(numbers
            .into_iter()
            .map(|n| Citation {
                number: Some(n),
                ..item.clone()
            })
            .collect());
    }
    let year = years[0];
    let prefix = inner[..year.start()].trim_end();
    let mut suffix = inner[year.end()..].trim();
    let mut author = prefix;
    if let Some(open) = prefix
        .chars()
        .next_back()
        .filter(|c| matches!(c, '(' | '[' | '【' | '〔'))
    {
        ensure!(paired(open, last), error);
        author = prefix[..prefix.len() - open.len_utf8()].trim_end();
        suffix = suffix.strip_suffix(last).context(error)?.trim_end();
    }
    author = author
        .trim_end_matches([',', ':', '、', '·', '—'])
        .trim_end();
    ensure!(
        !author.is_empty()
            && author.chars().any(char::is_alphabetic)
            && !year_re().is_match(author)
            && !author.contains([';', '。', '〔', '【', '[', '(']),
        error
    );
    ensure!(
        suffix.is_empty()
            || suffix == "年"
            || page_suffix(suffix)
                .is_some_and(|pg| pg.len == suffix.len() && (!pg.bare || years.len() == 1)),
        error
    );
    let names = narrative_names(author, true, references);
    ensure!(!names.authors.is_empty(), error);
    item.authors = names.authors;
    item.et_al = names.et_al;
    item.initials = names.initials;
    item.year = Some(year_key(year.as_str()));
    Ok(vec![item])
}
