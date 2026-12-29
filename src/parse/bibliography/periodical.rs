//! 从卷期和页码向前确定刊名边界，字段保留原文里的字符。
mod boundary;
mod byline;

use super::{
    bibliography_label, metadata::PRESS, BibliographicRecord as Record, ReferenceKind, ISSUE, PAGES,
};
use crate::parse::{
    first_year,
    normalize::{normalize_text, year_key, year_matches},
    reference::{chinese_dated_title, latin_byline_end, organization_byline, TITLE_MARKER},
    regexes::{PAGE_PREFIX, YEAR_DIGITS, YEAR_SUFFIX},
};
use regex::Regex;
use std::sync::LazyLock;

// 仅标出出版信息的结束位置。网址和 DOI 的取值仍交给各自的解析入口。
static EXTERNAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)
        [hｈ][tｔ]{2}[pｐ][sｓ]?[:：][/／]{2}
        | \b[dｄ][oｏ][iｉ]\s*[:：]
        | \b[1１][0０][.．][0-9０-９]{4,9}[/／]",
    )
    .unwrap()
});
// 访问日期有时在出版年和卷期之间。只略过注记里的年份，保留后面的字段。
const ACCESS_NOTE: &str = r"(?ix:[\[［]\s*(?:
    [12１２]\d{3}(?:[.．]\d{1,2}[.．]\d{1,2}|[-－/／年]\d{1,2}[^\]］]*)
    | (?:(?:cited|acesso|consultado)\b|访问日期|引用日期)[^\]］]+
)\s*[\]］])";

pub(super) fn entry_years(text: &str) -> impl Iterator<Item = regex::Match<'_>> {
    static ACCESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(ACCESS_NOTE).unwrap());
    let mut years = year_matches(text);
    for note in ACCESS.find_iter(text) {
        years.retain(|m| !note.range().contains(&m.start()));
    }
    years.into_iter()
}

static VOLUME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d+)\s*卷").unwrap());
static LEADING_YEAR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)^[(（]?({YEAR_DIGITS}{YEAR_SUFFIX})(?:[)）][.,，．。:：]?|[.,，．。:：])\s*"
    ))
    .unwrap()
});
static TAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?ix)
        (?:^|[\s,，.．。;；])\s*
        (?:(?P<year>{YEAR_DIGITS}{YEAR_SUFFIX})(?:\s*年)?\.?\s*
           (?:(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z-]*\.?\s*(?:\d{{1,2}})?\s*)?
           (?:;?\s*{ACCESS_NOTE})?\s*[,，;；.．:]\s*)?
        (?:(?P<label>vol|v|tomo|n(?:[úu]m|o|º)?)\.?\s*)?\*{{0,2}}(?P<volume>\d{{1,4}})\*{{0,2}}
        (?:\s*(?:[(（](?P<issue>\w{{1,3}}(?:[/／－–-]\d{{1,3}})?)[)）]
           |,?\s*n(?:[úu]m|o|º)?\.?\s*(?P<no>\d{{1,3}}(?:[-－–]\d{{1,3}})?)))?
        (?:\s*[(（](?P<mid>{YEAR_DIGITS}{YEAR_SUFFIX})[)）])?
        (?:,\s*(?:suppl?\.?\s*\d+|issn\s*\d{{4}}-\d{{3}}[\dx]|[a-z]{{3}}\./[a-z]{{3}}\.))?
        (?:,\s*(?:(?P<prepages>{YEAR_DIGITS})|[\p{{L}}\s-]+,\s*[\p{{L}}\s-]+)\s*,\s*{PAGE_PREFIX}[.．]?\s*
          |\s*[:,，：;]\s*(?:{PAGE_PREFIX}[.．]?\s*)?)
        (?P<pages>[a-z]{{0,2}}\d+(?:\s*[-‐‑－–—~～至]\s*\d+)?)
        (?:\s*(?:[,，.．]|[(（])\s*(?:[a-z]{{3,9}}\.?\s+)?(?P<end>{YEAR_DIGITS}{YEAR_SUFFIX})[)）]?)?
        (?:$|[\s.．,;。，；])"
    ))
    .unwrap()
});
static AUTHOR_DATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?i)(?:^|[\s,])(?:\({YEAR_DIGITS}{YEAR_SUFFIX}\)[.．,]?|{YEAR_DIGITS}{YEAR_SUFFIX}[.．,])\s+"))
        .unwrap()
});
static COLON_BYLINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([^:!?]{2,240}(?:\s\p{Lu}{1,4}|et al\.?)):\s+").unwrap());
static TRUNCATED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bet al\.[,:]?\s+").unwrap());

