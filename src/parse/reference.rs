//! 参考文献条目解析与参考区（标题、结束边界）识别。

mod names;
pub(crate) use names::{latin_byline, latin_byline_end, reference_initials};

use anyhow::{bail, Context, Result};
use std::collections::HashSet;
use std::sync::LazyLock;

use crate::model::{CitationStyle, Paragraph, ReferenceEntry, ReferenceKind};

use super::normalize::{
    first_year, is_han, normalize_heading, normalize_reference_author, normalize_surname,
    normalize_text, separate_authors,
};
use super::regexes::{
    and_re, doc_type_marker_re, editor_marker_re, english_et_al_re, explicit_number_re,
    initials_before_comma_re, initials_before_surname_re, person_with_initials_re,
    trailing_et_al_re,
};

const REFERENCE_HEADINGS: &[&str] = &[
    "reference",
    "references",
    "bibliography",
    "workscited",
    "literaturecited",
    "参考文献",
];
const APPENDIX_HEADINGS: &[&str] = &["appendix", "appendices", "附录"];

/// 从段落文本提取显式编号；无显式编号时回退到样式自动编号。
pub(crate) fn explicit_reference_number(paragraph: &Paragraph) -> Option<i32> {
    let text = normalize_text(&paragraph.text);
    explicit_number_re()
        .captures(&text)
        .and_then(|captures| {
            captures
                .name("bracket")
                .or_else(|| captures.name("period"))
                .or_else(|| captures.name("paren"))
                .or_else(|| captures.name("compact"))
                .and_then(|capture| capture.as_str().parse().ok())
        })
        .or(paragraph.auto_number)
}

/// 从作者前缀文本中提取归一化的作者列表（“姓, 首字母”与“首字母 姓,”两种英文写法、中文分隔符）。
fn reference_authors(prefix: &str) -> Vec<String> {
    let normalized = normalize_text(prefix);
    // 归一化作者：剥除前导空格并返回（修正后的起始位置, 作者键）。
    // person_with_initials_re 的姓氏字符类允许空格，可能从 `X. Lu` 的
    // 空格处开始匹配（" Lu"），需 trim 后让位置与其他正则对齐，按位置去重才有效。
    fn push_candidates(candidates: &mut Vec<(usize, String)>, surname: regex::Match<'_>) {
        let trimmed = surname.as_str().trim_start();
        let start = surname.start() + (surname.as_str().len() - trimmed.len());
        candidates.push((start, normalize_reference_author(trimmed)));
    }
    let mut candidates = Vec::new();
    for captures in person_with_initials_re().captures_iter(&normalized) {
        let Some(surname) = captures.name("surname") else {
            continue;
        };
        push_candidates(&mut candidates, surname);
    }
    for captures in initials_before_comma_re().captures_iter(&normalized) {
        let Some(surname) = captures.name("surname") else {
            continue;
        };
        push_candidates(&mut candidates, surname);
    }
    // “首字母在姓前”写法（如 `I. Merriford, and W. Stone.`），
    // 前两种正则只覆盖“姓, 首字母”与“姓 首字母,”，混合形式条目会漏掉这类作者。
    for captures in initials_before_surname_re().captures_iter(&normalized) {
        let Some(surname) = captures.name("surname") else {
            continue;
        };
        push_candidates(&mut candidates, surname);
    }
    candidates.sort_by_key(|item| item.0);

    // 按匹配位置去重：不同正则可能对同一位置重复匹配（取一次即可），
    // 但同姓不同人的作者（如 `Nolan, J., Z. Nolan, and X. Ward` 中两个 Nolan）
    // 位置不同，必须全部保留——按姓氏值去重会误合并，导致 et_al 引文无法匹配。
    let mut authors = Vec::new();
    let mut seen_starts = HashSet::new();
    for (start, key) in candidates {
        if !key.is_empty() && seen_starts.insert(start) {
            authors.push(key);
        }
    }
    if !authors.is_empty() {
        return authors;
    }
    let simplified = separate_authors(&and_re().replace_all(prefix, "|"));
    let mut parts = simplified
        .split(['|', ',', '，', ';', '；'])
        .map(str::trim)
        .filter(|part| !part.is_empty());
    // 无首字母等明确署名时，不能跳过段首说明，把「…，调查截至2020年」的尾部当作姓名。
    let Some(first) = parts.next().filter(|part| looks_like_author_name(part)) else {
        return Vec::new();
    };
    std::iter::once(first)
        .chain(parts.filter(|part| looks_like_author_name(part)))
        .map(normalize_surname)
        .filter(|value| !value.is_empty())
        .collect()
}

/// 常见中文机构作者后缀：课题组/银行/研究所/研究院/研究中心/委员会/公司/
/// 大学/学院/总局/管理局等。`looks_like_author_name` 对超长（>6 汉字）片段
/// 放行的依据——普通作者名不会这么长，机构作者（如“中国人民银行朔州市
/// 中心支行课题组”）则是论文中常见的署名方式。
fn looks_like_institution_name(piece: &str) -> bool {
    const SUFFIXES: &[&str] = &[
        "课题组",
        "银行",
        "研究所",
        "研究院",
        "研究中心",
        "委员会",
        "公司",
        "大学",
        "学院",
        "总局",
        "管理局",
        "支行",
        "分行",
        "人民银行",
        "国务院",
    ];
    SUFFIXES.iter().any(|suffix| piece.ends_with(suffix))
}

/// fallback 路径的“姓名形状”校验：拒绝标题/期刊片段被误当作作者。
///
/// 含汉字的片段必须是 2-6 个汉字且不含其他字符（`白清阳. 山谷湿度对苔藓`
/// 这类被标题内“和”切出的片段会因含句号而被拒绝）；7-20 个汉字的超长片段仅当
/// 以机构后缀结尾（课题组/银行/研究所等）才放行，否则拒绝。无汉字片段按拉丁
/// 姓名处理，排除数字与方括号（如 `[J]`、页码范围），避免 `郭亦松. 涨跌幅限制…[J]`
/// 被整体吞入。圆括号放行——机构缩写（`Field Survey Bureau (FSB)`）常见。
fn looks_like_author_name(piece: &str) -> bool {
    let piece = piece.trim();
    if piece.is_empty() {
        return false;
    }
    if piece.chars().any(is_han) {
        let count = piece.chars().count();
        if !piece.chars().all(is_han) {
            return false;
        }
        return (2..=6).contains(&count)
            || ((7..=20).contains(&count) && looks_like_institution_name(piece));
    }
    piece.chars().all(|character| {
        character.is_alphabetic()
            || matches!(character, ' ' | '.' | '-' | '\'' | '’' | '&' | '(' | ')')
    }) && piece
        .chars()
        .filter(|character| character.is_alphabetic())
        .count()
        >= 2
        && piece.len() <= 64
}

