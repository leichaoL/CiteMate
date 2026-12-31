//! 按原文位置查找遗漏的作者年份和特殊括号编号。报告只选取部分查漏线索。
use crate::parse::citation::{
    byline, looks_like_author_expression, narrative_names, number_cue, sample_period,
    strip_author_prefix_len, year_range_label,
};
use crate::parse::normalize::{is_han, year_digit, year_key, year_matches};
use crate::parse::regexes::{
    doc_type_marker_re, paired, review_position_re, HAN_BYLINE, YEAR_DIGITS, YEAR_SUFFIX,
};
use crate::{corrections::Rule, CheckResult, MissingCitation, ReferenceEntry};
use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

// 年份前允许非标准分隔与方括号，保留原文的全半角、空格和字节位置。
static BEFORE: LazyLock<Regex> = LazyLock::new(|| {
    let particles = crate::parse::regexes::PARTICLES;
    let list = crate::parse::regexes::english_byline(&format!(
        r"{particles}\p{{Latin}}[\p{{Latin}}\p{{M}}’'\-]+"
    ));
    let report = r"《[^《》\n]{2,80}报告》";
    let suffix = concat!(
        r"(?:\s*(?P<etal>等人?|[,，]?\s*(?i:et\s*al)[.．。]?))?",
        r"(?P<sep>\s*[,，、:：·•﹐﹕—]?\s*)(?P<open>[\[［【〔（(])?\s*$"
    );
    Regex::new(&format!(r"(?P<name>{list}|{report}|{HAN_BYLINE}){suffix}")).unwrap()
});

// 两个年份之间没有分隔。只在署名后的分隔符与明确的右边界之间查漏。
static JOINED_YEARS: LazyLock<Regex> = LazyLock::new(|| {
    let year = format!("{YEAR_DIGITS}{YEAR_SUFFIX}");
    Regex::new(&format!(
        r"(?i)[,，、(（\[［【〔]\s*({year})({year})\s*(?:[)）\]］】〕;；,，.。]|$)"
    ))
    .unwrap()
});

impl CheckResult {
    /// 返回当前核查范围内尚未被自动引文覆盖的线索，位置是段落原文的 UTF-8 字节范围。
    pub fn missing_citations(&self) -> Vec<MissingCitation> {
        scan(self.body.iter(), &self.citations, &self.references, &[])
    }
}

pub(in crate::parse) fn scan<'a>(
    body: impl Iterator<Item = &'a crate::Paragraph>,
    citations: &[crate::Citation],
    references: &[ReferenceEntry],
    rules: &[Rule],
) -> Vec<MissingCitation> {
    let mut covered = HashMap::<_, Vec<_>>::new();
    for citation in citations {
        if let Some(span) = citation.span {
            covered
                .entry(citation.paragraph.block_index)
                .or_default()
                .push(span);
        }
    }
    let mut by_year = HashMap::<_, Vec<_>>::new();
    let mut by_number = HashMap::<_, Vec<_>>::new();
    let organizations = super::organization_names(references);
    for entry in references {
        if let Some(n) = entry.number {
            by_number.entry(n).or_default().push(entry.entry_id);
        }
        if let Some(year) = entry.year.as_deref() {
            by_year.entry(year).or_default().push(entry);
        }
    }
    let mut result = Vec::new();
    for p in body {
        let first = result.len();
        let spans = covered.get(&p.block_index).map_or(&[][..], Vec::as_slice);
        let uncovered =
            |h: &MissingCitation| !spans.iter().any(|&(a, b)| a < h.span.1 && b > h.span.0);
        let mut start = 0;
        // 报告题名和带页码的多年引述都要保留整处。其余线索仍按单年索引查找。
        let mut marked = review_position_re()
            .captures_iter(&p.text)
            .filter_map(|hit| {
                if hit.name("english").is_some() {
                    return Some((hit.name("report_year").unwrap(), Some(hit)));
                }
                let years = hit.name("pages_year")?;
                years
                    .as_str()
                    .contains([',', '，', '、'])
                    .then_some((years, None))
            })
            .peekable();
        for year in year_matches(&p.text) {
            let marked_year = marked.next_if(|(m, _)| m.start() == year.start());
            if year.start() < start
                || spans
                    .iter()
                    .any(|&(a, b)| a < year.end() && b > year.start())
            {
                continue;
            }
            let span = crate::parse::citation::review_year(&p.text, year);
            let raw = &p.text[span.clone()];
            let key = year_key(raw);
            let entries = by_year.get(key.as_str()).map_or(&[][..], Vec::as_slice);
            let positions = spans.iter().copied();
            let hint = if let Some((_, Some(hit))) = marked_year {
                Some(report(p.block_index, &hit, entries))
            } else {
                let span = marked_year.map_or(span, |(years, _)| years.range());
                let group;
                let entries = if span.end > year.end() {
                    let Some(items) = super::year_entries(&p.text[span.clone()], references) else {
                        continue;
                    };
                    group = items;
                    &group
                } else {
                    entries
                };
                locate(
                    p,
                    span,
                    entries,
                    references,
                    &organizations,
                    positions,
                    rules,
                )
            };
            if let Some(hit) = hint.filter(uncovered) {
                start = hit.span.1;
                result.push(hit);
            }
        }
        for pair in JOINED_YEARS.captures_iter(&p.text) {
            let a = pair.get(1).unwrap();
            let b = pair.get(2).unwrap();
            // 按文末顺序各列一次。2011b2011 可提示 2011b 或 2011，不能推到 2011a。
            let years = [year_key(a.as_str()), year_key(b.as_str())];
            let entries: Vec<_> = references
                .iter()
                .filter(|r| r.year.as_ref().is_some_and(|y| years.contains(y)))
                .collect();
            let hint = locate(
                p,
                a.start()..b.end(),
                &entries,
                references,
                &organizations,
                spans.iter().copied(),
                &[],
            );
            if let Some(mut hint) = hint.filter(|h| !h.candidate_ids.is_empty() && uncovered(h)) {
                hint.reason = "年份可能重复或粘连，请核对原文和文末条目。";
                result.push(hint);
            }
        }
        number_hints(p, spans, &by_number, &mut result);
        result[first..].sort_by_key(|h| h.span);
    }
    result
}

