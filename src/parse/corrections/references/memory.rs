//! 跨稿只比较原段内容。分段记住交界两侧，署名记住整条，编号只记取号方式。
use super::*;
use sha2::Digest as _;
use std::collections::BTreeMap;

type Digest = [u8; 32];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceMemory {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    boundaries: Vec<Mark<bool>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    fields: Vec<Mark<Fields>>,
    // 旧版只有整表摘要。遇到原表才有足够信息构造内容定位。
    #[serde(
        default,
        rename = "references",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    legacy: BTreeMap<String, ReferencePlan>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Mark<T> {
    parts: Vec<Digest>,
    exact: Option<(Digest, usize)>,
    value: T,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Fields {
    byline: Option<ReferenceFields>,
    number: Option<Number>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
enum Number {
    Printed,
    Automatic,
    Omit(Digest),
}

// 年份和机构名称里的数字属于原文。只有明确的条首标签才从内容摘要中剥离。
pub(super) fn label(text: &str) -> Option<(i32, &str)> {
    let (open, close) = match text.chars().next()? {
        '[' => ("[", "]"),
        '(' => ("(", ")"),
        '【' => ("【", "】"),
        '〔' => ("〔", "〕"),
        '〈' => ("〈", "〉"),
        '第' => ("第", "号"),
        _ => ("", ""),
    };
    let tail = text.strip_prefix(open)?.trim_start();
    let end = tail.bytes().take_while(u8::is_ascii_digit).count();
    let n = tail[..end].parse::<i32>().ok()?;
    if n <= 0 || (1800..=2099).contains(&n) {
        return None;
    }
    let rest = &tail[end..];
    let body = if open.is_empty() {
        rest.strip_prefix(['.', ')', '、', ':'])?
    } else {
        rest.trim_start().strip_prefix(close)?
    }
    .trim_start();
    (!body.is_empty() && !body.starts_with(|c: char| c.is_ascii_digit())).then_some((n, body))
}

pub(super) fn key(text: &str) -> Digest {
    let text = normalize_text(text);
    let content = label(&text).map_or(text.as_str(), |(_, body)| body);
    Sha256::digest(content).into()
}

// 旧版还允许手填以空格隔开的编号。这类数字保留在原文中，仅在明确手填时取号。
pub(super) fn printed(text: &str) -> Option<i32> {
    if let Some((n, _)) = label(text) {
        return Some(n);
    }
    let prefix = text
        .trim_start_matches(['[', '(', '【', '〔', '〈', '第'])
        .trim_start();
    let digits = prefix.bytes().take_while(u8::is_ascii_digit).count();
    if (digits >= 4 && prefix == text)
        || !prefix[digits..].starts_with([']', ')', '】', '〕', '〉', '.', '、', ':', '号', ' '])
    {
        return None;
    }
    prefix[..digits].parse().ok().filter(|&n| n > 0)
}

pub(super) fn segment(p: &Paragraph) -> Digest {
    let mut hash = Sha256::new();
    hash.update(p.auto_number.unwrap_or_default().to_le_bytes());
    hash.update(normalize_text(&p.text));
    hash.finalize().into()
}

fn numbered_key(source: &Source, start: usize) -> Digest {
    // 数字编号制必须保留可读编号，只有原表仍相同时沿用手动去号。
    if source.style == CitationStyle::Numeric {
        source.automatic.digest
    } else {
        source.segments[start]
    }
}

fn same_byline(a: &ReferenceFields, b: &ReferenceFields) -> bool {
    a.authors == b.authors && a.year == b.year && a.more == b.more
}

impl<T> Mark<T> {
    // 只从当前核查的文稿取原文。摘要未命中或命中多处时不猜测。
    fn excerpt(&self, source: Option<&Source>, boundary: bool) -> Option<String> {
        let source = source?;
        let keys = if boundary {
            &source.segments
        } else {
            &source.keys
        };
        let range = self.locate(source, keys, &mut false)?;
        Some(source.paragraphs[range].join(if boundary { " ⏐ " } else { " " }))
    }

    fn new(source: &Source, keys: &[Digest], range: Range<usize>, value: T) -> Self {
        let parts = keys[range.clone()].to_vec();
        let repeated = keys
            .windows(parts.len())
            .filter(|seq| *seq == parts)
            .nth(1)
            .is_some();
        Self {
            parts,
            exact: repeated.then_some((source.automatic.digest, range.start)),
            value,
        }
    }

    fn locate(
        &self,
        source: &Source,
        keys: &[Digest],
        ambiguous: &mut bool,
    ) -> Option<Range<usize>> {
        if self.parts.is_empty() {
            return None;
        }
        if let Some((digest, start)) = self.exact {
            if digest != source.automatic.digest {
                return None;
            }
            let range = start..start.checked_add(self.parts.len())?;
            return (keys.get(range.clone()) == Some(&self.parts)).then_some(range);
        }
        let mut matches = keys
            .windows(self.parts.len())
            .enumerate()
            .filter(|(_, seq)| *seq == self.parts);
        let (start, _) = matches.next()?;
        if matches.next().is_some() {
            *ambiguous = true;
            return None;
        }
        Some(start..start + self.parts.len())
    }
}

impl ReferenceEdits {
    /// 顺序与 ReferenceMemory::remove 一致。只在管理页面打开时取得已定位的原文。
    pub fn memory_descriptions(&self) -> Vec<String> {
        let source = self.source.as_deref();
        let mut rows = Vec::with_capacity(self.memory.len());
        let mut add = |action: &str, excerpt: Option<String>| {
            rows.push(match excerpt {
                Some(text) => format!("{action}　·　本稿　{text}"),
                None => format!("{action}　·　未定位原文"),
            });
        };
        for mark in &self.memory.boundaries {
            add(
                if mark.value {
                    "拆分条目"
                } else {
                    "合并条目"
                },
                mark.excerpt(source, true),
            );
        }
        for mark in &self.memory.fields {
            let mut parts = Vec::new();
            if let Some(fields) = &mark.value.byline {
                let more = if fields.more { "等" } else { "" };
                parts.push(format!(
                    "修正署名和年份　{}{more} {}",
                    fields.authors, fields.year
                ));
            }
            if let Some(number) = &mark.value.number {
                parts.push(
                    match number {
                        Number::Automatic => "使用自动编号",
                        Number::Printed => "使用原文编号",
                        Number::Omit(_) => "忽略编号",
                    }
                    .to_owned(),
                );
            }
            add(&parts.join(" · "), mark.excerpt(source, false));
        }
        for plan in self.memory.legacy.values() {
            add(
                &format!("旧版整表纠错（{} 条文献）", plan.groups.len()),
                None,
            );
        }
        rows
    }
}

impl ReferenceMemory {
    /// 只移除选中的记忆，重新核查时再根据剩余的记忆分组。
    pub fn remove(&mut self, index: usize) {
        if index < self.boundaries.len() {
            self.boundaries.remove(index);
            return;
        }
        let index = index - self.boundaries.len();
        if index < self.fields.len() {
            self.fields.remove(index);
            return;
        }
        let key = self
            .legacy
            .keys()
            .nth(index - self.fields.len())
            .unwrap()
            .clone();
        self.legacy.remove(&key);
    }

    pub(super) fn import_fields(
        &mut self,
        source: &Source,
        groups: &[Group],
        old: ReferencePlan,
    ) -> Result<()> {
        for group in old.groups {
            let Some(fields) = group.fields else { continue };
            let range = group.range;
            let Some(index) = groups.iter().position(|g| g.range == range) else {
                continue;
            };
            if !self
                .fields
                .iter()
                .any(|m| m.locate(source, &source.keys, &mut false).as_ref() == Some(&range))
            {
                let fields = fields.validated(source, range.clone())?;
                self.remember(source, index, range, fields, None);
            }
        }
        Ok(())
    }
    pub fn len(&self) -> usize {
        self.fields.len() + self.boundaries.len() + self.legacy.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub(super) fn boundary(&mut self, source: &Source, at: usize, split: bool) {
        let range = at - 1..at + 1;
        self.boundaries
            .retain(|m| m.locate(source, &source.segments, &mut false).as_ref() != Some(&range));
        if source.automatic.groups.iter().any(|g| g.range.start == at) != split {
            let mut mark = Mark::new(source, &source.segments, range, split);
            if !split
                && (source.numbers[at].is_some()
                    || printed(&normalize_text(&source.paragraphs[at])).is_some())
            {
                mark.exact = Some((source.automatic.digest, at - 1));
            }
            self.boundaries.push(mark);
        }
    }

    pub(super) fn forget(&mut self, source: &Source, index: usize, group: &Group) {
        if let Some(current) = &group.fields {
            self.remember(
                source,
                index,
                group.range.clone(),
                source.baseline[index].clone(),
                Some(current),
            );
        }
    }

    pub(super) fn remember(
        &mut self,
        source: &Source,
        index: usize,
        range: Range<usize>,
        mut fields: ReferenceFields,
        current: Option<&ReferenceFields>,
    ) {
        let mut value = self
            .fields
            .iter()
            .position(|m| m.locate(source, &source.keys, &mut false).as_ref() == Some(&range))
            .map(|i| self.fields.remove(i).value)
            .unwrap_or_default();
        let baseline = &source.baseline[index];
        let now = current.unwrap_or(baseline);
        let start = range.start;
        // 制式或编号变动可能只启用一部分字段。只更新本次用户改过的部分。
        if fields.number != now.number {
            value.number = if fields.number == baseline.number {
                None
            } else if fields.number.is_empty() {
                Some(Number::Omit(numbered_key(source, start)))
            } else if printed(&normalize_text(&source.paragraphs[start]))
                == fields.number.parse().ok()
            {
                Some(Number::Printed)
            } else {
                Some(Number::Automatic)
            };
        }
        if !same_byline(&fields, now) {
            fields.number.clear();
            value.byline = (!same_byline(&fields, baseline)).then_some(fields);
        }
        if value.byline.is_some() || value.number.is_some() {
            self.fields
                .push(Mark::new(source, &source.keys, range, value));
        }
    }

    pub(super) fn reset(&mut self, source: &Source, plan: &ReferencePlan) {
        self.boundaries.retain(|m| {
            !m.locate(source, &source.segments, &mut false)
                .is_some_and(|r| {
                    let at = r.start + 1;
                    plan.groups.iter().any(|g| g.range.start == at)
                        != source.automatic.groups.iter().any(|g| g.range.start == at)
                })
        });
        for (i, group) in plan.groups.iter().enumerate() {
            self.forget(source, i, group);
        }
    }

    pub(super) fn take_legacy(
        &mut self,
        source: &Source,
        ambiguous: &mut bool,
    ) -> Result<Option<ReferencePlan>> {
        let digest = source.automatic.digest;
        let mut old = self.legacy.values().filter(|plan| plan.digest == digest);
        let Some(plan) = old.next() else {
            return Ok(None);
        };
        if old.any(|other| other != plan) {
            *ambiguous = true;
            return Ok(None);
        }
        let plan = plan.clone();
        let mut start = 0;
        for group in &plan.groups {
            ensure!(
                group.range.start == start
                    && !group.range.is_empty()
                    && group.range.end <= source.keys.len(),
                "旧版文末纠错分段与原稿不符。"
            );
            start = group.range.end;
        }
        ensure!(start == source.keys.len(), "旧版文末纠错没有覆盖全部原段。");
        self.legacy.retain(|_, p| p.digest != digest);
        for at in 1..start {
            let split = plan.groups.iter().any(|g| g.range.start == at);
            if split != source.automatic.groups.iter().any(|g| g.range.start == at)
                && !self
                    .boundaries
                    .iter()
                    .any(|m| m.locate(source, &source.segments, ambiguous) == Some(at - 1..at + 1))
            {
                self.boundary(source, at, split);
            }
        }
        Ok(Some(plan))
    }

    pub(super) fn groups(&self, source: &Source, ambiguous: &mut bool) -> Vec<Group> {
        let mut ends = vec![false; source.keys.len()];
        for g in &source.automatic.groups {
            ends[g.range.end - 1] = true;
        }
        for mark in &self.boundaries {
            if let Some(range) = mark
                .locate(source, &source.segments, ambiguous)
                .filter(|r| r.len() == 2)
            {
                ends[range.start] = mark.value;
            }
        }
        let mut start = 0;
        ends.into_iter()
            .enumerate()
            .filter_map(|(i, end)| {
                if !end {
                    return None;
                }
                let range = start..i + 1;
                start = i + 1;
                Some(Group {
                    range,
                    fields: None,
                })
            })
            .collect()
    }

    pub(super) fn apply(
        &self,
        source: &Source,
        groups: &mut [Group],
        entries: &mut [ReferenceEntry],
        ambiguous: &mut bool,
    ) -> Result<()> {
        for mark in &self.fields {
            let Some(range) = mark.locate(source, &source.keys, ambiguous) else {
                continue;
            };
            let Ok(i) = groups.binary_search_by_key(&range.start, |g| g.range.start) else {
                continue;
            };
            if groups[i].range != range {
                continue;
            }
            let entry = &mut entries[i];
            let start = range.start;
            let mut corrected = false;
            if source.style != CitationStyle::Numeric {
                if let Some(fields) = &mark.value.byline {
                    let values = fields.validated(source, range)?;
                    let number = entry.number;
                    values.apply(entry);
                    entry.number = number;
                    corrected = !same_byline(&values, &source.baseline[i]);
                }
            }
            if source.style != CitationStyle::AuthorYear {
                let number = match &mark.value.number {
                    Some(Number::Automatic) => source.numbers[start].map(Some),
                    Some(Number::Printed) => {
                        printed(&normalize_text(&source.paragraphs[start])).map(Some)
                    }
                    Some(Number::Omit(key)) if *key == numbered_key(source, start) => Some(None),
                    _ => None,
                };
                if let Some(n) = number {
                    corrected |= entry.number != n;
                    entry.number = n;
                }
            }
            if corrected {
                groups[i].fields = Some(ReferenceFields::from(&*entry));
            }
        }
        Ok(())
    }
}