pub(super) struct Organization<'a> {
    byline: &'a str,
    name: &'a str,
    alias: &'a str,
    rest: &'a str,
}

impl<'a> Organization<'a> {
    fn confirmed(self, entry: &ReferenceEntry) -> Option<Self> {
        (!entry.authors_more
            && self
                .leading_year()?
                .eq_ignore_ascii_case(entry.year.as_deref()?))
        .then_some(self)
    }

    // 只在署名紧跟独立年份时列简称候选，排除日期、区间和以年份开头的题名。
    pub(super) fn leading_year(&self) -> Option<&'a str> {
        let text = self.rest.trim_start_matches([' ', '.', ',', ':', '。']);
        let year = first_year(text)?;
        let after = &text[year.end()..];
        let standalone = match &text[..year.start()] {
            "(" => after.starts_with(')'),
            "" => {
                after.is_empty()
                    || after.starts_with([',', ':', '。'])
                    || after
                        .strip_prefix('.')
                        .is_some_and(|s| !s.starts_with(|c: char| c.is_ascii_digit()))
            }
            _ => false,
        };
        standalone.then(|| year.as_str())
    }
}

// 只接受完整词组逐词对应的英文简称。短标记 [J]、[DB] 等仍属于文献类型。
pub(super) fn organization_byline(text: &str) -> Option<Organization<'_>> {
    let start = explicit_number_re().find(text).map_or(0, |m| m.end());
    let text = &text[start..];
    let byline = text.split_inclusive([')', ']']).next()?;
    let (name, alias) = if let Some(s) = byline.strip_suffix(']') {
        s.rsplit_once('[')?
    } else {
        byline.strip_suffix(')')?.rsplit_once('(')?
    };
    let alias = alias.trim();
    let words = name.split_whitespace();
    (alias.len() >= 3
        && alias.bytes().all(|c| c.is_ascii_uppercase())
        && looks_like_author_name(name)
        && words
            .clone()
            .all(|w| w.len() >= 2 && w.bytes().all(|b| b.is_ascii_alphabetic()))
        && words.map(|w| w.as_bytes()[0]).eq(alias.bytes()))
    .then_some(Organization {
        byline,
        name: name.trim(),
        alias,
        rest: &text[byline.len()..],
    })
}

fn type_marker(text: &str) -> Option<regex::Match<'_>> {
    let mut markers = doc_type_marker_re().captures_iter(text);
    let first = markers.next()?.name("kind")?;
    if first.len() >= 3
        && organization_byline(text)
            .is_some_and(|org| org.byline.ends_with(']') && org.alias == first.as_str())
    {
        markers.next()?.name("kind")
    } else {
        Some(first)
    }
}

/// 识别参考文献条目的 GB/T 7714 文献类型（`[J]`/`[M]`/`[C]`/`[D]`/`[R]`/`[N]`/
/// `[S]`/`[P]`/`[A]`/`[Z]`/`[EB/OL]` 等），跳过条目编号 `[1]`。
///
/// 参考 TaShan-PaperChecker `extract_doc_type_marker`（`[A-Za-z]+(?:/[A-Za-z]+)?`
/// 且跳过纯数字）与 anystyle 的 CSL 类型分类。
pub(crate) fn reference_kind(text: &str) -> ReferenceKind {
    let Some(marker) = type_marker(text) else {
        return ReferenceKind::Unknown;
    };
    let marker = marker.as_str();
    let base = marker.split('/').next().unwrap_or(marker);
    match base.to_ascii_uppercase().as_str() {
        "J" => ReferenceKind::Journal,
        "M" => ReferenceKind::Book,
        "C" => ReferenceKind::Conference,
        "D" => ReferenceKind::Thesis,
        "R" => ReferenceKind::Report,
        "N" => ReferenceKind::Newspaper,
        "S" => ReferenceKind::Standard,
        "P" => ReferenceKind::Patent,
        "A" => ReferenceKind::Analytic,
        "Z" => ReferenceKind::Other,
        // EB/OL、DB/OL、CP/OL 等在线电子载体
        "EB" | "DB" | "CP" => ReferenceKind::Electronic,
        _ => ReferenceKind::Unknown,
    }
}

/// 提取条目中类型标识 `[X]` 的结束字节位置（用于“标识之后定位出版年份”）。
/// 与 `reference_kind` 共用正则，跳过数字编号。
fn doc_type_marker_end(text: &str) -> Option<usize> {
    type_marker(text).map(|m| m.end())
}

pub(super) static TITLE_MARKER: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?i)[\[［][JMDRCＪＭＤＲＣ](?:[/／][OＯ][LＬ])?[\]］]").unwrap()
});

/// 中文类型标记前的“署名，年份，题名”或“署名（年份），题名”。
pub(super) fn chinese_dated_title(text: &str) -> Option<(&str, &str, &str)> {
    let year = first_year(text)?;
    let left = text[..year.start()].trim_end();
    let right = text[year.end()..].trim_start();
    let (names, rest) = if let Some(names) = left.strip_suffix(['(', '（']) {
        (names, right.strip_prefix([')', '）'])?.trim_start())
    } else {
        (left.strip_suffix([',', '，'])?, right)
    };
    let title = rest.strip_prefix([',', '，'])?.trim();
    let byline = names.split(['、', ',', '，', ';', '；']).all(|part| {
        let name = part.trim();
        name.chars().count() >= 2 && name.chars().all(is_han)
    });
    (byline && !title.is_empty()).then_some((names, year.as_str(), title))
}

/// 署名和省略标记都只读题名前的作者区，避免把题名里的“平等”当作署名截断。
fn chinese_author_block(before_year: &str) -> &str {
    let block = before_year
        .split(['.', '。', ':', '：', '《'])
        .next()
        .unwrap()
        .trim_end_matches(|ch: char| {
            ch.is_whitespace() || matches!(ch, ',' | '，' | ';' | '；' | '(')
        });
    // 先去掉“主编”“（译）”等角色，再判断末尾是否为“等”。
    match editor_marker_re().find(block) {
        Some(role) => block[..role.start()].trim_end(),
        None => block,
    }
}