fn unnumbered(s: &str) -> &str {
    &s[bibliography_label(s).map_or(0, str::len)..]
}

fn clean(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || ",，.。．:：;；".contains(c))
}

fn head_year(text: &str) -> (Option<&str>, &str) {
    if let Some(m) = LEADING_YEAR.captures(text) {
        (Some(m.get(1).unwrap().as_str()), &text[m[0].len()..])
    } else {
        (None, text)
    }
}

// 作者后的年份须紧挨署名。不能把题名中的年份或页码范围当成出版年。
fn marked_title(before: &str, chinese: bool) -> (Option<&str>, Option<&str>) {
    let boundary = if chinese {
        if let Some((_, year, title)) = chinese_dated_title(before) {
            return (Some(year), Some(super::unquote_title(title)));
        }
        // 书名号内的小数点属于题名，例如《2019.5月调查报告》。
        before
            .find(['.', '．', '。', '《', '“', '"'])
            .map(|end| (end, true))
    } else if let Some(end) = latin_byline_end(before) {
        Some((end, true))
    } else {
        organization_byline(&normalize_text(before)).and_then(|org| {
            let prefix = before.split_inclusive([')', '）', ']', '］']).next()?;
            Some((prefix.len(), org.leading_year().is_some()))
        })
    };
    let Some((end, read_year)) = boundary else {
        return (None, None);
    };
    let byline_year = chinese
        .then(|| first_year(&before[..end]))
        .flatten()
        .filter(|m| {
            let suffix = before[m.end()..end].trim();
            if before[..m.start()].trim_end().ends_with(['(', '（']) {
                matches!(suffix, ")" | "）")
            } else {
                suffix.is_empty()
            }
        });
    let rest = clean(&before[end..]);
    let (year, rest) = if read_year {
        head_year(rest)
    } else {
        (None, rest)
    };
    let title = super::unquote_title(rest);
    (
        byline_year.map(|m| m.as_str()).or(year),
        (!title.is_empty()).then_some(title),
    )
}

fn publication_year(after: &str) -> Option<&str> {
    entry_years(after)
        .find(|m| {
            !after[..m.start()]
                .trim_end()
                .ends_with([':', '：', '-', '－', '–', '—', '第'])
                && !after[m.end()..]
                    .trim_start()
                    .starts_with(['-', '－', '–', '—', '页'])
        })
        .map(|m| m.as_str())
}

fn tail_year<'a>(c: &regex::Captures<'a>) -> Option<&'a str> {
    ["year", "mid", "prepages", "end"]
        .into_iter()
        .find_map(|k| c.name(k))
        .map(|m| m.as_str())
}

// 机构署名后直接写题名时，需有类型标记和出版年才能分条。卷期后的四位页码不算出版年。
pub(in crate::parse) fn marked_publication_year(rest: &str) -> Option<&str> {
    let body = rest.trim_start().strip_prefix('.')?.trim_start();
    let marker = TITLE_MARKER.find(body)?;
    if body[..marker.start()].trim().is_empty() {
        return None;
    }
    let publication = before_links(&body[marker.end()..]);
    if let Some(c) = TAIL.captures_iter(publication).last() {
        return tail_year(&c)
            .or_else(|| publication_year(&publication[..c.name("volume").unwrap().end()]));
    }
    publication_year(publication)
}