// 同年条目的题名可能只比原文多几个字。书名号内的逗号也不能当作字段分隔。
fn has_report_title(entry: &str, title: &str, year: &str) -> bool {
    const QUOTES: [(char, char); 3] = [('《', '》'), ('“', '”'), ('"', '"')];
    let bracketed_year = |s: &str| {
        s.strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .is_some_and(|s| s.trim() == year)
    };
    entry.match_indices(title).any(|(i, _)| {
        let before = entry[..i].trim_end();
        let after = entry[i + title.len()..].trim_start();
        let (left, right) = QUOTES
            .iter()
            .find_map(|&(open, close)| before.strip_suffix(open).zip(after.strip_prefix(close)))
            .unwrap_or((before, after));
        let left = left.trim_end();
        let right = right.trim_start();
        // 只把第一个独立年份视为前置出版年，避免在题名内的同一年份后截断。
        let start = left.is_empty()
            || left.ends_with([',', '.', '。', ';', ':'])
            || (left.rfind('(').is_some_and(|i| bracketed_year(&left[i..]))
                || left.rsplit([' ', ',', '.', '。', ';']).next() == Some(year))
                && year_matches(left).len() == 1;
        let next_field = right.split([',', '.', '。', ';']).next().unwrap().trim();
        let end = right.is_empty()
            || right.starts_with([',', '.', '。', ';'])
            || next_field == year
            || bracketed_year(next_field)
            || doc_type_marker_re()
                .find(right)
                .is_some_and(|m| m.start() == 0);
        start
            && end
            && left.matches('《').count() == left.matches('》').count()
            && left.matches('“').count() == left.matches('”').count()
            && left.matches('"').count().is_multiple_of(2)
    })
}

fn report_ids(name: &str, year: &str, entries: &[&ReferenceEntry]) -> Vec<usize> {
    // 查找和文末条目同样做 NFKC 及空白归一化，展示保留原文。
    let year = year_key(year);
    let mut title = crate::text::normalize_text(name.trim_matches(['《', '》']));
    let apostrophe = !name.starts_with('《') && title.contains(['’', '\'']);
    if apostrophe {
        title = title.replace('’', "'");
    }
    entries
        .iter()
        .filter(|r| {
            if apostrophe {
                has_report_title(&r.text.replace('’', "'"), &title, &year)
            } else {
                has_report_title(&r.text, &title, &year)
            }
        })
        .map(|r| r.entry_id)
        .collect()
}

pub(super) fn report(
    block_index: usize,
    hit: &regex::Captures<'_>,
    entries: &[&ReferenceEntry],
) -> MissingCitation {
    let span = hit.get(0).unwrap();
    MissingCitation {
        block_index,
        span: (span.start(), span.end()),
        candidate_ids: report_ids(&hit["report"], &hit["report_year"], entries),
        reason: "报告题名后附有年份，请核对是否为引文。",
    }
}

