//! 同一份规则提取器用于离线目录编译和本机导入。只读取文内引文实际用到的 CSL 节点。
use anyhow::{bail, ensure, Context, Result};
use roxmltree::Node;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct Syntax {
    pub prefix: String,
    pub suffix: String,
    pub superscript: bool,
    pub separate_numbers: bool,
    pub delimiter: String,
    pub author_delimiter: Option<String>,
    pub year_in_parens: bool,
    pub et_al: Option<(u32, u32)>,
    pub name_join: Option<String>,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct Profile {
    pub numeric: bool,
    pub latin: Syntax,
    pub chinese: Option<Syntax>,
    pub collapse: bool,
    pub ascending: bool,
    pub year_suffix: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StyleEntry {
    pub key: String,
    pub title: String,
    pub short: String,
    pub issn: Vec<String>,
    pub authors: String,
    pub path: String,
    pub parent: Option<String>,
    pub profile: Option<usize>,
    pub bib: Option<usize>,
    pub reason: String,
}

#[derive(Default, Serialize, Deserialize)]
pub struct CatalogData {
    pub sources: [String; 2],
    pub entries: Vec<StyleEntry>,
    pub profiles: Vec<Profile>,
    pub bibliographies: Vec<BibStyle>,
}

pub fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|n| n.has_tag_name(name))
}

pub fn parent_id<'a>(info: Node<'a, '_>) -> Option<&'a str> {
    info.children()
        .find(|n| n.has_tag_name("link") && n.attribute("rel") == Some("independent-parent"))
        .and_then(|n| n.attribute("href"))
}

fn lang(layout: Node<'_, '_>, code: &str) -> bool {
    layout.attribute("locale").is_some_and(|langs| {
        langs.split_whitespace().any(|tag| {
            tag.split('-')
                .next()
                .is_some_and(|l| l.eq_ignore_ascii_case(code))
        })
    })
}

fn normalized(value: &str) -> String {
    value.nfkc().collect()
}

fn author_name<'a, 'i>(root: Node<'a, 'i>, layout: Node<'a, 'i>) -> Option<Node<'a, 'i>> {
    // 只沿引文实际引用的宏找人名，避免采用文末作者或编辑的省略设置。
    for item in layout.descendants().filter(Node::is_element) {
        let scope = if let Some(name) = item.attribute("macro") {
            let Some(node) = root
                .children()
                .find(|n| n.has_tag_name("macro") && n.attribute("name") == Some(name))
            else {
                continue;
            };
            node
        } else if item.has_tag_name("names") {
            item
        } else {
            continue;
        };
        if let Some(names) = scope.descendants().find(|n| {
            n.has_tag_name("names")
                && n.attribute("variable")
                    .is_some_and(|v| v.split_whitespace().any(|v| v == "author"))
        }) {
            return child(names, "name");
        }
    }
    None
}

fn author_syntax(
    root: Node<'_, '_>,
    citation: Node<'_, '_>,
    layout: Node<'_, '_>,
) -> Result<Syntax> {
    let name = author_name(root, layout);
    let get = |key: &str| {
        name.and_then(|n| n.attribute(key))
            .or_else(|| citation.attribute(key))
            .or_else(|| root.attribute(key))
    };
    let mut syntax = Syntax::default();
    if let (Some(min), Some(keep)) = (get("et-al-min"), get("et-al-use-first")) {
        let (min, keep) = (min.parse()?, keep.parse()?);
        ensure!(min > keep && keep > 0, "作者省略人数设置无效");
        syntax.et_al = Some((min, keep));
    }
    syntax.name_join = match get("and") {
        Some("symbol") => Some("&".to_owned()),
        Some("text") => Some("text".to_owned()),
        _ => name
            .and_then(|n| n.attribute("delimiter"))
            .filter(|s| *s == "、")
            .map(str::to_owned),
    };
    let mut current = layout
        .children()
        .find(|n| n.has_tag_name("group"))
        .filter(|_| {
            layout
                .children()
                .find(Node::is_element)
                .is_some_and(|n| n.attribute("value") == Some("("))
        })
        .unwrap_or(layout);
    while let Some(first) = current
        .children()
        .find(Node::is_element)
        .filter(|n| n.has_tag_name("group"))
    {
        current = first;
    }
    if let Some(date) = current.children().filter(Node::is_element).nth(1) {
        syntax.year_in_parens = date
            .attribute("prefix")
            .is_some_and(|v| normalized(v) == "(")
            && date
                .attribute("suffix")
                .is_some_and(|v| normalized(v) == ")");
        if current != layout && !syntax.year_in_parens {
            syntax.author_delimiter = current
                .attribute("delimiter")
                .filter(|s| matches!(normalized(s).as_str(), ", " | "," | " " | ": " | ":"))
                .map(str::to_owned);
        }
    }
    ensure!(
        syntax.author_delimiter.is_some()
            || syntax.et_al.is_some()
            || syntax.year_in_parens
            || syntax.name_join.is_some(),
        "缺少可核对的著者年份规则"
    );
    Ok(syntax)
}

