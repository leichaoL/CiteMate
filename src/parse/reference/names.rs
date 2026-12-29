//! 从条目起点逐人读取署名。保留原文字节边界，匹配时才归一化姓氏。
use super::normalize_surname;
use regex::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;

static NAMES: LazyLock<[Regex; 4]> = LazyLock::new(|| {
    let word = format!(r"\p{{Lu}}{}+", crate::parse::regexes::name_letters());
    let family = crate::parse::regexes::surname();
    // 带点缩写只连续读取同样带点的字母，保留后续篇名开头的 A。
    let dotted = crate::parse::regexes::DOTTED_INITIALS;
    let bare = r"\p{Lu}\p{M}*(?:[\s-]?\p{Lu}\p{M}*){0,3}\.?";
    let given = format!(r"{word}(?:\s+(?:{word}|{dotted}))?");
    [
        format!(r"(?P<family>{family})(?:\s*[,，]\s*|\s+)(?P<given>{dotted}|{bare})"),
        format!(r"(?P<given>{dotted})\s*(?P<family>{family})"),
        format!(r"(?P<family>{family})\s*[,，]\s*(?P<given>{given})"),
        format!(r"(?P<given>{given})\s+(?P<family>{family})"),
    ]
    .map(|pattern| {
        Regex::new(&format!(
            r#"^(?P<name>{pattern})(?:$|[\s,，;；.．。:：（(&“"…])"#
        ))
        .unwrap()
    })
});

static CONNECTOR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?i:and\b|&)").unwrap());
static TRUNCATED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?i:et\s+al\b|…|\.{3})").unwrap());

struct Name<'a> {
    family: &'a str,
    given: &'a str,
}

pub(super) struct Byline<'a> {
    pub(super) end: usize,
    names: Vec<Name<'a>>,
    pub(super) truncated: bool,
}

impl Byline<'_> {
    pub(super) fn keys(&self) -> Vec<String> {
        self.names
            .iter()
            .map(|name| normalize_surname(name.family))
            .collect()
    }
}

// 首位小写缩写只在后接完整的“姓, 大写缩写.”时采用，原文大小写保留给格式检查。
fn lowercase_first(text: &str) -> Option<regex::Captures<'_>> {
    let first = crate::parse::lowercase_initial_first_author_re().captures(text)?;
    let next = text[first["name"].len()..]
        .trim_start()
        .strip_prefix([',', '，'])?
        .trim_start();
    let second = NAMES[0].captures(next)?;
    (second["name"].contains([',', '，']) && second["given"].ends_with('.')).then_some(first)
}

pub(super) fn parse(text: &str) -> Option<Byline<'_>> {
    let mut rest = text.trim_start();
    let mut names = Vec::new();
    let mut end = 0;
    let mut linked = false;
    let mut full_names = false;
    let mut truncated = false;
    loop {
        // 全名列表优先读完 Campbell R. Harvey。无倒置的全名须有前后连接词，避免吞掉篇名。
        let [family_initials, initials_family, inverted, natural] = &*NAMES;
        let full = || {
            let c = natural.captures(rest)?;
            let suffix = rest[c["name"].len()..].trim_start_matches(|ch: char| {
                ch.is_whitespace() || matches!(ch, ',' | '，' | ';' | '；')
            });
            (linked || CONNECTOR.is_match(suffix)).then_some((true, c))
        };
        let found = full_names
            .then(full)
            .flatten()
            .or_else(|| family_initials.captures(rest).map(|c| (false, c)))
            .or_else(|| initials_family.captures(rest).map(|c| (false, c)))
            .or_else(|| inverted.captures(rest).map(|c| (true, c)))
            .or_else(|| {
                if names.is_empty() {
                    lowercase_first(rest).map(|c| (false, c))
                } else {
                    None
                }
            })
            .or_else(|| if linked && !full_names { full() } else { None });
        let Some((is_full, person)) = found else {
            if linked || names.is_empty() {
                return None;
            }
            break;
        };
        let tail = &rest[person["name"].len()..];
        end = text.len() - tail.len();
        names.push(Name {
            family: person.name("family").unwrap().as_str(),
            given: person.name("given").unwrap().as_str(),
        });
        full_names = is_full;
        let tail = tail.trim_start();
        let separator = tail.strip_prefix([',', '，', ';', '；']);
        rest = separator.unwrap_or(tail).trim_start();
        if TRUNCATED.is_match(rest) {
            truncated = true;
            break;
        }
        let connector = CONNECTOR.find(rest);
        linked = connector.is_some();
        if let Some(connector) = connector {
            rest = rest[connector.end()..].trim_start();
        } else if separator.is_none() {
            break;
        }
    }
    Some(Byline {
        end,
        names,
        truncated,
    })
}