fn body_after_authors(text: &str) -> Option<&str> {
    if let Some(m) = COLON_BYLINE.find(text).or_else(|| TRUNCATED.find(text)) {
        return Some(&text[m.end()..]);
    }
    if let Some(end) = byline::extended_end(text).or_else(|| latin_byline_end(text)) {
        return Some(clean(&text[end..]));
    }
    None
}

fn latin_fields<'a>(
    head: &'a str,
    published: Option<&str>,
    place: bool,
) -> Option<(&'a str, &'a str, Option<&'a str>)> {
    let text = clean(head);
    let text = text.strip_suffix("[Internet]").map_or(text, clean);
    // 姓名中可有非英文连接词。明确的著者年分隔符优先于不完整的英文署名。
    let date = AUTHOR_DATE.find(text).filter(|m| {
        published.is_none_or(|year| m.as_str().contains('(') && m.as_str().contains(year))
    });
    let (year, body) = if let Some(m) = date {
        // “题名. 年份. 刊名”中，独立年份位于题名与刊名之间。
        if text[..m.start()].ends_with('.') && !m.as_str().contains('(') {
            if let Some(title) = body_after_authors(&text[..m.start()]) {
                let journal = clean(&text[m.end()..]);
                if !title.is_empty()
                    && !journal.contains(". ")
                    && journal.starts_with(char::is_alphabetic)
                {
                    return Some((title, journal, first_year(m.as_str()).map(|m| m.as_str())));
                }
            }
        }
        let (year, body) = head_year(clean(&text[m.start()..]));
        // 部分文献将简短引文标签置于完整条目前。只有首姓和两个年份都一致才跨过它。
        let surname = text.split([',', ' ']).next()?;
        let repeated = body
            .strip_prefix(surname)
            .and_then(|s| s.strip_prefix(','))
            .and_then(|s| {
                AUTHOR_DATE
                    .find(s)
                    .map(|d| head_year(clean(&s[d.start()..])))
            });
        repeated.filter(|(y, _)| *y == year).unwrap_or((year, body))
    } else {
        let body = body_after_authors(text)?;
        if published.is_some() {
            (None, body)
        } else {
            let (year, rest) = head_year(body);
            if let Some((year, title)) = body.split_once(' ').filter(|(word, _)| {
                first_year(word).is_some_and(|m| m.as_str() == *word)
                    && text[..text.len() - body.len()].trim_end().ends_with(',')
            }) {
                (Some(year), title)
            } else {
                (year, rest)
            }
        }
    };
    let (title, journal) = boundary::split(
        body,
        year.is_some() || place || COLON_BYLINE.is_match(text),
        place,
    )?;
    Some((title, journal, year))
}

// 无卷号时以独立的带括号期号、期号标签或句末出版年定位，避免把页码当卷号。
static SHORT_TAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?ix)
        (?:[,\s.．;:]+)
        (?:
            (?:\((?P<issue>\d{{1,3}}(?:[-－–]\d{{1,3}})?)\)|n(?:[úu]m|o|º)?\.\s*(?P<label>\d{{1,3}}))
            (?:\s*[:,]\s*(?:{PAGE_PREFIX}[.．]?\s*)?(?P<pages>\d+\s*[-－–]\s*\d+))?(?:[.;]|$)
          | (?P<year>{YEAR_DIGITS}{YEAR_SUFFIX})
            (?:[;,]\s*(?P<range>\d+\s*[-－–]\s*\d+)|\s*\(ASAP\))?
            [\s.．]* (?:Publisher\s+Full\s+Text|Reference\s+Source)?\s*$
          | (?P<first>\d+\s*[-－–]\s*\d+),\s*(?P<last>{YEAR_DIGITS})[.．]?$
        )"
    ))
    .unwrap()
});

