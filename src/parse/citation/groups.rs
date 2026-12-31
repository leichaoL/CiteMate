//! 连续年份共享署名。出现新署名时另取原文范围，页码与说明不参与续年。
use super::{
    comma_separated_han_authors, is_han, looks_like_author_expression, narrative_author_re,
    sample_period, year_matches,
};
use crate::parse::normalize::{year_digit, year_key};
use crate::parse::regexes::{author_prefix_re, page_suffix, paired};

pub(super) struct Group<'a> {
    pub text: &'a str,
    pub authors: &'a str,
    pub years: Vec<String>,
}

// 括号式与叙述式共用。只有带后缀的年份能引出独立的小写字母，p.、pp. 和新作者另读。
pub(super) fn add_year(text: &str, year: regex::Match<'_>, labels: &mut Vec<String>) -> usize {
    labels.push(year_key(year.as_str()));
    suffixes(text, year, |base, letter| {
        labels.push(year_key(&format!("{base}{letter}")))
    })
}

pub(super) fn suffixes(
    text: &str,
    year: regex::Match<'_>,
    mut append: impl FnMut(&str, char),
) -> usize {
    let mut end = year.end();
    let Some(base) = year.as_str().strip_suffix(|ch: char| !year_digit(ch)) else {
        return end;
    };
    while let Some(rest) = text[end..].trim_start().strip_prefix([',', '，', '、']) {
        let mut tail = rest.trim_start().chars();
        let Some(letter) = tail
            .next()
            .filter(|ch| ch.is_ascii_lowercase() || ('ａ'..='ｚ').contains(ch))
        else {
            break;
        };
        let after = tail.as_str().trim_start();
        if !ends_year_list(after) && !after.starts_with([';', '；', ']', '］']) {
            break;
        }
        append(base, letter);
        end = text.len() - tail.as_str().len();
    }
    end
}

fn joins_years(gap: &str) -> bool {
    let link = gap.trim();
    let word = link.trim_start_matches([',', '，', '、']).trim_start();
    !link.is_empty()
        && (matches!(word, "" | "和" | "与" | "及" | "&" | "＆")
            || word.eq_ignore_ascii_case("and"))
}

fn ends_year_list(after: &str) -> bool {
    let tail = after.trim_start();
    tail.is_empty()
        || tail.starts_with([',', '，', '、', '：', ':', '和', '及', '与', '＆', '&'])
        || tail.starts_with("and ")
}

fn year_end(segment: &str, end: usize) -> usize {
    match segment[end..].trim_start().strip_prefix('年') {
        Some(after) => segment.len() - after.len(),
        None => end,
    }
}

// 页码列表可能读到下一年的数字。只有独立年份另带明确页码，才沿用上一署名。
fn another_paged_year(segment: &str, start: usize, end: usize, year: regex::Match<'_>) -> bool {
    let prefix = segment[start..year.start()].trim_end();
    let Some(before) = prefix.strip_suffix([',', '，', '、']) else {
        return false;
    };
    let before = before.trim_end();
    // 「第18、2020、35页」是同一串页码；「18–21，2020，35页」中后一年单列页码。
    if start + before.len() > end
        || (year.end() < end && (prefix.ends_with('、') || before.contains('第')))
        || !before.ends_with(|c: char| year_digit(c) || c == '页')
    {
        return false;
    }
    // 先核对紧随年份的第一段页码。不能只读「第3季度」或「11:30」的开头。
    let after = year_end(segment, suffixes(segment, year, |_, _| {}));
    let tail = segment[after..].trim_start();
    let first = tail
        .match_indices([',', '，', '、'])
        .find(|(i, _)| *i > 0)
        .map_or(tail, |(i, _)| &tail[..i])
        .trim_end();
    page_suffix(first).is_some_and(|p| !p.bare && p.len == first.len())
}

fn page_end(
    segment: &str,
    start: usize,
    limit: usize,
    bracketed: bool,
    next: Option<regex::Match<'_>>,
) -> Option<usize> {
    let pages = page_suffix(&segment[start..limit])?;
    let end = start + pages.len;
    if pages.bare && !bracketed {
        // 无页码标记时，后面须有完整的新署名或另带页码的年份。
        let year = next?;
        if year.start() >= end && end != limit {
            byline(&segment[end..year.start()], false)?;
        } else if year.start() < end && !another_paged_year(&segment[..limit], start, end, year) {
            return None;
        }
    }
    Some(end)
}