/// 即使自动识别没有得出完整作者键，手工核对也只取题名和出版信息之前的署名。
pub(super) fn review_byline(text: &str) -> (&str, bool) {
    let prefix = first_year(text).map_or(text, |m| &text[..m.start()]);
    let prefix = prefix.split(['《', '“', '"', '【']).next().unwrap().trim();
    if let Some(line) = names::parse(prefix) {
        return (&prefix[..line.end], line.truncated);
    }
    let block = chinese_author_block(prefix);
    let truncated = trailing_et_al_re().is_match(block) || block.ends_with('…');
    (block, truncated)
}

/// 解析中文参考文献条目：`作者：《标题》，《期刊》年份第 X 期。`
fn parse_chinese_reference(clean: &str) -> Option<(Vec<String>, String)> {
    if !clean
        .chars()
        .find(|character| !character.is_whitespace())
        .is_some_and(super::normalize::is_han)
    {
        return None;
    }
    // 年份优先取类型标识之后（出版信息区）的第一个年份：GB/T 标题可能含年份
    // （如“2020年中国金融稳定报告[R]…2021.”），取标题年份会导致误匹配。
    // 无类型标识（脚注格式等）时回退到全文第一个年份。
    // 注意：对子串取 Match 后必须把偏移加回，才能用回 `clean` 切片。
    let year_span = match reference_kind(clean) {
        ReferenceKind::Unknown => first_year(clean).map(|matched| (matched.start(), matched.end())),
        _ => {
            let marker_end = doc_type_marker_end(clean).unwrap_or(0);
            first_year(&clean[marker_end..])
                .map(|matched| (marker_end + matched.start(), marker_end + matched.end()))
                .or_else(|| first_year(clean).map(|matched| (matched.start(), matched.end())))
        }
    }?;
    // 出版区另有年份时，前置的括号年份仍是署名的终点。
    let prefix = &clean[..year_span.0];
    let byline = TITLE_MARKER
        .find(prefix)
        .and_then(|m| chinese_dated_title(&prefix[..m.start()]))
        .map_or(prefix, |(names, _, _)| names);
    let author_text = chinese_author_block(byline);
    let leading = leading_segment(author_text);
    let authors = reference_author_candidates(author_text, &leading);
    let year = &clean[year_span.0..year_span.1];
    (!authors.is_empty()).then(|| (authors, year.to_lowercase()))
}

/// 作者区第一个逗号之前的片段，作为逗号逐段校验的兜底。
fn leading_segment(value: &str) -> String {
    value
        .find([',', '，'])
        .map(|position| value[..position].to_owned())
        .unwrap_or_else(|| value.to_owned())
}

/// 条目作者列表是否被 `等` / `et al.` 截断（`张三、李四等`、`Smith, J. et al.`）。
///
/// 只检查作者区（年份之前的文本）：出版信息里的“等”不属于作者截断标记。正文用
/// `等` 引用这类条目时作者列表本就不完整，匹配层据此放宽人数要求。
pub(super) fn author_list_is_truncated(text: &str) -> bool {
    // 与姓名提取共用编号规则，序号“1.”的句点不属于署名。
    let clean = explicit_number_re().replace(text, "$initial");
    let Some(year) = first_year(&clean) else {
        return false;
    };
    let author_block = &clean[..year.start()];
    if english_et_al_re().is_match(author_block)
        || author_block.contains('…')
        || author_block.contains("...")
    {
        if let Some(byline) = names::parse(author_block) {
            return byline.truncated;
        }
    }
    // 英文名字首字母后的句点不结束作者区，如 Smith, J., Lee, D., et al. (2023)。
    let names = author_block.trim_end_matches([' ', '.', ',', '(']);
    if english_et_al_re()
        .find(names)
        .is_some_and(|m| m.end() == names.len())
    {
        return true;
    }
    trailing_et_al_re().is_match(chinese_author_block(author_block))
}

/// 解析作者区：先按既有规则解析，再尝试把半角逗号也当作作者分隔符。
///
/// 逗号在英文「姓, 首字母」写法里是姓氏与首字母的分隔符，不能无条件替换为分隔符。
/// 这里比较两条路径的作者数量：逗号路径解析出的作者更多时才采用它。中文条目
/// `余青禾,罗南辰,2012` 会因此得到两位作者；`Chen, J. and J. Roth` 两条路径结果
/// 一致（逗号片段 `J.` 不是姓名形状，会被丢弃），保持原样。
fn reference_author_candidates(author_text: &str, leading_segment: &str) -> Vec<String> {
    let authors = reference_authors(author_text);
    if author_text.contains(',') {
        let comma_separated = reference_authors(&author_text.replace(',', "、"));
        if comma_separated.len() > authors.len() {
            return comma_separated;
        }
    }
    if authors.is_empty() {
        return reference_authors(leading_segment);
    }
    authors
}

// 保留文末的完整署名键。另用逐词核实过的全称找到同一条文献。
fn single_organization(entry: &ReferenceEntry) -> Option<Organization<'_>> {
    if entry.authors.len() != 1 {
        return None;
    }
    let org = organization_byline(&entry.text)?;
    (entry.authors[0] == normalize_reference_author(org.byline)).then_some(org)
}

pub(crate) fn printed_full_name(entry: &ReferenceEntry) -> Option<&str> {
    Some(single_organization(entry)?.confirmed(entry)?.name)
}

// 逐词核对，保留原文中的连续空格与不换行空格。连写的短名不能冒充全称。
pub(crate) fn organization_at_end<'a>(text: &'a str, entry: &ReferenceEntry) -> Option<&'a str> {
    name_at_end(text, printed_full_name(entry)?)
}

pub(super) fn name_at_end<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let mut prefix = text;
    for word in name.split_whitespace().rev() {
        let head = prefix.trim_end();
        let (left, actual) = head.split_at_checked(head.len().checked_sub(word.len())?)?;
        if !word.eq_ignore_ascii_case(actual) || left.ends_with(|c: char| c.is_ascii_alphabetic()) {
            return None;
        }
        prefix = left;
    }
    Some(&text[prefix.len()..])
}

