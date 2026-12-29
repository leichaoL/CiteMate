//! 共用可见 DOI 边界。只在 doi.org 网址中解码百分号转义。
use percent_encoding::percent_decode_str;
use regex::Regex;
use std::sync::LazyLock;

static PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:doi\s*[:：]?\s*)?(?P<link>https?://(?:dx\.)?doi\.org/)?(?P<id>10\.[0-9]{4,9}(?:/|%2f))").unwrap()
});

pub(crate) fn start(text: &str) -> Option<usize> {
    PREFIX.captures(text)?.name("id").map(|m| m.start())
}

pub(crate) fn printed(text: &str) -> Option<String> {
    printed_token(text).map(|doi| doi.id)
}

pub(crate) fn printed_token(text: &str) -> Option<Identifier<'_>> {
    extract(text, true)
}

pub(crate) fn field(value: &str) -> Option<String> {
    extract(value, false).map(|doi| doi.id)
}

/// 裸号和粘连的数据库编号可能都以长数字结尾。只接受样本已核对的完整结构。
pub(super) fn long_identifier(text: &str) -> Option<String> {
    static KNOWN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i-u)\A10\.(?:",
            r"3102/[0-9]{7}X[0-9]{9}|3152/[0-9]{9}X[0-9]{14}|1177/[0-9]{7}X[0-9]{10}",
            r"|1590/S[0-9]{4}-[0-9]{4}(?:19|20)[0-9]{11}",
            r"|1002/[a-z]{3}\.(?:19|20)[0-9]{2}\.[0-9]{12}",
            r"|1097/[a-z]{3}\.0{12}[0-9]{4})\z"
        ))
        .unwrap()
    });
    field(text).filter(|id| KNOWN.is_match(id))
}

pub(crate) struct Identifier<'a> {
    pub id: String,
    pub link: Option<&'a str>,
    pub span: std::ops::Range<usize>,
}

pub(crate) fn addition(text: &str) -> Option<String> {
    let doi = printed_token(text)?;
    // 保留原有链接写法。外层括号明确长数字和末尾句点的边界。
    Some(match doi.link {
        Some(url) => format!(" ({url})"),
        None => format!(" (DOI: {})", doi.id),
    })
}

// 一些文末原文把 DOI、PubMed 编号和网页标签直接连写。保留整个原文，不猜截断位置。
fn ambiguous_tail(suffix: &str, unbounded: bool) -> bool {
    static ATTACHED: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)(?:pmc[0-9]{6,}|</p>|<br/?>|/html)$").unwrap());
    if ATTACHED.is_match(suffix) {
        return true;
    }
    if !unbounded {
        return false;
    }
    let stem = suffix.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = suffix.len() - stem.len();
    // 单独一串数字也可能是合法 DOI，尤其是出版年加文章号。
    digits > 18
        || (digits >= 8 && !stem.ends_with('/') && stem.bytes().any(|b| b.is_ascii_digit()))
        || (digits >= 11 && stem.contains('.'))
}