/// 只从已识别的署名取名，核对位置后才将全名或缩写转为首字母。
pub(crate) fn reference_initials(entry: &crate::ReferenceEntry) -> Option<Vec<String>> {
    let text = super::explicit_number_re().replace(&entry.text, "$initial");
    let byline = parse(&text)?;
    if byline.keys() != entry.authors {
        return None;
    }
    Some(
        byline
            .names
            .iter()
            .map(|name| {
                let letters: String = name
                    .given
                    .split(['.', ' ', '-'])
                    .filter_map(|s| s.chars().next())
                    .collect();
                normalize_surname(&letters)
            })
            .collect(),
    )
}

pub(crate) fn latin_byline_end(text: &str) -> Option<usize> {
    parse(text)
        .filter(|line| !line.truncated)
        .map(|line| line.end)
}

pub(crate) fn latin_byline(text: &str) -> Option<(usize, Vec<Value>)> {
    let byline = parse(text).filter(|line| !line.truncated)?;
    let authors = byline
        .names
        .into_iter()
        .map(|name| json!({"family": name.family, "given": name.given}))
        .collect();
    Some((byline.end, authors))
}

#[cfg(test)]
mod tests {
    use super::{latin_byline, latin_byline_end};
    use crate::parse::reference::{author_list_is_truncated, parse_author_year_reference};
    use serde_json::json;

    #[test]
    fn lowercase_initial_requires_a_second_unambiguous_bylined_name() {
        let text = "Parker, j., Bell, R. M. and Fox, B., 2021, A sample title.";
        let (end, names) = latin_byline(text).unwrap();
        assert_eq!(&text[..end], "Parker, j., Bell, R. M. and Fox, B.");
        assert_eq!(names[0], json!({"family":"Parker","given":"j."}));
        assert_eq!(
            parse_author_year_reference(text).unwrap().0,
            ["parker", "bell", "fox"]
        );
        for text in [
            "Review, v. 7. 2021.",
            "Annual, a., A study of price changes. 2020.",
            "Bulletin, p., Series A. 2015.",
            "Parker, j. (2021). A sample title.",
        ] {
            assert!(latin_byline(text).is_none(), "{text}");
        }
    }

    #[test]
    fn a_terminal_initial_stops_before_the_title() {
        for (byline, rest, expected) in [
            (
                "Davis A, Clark B.",
                " The value of local ties. Management Science. 2021;67(5):102-121.",
                vec!["davis", "clark"],
            ),
            (
                "Nguyen T, Tran H.",
                " Urban growth and debt[J]. Journal of Urban Economics, 2023, 135: 103501.",
                vec!["nguyen", "tran"],
            ),
            (
                "King A, Reed B, Park C.",
                " Energy prices and entry. Energy Economics. 2011 Jul;33(4):721-739.",
                vec!["king", "reed", "park"],
            ),
            (
                "BARTON A.",
                " A network of local firms[J]. Journal of Economic Dynamics, 2017, 15(3):41-63.",
                vec!["barton"],
            ),
            (
                "A. Richter, M. López",
                ", Trade links and new products. Regional Science Review 22, 17–26 (2020).",
                vec!["richter", "lopez"],
            ),
        ] {
            let text = format!("{byline}{rest}");
            let (end, names) = latin_byline(&text).unwrap();
            assert_eq!(latin_byline_end(&text), Some(end));
            assert_eq!(&text[..end], byline);
            assert_eq!(names.len(), expected.len());
            let numbered = format!("[25] {text}");
            assert_eq!(parse_author_year_reference(&numbered).unwrap().0, expected);
        }
    }