/// 只读取出版年之前逐人列在署名内的全称和简称。
pub(crate) fn printed_abbreviations(entry: &ReferenceEntry) -> Option<Vec<&str>> {
    if let Some(org) = single_organization(entry) {
        return Some(vec![org.confirmed(entry)?.alias]);
    }
    let year = first_year(&entry.text)?;
    if !year.as_str().eq_ignore_ascii_case(entry.year.as_deref()?) {
        return None;
    }
    let mut byline = &entry.text[..year.start()];
    let mut aliases = Vec::new();
    for author in &entry.authors {
        let (name, rest) = byline.split_once('(')?;
        let (alias, tail) = rest.split_once(')')?;
        let alias = alias.trim();
        if alias.len() < 2
            || !alias.bytes().all(|b| b.is_ascii_uppercase())
            || name.contains(['.', ':', ')'])
            || name.split_whitespace().count() < 2
        {
            return None;
        }
        if author.strip_suffix(&alias.to_ascii_lowercase())? != normalize_reference_author(name) {
            return None;
        }
        aliases.push(alias);
        byline = tail.trim_start_matches([' ', ',', ';']);
    }
    byline
        .trim_matches([' ', '.', '(', ':'])
        .is_empty()
        .then_some(aliases)
}

// 只在独立条首扩展年份与机构名，避免把卷期、页码和题名里的数字当成新条目。
fn dated_byline(text: &str) -> Option<(Vec<String>, String)> {
    static DATE: LazyLock<regex::Regex> = LazyLock::new(|| {
        let year = r"((?:1[0-9]{3}|20[0-9]{2})[a-zA-Z]?)";
        // 无括号时，年份前须有署名分隔，后须有题名，不能只跟一段页码。
        regex::Regex::new(&format!(
            r#"^[^()]*?(?:\({year}\)\s*\.\s*\S|[.,]\s*{year}\s*\.\s*["“‘']?(?:[0-9]+[- ])?\p{{L}})"#,
        ))
        .unwrap()
    });
    let hit = DATE.captures(text)?;
    let date = hit.get(1).or_else(|| hit.get(2)).unwrap();
    let year = date.as_str();
    let prefix = text[..date.start()]
        .trim_end()
        .trim_end_matches(['(', ','])
        .trim_end();
    // “Volume II.”等卷章标识也能被读成姓和首字母。
    static CONTINUATION: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)^(?:(?:volume|vol|part|chapter|section|appendix|model|table|figure)\s+[a-z0-9]+\.?$|(?:the )?journal of\b)",
        ).unwrap()
    });
    if hit.get(2).is_some() && CONTINUATION.is_match(prefix) {
        return None;
    }
    if let Some(key) = numbered_group(prefix.trim_end_matches('.')) {
        return Some((vec![key], year.to_ascii_lowercase()));
    }
    if &year[..4] < "1800" && !prefix.contains(|c: char| c.is_ascii_digit()) {
        let byline = names::parse(prefix)?;
        if byline.end == prefix.len() {
            return Some((byline.keys(), year.to_ascii_lowercase()));
        }
    }
    None
}

/// 正文与文末共用带编号的机构全称，普通人名仍按姓氏归一化。
pub(super) fn numbered_group(name: &str) -> Option<String> {
    if name.contains(|c: char| c.is_ascii_digit()) {
        // 大写单词加卷号也常见于续行，要求同时出现机构或协作项目的称谓。
        static GROUP: LazyLock<regex::Regex> = LazyLock::new(|| {
            regex::Regex::new(concat!(
                r"(?i)\b(?:consortium|project|study|group|team|collaboration|network|support|",
                r"committee|institute|university|foundation|association|center|centre|",
                r"organization|organisation|agency|council|laboratory)\b",
            ))
            .unwrap()
        });
        if name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '&' | '’' | '\''))
            && GROUP.is_match(name)
            && name
                .split_whitespace()
                .filter(|w| w.starts_with(char::is_uppercase))
                .count()
                >= 2
        {
            // 保留机构编号，避免将不同编号的项目当成同一作者。
            let key = name
                .chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect();
            return Some(key);
        }
    }
    None
}

/// 解析作者—年份制参考文献条目，返回（作者列表, 年份）。
pub(crate) fn parse_author_year_reference(text: &str) -> Option<(Vec<String>, String)> {
    // 出版年可能位于长题名之后。先读完整段落，再按署名和出版信息划分条目。
    let clean = normalize_text(text);
    let clean = explicit_number_re()
        .replace(&clean, "$initial")
        .into_owned();
    if let Some(parsed) = parse_chinese_reference(&clean) {
        return Some(parsed);
    }
    if let Some(parsed) = dated_byline(&clean) {
        return Some(parsed);
    }
    if let Some(org) = organization_byline(&clean) {
        if let Some(year) = org
            .leading_year()
            .or_else(|| super::bibliography::marked_publication_year(org.rest))
        {
            return Some((
                vec![normalize_reference_author(org.byline)],
                year.to_ascii_lowercase(),
            ));
        }
    }
    let year = first_year(&clean)?;
    let prefix = &clean[..year.start()];
    let authors = if let Some(byline) = names::parse(&clean) {
        byline.keys()
    } else {
        reference_authors(prefix)
    };
    (!authors.is_empty()).then(|| (authors, year.as_str().to_lowercase()))
}

/// 估算段落像不像一条参考文献：1 表示像，0 表示不像。
fn reference_likeness(paragraph: &Paragraph) -> usize {
    if crate::text::is_blank(&paragraph.text) {
        0
    } else if explicit_reference_number(paragraph).is_some()
        || parse_author_year_reference(&paragraph.text).is_some()
    {
        1
    } else {
        0
    }
}