// 只在上一条的年份或闭括号后处理连接词，保留姓名本身的首字。
pub(super) fn following(text: &str) -> &str {
    let name =
        text.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '，' | '、'));
    if let Some((word, rest)) = name.split_once(char::is_whitespace) {
        if word.eq_ignore_ascii_case("and") || word == "&" {
            return rest.trim_start();
        }
    }
    if let Some(rest) = name
        .strip_prefix("以及")
        .or_else(|| name.strip_prefix(['和', '与', '及']))
    {
        let rest = rest.trim_start();
        if rest.chars().take_while(|c| is_han(*c)).count() >= 2
            || rest.starts_with(char::is_uppercase)
        {
            return rest;
        }
    }
    name
}

// 说明后须有独立且完整的署名。普通逗号可能连接作者，不能据此丢掉名单前半段。
pub(super) fn after_note(value: &str) -> &str {
    static NOTE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"^(?:RRID:\s*[A-Za-z0-9_-]+,\s*|(?i:but\s+see)\s+",
            r"|(?:[^;；]+,\s*)?referred to as [^;；]+? by\s+|termed ‘[^’]+’ in\s+",
            r"|[^;；]+,\s*(?i:(?:also )?see)\s+|[^;；]+,\s*(?i:based on)\s+[^,]+,\s*",
            r"|(?:[a-z]+\s+){2,}[a-z]+:\s+)"
        ))
        .unwrap()
    });
    let Some(prefix) = NOTE.find(value) else {
        return value;
    };
    let tail = &value[prefix.end()..];
    let name =
        tail.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '，' | '(' | '（'));
    if narrative_author_re()
        .find(name)
        .is_some_and(|m| m.start() == 0)
    {
        tail
    } else {
        value
    }
}

fn byline(gap: &str, initial: bool) -> Option<&str> {
    let value = if initial {
        after_note(gap.trim_start())
    } else {
        following(gap)
    };
    let value = match author_prefix_re().find(value) {
        Some(prefix) if prefix.as_str().contains([',', '，']) => &value[prefix.end()..],
        _ => value,
    };
    let name = value.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '，'));
    if !looks_like_author_expression(name) || sample_period(name) {
        return None;
    }
    if !initial {
        // 新署名要有分隔和完整的作者表达式。不能把「数据截至2020年」当作新作者。
        if value.len() == gap.len()
            || name.len() == value.len()
            || matches!(name, "版本" | "版次" | "日期" | "年份")
        {
            return None;
        }
        if !narrative_author_re()
            .find(name)
            .is_some_and(|m| m.start() == 0)
            && comma_separated_han_authors(&name.replace('，', ",")).is_none()
        {
            return None;
        }
    }
    Some(name)
}

// 数字说明可能自带年份。先核对左右两条引文，再决定是否续年。
static NOTE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(concat!(
        r"[,，]\s*\d{4}年为样本期|(?:[,，]\s*\d{4}\s*)?[,，:：]\s*",
        r"(?:第?\d+(?:[-–—－]\d+)?(?:月|日|季度|期|章|[%％])",
        r"|\d+[.．]\d+[%％]?|\d{1,2}[:：]\d{2}|\d+[/／]\d+)"
    ))
    .unwrap()
});

