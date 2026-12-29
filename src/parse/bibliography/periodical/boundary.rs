//! 在已确定卷期或出版年的拉丁文字条目中定位题名和刊名。
use super::clean;
use regex::Regex;
use std::sync::LazyLock;

static QUOTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?:^|[,，.]\s+)[“"]([^”"]+)[”"]"#).unwrap());
static INTRO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?i:in|en|em)\s*:?\s+").unwrap());
static PLACE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r",\s+\p{Lu}[\p{L}-]*(?:\s+(?:d[aeo]|del|\p{Lu}[\p{L}-]*)){0,3}$").unwrap()
});

fn abbreviated(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_some_and(char::is_uppercase)
        && chars.as_str().chars().count() <= 9
        && chars.all(|c| c.is_lowercase() || c == '-' || (word.contains('-') && c.is_uppercase()))
}

// 从末端聚合 J. Econ. Stud. 一类短缩写；题名中的 U.S. 和疑问句仍保留。
fn sentence_end(body: &str) -> Option<usize> {
    let mut stops = body
        .rmatch_indices(['.', '!', '?', '。', '．', ';'])
        .filter(|(i, c)| body[i + c.len()..].starts_with(char::is_whitespace))
        .map(|(i, c)| i + c.len());
    let mut end = stops.next()?;
    for previous in stops {
        let segment = body[previous..end].trim();
        let Some(stem) = segment.strip_suffix('.') else {
            break;
        };
        let short = stem.chars().count() <= 4 && abbreviated(stem);
        let tail = body[end..].trim();
        let sequence = tail.contains(". ") && abbreviated(stem);
        let pair = tail.chars().count() <= 4
            && abbreviated(tail)
            && stem.split_whitespace().count() <= 2
            && stem.split_whitespace().all(abbreviated);
        let prefix = body[..previous].trim_end_matches('.');
        let chain = tail.chars().count() <= 7
            && abbreviated(tail)
            && abbreviated(stem)
            && prefix
                .split_whitespace()
                .next_back()
                .is_some_and(|word| word.len() <= 4 && abbreviated(word));
        let series = ((tail.starts_with("Revista ") || tail.starts_with("Journal of "))
            && stem.chars().all(char::is_alphabetic))
            || stem.starts_with("Boletim ")
            || stem.starts_with("Revista de ");
        if !short && !sequence && !pair && !chain && !series {
            break;
        }
        end = previous;
    }
    Some(end)
}

fn parts(body: &str, comma: bool) -> Option<(&str, &str)> {
    if let Some(m) = QUOTED.captures(body) {
        let after = &body[m.get(0).unwrap().end()..];
        if !after.trim_start().starts_with([':', '：', '–', '—']) && !clean(after).contains(". ")
        {
            return Some((m.get(1).unwrap().as_str(), after));
        }
    }
    if let Some(end) = sentence_end(body) {
        return Some(body.split_at(end));
    }
    if comma {
        body.rsplit_once([',', '，'])
    } else {
        None
    }
}

pub(super) fn split(body: &str, comma: bool, place_possible: bool) -> Option<(&str, &str)> {
    let (title, journal) = parts(body, comma)?;
    let title = clean(title);
    let title = title.strip_suffix(" [Data set]").map_or(title, clean);
    let mut journal = clean(journal).trim_matches('*');
    if let Some(prefix) = INTRO.find(journal) {
        journal = &journal[prefix.end()..];
    }
    // 葡语著录可在刊名与显式卷标 v. 之间附出版地。
    if place_possible {
        if let Some(city) = PLACE.find(journal) {
            journal = &journal[..city.start()];
        }
    }
    (!title.is_empty() && journal.chars().next()?.is_alphabetic()).then_some((title, journal))
}