pub(super) fn locate(
    paragraph: &crate::Paragraph,
    year: std::ops::Range<usize>,
    entries: &[&ReferenceEntry],
    references: &[ReferenceEntry],
    organizations: &[&str],
    spans: impl Iterator<Item = (usize, usize)>,
    rules: &[Rule],
) -> Option<MissingCitation> {
    let text = paragraph.text.as_str();
    let block_index = paragraph.block_index;
    if crate::parse::citation::is_document_number(text, year.clone()) {
        return None;
    }
    let prefix = &text[..year.start];
    if crate::parse::citation::date_description(prefix) {
        return None;
    }
    // 姓名不含数字。上一个数字可截住长段回扫，又不会切断长名单。
    let mut clause = prefix
        .rsplit(|c: char| year_digit(c) || c == '\n')
        .next()
        .unwrap();
    // 题名本身可包含年份和分号。
    if clause.contains("报告》") {
        if let Some(left) = prefix.rfind('《') {
            clause = &prefix[left..];
        }
    }
    let hit = BEFORE.captures(clause)?;
    let name = hit.name("name").unwrap();
    let after = text[year.end..]
        .trim_start()
        .trim_start_matches([')', '）', ']', '］', '】', '〕']);
    let (mut raw, mut literal) = byline::complete(clause, name, after, references);
    // 普通查漏只回看一个英文姓；文末确有全称时，保留完整的机构署名。
    let lead = &clause[..name.end()];
    if let Some(full) = organizations
        .iter()
        .filter_map(|name| crate::parse::reference::name_at_end(lead, name))
        .filter(|full| full.len() > raw.len())
        .max_by_key(|full| full.len())
    {
        raw = full;
        literal = true;
    }
    let mut start = prefix.len() - clause.len() + name.end() - raw.len();
    let opener = hit.name("open").map(|m| m.as_str().chars().next().unwrap());
    let open = opener.is_some();
    let pages = crate::parse::regexes::page_suffix(&text[year.end..]);
    let bare = pages.as_ref().is_some_and(|p| p.bare);
    let mut end = year.end + pages.as_ref().map_or(0, |p| p.len);
    let rest = text[end..].trim_start();
    let enclosing = text[..start].trim_end().chars().next_back();
    let enclosed = if let (
        Some(left @ ('[' | '［' | '【' | '〔')),
        Some(right @ (']' | '］' | '】' | '〕')),
    ) = (enclosing, rest.chars().next())
    {
        if !paired(left, right) {
            return None;
        }
        true
    } else {
        false
    };
    if bare
        && (!open && !enclosed && !rest.starts_with([';', '；', ')', '）'])
            || !year_matches(&text[year.end..end]).is_empty())
    {
        return None;
    }
    if let Some(opener) = opener {
        // Smith (2020, p. 8; Lee, 2022) 的分号后可能已有严格引文。
        if let Some(close) = rest.chars().next().filter(|&c| paired(opener, c)) {
            end = text.len() - rest.len() + close.len_utf8();
        } else if !matches!(opener, '(' | '（') || !rest.starts_with([';', '；']) {
            return None;
        }
    } else if rest.starts_with([
        '年', '月', '日', '季', '期', '号', '/', '／', '-', '－', '–', '—', '%', '％',
    ]) || rest
        .strip_prefix(['.', '．'])
        .is_some_and(|s| s.starts_with(year_digit))
    {
        return None;
    }

    let name = byline::in_context(raw, &text[..start], &text[end..], references, spans);
    if matches!(opener, Some('(' | '（'))
        && pages.is_none()
        && byline::date_label(name, &text[year.clone()], &text[end..], references)
    {
        return None;
    }
    start += raw.len() - name.len();
    let raw = name;
    let mut candidate_ids = Vec::new();
    let reason = if raw.starts_with('《') {
        candidate_ids = report_ids(raw, &text[year], entries);
        "报告题名后附有年份，请核对是否为引文。"
    } else {
        let names = narrative_names(raw, literal, references);
        let etal = names.et_al || hit.name("etal").is_some();
        if !etal && byline::field_list(&names.authors, references) {
            return None;
        }
        if !etal
            && text[year.clone()].contains([',', '，', '、'])
            && year_range_label(raw)
            && !byline::known(&names.authors, references)
        {
            return None;
        }
        let first = names.authors.first()?;
        let han = first.chars().all(is_han);
        let raw_start = start;
        // 先保留文末印出的全名，缺少全名时再从行文末尾找同年姓名。
        let key = if literal {
            first
        } else if han && references.iter().any(|r| r.authors.first() == Some(first)) {
            start += raw.find(first)?;
            first
        } else if han {
            let author = entries
                .iter()
                .filter_map(|r| r.authors.first())
                .filter(|n| first.ends_with(n.as_str()))
                .max_by_key(|n| n.len())
                .unwrap_or(first);
            start += raw.find(author)?;
            author
        } else {
            start += strip_author_prefix_len(raw);
            first
        };
        candidate_ids.extend(
            entries
                .iter()
                .filter(|r| {
                    r.authors.first() == Some(key)
                        || !organizations.is_empty()
                            && crate::parse::organization_at_end(raw, r) == Some(raw)
                })
                .map(|r| r.entry_id),
        );

        // 只给已启用的页码写法补疑点。按原署名起点定位，避免重复扣除引述语。
        let mut name = raw;
        if candidate_ids.is_empty()
            && !rules.is_empty()
            && han
            && pages.is_some()
            && Rule::from_text(&text[raw_start..end]).is_some_and(|rule| rules.contains(&rule))
        {
            if let Some(short) = byline::after_see(raw, references) {
                start = raw_start + raw.len() - short.len();
                name = short;
            }
            if name.ends_with("区间") && !year_matches(&text[year.end..end]).is_empty() {
                return None;
            }
        }
        if candidate_ids.is_empty() && !etal {
            let key = if name == raw { key.as_str() } else { name };
            let explicit = open || enclosed || pages.is_some() || !hit["sep"].trim().is_empty();
            let named = literal
                && references
                    .iter()
                    .any(|r| r.authors.first().map(String::as_str) == Some(key));
            if !explicit
                || !looks_like_author_expression(name)
                || (han
                    && ((key.chars().count() > 4 && !named)
                        || sample_period(key)
                        || matches!(
                            key,
                            "时间"
                                | "年份"
                                | "日期"
                                | "样本"
                                | "版本"
                                | "版次"
                                | "期间"
                                | "数据"
                                | "截至"
                                | "季度"
                                | "年度"
                        )))
            {
                return None;
            }
        }
        if pages.is_some() {
            "作者和年份后附有页码，请核对是否为引文。"
        } else if etal {
            "作者后有省略标记和年份，请核对是否为引文。"
        } else if open || enclosed {
            "作者后有括号标注的年份，请核对是否为引文。"
        } else {
            "作者和年份连用，尚未计入引文。"
        }
    };
    if bare && candidate_ids.is_empty() {
        return None;
    }
    Some(MissingCitation {
        block_index,
        span: (start, end),
        candidate_ids,
        reason,
    })
}