/// 定位参考文献区标题；多个候选时按“标题层级 + 后续条目密度”评分。
pub(crate) fn find_reference_heading(
    top_level: &[&Paragraph],
    configured: Option<&str>,
) -> Result<Paragraph> {
    let requested: Vec<String> = match configured {
        Some(value) => vec![normalize_heading(value)],
        None => REFERENCE_HEADINGS
            .iter()
            .map(|value| normalize_heading(value))
            .collect(),
    };
    let candidates: Vec<&Paragraph> = top_level
        .iter()
        .copied()
        .filter(|paragraph| requested.contains(&normalize_heading(&paragraph.text)))
        .collect();
    if candidates.is_empty() {
        let expected = configured
            .map(str::to_owned)
            .unwrap_or_else(|| REFERENCE_HEADINGS.join("、"));
        bail!("未找到参考文献标题（期望：{expected}）。");
    }

    let mut scored: Vec<(usize, &Paragraph)> = candidates
        .into_iter()
        .map(|candidate| {
            let mut score = usize::from(candidate.outline_level.is_some()) * 100;
            for item in top_level
                .iter()
                .filter(|item| {
                    item.root_order.unwrap_or(usize::MAX)
                        > candidate.root_order.unwrap_or(usize::MAX)
                })
                .take(30)
            {
                if candidate.outline_level.is_some()
                    && item.outline_level.is_some()
                    && item.outline_level <= candidate.outline_level
                {
                    break;
                }
                score += reference_likeness(item);
            }
            (score, candidate)
        })
        .collect();
    scored.sort_by_key(|item| std::cmp::Reverse(item.0));
    if scored.len() > 1 && scored[0].0 == scored[1].0 {
        let locations = scored
            .iter()
            .filter(|(score, _)| *score == scored[0].0)
            .map(|(_, paragraph)| paragraph.location.clone())
            .collect::<Vec<_>>()
            .join("；");
        bail!(
            "发现多个同等可信度的参考文献标题候选，请使用“参考文献标题”指定。候选位置：{locations}"
        );
    }
    Ok(scored[0].1.clone())
}

// 英文摘要可能与末条文献同一段落样式，且两者之间没有空行。
// 只认文末成对的摘要、关键词标签，单独出现的 Abstract 也可能是题名的一部分。
fn english_summary_start(later: &[&Paragraph]) -> Option<usize> {
    let mut tail = later
        .iter()
        .copied()
        .rev()
        .filter(|p| !crate::text::is_blank(&p.text));
    let label = |p: &Paragraph| {
        // Word 自动列表的序号存放在段落属性中，正文仍可能恰好以标签开头。
        if p.auto_number.is_some() {
            return None;
        }
        p.text.split_once([':', '：']).map(|(key, _)| {
            key.split_whitespace()
                .collect::<String>()
                .to_ascii_lowercase()
        })
    };
    let keywords = tail.next()?;
    let summary = tail.next()?;
    if label(keywords)? != "keywords" || label(summary)? != "abstract" {
        return None;
    }
    if let Some(title) = tail.next() {
        let text = title.text.trim();
        // 短卷名和“出版地: 出版社”也常用首字母大写。带冒号时须有连词或冠词等线索。
        let words = text.split_whitespace();
        let imprint = text.ends_with(" Press")
            || text.contains([':', '：'])
                && !words.clone().any(|word| {
                    word.starts_with(char::is_lowercase) || matches!(word, "A" | "An" | "The")
                });
        if text.starts_with(|c: char| c.is_ascii_uppercase())
            && !imprint
            && words.clone().count() >= 3
            && words
                .filter(|word| word.starts_with(char::is_uppercase))
                .count()
                >= 2
            && !text.ends_with([',', ';'])
            && !text.contains(['.', '/'])
            && reference_likeness(title) == 0
        {
            return title.root_order;
        }
    }
    summary.root_order
}

/// 定位参考文献区结束边界；返回（结束 root_order, 说明）。
pub(crate) fn find_reference_end(
    top_level: &[&Paragraph],
    heading: &Paragraph,
    configured_end: Option<&str>,
) -> Result<(usize, Option<String>)> {
    let heading_order = heading
        .root_order
        .context("参考文献标题没有可用的主文档位置")?;
    let later: Vec<&Paragraph> = top_level
        .iter()
        .copied()
        .filter(|paragraph| {
            paragraph
                .root_order
                .is_some_and(|order| order > heading_order)
        })
        .collect();
    if let Some(end_heading) = configured_end {
        let requested = normalize_heading(end_heading);
        if let Some(paragraph) = later.iter().find(|paragraph| {
            let normalized = normalize_heading(&paragraph.text);
            normalized == requested || normalized.starts_with(&requested)
        }) {
            return Ok((paragraph.root_order.unwrap(), None));
        }
        bail!("未找到指定的参考文献结束标题：{end_heading}");
    }
    let summary_start = english_summary_start(&later);
    let mut first_blank_after_entries: Option<usize> = None;
    let mut saw_reference_entry = false;
    for (index, paragraph) in later.iter().enumerate() {
        let normalized = normalize_heading(&paragraph.text);
        let same_or_higher = heading.outline_level.is_some()
            && paragraph.outline_level.is_some()
            && paragraph.outline_level <= heading.outline_level;
        let appendix = APPENDIX_HEADINGS
            .iter()
            .map(|value| normalize_heading(value))
            .any(|prefix| normalized.starts_with(&prefix));
        if same_or_higher || appendix {
            return Ok((paragraph.root_order.unwrap(), None));
        }
        if crate::text::is_blank(&paragraph.text) {
            if saw_reference_entry && first_blank_after_entries.is_none() {
                first_blank_after_entries = Some(index);
            }
            continue;
        }
        if let Some(first_blank) = first_blank_after_entries.take() {
            if index >= first_blank + 2 && reference_likeness(paragraph) == 0 {
                return Ok((
                    later[first_blank].root_order.unwrap(),
                    Some(
                        "参考文献区在连续空段落后出现非条目内容，已据此结束参考文献范围。"
                            .to_owned(),
                    ),
                ));
            }
        }
        if saw_reference_entry && summary_start == paragraph.root_order {
            return Ok((paragraph.root_order.unwrap(), None));
        }
        saw_reference_entry |= reference_likeness(paragraph) > 0;
    }
    let end = top_level
        .iter()
        .filter_map(|paragraph| paragraph.root_order)
        .max()
        .unwrap_or(heading_order)
        + 1;
    Ok((
        end,
        Some("参考文献区未找到结构化终点，已使用文档末尾作为边界。".to_owned()),
    ))
}

/// 新条目有明确的署名和题名，但出版年可能另起一段。
static UNDATED: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(concat!(
        r"^(?P<names>(?:\p{Han}{2,6}[、和与,，]?){1,4})",
        r"(?:[:：]\s*《|[.。]\s*.+\[[JMDCR](?:/OL)?\])",
    ))
    .unwrap()
});

pub(super) fn undated_byline(text: &str) -> Option<&str> {
    let matched = UNDATED.captures(text)?;
    first_year(text)
        .is_none()
        .then(|| matched.name("names").unwrap().as_str())
}

