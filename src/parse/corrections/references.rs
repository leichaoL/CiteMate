//! 只改变文末识别的输入。分组覆盖所有非空原段，文稿内的段落 ID 每次从本轮提取。
mod memory;
use super::*;
use crate::parse::{
    bibliography::{before_links, has_publication_year},
    normalize::separate_authors,
    normalize_surname,
    reference::{
        author_list_is_truncated, explicit_reference_number, parse_author_year_reference,
        review_byline,
    },
};
pub use memory::ReferenceMemory;
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceFields {
    pub authors: String,
    pub more: bool,
    pub year: String,
    pub number: String,
}

impl From<&ReferenceEntry> for ReferenceFields {
    fn from(r: &ReferenceEntry) -> Self {
        Self {
            authors: r.authors.join("、"),
            more: r.authors_more,
            year: r.year.clone().unwrap_or_default(),
            number: r.number.map_or_else(String::new, |n| n.to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Group {
    range: Range<usize>,
    fields: Option<ReferenceFields>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferencePlan {
    digest: [u8; 32],
    groups: Vec<Group>,
}

#[derive(Debug)]
struct Source {
    automatic: ReferencePlan,
    paragraphs: Vec<String>,
    keys: Vec<[u8; 32]>,
    segments: Vec<[u8; 32]>,
    baseline: Vec<ReferenceFields>,
    numbers: Vec<Option<i32>>,
    style: CitationStyle,
}

#[derive(Debug, Clone, Default)]
pub struct ReferenceEdits {
    /// 只描述本次文稿里实际命中的分段和字段，不按位置写入记忆库。
    pub saved: Option<ReferencePlan>,
    pub memory: ReferenceMemory,
    pub ambiguous: bool,
    source: Option<Arc<Source>>,
}

pub enum ReferenceChange {
    /// 在本条第 offset 个非空段之前拆分（从 0 开始）。
    Split(usize),
    MergeNext,
    Fields(ReferenceFields),
    RestoreFields,
    Reset,
}

// 只按完整单词核对，允许 van der Meer 这样的复姓，Smith 不能命中 Smithson。
fn follows_byline(words: &mut &[String], key: &str) -> bool {
    while !words.is_empty() {
        let mut rest = key;
        for (i, word) in words.iter().enumerate() {
            let Some(tail) = rest.strip_prefix(word) else {
                break;
            };
            if tail.is_empty() {
                *words = &words[i + 1..];
                return true;
            }
            rest = tail;
        }
        *words = &words[1..];
    }
    false
}

fn unnumbered(text: &str) -> &str {
    let value = memory::label(text).map_or(text, |(_, body)| body);
    value.strip_prefix("【作者】").unwrap_or(value).trim_start()
}

impl ReferenceFields {
    fn validated(&self, source: &Source, range: Range<usize>) -> Result<Self> {
        let text = normalize_text(&source.paragraphs[range.clone()].join(" "));
        let content = before_links(unnumbered(&text));
        let (byline, truncated) = review_byline(content);
        let words: Vec<_> = separate_authors(byline)
            .split(|c: char| c.is_whitespace() || ",;；、|.()[]".contains(c))
            .map(normalize_surname)
            .filter(|s| !s.is_empty())
            .collect();
        let mut rest = words.as_slice();
        let mut keys = Vec::new();
        if !self.authors.trim().is_empty() {
            for name in self.authors.split(['、', '，', ',', ';', '；']) {
                let key = normalize_surname(name.trim());
                ensure!(!key.is_empty(), "请填写作者姓名，英文只填姓氏。");
                ensure!(
                    follows_byline(&mut rest, &key),
                    "请按文末署名的顺序填写作者，英文只填完整姓氏。"
                );
                keys.push(key);
            }
        }
        let year = year_key(self.year.trim());
        if !year.is_empty() {
            ensure!(
                has_publication_year(content, &year),
                "请填写原文里的出版年份（1800 至 2099），保留 a、b 等后缀。"
            );
        }
        ensure!(!self.more || !keys.is_empty(), "请先填写已列出的作者。");
        ensure!(
            !self.more || truncated,
            "请核对署名末尾是否有“等”或 et al. 等省略标记。"
        );
        ensure!(
            source.style != CitationStyle::Numeric || (keys.is_empty() && year.is_empty()),
            "数字编号制仅使用编号。"
        );
        let number = normalize_text(&self.number);
        if !number.is_empty() {
            ensure!(
                source.style != CitationStyle::AuthorYear,
                "作者—年份制不使用编号。"
            );
            let n = number
                .parse::<i32>()
                .ok()
                .filter(|&n| n > 0 && number.bytes().all(|b| b.is_ascii_digit()))
                .context("编号应为正整数。")?;
            let first = normalize_text(&source.paragraphs[range.start]);
            let printed = memory::printed(&first) == Some(n);
            ensure!(
                printed || source.numbers[range.start] == Some(n),
                "请填写本条开头的完整编号或 Word 自动编号。"
            );
        }
        Ok(Self {
            authors: keys.join("、"),
            more: self.more,
            year,
            number,
        })
    }

    fn apply(&self, entry: &mut ReferenceEntry) {
        entry.authors = self
            .authors
            .split_terminator('、')
            .map(String::from)
            .collect();
        entry.authors_more = self.more;
        entry.year = (!self.year.is_empty()).then(|| self.year.clone());
        entry.number = self.number.parse().ok();
    }
}

impl Corrections {
    pub fn correct_reference(&self, index: usize, change: ReferenceChange) -> Result<Self> {
        use ReferenceChange::*;
        let mut next = self.clone();
        let refs = &mut next.references;
        let source = refs.source.as_ref().context("请先核查文稿。")?;
        let plan = refs.saved.as_ref().unwrap_or(&source.automatic);
        let groups = &plan.groups;
        let range = groups.get(index).context("请先选择文献。")?.range.clone();
        match change {
            Split(offset) => {
                ensure!(
                    offset > 0 && offset < range.len(),
                    "请选择条目内的分段位置。"
                );
                refs.memory.forget(source, index, &groups[index]);
                refs.memory.boundary(source, range.start + offset, true);
            }
            MergeNext => {
                let next = groups.get(index + 1).context("已经是最后一条。")?;
                refs.memory.forget(source, index, &groups[index]);
                refs.memory.forget(source, index + 1, next);
                refs.memory.boundary(source, range.end, false);
            }
            Fields(fields) => {
                let values = fields.validated(source, range.clone())?;
                refs.memory
                    .remember(source, index, range, values, groups[index].fields.as_ref());
            }
            RestoreFields => refs.memory.forget(source, index, &groups[index]),
            Reset => refs.memory.reset(source, plan),
        }
        Ok(next)
    }
}

impl ReferenceEdits {
    pub fn has_fields(&self, i: usize) -> bool {
        self.saved
            .as_ref()
            .is_some_and(|p| p.groups[i].fields.is_some())
    }

    pub fn changed(&self, i: usize) -> bool {
        let Some(plan) = &self.saved else {
            return false;
        };
        let group = &plan.groups[i];
        let auto = &self.source.as_ref().unwrap().automatic.groups;
        let j = auto.partition_point(|g| g.range.start < group.range.start);
        auto.get(j) != Some(group)
    }

    pub fn paragraphs(&self, i: usize) -> &[String] {
        let source = self.source.as_ref().unwrap();
        let group = &self.saved.as_ref().unwrap_or(&source.automatic).groups[i];
        &source.paragraphs[group.range.clone()]
    }

    pub fn style(&self) -> Option<CitationStyle> {
        self.source.as_ref().map(|s| s.style)
    }

    pub(in crate::parse) fn prepare(
        &mut self,
        paragraphs: &[&Paragraph],
        entries: &mut Vec<ReferenceEntry>,
        style: CitationStyle,
    ) -> Result<()> {
        let lines: Vec<_> = paragraphs
            .iter()
            .copied()
            .filter(|p| !crate::text::is_blank(&p.text))
            .collect();
        let mut hash = Sha256::new();
        hash.update(style.report_value());
        for p in &lines {
            hash.update(p.text.len().to_le_bytes());
            hash.update(&p.text);
            hash.update(p.auto_number.unwrap_or_default().to_le_bytes());
        }
        let mut start = 0;
        let groups = entries
            .iter()
            .map(|entry| {
                let len = entry.paragraph_ids.len();
                hash.update(len.to_le_bytes());
                let range = start..start + len;
                start += len;
                Group {
                    range,
                    fields: None,
                }
            })
            .collect();
        let mut source = Source {
            keys: lines.iter().map(|p| memory::key(&p.text)).collect(),
            segments: lines.iter().map(|p| memory::segment(p)).collect(),
            baseline: Vec::new(),
            automatic: ReferencePlan {
                digest: hash.finalize().into(),
                groups,
            },
            paragraphs: lines.iter().map(|p| p.text.clone()).collect(),
            numbers: lines.iter().map(|p| p.auto_number).collect(),
            style,
        };
        self.ambiguous = false;
        self.saved = None;
        let legacy = self.memory.take_legacy(&source, &mut self.ambiguous)?;
        let mut groups = self.memory.groups(&source, &mut self.ambiguous);
        let auto = &source.automatic.groups;
        if groups != *auto {
            let mut next = Vec::with_capacity(groups.len());
            for group in &groups {
                let range = group.range.clone();
                let i = auto.partition_point(|g| g.range.start < range.start);
                let mut entry = if auto.get(i).is_some_and(|g| g.range == range) {
                    entries[i].clone()
                } else {
                    regroup(&lines[range], style)
                };
                entry.entry_id = next.len() + 1;
                next.push(entry);
            }
            *entries = next;
        }
        source.baseline = entries.iter().map(ReferenceFields::from).collect();
        if let Some(old) = legacy {
            self.memory.import_fields(&source, &groups, old)?;
        }
        self.memory
            .apply(&source, &mut groups, entries, &mut self.ambiguous)?;
        ensure!(
            style != CitationStyle::Numeric || entries.iter().any(|r| r.number.is_some()),
            "数字编号制须保留至少一个可读编号。"
        );
        if groups != *auto {
            self.saved = Some(ReferencePlan {
                digest: source.automatic.digest,
                groups,
            });
        }
        self.source = Some(Arc::new(source));
        Ok(())
    }
}

fn regroup(lines: &[&Paragraph], style: CitationStyle) -> ReferenceEntry {
    let first = lines[0];
    let text = normalize_text(
        &lines
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
    );
    let number = (style != CitationStyle::AuthorYear)
        .then(|| explicit_reference_number(first))
        .flatten();
    let (authors, year) = (style != CitationStyle::Numeric)
        .then(|| parse_author_year_reference(&text))
        .flatten()
        .map(|(a, y)| (a, Some(y)))
        .unwrap_or_default();
    ReferenceEntry {
        entry_id: 0,
        authors_more: style != CitationStyle::Numeric && author_list_is_truncated(&text),
        text,
        location: first.location.clone(),
        paragraph_ids: lines.iter().map(|p| p.paragraph_id.clone()).collect(),
        number,
        authors,
        year,
        used_by: Vec::new(),
    }
}