fn extract(text: &str, sentence: bool) -> Option<Identifier<'_>> {
    let caps = PREFIX.captures(text)?;
    let before = text[..caps.get(0)?.start()].trim_end();
    let rest = &text[caps.name("id")?.start()..];
    let token = rest
        .split(|c: char| c.is_whitespace() || "，。；、！？）】》”’\"".contains(c))
        .next()?;
    // 出版者的后缀内也可能出现 10.xxxx/。只在分隔符之后判断有无第二个 DOI。
    if PREFIX.is_match(&rest[token.len()..])
        || token
            .split([';', ','])
            .skip(1)
            .any(|part| PREFIX.is_match(part))
    {
        return None;
    }
    // 只去掉一处句末标点。圆括号、尖括号可能是标识符本身的一部分。
    let quoted = rest[token.len()..].starts_with(['）', '】', '》', '”', '’', '"']);
    let mut raw = if sentence && !quoted {
        token.strip_suffix(['.', ',', ';', '．']).unwrap_or(token)
    } else {
        token
    };
    for (open, close) in [('(', ')'), ('[', ']'), ('<', '>')] {
        if before.ends_with(open) && raw.ends_with(close) {
            raw = &raw[..raw.len() - 1];
            break;
        }
    }
    let end = caps.name("id")?.start() + raw.len();
    let span = caps.get(0)?.start()..end;
    let link = caps.name("link").map(|prefix| &text[prefix.start()..end]);
    let id = if link.is_some() {
        let path = raw.split_once('?').map_or(raw, |(path, _)| path);
        let path = match path.split_once('#') {
            Some((path, fragment)) if !fragment.is_empty() => path,
            _ => path,
        };
        if path
            .split('%')
            .skip(1)
            .any(|s| s.len() < 2 || !s.as_bytes()[..2].iter().all(u8::is_ascii_hexdigit))
        {
            return None;
        }
        percent_decode_str(path).decode_utf8().ok()?.into_owned()
    } else {
        raw.to_owned()
    };
    let (_, suffix) = id.split_once('/')?;
    if sentence
        && ambiguous_tail(
            suffix,
            !quoted && caps.name("link").is_none() && token == raw,
        )
    {
        return None;
    }
    if !suffix.chars().any(|c| c.is_ascii_alphanumeric())
        || suffix.split('/').any(|part| matches!(part, "." | ".."))
    {
        return None;
    }
    let mut closing = Vec::new();
    for c in suffix.chars() {
        match c {
            '(' => closing.push(')'),
            '<' => closing.push('>'),
            ')' | '>' if closing.pop() == Some(c) => (),
            _ if c.is_ascii_alphanumeric() || "-._;/:+#?=&".contains(c) => (),
            _ => return None,
        }
    }
    closing.is_empty().then_some(Identifier { id, link, span })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_addition_preserves_printed_resolver_paths_and_is_readable_again() {
        for (raw, suffix) in [
            ("DOI:10.1234/x+Y.", " (DOI: 10.1234/x+Y)"),
            ("DOI：10.1234/x+Y．", " (DOI: 10.1234/x+Y)"),
            (
                "DOI：https://doi.org/10.1234/x%2BY.",
                " (https://doi.org/10.1234/x%2BY)",
            ),
            (
                "[http://dx.doi.org/10.1234/X(3)].",
                " (http://dx.doi.org/10.1234/X(3))",
            ),
            (
                "https://doi.org/10.1234/x%23y?lang=en#abstract",
                " (https://doi.org/10.1234/x%23y?lang=en#abstract)",
            ),
        ] {
            assert_eq!(addition(raw).as_deref(), Some(suffix));
            assert_eq!(printed(raw), printed(suffix));
        }
        assert!(addition("DOI:10.1234/x. DOI:10.1234/y.").is_none());
        assert!(printed("DOI:10.1234/x．y").is_none());
        assert!(field("10.1234/x．").is_none());
    }

    #[test]
    fn adjoining_database_identifiers_and_web_markup_are_not_part_of_a_printed_doi() {
        for text in [
            "Vol. 16, 2–8. 10.1234/test.19.12345678",
            "DOI:10.1234/a-2021-32123-z12345678",
            "10.1234/j.abcd123456789012",
            "10.1234/test.320PMC1234567",
            "10.1234/part.123.PMC123456712345678",
            "https://doi.org/10.1234/test</p>",
            "doi:10.1234/test.<br>",
            "doi:10.1234/j.2020.3/html.",
        ] {
            assert_eq!(printed(text), None, "{text}");
        }
        for id in [
            "10.1234/20180145",
            "10.1234/aer.20180145",
            "10.1234/1234567890123456",
        ] {
            assert_eq!(printed(id).as_deref(), Some(id));
        }
        let id = "10.1234/test.19.12345678";
        assert_eq!(field(id).as_deref(), Some(id));
        for text in [
            format!("DOI:{id}."),
            format!("({id})"),
            format!("https://doi.org/{id}"),
        ] {
            assert_eq!(printed(&text).as_deref(), Some(id), "{text}");
        }
    }

    #[test]
    fn keeps_distinct_doi_characters_and_removes_only_the_printed_wrapper() {
        for id in [
            "10.1234/X+Y",
            "10.1234/alpha+",
            "10.1234/alpha#",
            "10.1234/(Part1)(Part2)",
            "10.1234/part(2)/sec:1",
            "10.1234/(SICI)1234-5678(199707)18:1+<99::aid-abc>3.0.co;2-#",
            "10.1234/item.",
            "10.1234/journal.10.1234/journal.291.5501.19c",
            "10.1234/001/",
            "10.1234/2016-",
        ] {
            assert_eq!(field(id).as_deref(), Some(id));
            for formatted in [
                format!("DOI:{id}."),
                format!("（DOI： {id}）。"),
                format!("(doi:{id})."),
                format!("[https://doi.org/{id}]."),
                format!("<http://dx.doi.org/{id}>."),
            ] {
                assert_eq!(printed(&formatted).as_deref(), Some(id), "{formatted}");
            }
        }
    }

    #[test]
    fn decodes_resolver_paths_once_and_separates_query_and_fragment() {
        for (text, id) in [
            ("<https://doi.org/10.1234/a%2Bb%23c>.", "10.1234/a+b#c"),
            (
                "https://doi.org/10.1234%2Fx%28v2%29?via=foo#ref",
                "10.1234/x(v2)",
            ),
            ("https://dx.doi.org/10.1234/X+Y#abstract", "10.1234/X+Y"),
            ("DOI:10.1234/Q1?x=1#abc", "10.1234/Q1?x=1#abc"),
        ] {
            assert_eq!(printed(text).as_deref(), Some(id));
        }
    }

    #[test]
    fn ambiguous_or_incomplete_doi_never_yields_a_shorter_link() {
        for text in [
            "10.1234/",
            "10.1234/.",
            "10.1234/a)",
            "10.1234/a<part",
            "10.1234/a).",
            "10.1234/)(x",
            "10.1234/a 10.1234/b",
            "10.1234/a;10.1234/b",
            "10.1234/a+待核对",
            "110.1234/test",
            "10.123/test",
            "10.1234/../a",
            "https://doi.org/10.1234/%2e%2e/a",
            "https://doi.org/10.1234/a%Q",
            "https://doi.org/10.1234/a%0ab",
            "https://doi.org/10.1234/%2Fb%20note",
        ] {
            assert_eq!(printed(text), None, "{text}");
        }
    }
}