    #[test]
    fn metadata_retains_the_spelling_while_keys_fold_diacritics() {
        for (prefix, suffix, names, keys) in [
            (
                " André, É., & Long, M.",
                " (2020). Liquidity and retail markets.",
                vec![("André", "É."), ("Long", "M.")],
                vec!["andre", "long"],
            ),
            (
                "de Vries, J., & van der Meer, P.",
                " (2019). Networks and mobility.",
                vec![("de Vries", "J."), ("van der Meer", "P.")],
                vec!["devries", "vandermeer"],
            ),
            (
                "O’Neil, P., & García-López, M.",
                " (2021). Do borders matter?",
                vec![("O’Neil", "P."), ("García-López", "M.")],
                vec!["oneil", "garcialopez"],
            ),
            (
                "Parker, James, and Susan Lin",
                ". “A changing labor market.” Economic Inquiry 55, no. 2 (2017):298–320.",
                vec![("Parker", "James"), ("Lin", "Susan")],
                vec!["parker", "lin"],
            ),
            (
                "Young, Laura and Paul Adams",
                " (2018) Information and housing supply.",
                vec![("Young", "Laura"), ("Adams", "Paul")],
                vec!["young", "adams"],
            ),
            (
                "Murphy, Angela, Michael Chang, and Robert Reed",
                ", 2023, Entry and exit: A regional comparison.",
                vec![
                    ("Murphy", "Angela"),
                    ("Chang", "Michael"),
                    ("Reed", "Robert"),
                ],
                vec!["murphy", "chang", "reed"],
            ),
            (
                "Carter, Robert",
                ". Ports and cities. London: Example Press, 2008.",
                vec![("Carter", "Robert")],
                vec!["carter"],
            ),
            (
                "Graham, John R., and Campbell R. Harvey",
                ". Market concentration. Journal of Examples, 2021.",
                vec![("Graham", "John R."), ("Harvey", "Campbell R.")],
                vec!["graham", "harvey"],
            ),
        ] {
            let text = format!("{prefix}{suffix}");
            let (end, parsed) = latin_byline(&text).unwrap();
            assert_eq!(&text[..end], prefix);
            let expected: Vec<_> = names
                .into_iter()
                .map(|(family, given)| json!({"family": family, "given": given}))
                .collect();
            assert_eq!(parsed, expected);
            assert_eq!(parse_author_year_reference(&text).unwrap().0, keys);
        }
    }

    #[test]
    fn mixed_order_and_repeated_surnames_keep_each_person() {
        let text = "Huang, J., Z. Huang, C.W. Zhou, T. J. Smith, and D.Wu. 2023. A paper.";
        let (end, names) = latin_byline(text).unwrap();
        assert_eq!(&text[end..], ". 2023. A paper.");
        assert_eq!(
            names,
            [
                json!({"family":"Huang","given":"J."}),
                json!({"family":"Huang","given":"Z."}),
                json!({"family":"Zhou","given":"C.W."}),
                json!({"family":"Smith","given":"T. J."}),
                json!({"family":"Wu","given":"D."}),
            ]
        );
        assert_eq!(
            parse_author_year_reference(text).unwrap().0,
            ["huang", "huang", "zhou", "smith", "wu"]
        );
    }

    #[test]
    fn partial_lists_are_not_accepted_as_complete_metadata() {
        for text in [
            "Lin, J., Ray, D., et al. (2023). Title.",
            "Lin J, Ray D, et al. Title[J]. Finance, 2023.",
            "Lin, J., Ray, D., … Smith, A. (2023). Title.",
        ] {
            assert!(latin_byline(text).is_none());
            assert!(latin_byline_end(text).is_none());
            assert!(author_list_is_truncated(text));
            assert_eq!(parse_author_year_reference(text).unwrap().0, ["lin", "ray"]);
        }
        assert!(latin_byline("World Bank. 2020. Title.").is_none());
        assert!(latin_byline("Smith, J. and unknown. 2021. Title.").is_none());
        assert!(!author_list_is_truncated(
            "Lin, J. A reply to Ray et al. Journal, 2023."
        ));
    }

    #[test]
    fn title_case_is_not_a_byline_without_an_author_connector() {
        let text = "Parker, James, Market Power, Financial Studies 14, 21-37 (2017).";
        assert_eq!(latin_byline_end(text), Some("Parker, James".len()));
        assert_eq!(parse_author_year_reference(text).unwrap().0, ["parker"]);
    }
}