struct ShortPublication<'a> {
    title: &'a str,
    journal: &'a str,
    year: Option<&'a str>,
    issue: Option<&'a str>,
    pages: Option<&'a str>,
}

fn short_publication(text: &str) -> Option<ShortPublication<'_>> {
    let c = SHORT_TAIL.captures_iter(text).last()?;
    let head = &text[..c.get(0).unwrap().start()];
    let issue = c
        .name("issue")
        .or_else(|| c.name("label"))
        .map(|m| m.as_str());
    let pages = c
        .name("pages")
        .or_else(|| c.name("range"))
        .or_else(|| c.name("first"))
        .map(|m| m.as_str());
    let published = c
        .name("year")
        .or_else(|| c.name("last"))
        .map(|m| m.as_str());
    let (title, journal, before) = latin_fields(head, published, false)?;
    let year = published.or(before);
    if journal.contains(['|', '｜']) || journal.ends_with("Press") || journal.contains(": ") {
        return None;
    }
    Some(ShortPublication {
        title,
        journal,
        year,
        issue,
        pages,
    })
}

pub(in crate::parse) fn before_links(raw: &str) -> &str {
    EXTERNAL
        .find(raw)
        .map_or(raw, |m| &raw[..m.start()])
        .trim_end()
}

pub(super) fn parse(r: &mut Record) {
    let text = before_links(unnumbered(&r.raw));
    let marker = TITLE_MARKER.find(text);
    let publication = marker.map_or(text, |m| &text[m.end()..]);
    let mut leading_year = None;
    if let Some(m) = marker {
        let (year, title) = marked_title(&text[..m.start()], r.chinese);
        leading_year = year;
        r.title = title.map(str::to_owned);
        if r.kind == ReferenceKind::Journal {
            let journal = clean(publication)
                .split([',', '，', '。', '；', ';'])
                .next()
                .unwrap()
                .trim_end_matches('.');
            r.container = (!journal.is_empty()).then(|| journal.into());
        } else {
            r.container = None;
        }
        r.year = publication_year(publication).or(year).map(year_key);
    } else if let Some(c) = PRESS.captures(text) {
        r.kind = ReferenceKind::Book;
        r.title = Some(c[1].into());
        r.container = None;
        return;
    } else if r.chinese && text.contains(['《', '“']) {
        // 书名号、引号内的调查年份与正文匹配用的出版年相互独立。
        let outside = super::QUOTED.replace_all(text, " ");
        r.year = publication_year(&outside).map(year_key);
    } else if r
        .year
        .as_ref()
        .is_some_and(|year| !entry_years(text).any(|m| year_key(m.as_str()) == *year))
    {
        r.year = None;
    }
    if !matches!(r.kind, ReferenceKind::Journal | ReferenceKind::Unknown) {
        return;
    }
    let tail = TAIL.captures_iter(publication).last();
    if let Some(c) = tail {
        let head = &publication[..c.get(0).unwrap().start()];
        let year = tail_year(&c);
        let number = &c["volume"];
        let number_is_year =
            year.is_none() && r.year.as_ref().is_some_and(|y| *y == year_key(number));
        let label = c.name("label").map(|m| m.as_str().to_ascii_lowercase());
        let issue_only = label.as_ref().is_some_and(|s| s.starts_with('n'));
        r.volume = (!number_is_year && !issue_only).then(|| number.into());
        r.issue = c
            .name("issue")
            .or_else(|| c.name("no"))
            .or_else(|| issue_only.then(|| c.name("volume").unwrap()))
            .map(|v| v.as_str().to_owned());
        if r.chinese
            && marker.is_none()
            && r.issue.is_none()
            && year.is_none()
            && c[0].contains([':', '：'])
            && number.chars().count() <= 3
        {
            // 中文会计期刊的“刊名, 3: 42–58”只列期号。
            r.issue = r.volume.take();
        }
        r.pages = Some(c["pages"].into());
        if marker.is_some() {
            let journal = clean(head);
            if !journal.is_empty() {
                r.container = Some(journal.to_owned());
            }
        } else if !r.chinese {
            if let Some((title, journal, before)) =
                latin_fields(head, year, matches!(label.as_deref(), Some("v" | "n")))
            {
                r.title = Some(title.into());
                r.container = Some(journal.into());
                leading_year = before;
            }
        }
        // 卷期与页码明确后，单页 2018 不能替代出版年。
        if r.chinese && marker.is_some() {
            if !number_is_year {
                r.year = year
                    .or_else(|| publication_year(head))
                    .or(leading_year)
                    .map(year_key);
            }
        } else if let Some(y) = year.or(leading_year) {
            r.year = Some(year_key(y));
        }
    } else if let Some(short) = (!r.chinese && marker.is_none())
        .then(|| short_publication(text))
        .flatten()
    {
        r.title = Some(short.title.into());
        r.container = Some(short.journal.into());
        r.issue = short.issue.map(str::to_owned);
        r.pages = short.pages.map(str::to_owned);
        if let Some(year) = short.year {
            r.year = Some(year_key(year));
        }
    } else {
        r.pages = PAGES
            .captures_iter(publication)
            .last()
            .map(|c| c[1].to_owned());
        if let Some(c) = ISSUE.captures_iter(publication).last() {
            r.volume = c.get(2).map(|m| m.as_str().to_owned());
            r.issue = [1, 3, 4, 5]
                .into_iter()
                .find_map(|i| c.get(i))
                .map(|m| m.as_str().to_owned());
        }
    }
    if r.chinese {
        if let Some(v) = VOLUME.captures(publication) {
            r.volume = Some(v[1].into());
        }
    }
    r.infer_journal_kind();
}