fn year_after_break(p: &Paragraph) -> Option<String> {
    if p.auto_number.is_some() {
        return None;
    }
    let text = normalize_text(&p.text);
    let year = first_year(&text)?;
    let rest = text[year.end()..].trim_start();
    let published = match &text[..year.start()] {
        "(" => rest
            .strip_prefix(')')
            .is_some_and(|s| s.trim_start().starts_with(['.', ',', ':', '。'])),
        "" => rest.starts_with("年第"),
        _ => false,
    };
    published.then(|| year.as_str().to_lowercase())
}

fn incomplete_entry(text: &str, next: Option<&Paragraph>) -> Option<(Vec<String>, Option<String>)> {
    if let Some(prefix) = undated_byline(text) {
        // 未闭合的题名保留边界提示，不能单凭书名号拆出一条新文献。
        if let Some((_, tail)) = text.split_once('《') {
            let (title, _) = tail.split_once('》')?;
            if title.trim().is_empty() {
                return None;
            }
        }
        let authors = reference_author_candidates(prefix, &leading_segment(prefix));
        let year = if text.ends_with(['。', '.']) {
            None
        } else {
            next.and_then(year_after_break)
        };
        return (!authors.is_empty()).then_some((authors, year));
    }
    // 英文署名单独成段时，需要完整读完本段，且下段有出版年。
    if !text.contains(',') {
        return None;
    }
    let year = year_after_break(next?)?;
    let byline = names::parse(text)?;
    (byline.end == text.len()).then(|| (byline.keys(), Some(year)))
}