fn numeric_syntax<'a, 'i>(root: Node<'a, 'i>, layout: Node<'a, 'i>) -> Result<Syntax> {
    let mut path = Vec::new();
    for call in layout.descendants().filter(Node::is_element) {
        if call.attribute("variable") == Some("citation-number") {
            path.extend(call.ancestors().take_while(|n| !n.has_tag_name("citation")));
            break;
        }
        if let Some(name) = call.attribute("macro") {
            let number = root
                .children()
                .find(|m| m.has_tag_name("macro") && m.attribute("name") == Some(name))
                .and_then(|m| {
                    m.descendants().find(|n| {
                        n.is_element() && n.attribute("variable") == Some("citation-number")
                    })
                });
            if let Some(number) = number {
                path.extend(number.ancestors().take_while(|n| !n.has_tag_name("macro")));
                path.extend(call.ancestors().take_while(|n| !n.has_tag_name("citation")));
                break;
            }
        }
    }
    ensure!(!path.is_empty(), "未识别文内编号变量");
    let mut syntax = Syntax {
        delimiter: layout.attribute("delimiter").unwrap_or_default().to_owned(),
        ..Default::default()
    };
    for elem in path {
        syntax.superscript |= elem.attribute("vertical-align") == Some("sup");
        let left = elem.attribute("prefix").unwrap_or_default().trim();
        let right = elem.attribute("suffix").unwrap_or_default().trim();
        if elem != layout && !left.is_empty() && !right.is_empty() {
            syntax.separate_numbers = true;
        }
        syntax.prefix.insert_str(0, left);
        syntax.suffix.push_str(right);
    }
    ensure!(
        matches!(
            (
                normalized(&syntax.prefix).as_str(),
                normalized(&syntax.suffix).as_str()
            ),
            ("[", "]") | ("(", ")")
        ) || (syntax.prefix.is_empty() && syntax.suffix.is_empty() && syntax.superscript),
        "暂不支持该数字引文的外框"
    );
    Ok(syntax)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BibStyle {
    pub example: Option<String>,
    pub latin: BibLayout,
    pub chinese: Option<BibLayout>,
    pub author_year_sort: bool,
    pub et_al: Option<(usize, usize)>,
    pub hanging: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BibLayout {
    pub italic_journal: bool,
    pub doi_prefix: Option<String>,
    pub numbering: Option<String>,
    pub end: Option<char>,
}

pub fn bibliography(root: Node<'_, '_>) -> Option<BibStyle> {
    let b = child(root, "bibliography")?;
    let layouts: Vec<_> = b.children().filter(|n| n.has_tag_name("layout")).collect();
    let default = layouts.iter().find(|n| n.attribute("locale").is_none())?;
    let read = |locale| {
        let layout = layouts
            .iter()
            .find(|l| lang(**l, locale))
            .unwrap_or(default);
        let first = layout.children().find(Node::is_element);
        let numbering = first
            .filter(|n| n.attribute("variable") == Some("citation-number"))
            .map(|n| {
                format!(
                    "{}#{}",
                    n.attribute("prefix").unwrap_or_default(),
                    n.attribute("suffix").unwrap_or_default()
                )
            });
        let end = layout
            .attribute("suffix")
            .or_else(|| {
                layout
                    .children()
                    .rev()
                    .find(Node::is_element)?
                    .attribute("suffix")
            })
            .and_then(|s| s.trim_end().chars().last())
            .filter(|s| matches!(s, '.' | '。'));
        let mut stack = vec![*layout];
        let mut visited = std::collections::HashSet::new();
        let mut journal_fonts = std::collections::HashSet::new();
        let mut doi_formats = std::collections::HashSet::new();
        while let Some(scope) = stack.pop() {
            for node in scope.descendants().filter(|n| n.has_tag_name("text")) {
                if let Some(name) = node.attribute("macro") {
                    if visited.insert(name) {
                        if let Some(m) = root
                            .children()
                            .find(|m| m.has_tag_name("macro") && m.attribute("name") == Some(name))
                        {
                            stack.push(m);
                        }
                    }
                }
                match node.attribute("variable") {
                    Some("container-title") => {
                        journal_fonts.insert(node.attribute("font-style"));
                    }
                    Some("DOI") => {
                        doi_formats.insert(node.attribute("prefix"));
                    }
                    _ => {}
                }
            }
        }
        let italic_journal = journal_fonts.len() == 1 && journal_fonts.contains(&Some("italic"));
        let doi_prefix = if doi_formats.len() == 1 {
            doi_formats
                .into_iter()
                .next()
                .flatten()
                .filter(|prefix| {
                    matches!(
                        *prefix,
                        "https://doi.org/" | "http://doi.org/" | "doi:" | "DOI:"
                    )
                })
                .map(str::to_owned)
        } else {
            None
        };
        BibLayout {
            numbering,
            end,
            italic_journal,
            doi_prefix,
        }
    };
    let latin = read("en");
    let chinese = read("zh");
    let sort: Vec<_> = child(b, "sort")
        .into_iter()
        .flat_map(|s| s.children())
        .filter(|n| n.has_tag_name("key") && n.attribute("sort") != Some("descending"))
        .filter_map(|n| n.attribute("variable").or(n.attribute("macro")))
        .collect();
    let author_year_sort = matches!(sort.as_slice(), [a,d,..] if a.contains("author") && (d.contains("year") || d.contains("date") || d.contains("issued")));
    let attr = |name| {
        b.attribute(name)
            .or(root.attribute(name))
            .and_then(|v| v.parse::<usize>().ok())
    };
    let et_al = attr("et-al-min")
        .zip(attr("et-al-use-first"))
        .filter(|(min, keep)| min > keep && *keep > 0);
    static PROBES: std::sync::LazyLock<std::collections::HashMap<String, (u32, String)>> =
        std::sync::LazyLock::new(|| {
            serde_json::from_str(include_str!("../../assets/csl/journals.json")).unwrap()
        });
    let example = child(root, "info")
        .and_then(|i| child(i, "title"))
        .and_then(|title| title.text())
        .and_then(|name| PROBES.get(name.trim()))
        .filter(|(checksum, _)| {
            let xml = root.document().input_text().replace("\r\n", "\n");
            crc32fast::hash(xml.as_bytes()) == *checksum
        })
        .map(|(_, text)| text.clone());
    Some(BibStyle {
        example,
        chinese: (latin != chinese).then_some(chinese),
        latin,
        author_year_sort,
        et_al,
        hanging: b.attribute("hanging-indent") == Some("true"),
    })
}

pub fn compile(root: Node<'_, '_>) -> Result<Profile> {
    ensure!(
        root.has_tag_name(("http://purl.org/net/xbiblio/csl", "style")),
        "CSL 根元素或命名空间无效"
    );
    ensure!(
        root.attribute("class") == Some("in-text"),
        "脚注或非文内样式"
    );
    let info = child(root, "info").context("CSL 缺少 info")?;
    let citation = child(root, "citation").context("缺少文内引文定义")?;
    let layouts: Vec<_> = citation
        .children()
        .filter(|n| n.has_tag_name("layout"))
        .collect();
    let mut defaults = layouts
        .iter()
        .copied()
        .filter(|n| n.attribute("locale").is_none());
    let default = defaults.next().context("缺少默认引文布局")?;
    ensure!(defaults.next().is_none(), "存在多个默认引文布局");
    let branch = |code| {
        layouts
            .iter()
            .copied()
            .find(|l| lang(*l, code))
            .unwrap_or(default)
    };
    let format = info
        .children()
        .filter(|n| n.has_tag_name("category"))
        .find_map(|n| n.attribute("citation-format"));
    let has_number = citation
        .descendants()
        .any(|n| n.is_element() && n.attribute("variable") == Some("citation-number"));
    let has_author = author_name(root, default).is_some();
    let numeric = match format {
        Some("author-date") if has_number && !has_author => true,
        Some("author-date") => false,
        Some("numeric") if has_author && !has_number => false,
        Some("numeric") => true,
        None if has_number => true,
        None if has_author || default.descendants().any(|n| n.has_tag_name("date")) => false,
        _ => bail!("只支持著者年份和数字编号制"),
    };
    let read = |layout| {
        if numeric {
            numeric_syntax(root, layout)
        } else {
            author_syntax(root, citation, layout)
        }
    };
    let latin = read(branch("en"))?;
    let zh = read(branch("zh"))?;
    let sort = child(citation, "sort").and_then(|n| child(n, "key"));
    Ok(Profile {
        numeric,
        chinese: (latin != zh).then_some(zh),
        latin,
        collapse: numeric && citation.attribute("collapse") == Some("citation-number"),
        ascending: numeric
            && sort.is_some_and(|n| {
                n.attribute("variable") == Some("citation-number")
                    && n.attribute("sort") != Some("descending")
            }),
        year_suffix: !numeric && citation.attribute("disambiguate-add-year-suffix") == Some("true"),
    })
}