// 仅在同稿有至少两条同一分隔形式、且占明确多数时，拆分只有卷期而无页码的弱证据。
static VOLUME_ONLY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[,，\s]+(\d{1,3})\s*[(（](\d{1,3})[）)]\.?$").unwrap());

pub(super) fn complete_consistent_layout(records: &mut [Record]) {
    let mut comma = 0;
    let mut periods = 0;
    for r in records
        .iter()
        .filter(|r| !r.chinese && r.kind == ReferenceKind::Journal)
    {
        let (Some(title), Some(journal)) = (&r.title, &r.container) else {
            continue;
        };
        if let Some((_, after)) = r.raw.split_once(title) {
            if let Some((gap, _)) = after.split_once(journal) {
                match gap.trim() {
                    "," => comma += 1,
                    "." => periods += 1,
                    _ => {}
                }
            }
        }
    }
    if comma.max(periods) < 2 || comma == periods {
        return;
    }
    let sep = if comma > periods { ',' } else { '.' };
    for r in records
        .iter_mut()
        .filter(|r| !r.chinese && r.kind == ReferenceKind::Unknown && r.container.is_none())
    {
        let text = unnumbered(&r.raw);
        let Some(c) = VOLUME_ONLY.captures(text) else {
            continue;
        };
        let Some(body) = body_after_authors(&text[..c.get(0).unwrap().start()]) else {
            continue;
        };
        let (Some(_), body) = head_year(body) else {
            continue;
        };
        let Some((title, journal)) = body.rsplit_once(sep) else {
            continue;
        };
        let (title, journal) = (title.trim(), journal.trim());
        if title.is_empty()
            || !journal.chars().next().is_some_and(char::is_alphabetic)
            || journal.contains(['.', ','])
        {
            continue;
        }
        r.title = Some(title.into());
        r.container = Some(journal.into());
        r.kind = ReferenceKind::Journal;
        r.volume = Some(c[1].into());
        r.issue = Some(c[2].into());
    }
}