/// 以明确编号或署名划分条目。保留全部段落 ID，供报告、格式核对和高亮共用。
pub(crate) fn build_reference_entries<'a>(
    paragraphs: impl IntoIterator<Item = &'a Paragraph>,
    style: CitationStyle,
) -> Result<Vec<ReferenceEntry>> {
    let mut entries: Vec<ReferenceEntry> = Vec::new();
    let mut paragraphs = paragraphs.into_iter().peekable();
    while let Some(paragraph) = paragraphs.next() {
        let mut text = normalize_text(&paragraph.text);
        if text.is_empty() {
            continue;
        }
        let number = if style == CitationStyle::AuthorYear {
            None
        } else {
            explicit_reference_number(paragraph)
        };
        let parsed = if style == CitationStyle::Numeric {
            None
        } else {
            parse_author_year_reference(&paragraph.text)
        };
        let mut ids = vec![paragraph.paragraph_id.clone()];
        let mut authors = Vec::new();
        let mut year = None;
        if let Some((keys, value)) = parsed {
            authors = keys;
            year = Some(value);
        } else if number.is_none() {
            let incomplete = if style != CitationStyle::Numeric
                && entries.last().is_none_or(|entry| entry.number.is_none())
            {
                incomplete_entry(&text, paragraphs.peek().copied())
            } else {
                None
            };
            if let Some((keys, published)) = incomplete {
                authors = keys;
                year = published;
                if year.is_some() {
                    let source = paragraphs.next().unwrap();
                    text.push(' ');
                    text.push_str(&normalize_text(&source.text));
                    ids.push(source.paragraph_id.clone());
                }
            } else if let Some(last) = entries.last_mut() {
                last.text.push(' ');
                last.text.push_str(&text);
                last.paragraph_ids.extend(ids);
                continue;
            }
        }
        entries.push(ReferenceEntry {
            entry_id: entries.len() + 1,
            authors_more: style != CitationStyle::Numeric && author_list_is_truncated(&text),
            text,
            location: paragraph.location.clone(),
            paragraph_ids: ids,
            number,
            authors,
            year,
            used_by: Vec::new(),
        });
    }
    if entries.is_empty() {
        bail!("参考文献区为空，或没有可识别的参考文献段落。")
    }
    if style == CitationStyle::Numeric && !entries.iter().any(|entry| entry.number.is_some()) {
        bail!("已选择数字编号制，但参考文献条目没有可读取的编号。")
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn et_al_after_initials_only_marks_an_abbreviated_author_list() {
        assert!(author_list_is_truncated(
            "Lin, J., Ray, D., et al. (2023). Title."
        ));
        assert!(!author_list_is_truncated(
            "Lin, J. A reply to Ray et al. Journal, 2023."
        ));
    }

    #[test]
    fn reference_terminal_initials_preserve_all_authors() {
        for text in [
            "Smith J, Doe J. 2020. Title. Journal.",
            "Smith J, Doe J (2020). Title. Journal.",
        ] {
            assert_eq!(
                parse_author_year_reference(text),
                Some((
                    vec!["smith".to_owned(), "doe".to_owned()],
                    "2020".to_owned()
                )),
                "{text}"
            );
        }
    }

    /// 常见格式变体解析回归：英文 APA/Harvard/前缀姓/连字符姓/et al./报告编号/
    /// 学位论文/报纸/网页、中文 GB/T 顿号/报纸无版次/会议无出版社/电子无引用日期/
    /// 析出文献/其他类型、编著者标识（编）、机构缩写。
    /// 这些格式在参考项目（TaShan/anystyle/RefChecker）中均有支持，回归防退化。
    #[test]
    fn reference_format_variants() {
        // (条目文本, 期望年份, 是否必须含至少一个作者)
        let cases: &[(&str, &str)] = &[
            ("Smith, J. (2020). Title. Journal, 5(2), 10-20.", "2020"),
            ("Smith J, Doe J. 2020. Title. Journal 5(2): 10-20.", "2020"),
            ("van der Waals, J. 2020. Title. Journal.", "2020"),
            ("Müller-Osorio, A. and Smith, B. 2020. Title. Journal.", "2020"),
            ("Smith, J. et al. 2020. Title. Journal.", "2020"),
            ("Smith, J. 2020. Title. Report No. 123.", "2020"),
            ("Smith, J. 2020. Title [PhD thesis]. University of X.", "2020"),
            ("Smith, J. 2020. Title. The Times, 1 May, p. 5.", "2020"),
            (
                "Smith, J. 2020. Title. Available at: https://example.com (Accessed: 2021-01-01).",
                "2020",
            ),
            ("张三、李四. 标题[J]. 期刊, 2020, 5(2): 10-20.", "2020"),
            ("张三. 标题[N]. 人民日报, 2020-05-01.", "2020"),
            ("张三. 标题[C]//国际会议论文集. 2020: 10-20.", "2020"),
            ("张三. 标题[EB/OL]. (2020-01-01). https://x.com.", "2020"),
            (
                "Anderson, R. M., C. J. L. Murray, and K. Smith. (2012). Title. Journal, 10(1), 1-20.",
                "2012",
            ),
            (
                "Chen, Q., I. Merriford, and W. Stone. 2010. Coastal transects. Journal of Finance 65(1): 1-30.",
                "2010",
            ),
            // 编著者标识：`张三（编）`、`李四 主编`、`王五（译）`
            ("张三（编）. 书名[M]. 北京: 北京大学出版社, 2020.", "2020"),
            ("张三, 李四（主编）. 书名[M]. 北京: 出版社, 2020.", "2020"),
            // 作者区带“等”（GB/T 三作者以上变体）
            ("张三, 李四, 等. 标题[J]. 期刊, 2020(1): 1-10.", "2020"),
            ("张三. 标题[A]//母体文献. 北京: 出版社, 2020: 10-20.", "2020"),
            (
                "World Health Organization (WHO). 2020. Title. Journal.",
                "2020",
            ),
            ("Smith, J. (2020, May). Title. Journal.", "2020"),
            ("张三. 标题[Z]. 2020.", "2020"),
            ("张三. 标题[J]. 期刊, 2020(1):1-10.", "2020"),
        ];
        for (text, expected_year) in cases {
            let parsed = parse_author_year_reference(text);
            assert!(parsed.is_some(), "条目应可解析：{text}");
            let (authors, year) = parsed.unwrap();
            assert!(!authors.is_empty(), "作者不应为空：{text}");
            assert_eq!(year, *expected_year, "年份不符：{text}");
        }
        // 编著者标识被剥除：作者键是纯姓名
        let (authors, _) =
            parse_author_year_reference("张三（编）. 书名[M]. 北京: 北京大学出版社, 2020.")
                .expect("（编）条目应可解析");
        assert_eq!(authors, vec!["张三"], "编著者标识应被剥除");
    }

    /// GB/T 7714（句号分隔）与脚注（冒号分隔）两种中文参考文献格式的作者解析。
    /// 回归：标题/期刊混入作者键会导致双作者引文误报“近似匹配”、单作者条目
    /// 误报“缺失条目 + 未被引用”。
    #[test]
    fn gbt_and_footnote_chinese_reference_authors() {
        let cases: &[(&str, &[&str])] = &[
            // 脚注格式（全角冒号 + 书名号）
            (
                "林遥、顾小辰:《海鸟选择岩礁还是沙滩？——海岛观察的新记录》，《观测学刊》2024年第3期。",
                &["林遥", "顾小辰"],
            ),
            // GB/T 7714 格式（句号分隔 + [J]）
            (
                "林遥和顾小辰. 海鸟选择岩礁还是沙滩?——海岛观察的新记录[J]. 观测学刊, 2024(3):61-76.",
                &["林遥", "顾小辰"],
            ),
            (
                "白清阳. 山谷湿度对苔藓分布影响的调查[J]. 样例学报, 2004(4):13-21.",
                &["白清阳"],
            ),
            (
                "梁星禾. 季节变化对ST标记点水量的影响[J]. 示例测量研究, 2003(5):212-216.",
                &["梁星禾"],
            ),
            (
                "叶城和秦澜. 山谷回声分布的观察及复现实验[J]. 学术示例, 2003(2):11-16, 27.",
                &["叶城", "秦澜"],
            ),
            (
                "宋秋, 陈澈, 余林枫和苏然. 湖泊水草与水面温度——基于两组样地的实地观测[J]. 样例学报, 2022(11):24-30.",
                &["宋秋", "陈澈", "余林枫", "苏然"],
            ),
            (
                "田立青, 贺朗, 迟初禾和Kirby Cao. 风向变化、气温与降雨分布[J]. 样例学报, 2024(3):37-55.",
                &["田立青", "贺朗", "迟初禾", "kirbycao"],
            ),
            // 标题内含半角冒号（冒号在年份之前）：不能把标题冒号当作作者区结束。
            (
                "俞雨宁和唐安原. 潮间带观察30年:记录与复测[J]. 自然观察, 2021, 42(4):20-36.",
                &["俞雨宁", "唐安原"],
            ),
            (
                "曲霖, 程晓山和付恒. 遮阴的空间效应:基于植物间距的研究[J]. 学术示例, 2022, 36(12):11-18.",
                &["曲霖", "程晓山", "付恒"],
            ),
            (
                "萧亦宁和高芷. 海岛风力评价研究:FISET的构建[J]. 示例季刊, 2009(11):13-17.",
                &["萧亦宁", "高芷"],
            ),
        ];
        for (text, expected) in cases {
            let parsed = parse_author_year_reference(text);
            let authors = parsed
                .as_ref()
                .map(|(authors, _)| authors.iter().map(String::as_str).collect::<Vec<_>>());
            assert_eq!(
                authors.as_deref(),
                Some(*expected),
                "作者解析与预期不符：{text}"
            );
        }
    }

    /// GB/T 7714 各类文献类型（期刊/专著/会议/学位论文/报告/报纸/电子/专利）
    /// 的作者与年份提取。年份优先取类型标识之后（出版信息区），标题内年份
    /// （如年度报告标题）不能抢走出版年。
    #[test]
    fn gbt_reference_kinds_parse() {
        let cases: &[(&str, &[&str], &str, ReferenceKind)] = &[
            // [J] 期刊
            (
                "张伟. 论文标题[J]. 经济研究, 2020, 55(3): 1-10.",
                &["张伟"],
                "2020",
                ReferenceKind::Journal,
            ),
            // [M] 专著：出版项 `出版地: 出版社, 年份`
            (
                "李强. 经济学原理[M]. 北京: 北京大学出版社, 2019: 15-30.",
                &["李强"],
                "2019",
                ReferenceKind::Book,
            ),
            // [C] 会议论文：// 连接母体文献
            (
                "王芳. 会议论文标题[C]//中国金融学年会论文集. 北京: 中国金融出版社, 2018: 20-25.",
                &["王芳"],
                "2018",
                ReferenceKind::Conference,
            ),
            // [D] 学位论文
            (
                "赵敏. 博士论文标题[D]. 上海: 上海财经大学, 2021.",
                &["赵敏"],
                "2021",
                ReferenceKind::Thesis,
            ),
            // [R] 报告
            (
                "陈刚. 研究报告标题[R]. 北京: 国务院发展研究中心, 2022: 1-5.",
                &["陈刚"],
                "2022",
                ReferenceKind::Report,
            ),
            // [N] 报纸：日期 YYYY-MM-DD
            (
                "刘洋. 报纸文章标题[N]. 人民日报, 2020-05-01(3).",
                &["刘洋"],
                "2020",
                ReferenceKind::Newspaper,
            ),
            // [EB/OL] 电子文献：发布 (2020) 与引用 [2021] 双日期，取发布年份
            (
                "孙丽. 电子文献标题[EB/OL]. (2020-01-15)[2021-06-30]. https://example.com/path.",
                &["孙丽"],
                "2020",
                ReferenceKind::Electronic,
            ),
            // [P] 专利
            (
                "周杰, 吴迪. 一种方法[P]. 中国专利: CN1234567A, 2019.",
                &["周杰", "吴迪"],
                "2019",
                ReferenceKind::Patent,
            ),
            // 标题内年份（年度报告）：出版年份 2021 不应被标题里的 2020 抢走
            (
                "中国人民银行. 2020年中国金融稳定报告[R]. 北京: 中国人民银行, 2021.",
                &["中国人民银行"],
                "2021",
                ReferenceKind::Report,
            ),
        ];
        for (text, expected_authors, expected_year, expected_kind) in cases {
            let parsed = parse_author_year_reference(text);
            let authors = parsed
                .as_ref()
                .map(|(authors, _)| authors.iter().map(String::as_str).collect::<Vec<_>>());
            let year = parsed.as_ref().map(|(_, year)| year.as_str());
            assert_eq!(
                authors.as_deref(),
                Some(*expected_authors),
                "作者解析与预期不符：{text}"
            );
            assert_eq!(year, Some(*expected_year), "年份解析与预期不符：{text}");
            assert_eq!(
                reference_kind(text),
                *expected_kind,
                "类型识别与预期不符：{text}"
            );
        }
    }

    /// 文献类型标识识别的边界：条目编号 `[1]`、电子文献引用日期 `[2021-06-30]`
    /// 是数字方括号，不应误判为类型；全角方括号 `［J］` 应识别。
    #[test]
    fn reference_kind_marker_edge_cases() {
        assert_eq!(
            reference_kind("张伟. 论文标题[J]. 经济研究, 2020."),
            ReferenceKind::Journal
        );
        assert_eq!(
            reference_kind("[1] 张伟. 论文标题[J]. 经济研究, 2020."),
            ReferenceKind::Journal,
            "条目编号 [1] 后仍应识别到 [J]"
        );
        assert_eq!(
            reference_kind("孙丽. 标题[EB/OL]. (2020-01-15)[2021-06-30]. https://x.cn."),
            ReferenceKind::Electronic
        );
        assert_eq!(
            reference_kind("王芳. 标题［C］//论文集. 北京: 出版社, 2018."),
            ReferenceKind::Conference,
            "全角方括号类型标识应识别"
        );
        assert_eq!(
            reference_kind("李强. 经济学原理. 北京: 北京大学出版社, 2019."),
            ReferenceKind::Unknown,
            "无类型标识时返回 Unknown"
        );
        assert_eq!(
            reference_kind("陈刚. 标题[R/OL]. (2013-04-16). https://x.cn."),
            ReferenceKind::Report
        );
    }

    /// 中文长机构作者条目（“XX课题组/银行”等，>6 汉字）不应被姓名形状校验拒绝。
    /// 回归：长机构名也能起始一条独立文献。
    #[test]
    fn institutional_chinese_author_reference() {
        let cases: &[(&str, &str)] = &[
            (
                "北岸湖泊研究中心星岛观测站课题组,2001:《光照与水分的相互作用:对水生植物生长的研究》,《示例观察》第7期,第14-27页。",
                "2001",
            ),
            (
                "北岸湖泊研究中心石桥观测站课题组,2002:《湖泊取样中的测量误差分析:石桥案例研究》,《示例观察》第2期,第113-120页。",
                "2002",
            ),
            (
                "清溪研究中心水文部课题组,2017:《风向变化对海岸观测精度的影响测算与建议》,《示例季刊》第8期,第3-11页。",
                "2017",
            ),
        ];
        for (text, expected_year) in cases {
            let parsed = parse_author_year_reference(text);
            assert!(parsed.is_some(), "课题组条目应可解析：{text}");
            assert_eq!(
                parsed.as_ref().map(|(_, year)| year.as_str()),
                Some(*expected_year),
                "课题组条目年份：{text}"
            );
            assert!(
                parsed
                    .as_ref()
                    .is_some_and(|(authors, _)| { authors.len() == 1 && authors[0].len() >= 8 }),
                "机构名应作为作者键保留：{text}"
            );
        }
        // 超长但无机构后缀的片段仍应拒绝（防标题被吞）。
        assert!(!looks_like_author_name(
            "分辨率取样方式与地表水分的比较研究"
        ));
    }

    /// 机构作者条目（FSB/IMF/IOSCO 等）不应被姓名形状校验拒绝：圆括号缩写
    /// （`(FSB)`）与长机构名是机构条目的常见写法，被拒绝会导致条目解析失败
    /// 并误并入前一条（混排虚构稿回归：41 条被误并为 39 条）。
    #[test]
    fn institutional_author_reference() {
        let cases: &[(&str, &str)] = &[
            (
                "Field Survey Bureau (FSB) and Island Mapping Forum (IMF). 2009. Open maps and seasonal shifts.",
                "2009",
            ),
            (
                "International Society of Coastal Observers (IOSCO). 2012. Notes on shoreline observation methods.",
                "2012",
            ),
            // 单一机构名 + 年份
            (
                "World Bank. 2020. Global financial development report.",
                "2020",
            ),
        ];
        for (text, expected_year) in cases {
            let parsed = parse_author_year_reference(text);
            assert!(parsed.is_some(), "机构作者条目应可解析：{text}");
            assert_eq!(
                parsed.as_ref().map(|(_, year)| year.as_str()),
                Some(*expected_year),
                "机构条目年份：{text}"
            );
            assert!(
                parsed
                    .as_ref()
                    .is_some_and(|(authors, _)| authors.iter().any(|author| author.len() >= 8)),
                "机构名应作为作者键保留：{text}"
            );
        }
    }
}