fn numeric_note(
    segment: &str,
    after_year: usize,
    note: regex::Match<'_>,
    years: &[regex::Match<'_>],
) -> Option<std::ops::Range<usize>> {
    let start = segment[..note.start()].trim_end().len().max(after_year);
    let next = years.get(years.partition_point(|y| y.start() < note.end()))?;
    let right = &segment[note.end()..next.start()];
    if !right.trim_start().starts_with([',', '，', '、']) {
        return None;
    }
    byline(right, false)?;
    Some(start..note.end())
}

fn letter(c: char) -> bool {
    c.is_ascii_alphabetic() || ('ａ'..='ｚ').contains(&c) || ('Ａ'..='Ｚ').contains(&c)
}

pub(super) fn begins_word(text: &str, year: regex::Match<'_>) -> bool {
    year.as_str().ends_with(letter) && text[year.end()..].starts_with(letter)
}

pub(super) fn groups<'a>(
    segment: &'a str,
    fragment: bool,
    entries: &[super::ReferenceEntry],
) -> Vec<Group<'a>> {
    let mut groups = Vec::new();
    let matches = year_matches(segment);
    // 2017Grove 不能按 2017g 匹配；2017g2017 的后一年也不能接在伪署名后。
    let joined = |year: regex::Match<'_>| {
        begins_word(segment, year)
            || segment[..year.start()]
                .strip_suffix(letter)
                .is_some_and(|prefix| prefix.ends_with(year_digit))
    };
    let mut years = matches.iter().copied().peekable();
    let mut notes = NOTE.find_iter(segment).peekable();
    let mut cursor = 0;
    while let Some(first) = years.next() {
        let gap = &segment[cursor..first.start()];
        let initial = cursor == 0;
        // 机构名中可能有四位编号。末尾编号与连续年份相似，须有文末全称佐证。
        if initial
            && years.peek().is_some_and(|next| {
                let name = segment[..next.start()].trim_end_matches([',', '，', ' ']);
                crate::parse::reference::numbered_group(name).is_some_and(|key| {
                    !joins_years(&segment[first.end()..next.start()])
                        || entries
                            .iter()
                            .any(|r| matches!(r.authors.as_slice(), [author] if *author == key))
                })
            })
        {
            continue;
        }
        let bracket = gap
            .trim_end()
            .chars()
            .next_back()
            .filter(|c| matches!(c, '[' | '［' | '【' | '〔'));
        let mut labels = Vec::new();
        cursor = year_end(segment, add_year(segment, first, &mut labels));
        let (first_end, first_count) = (cursor, labels.len());
        if joined(first) {
            continue;
        }
        let authors = byline(gap, initial);
        while notes.next_if(|n| n.end() <= cursor).is_some() {}
        let note = notes
            .peek()
            .filter(|_| authors.is_some() && bracket.is_none())
            .and_then(|n| numeric_note(segment, cursor, *n, &matches));
        let limit = note.as_ref().map_or(segment.len(), |n| n.start);
        let pages_at = |pos, next| page_end(segment, pos, limit, bracket.is_some(), next);
        let mut pages = pages_at(cursor, years.peek().copied());
        if pages.is_none() {
            while let Some(next) = years.next_if(|y| {
                y.end() <= limit && !joined(*y) && joins_years(&segment[cursor..y.start()])
            }) {
                cursor = year_end(segment, add_year(segment, next, &mut labels));
            }
            if labels.len() > 1 && ends_year_list(&segment[cursor..]) {
                pages = pages_at(cursor, years.peek().copied());
            }
        }
        if let Some(mut end) = pages {
            loop {
                if let Some(next) = years.next_if(|y| {
                    bracket.is_none()
                        && y.end() <= limit
                        && !joined(*y)
                        && another_paged_year(&segment[..limit], cursor, end, *y)
                }) {
                    cursor = year_end(segment, add_year(segment, next, &mut labels));
                } else if years.next_if(|y| y.start() < end).is_some() {
                    continue;
                } else {
                    cursor = end;
                }
                let Some(more) = page_end(segment, cursor, limit, false, None) else {
                    break;
                };
                end = more;
            }
        }
        // 「林远〔2010〕」留给查漏。跳过成对的右括号，下一项仍按原分隔符解析。
        if let Some(open) = bracket {
            let rest = segment[cursor..].trim_start();
            if let Some(close) = rest.chars().next().filter(|&c| paired(open, c)) {
                cursor = segment.len() - rest.len() + close.len_utf8();
            }
            continue;
        }
        if let Some(authors) = authors {
            let start = authors.as_ptr() as usize - segment.as_ptr() as usize;
            // 说明前还可能有另一条引文。只有这一组恰好读到分界时才越过说明。
            let end = if let Some(note) = note.filter(|n| cursor == n.start) {
                cursor = note.end;
                while years.next_if(|y| y.start() < cursor).is_some() {}
                note.start
            } else if labels.len() > first_count
                && pages.is_none()
                && !ends_year_list(&segment[cursor..])
            {
                // 「2020 和 2021 年为样本期」整段都是说明。
                labels.truncate(first_count);
                first_end
            } else if fragment || years.peek().is_some() || segment[cursor..].starts_with(", for ")
            {
                cursor
            } else {
                segment.len()
            };
            groups.push(Group {
                text: segment[start..end].trim_end(),
                authors,
                years: labels,
            });
        }
    }
    groups
}