// 只处理有引文语境的特殊括号。普通方括号仅用于延续一串编号。
static NUMERIC_GROUP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?P<open>[\[［【〔])(?P<items>[0-9０-９,，、;；\s–—－\-]+)(?P<close>[\]］】〕])")
        .unwrap()
});

fn number_hints(
    p: &crate::Paragraph,
    covered: &[(usize, usize)],
    by_number: &HashMap<i32, Vec<usize>>,
    result: &mut Vec<MissingCitation>,
) {
    if !p.text.contains(['【', '〔']) {
        return;
    }
    let mut last: Option<usize> = None;
    for captures in NUMERIC_GROUP.captures_iter(&p.text) {
        let group = captures.get(0).unwrap();
        let start = group.start();
        let end = group.end();
        let prefix = p.text[..start].trim_end();
        let adjacent = last.take().is_some_and(|prev| {
            matches!(
                p.text[prev..start].trim(),
                "" | "、" | "," | "，" | "与" | "和" | "及"
            )
        });
        if !adjacent && !number_cue(prefix) {
            continue;
        }
        if !paired(
            captures["open"].chars().next().unwrap(),
            captures["close"].chars().next().unwrap(),
        ) || p.text[end..]
            .trim_start()
            .starts_with(['章', '节', '号', '期', '组', '年'])
        {
            continue;
        }
        let content = crate::text::normalize_text(&captures["items"]).replace('、', ",");
        if !year_matches(&content).is_empty() {
            continue;
        }
        let Ok(numbers) = crate::parse::expand_numeric_content(&content) else {
            continue;
        };
        if numbers.len() > 100 || numbers.iter().any(|n| *n <= 0) {
            continue;
        }
        last = Some(end);
        if matches!(&captures["open"], "[" | "［")
            || covered.iter().any(|&(a, b)| a < end && b > start)
        {
            continue;
        }
        let mut candidate_ids = Vec::new();
        for number in numbers {
            if let Some(ids) = by_number.get(&number) {
                for &id in ids {
                    if !candidate_ids.contains(&id) {
                        candidate_ids.push(id);
                    }
                }
            }
        }
        result.push(MissingCitation {
            block_index: p.block_index,
            span: (start, end),
            candidate_ids,
            reason: "文献编号使用特殊括号，请核对是否为引文。",
        });
    }
}
