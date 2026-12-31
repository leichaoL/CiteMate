//! 文内引文解析：作者—年份制（括号式/叙述式）与数字编号制（括号/上标）。

pub(super) mod byline;
mod groups;

use std::sync::{Arc, LazyLock};

use regex::Regex;

use crate::model::{
    Citation, CitationFormat, CitationStatus, CitationStyle, NumericDelimiter, Paragraph,
    ReferenceEntry,
};

use super::normalize::{
    is_han, normalize_surname, normalize_text, separate_authors, year_digit, year_matches,
};
use super::regexes::{
    and_re, author_prefix_re, bracket_pattern_re, english_list_re, leading_the_re,
    multi_char_connector_words, narrative_author_re, paren_pattern_re, single_char_connector_words,
    trailing_et_al_re, DOTTED_INITIALS, NAME_DASHES,
};

/// 展开数字引文内容：`1, 3-5` → [1, 3, 4, 5]。
pub(crate) fn expand_numeric_content(content: &str) -> std::result::Result<Vec<i32>, String> {
    expand_numbers(content, &[])
}

// 只在核查方括号时传入文末条目。长区间须有逐号证据，替换仍用原有上限。
fn complete_range(start: i32, end: i32, entries: &[ReferenceEntry]) -> bool {
    if (end - start) as usize >= entries.len() || (1800..=2099).contains(&start) {
        return false;
    }
    let numbers: std::collections::HashSet<_> = entries.iter().filter_map(|r| r.number).collect();
    (start..=end).all(|n| numbers.contains(&n))
}

fn expand_numbers(content: &str, entries: &[ReferenceEntry]) -> Result<Vec<i32>, String> {
    let mut result = Vec::new();
    for token in content.split([',', '，', ';', '；']) {
        let token = token.trim();
        if token.is_empty() {
            return Err("数字引文包含空编号。".to_owned());
        }
        let range_parts: Vec<&str> = token.split(['-', '–', '—']).collect();
        match range_parts.as_slice() {
            [single] if single.trim().parse::<i32>().is_ok() => {
                result.push(single.trim().parse().unwrap());
            }
            [start, end] => {
                let start = start
                    .trim()
                    .parse::<i32>()
                    .map_err(|_| "数字引文格式不正确。")?;
                let end = end
                    .trim()
                    .parse::<i32>()
                    .map_err(|_| "数字引文格式不正确。")?;
                if end < start || (end - start > 100 && !complete_range(start, end, entries)) {
                    return Err("数字引文范围无效或超过 100 项。".to_owned());
                }
                result.extend(start..=end);
            }
            _ => return Err("数字引文内容不符合编号、列表或范围格式。".to_owned()),
        }
    }
    (!result.is_empty())
        .then_some(result)
        .ok_or_else(|| "数字引文为空。".to_owned())
}

/// 数字引文的括号模式，按分隔符返回模式及其具体表面格式。
pub(crate) fn numeric_pattern_specs(delimiter: NumericDelimiter) -> Vec<(Regex, CitationFormat)> {
    let mut patterns = Vec::new();
    if matches!(
        delimiter,
        NumericDelimiter::Bracket | NumericDelimiter::Both
    ) {
        patterns.push((bracket_pattern_re().clone(), CitationFormat::NumericBracket));
    }
    if delimiter.allows_paren() {
        patterns.push((paren_pattern_re().clone(), CitationFormat::NumericParen));
    }
    patterns
}

/// 剥除作者表达式开头的中文行文引述词（`如`/`见`/`参见`/`本文参考`…）。
///
/// 单字引述词同时是罕见姓氏（见/据），若无条件剥离会把 `见军（2020）` 剥成 `军`；
/// 行文年份也会被剥成残片（`如2020年` → `份`）。因此单字词按“剥离后仍是作者材料”
/// 逐字判断：后面直接跟另一个引述词（`如见…`），或剩余部分是拉丁字母开头
/// （`如Smith`），或至少有 2 个连续汉字（`如余青禾`）才剥离。多字引述词
/// （本文参考/资料来源等）本身不可能是姓氏，无条件剥离。`regex` crate 不支持
/// 前瞻，守卫只能写在代码里。
fn strip_chinese_connectors(value: &str) -> String {
    let mut rest = value.trim_start();
    for _ in 0..8 {
        if let Some(word) = multi_char_connector_words()
            .iter()
            .find(|word| rest.starts_with(**word))
        {
            rest = rest[word.len()..]
                .trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '，'));
            continue;
        }
        let Some(character) = rest.chars().next() else {
            break;
        };
        let is_single = |character: char| {
            single_char_connector_words()
                .iter()
                .any(|word| word.len() == character.len_utf8() && word.starts_with(character))
        };
        if !is_single(character) {
            break;
        }
        let after = &rest[character.len_utf8()..];
        let after = after.trim_start_matches(['，', ',']).trim_start();
        let next_is_connector = after.chars().next().is_some_and(|next| {
            is_single(next)
                || multi_char_connector_words()
                    .iter()
                    .any(|word| after.starts_with(word))
        });
        let han_count = after.chars().take_while(|item| is_han(*item)).count();
        let latin_author = after
            .chars()
            .next()
            .is_some_and(|next| next.is_ascii_alphabetic());
        if !next_is_connector && han_count < 2 && !latin_author {
            break;
        }
        rest = after;
    }
    rest.to_owned()
}

/// 中文作者用半角逗号分隔时补上分隔符：`林文远,周晴` → `林文远|周晴`。
///
/// 中文出版物里作者分隔符混用普遍（`、`/`和`/`与` 与半角逗号 `,`），仅靠
/// `'&' | '和' | '与' | '、'` 替换会让 `林文远,周晴` 粘连成一个作者键
/// `林文远周晴`（`normalize_surname` 丢弃逗号），使引文误报缺失、条目误报未被引用。
///
/// 各段均由 2–6 字的汉字姓名组成时才切分。允许段内再用顿号、和、与分隔。
fn comma_separated_han_authors(value: &str) -> Option<String> {
    let pieces: Vec<&str> = value.split(',').map(str::trim).collect();
    if pieces.len() < 2 {
        return None;
    }
    let all_han_names = pieces.iter().all(|piece| byline::name_group(piece));
    all_han_names.then(|| pieces.join("|"))
}

pub(crate) fn parse_author_expression(value: &str) -> (Vec<String>, bool) {
    let parsed = cited_names(value);
    (parsed.authors, parsed.et_al)
}

static INITIALS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("^{DOTTED_INITIALS}")).unwrap());

impl Citation {
    /// 仅在本条引文内寻找唯一的缩写，返回原段落的 UTF-8 字节范围。
    pub fn initial_span(&self, token: &str) -> Option<(usize, usize)> {
        static DOTTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(DOTTED_INITIALS).unwrap());
        let (start, end) = self.span?;
        let mut found = DOTTED
            .find_iter(&self.paragraph.text[start..end])
            .filter(|m| normalize_text(m.as_str()) == token);
        let m = found.next()?;
        found
            .next()
            .is_none()
            .then_some((start + m.start(), start + m.end()))
    }
}

/// “Group A. Smith (2020)” 里的 A 属于上一句。查漏与正式引文从同一个字节开始。
pub(super) fn after_label<'a>(before: &str, name: &'a str) -> &'a str {
    if !INITIALS.is_match(name) {
        return name;
    }
    static LABEL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:group|table|fig(?:ure)?|part|appendix|panel|section|model|case)\s+$")
            .unwrap()
    });
    if LABEL.is_match(before) || before.ends_with(|c: char| c.is_ascii_alphanumeric()) {
        return name.split_once(['.', '．']).unwrap().1.trim_start();
    }
    ["U.S.", "U.K.", "U.N.", "E.U."]
        .into_iter()
        .find_map(|abbr| name.strip_prefix(abbr))
        .map_or(name, str::trim_start)
}

#[derive(Default)]
pub(super) struct CitedNames {
    pub(super) authors: Vec<String>,
    pub(super) initials: Vec<(usize, Option<String>)>,
    pub(super) et_al: bool,
}

/// 先拆并列的作者，再区分缩写和姓。直接去掉空白和句点会把 C. Han 拼成 Chan。
fn cited_names(value: &str) -> CitedNames {
    let mut value = normalize_text(value);
    if let Some(prefix) = author_prefix_re().find(&value) {
        value = value[prefix.end()..]
            .trim_start_matches([',', ' '])
            .to_owned();
    }
    value = strip_chinese_connectors(&value);
    value = leading_the_re().replace(&value, "").into_owned();
    name_list(value)
}

// 资料引述后的姓名边界已确定。“见周宁”“据周宁”里的姓不能再当作引述词。
pub(super) fn narrative_names(
    value: &str,
    literal: bool,
    entries: &[ReferenceEntry],
) -> CitedNames {
    if let Some(key) = super::reference::numbered_group(value) {
        return CitedNames {
            authors: vec![key],
            ..Default::default()
        };
    }
    let parse = |text: &str| {
        if literal {
            name_list(normalize_text(text))
        } else {
            cited_names(text)
        }
    };
    let full = parse(value);
    if let Some((left, right)) = byline::unusual_pair(value) {
        if !value.contains('、') || !byline::known(&full.authors, entries) {
            if let Some(authors) = byline::listed_pair(left, right, entries) {
                return CitedNames {
                    authors,
                    ..Default::default()
                };
            }
            let first = left
                .strip_suffix(['和', '与', '及'])
                .filter(|s| byline::name_group(s))
                .unwrap_or(left);
            let last = groups::following(right);
            return parse(&format!("{first}、{last}"));
        }
    }
    // “张永和与周宁”也可能在第二个字处分开。仅用文末同序名单改判。
    static ADJACENT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"([和与])\s*(?:以及|[和与及])").unwrap());
    if let std::borrow::Cow::Owned(alt) = ADJACENT.replace_all(value, "$1、") {
        let names = parse(&alt);
        if !byline::known(&full.authors, entries) && byline::known(&names.authors, entries) {
            return names;
        }
    }
    // “及”可以连接中英文姓名，优先保留文末已有的完整署名。
    if value.contains('及')
        && !value.contains("涉及")
        && !value.contains("提及")
        && !byline::known(&full.authors, entries)
    {
        let split = parse(&value.replace("以及", "、").replace('及', "、"));
        if split.authors.len() > full.authors.len()
            && split
                .authors
                .iter()
                .all(|n| byline::name_group(n) || !n.contains(is_han))
        {
            return split;
        }
    }
    full
}

fn name_list(mut value: String) -> CitedNames {
    // 先辨认完整名单，去掉 et al. 后可能只剩逗号分隔的人名。
    let listed = value.split_once(',').is_some_and(|(first, rest)| {
        // “唐尧, Frost, and Cole” 的英文部分可带末逗号，也可列出更多作者。
        english_list_re().is_match(value.trim())
            || byline::name_group(first)
                && if rest.contains(',') {
                    english_list_re().is_match(rest.trim())
                } else {
                    and_re().is_match(rest) || rest.contains('&')
                }
    });
    let marker = trailing_et_al_re().find(&value);
    let et_al = marker.is_some();
    if let Some(marker) = marker {
        value.truncate(marker.start());
    }
    static PERSON: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!("^{}$", super::regexes::initialed_surname())).unwrap()
    });
    static SURNAME: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(&format!("^{}$", super::regexes::surname())).unwrap());
    // 顿号表明列举。仅用逗号连接的带点缩写名单可能是倒写姓名，只供核对。
    let marked = value.contains('、');
    let sequence = !listed
        && value.contains(',')
        && (marked || value.contains('.'))
        && value
            .split([',', '、'])
            .map(str::trim)
            .all(|part| PERSON.is_match(part) || SURNAME.is_match(part));
    let uncertain = sequence && !marked;
    if listed || sequence || (et_al && value.trim_end().ends_with(',')) {
        // 无空格的“,and”也要让后续的并列词识别保留单词边界。
        value = value.trim_end_matches([' ', ',']).replace(',', "| ");
    }
    if let Some(separated) = comma_separated_han_authors(&value) {
        value = separated;
    }
    value = separate_authors(&and_re().replace_all(&value, "|"));
    static DOTTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\p{Lu}\p{M}*\.").unwrap());
    let mut result = CitedNames {
        et_al,
        ..Default::default()
    };
    for mut name in value.split('|').map(str::trim) {
        if name.contains('.') && DOTTED.is_match(name) {
            let given = if PERSON.is_match(name) {
                let initial = INITIALS.find(name).unwrap();
                name = &name[initial.end()..];
                (!uncertain).then(|| initial.as_str().to_owned())
            } else {
                None
            };
            result.initials.push((result.authors.len(), given));
        }
        let key = normalize_surname(name);
        if !key.is_empty() {
            result.authors.push(key);
        }
    }
    result
}

/// 在原始文本开头依次剥除作者表达式前缀（引述语/中文引述词/冠词），
/// 返回剥除的字节数。与 `parse_author_expression` 的剥离顺序一致（中文引述词共用
/// `strip_chinese_connectors`），用于把叙述式引文的 span 起点精确到“作者名”，
/// 而不是前缀行文（如“本文参考”“如”）。
pub(super) fn strip_author_prefix_len(value: &str) -> usize {
    let mut stripped = 0usize;
    loop {
        let rest = &value[stripped..];
        let before = rest.len();
        let mut advanced = false;
        for pattern in [author_prefix_re(), leading_the_re()] {
            if let Some(matched) = pattern.find(rest) {
                if matched.start() == 0 {
                    stripped += matched.end();
                    advanced = true;
                    break;
                }
            }
        }
        if !advanced {
            // 中文引述词与 `parse_author_expression` 共用同一剥离函数（含单字词守卫），
            // 避免两处词表/守卫分叉导致高亮 span 与作者键不一致。
            stripped += before - strip_chinese_connectors(rest).len();
        }
        if stripped >= value.len() || value.len() - stripped == before {
            break;
        }
    }
    stripped
}

/// 只有完整的更新时间或发表时间说明才排除 Summer 等同名作者。
pub(super) fn date_description(value: &str) -> bool {
    static DATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)\b(?:updated to|published in)\s+(?:January|February|March|April|May|June|July|",
            r"August|September|October|November|December|Spring|Summer|Fall|Autumn|Winter)$"
        ))
        .unwrap()
    });
    DATE.is_match(value.trim_end())
}

/// 判断片段是否像“作者表达式”——用于拒绝日期说明（如“离2020年”）被误当作者。
pub(crate) fn looks_like_author_expression(value: &str) -> bool {
    let value = normalize_text(value);
    // 姓名键会丢掉数字，须在此区分「图表2」和真正署名「图表」。
    if value.contains("图表") {
        static CHART: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^(?:参考\s*)?图表\s*[0-9]+(?:\s*[-–—.、]\s*[0-9]+)*$").unwrap()
        });
        let label = value[strip_author_prefix_len(&value)..].trim_start_matches([',', ' ']);
        if CHART.is_match(label) {
            return false;
        }
    }
    if value.strip_suffix('=').is_some_and(|s| {
        s.trim_start_matches("样本量")
            .trim()
            .eq_ignore_ascii_case("n")
    }) || matches!(
        value.to_ascii_uppercase().as_str(),
        "Q1" | "Q2" | "Q3" | "Q4"
    ) {
        return false;
    }
    let has_name_character = value.chars().any(|character| {
        character.is_uppercase() || ('\u{4e00}'..='\u{9fff}').contains(&character)
    });
    if !has_name_character || date_description(&value) {
        return false;
    }
    let (authors, _) = parse_author_expression(&value);
    let month_names = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    authors.first().is_some_and(|author| {
        !month_names.contains(&author.as_str())
            // 中文作者的全名至少应有两个汉字；这可排除“离2020年”等日期说明
            // 被误当成“作者 + 年份”的情形。
            && (!author.chars().all(is_han) || author.chars().count() >= 2)
    })
}

pub(crate) struct BracketPart<'a> {
    pub content: &'a str,
    // 完整括号可构成「作者（年份）」。断开的外层片段只解析自身。
    pair: Option<(usize, usize)>,
    nested: bool,
}

// 题名后仅附一个年份，或署名（年份）后另附页码，保留完整外层证据。
fn keep_enclosing_text(text: &str, outer: std::ops::Range<usize>, part: &BracketPart<'_>) -> bool {
    let Some((start, end)) = part.pair else {
        return false;
    };
    if !is_year_only_content(part.content) {
        return false;
    }
    let left = groups::after_note(text[outer.start..start].trim_start());
    let byline = &left[strip_author_prefix_len(left)..];
    super::regexes::page_suffix(&text[end..outer.end]).is_some_and(|p| !p.bare)
        || !narrative_author_re()
            .find(byline)
            .is_some_and(|m| m.start() == 0)
}

/// 混用全半角仍配对。内层引文与外层其余文字分开，避免重复计数。
pub(crate) fn balanced_parentheses(text: &str) -> Vec<BracketPart<'_>> {
    struct Opening {
        start: usize,
        inner: usize,
        cursor: usize,
        year_index: usize,
    }

    let mut parts: Vec<BracketPart<'_>> = Vec::new();
    let mut stack = Vec::new();
    let mut first_part = 0;
    let mut years = year_matches(text).into_iter().peekable();
    let mut year_index = 0;
    for (index, c) in text.match_indices(['(', '（', ')', '）']) {
        while years.next_if(|y| y.start() < index).is_some() {
            year_index += 1;
        }
        let end = index + c.len();
        if matches!(c, "(" | "（") {
            if stack.is_empty() {
                first_part = parts.len();
            }
            stack.push(Opening {
                start: index,
                inner: end,
                cursor: end,
                year_index,
            });
            continue;
        }
        let Some(mut open) = stack.pop() else {
            continue;
        };
        let count = year_index - open.year_index;
        if let Some(parent) = stack.last_mut() {
            if count == 0 || (count == 1 && is_document_number(text, open.inner..index)) {
                continue;
            }
            let left = &text[parent.cursor..open.start];
            parts.push(BracketPart {
                content: if parent.cursor == parent.inner {
                    left
                } else {
                    groups::following(left)
                },
                pair: None,
                nested: true,
            });
            parent.cursor = end;
        } else if count == 1
            && open.cursor != open.inner
            && parts[first_part..]
                .iter()
                .any(|part| keep_enclosing_text(text, open.inner..index, part))
        {
            parts.truncate(first_part);
            open.cursor = open.inner;
        }
        let complete = open.cursor == open.inner;
        let content = &text[open.cursor..index];
        parts.push(BracketPart {
            content: if complete {
                content
            } else {
                groups::following(content)
            },
            pair: complete.then_some((open.start, end)),
            nested: !stack.is_empty(),
        });
    }
    parts
}

/// 叙述式引文的括号内只允许年份列表，带后缀的年份可以合写。
pub(super) fn valid_years_only(content: &str) -> Vec<String> {
    let normalized = normalize_text(content);
    let marks = [',', ';', '、'];
    let separator = |ch: char| ch.is_whitespace() || marks.contains(&ch);
    let mut labels = Vec::new();
    let mut cursor = 0;
    for year in year_matches(&normalized) {
        let gap = &normalized[cursor..year.start()];
        if !gap.chars().all(separator) || (cursor > 0 && !gap.contains(marks)) {
            return Vec::new();
        }
        cursor = groups::add_year(&normalized, year, &mut labels);
    }
    if !normalized[cursor..].chars().all(separator) {
        return Vec::new();
    }
    labels
}

// 查漏保留裸年和后一作者各自的范围，方括号里的合写后缀按同一组核对。
pub(super) fn review_year(text: &str, year: regex::Match<'_>) -> std::ops::Range<usize> {
    let mut span = year.range();
    if groups::begins_word(text, year) {
        span.end -= year.as_str().chars().next_back().unwrap().len_utf8();
    } else if !year.as_str().ends_with(year_digit)
        && text[..year.start()]
            .rsplit_once(['[', '［'])
            .is_some_and(|(_, name)| !name.contains([']', '］']))
    {
        span.end = groups::suffixes(text, year, |_, _| {});
    }
    span
}

fn preceding_char_window(text: &str, end: usize, max_chars: usize) -> &str {
    let prefix = &text[..end];
    let start = prefix
        .char_indices()
        .rev()
        .nth(max_chars)
        .map(|(index, _)| index)
        .unwrap_or(0);
    &text[start..end]
}

/// 发文代字、年份和顺序号，或以连字符连接的项目编号。
fn document_number(text: &str, year: std::ops::Range<usize>) -> Option<std::ops::Range<usize>> {
    static SERIAL: std::sync::LazyLock<Regex> =
        std::sync::LazyLock::new(|| Regex::new(r"^\s*(?:第\s*)?[0-9０-９]+\s*号").unwrap());
    let digits = text[year.clone()].trim();
    if digits.chars().count() != 4 || !digits.chars().all(year_digit) {
        return None;
    }
    let (index, open) = text[..year.start].trim_end().char_indices().next_back()?;
    if open == '-' {
        // AB05-XY-2016-128700 不是作者与出版年。保留 Li-Wang, 2016 和年份区间。
        static CODE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"\b(?:[A-Z][A-Z0-9]+-)+$").unwrap());
        static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^-\s*([0-9]{3,})").unwrap());
        let code = CODE.find(&text[..year.start])?;
        let serial = ID.captures(&text[year.end..])?.get(1).unwrap();
        return (!is_year_only_content(serial.as_str()))
            .then_some(code.start()..year.end + serial.end());
    }
    let mut after = text[year.end..].trim_start().chars();
    let label = text[..index].trim_end();
    match (open, after.next()?) {
        ('〔', '〕') | ('【', '】') | ('[', ']') | ('［', '］') if label.ends_with(is_han) => {
        }
        ('(' | '（', ')' | '）') if label.ends_with(['发', '函', '办', '令', '字']) => {}
        _ => return None,
    }
    let tail = after.as_str();
    let serial = SERIAL.find(tail)?;
    Some(label.trim_end_matches(is_han).len()..text.len() - tail.len() + serial.end())
}

pub(super) fn is_document_number(text: &str, year: std::ops::Range<usize>) -> bool {
    document_number(text, year).is_some()
}

// 逗号两侧的引文和文号可以同时出现，截取原文切片可保持高亮位置。
fn citation_segments(content: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let separator = |c: char| c.is_whitespace() || matches!(c, ',' | '，' | '、');
    // [作者, 年份; 作者, 年份] 整组交给查漏。单独的 [年份]、[简称] 仍属于所在片段。
    let mut last = 0;
    let bracketed = bracket_pattern_re()
        .captures_iter(content)
        .filter_map(|hit| {
            let group = &hit["content"];
            let year = super::first_year(group)?;
            let name = group[..year.start()].trim_end_matches(separator);
            looks_like_author_expression(name).then(|| hit.get(0).unwrap().range())
        });
    let pieces = bracketed
        .chain(std::iter::once(content.len()..content.len()))
        .map(|skip| {
            let piece = &content[last..skip.start];
            last = skip.end;
            piece
        });
    for segment in pieces.flat_map(|piece| piece.split([';', '；'])) {
        let mut start = 0;
        if segment.contains('号') || segment.matches('-').nth(1).is_some() {
            for year in year_matches(segment) {
                if let Some(number) = document_number(segment, year.range()) {
                    if start < number.start {
                        parts.push(segment[start..number.start].trim_end_matches(separator));
                    }
                    let rest = segment[number.end..].trim_start_matches(separator);
                    start = segment.len() - rest.len();
                }
            }
        }
        parts.push(&segment[start..]);
    }
    parts
}

pub(super) fn sample_period(text: &str) -> bool {
    [
        "样本期",
        "样本期间",
        "样本年份",
        "时间窗口",
        "样本区间",
        "观察期",
        "研究期间",
        "时段",
    ]
    .iter()
    .any(|suffix| text.trim_end().ends_with(suffix))
}

// “区间为：[1,2]”和“区间[1,2]”说明同一范围，只看紧邻括号的词。
fn value_label(before: &str) -> &str {
    before
        .trim_end()
        .trim_end_matches([':', '：', '=', '＝'])
        .trim_end()
        .trim_end_matches(['为', '是'])
        .trim_end()
}

pub(super) fn year_range_label(before: &str) -> bool {
    let label = value_label(before);
    sample_period(label)
        || ["年度样本", "样本年度", "会计年度"]
            .into_iter()
            .chain(byline::STATISTICAL_PERIODS)
            .any(|s| label.ends_with(s))
}

// 同一段落的多种解析路径共用快照，仅在找到引文时复制一次。
struct CitationSource<'a> {
    paragraph: &'a Paragraph,
    references: &'a [ReferenceEntry],
    snapshot: Option<Arc<Paragraph>>,
}

impl<'a> CitationSource<'a> {
    fn new(paragraph: &'a Paragraph, references: &'a [ReferenceEntry]) -> Self {
        Self {
            paragraph,
            references,
            snapshot: None,
        }
    }

    fn shared(&mut self) -> Arc<Paragraph> {
        Arc::clone(
            self.snapshot
                .get_or_insert_with(|| Arc::new(self.paragraph.clone())),
        )
    }
}

/// 解析段落中的作者—年份制引文（括号式 + 叙述式），返回（引文列表, 下一引文 ID）。
fn parse_author_year_citations(
    source: &mut CitationSource<'_>,
    start_id: usize,
) -> (Vec<Citation>, usize) {
    let paragraph = source.paragraph;
    let mut citations = Vec::new();
    let mut current_id = start_id;
    let spans = balanced_parentheses(&paragraph.text);

    for part in &spans {
        for group in citation_segments(part.content)
            .into_iter()
            .flat_map(|segment| groups::groups(segment, part.pair.is_none(), source.references))
        {
            // 使用原始切片偏移，保留全角标点与多字节字符边界。
            let a = group.text.as_ptr() as usize - paragraph.text.as_ptr() as usize;
            let span = (a, a + group.text.len());
            let first = byline::introduced(group.authors, source.references);
            let names = narrative_names(
                first.unwrap_or(group.authors),
                first.is_some(),
                source.references,
            );
            if !names.et_al && byline::field_list(&names.authors, source.references) {
                continue;
            }
            for year in group.years {
                current_id += 1;
                citations.push(Citation {
                    citation_id: current_id,
                    raw: normalize_text(group.text),
                    paragraph: source.shared(),
                    kind: "括号式".to_owned(),
                    source_format: CitationFormat::AuthorYear,
                    authors: names.authors.clone(),
                    alternative_first: byline::alternative_first(group.authors, &names.authors, ""),
                    initials: names.initials.clone(),
                    year: Some(year),
                    et_al: names.et_al,
                    number: None,
                    status: CitationStatus::Unmatched,
                    matched_reference_ids: Vec::new(),
                    candidate_reference_ids: Vec::new(),
                    message: String::new(),
                    span: Some(span),
                    evidence: None,
                    format_issue: false,
                });
            }
        }
    }

    for part in spans {
        let Some((start, end)) = part.pair else {
            continue;
        };
        let content = part.content;
        let years = valid_years_only(content);
        if years.is_empty() {
            continue;
        }
        let before = paragraph.text[..start]
            .rsplit(['。', '；', ';', '（', '）', '(', ')', '\n'])
            .next()
            .unwrap();
        if sample_period(before) {
            continue;
        }
        let inner = start + paragraph.text[start..].chars().next().unwrap().len_utf8();
        if is_document_number(&paragraph.text, inner..inner + content.len()) {
            continue;
        }
        if date_description(before) {
            continue;
        }
        // “机构全称 [简称] (年份)”只在同一条文献已经印出这组署名时采用。
        let alias = before
            .trim_end()
            .strip_suffix(']')
            .and_then(|s| s.rsplit_once('['));
        let head = alias.map_or(before, |(name, _)| name).trim_end();
        let (printed, byline, literal) =
            if let Some(name) = byline::numbered_at_end(head, source.references) {
                (name, name, true)
            } else {
                let Some(authors) = narrative_author_re()
                    .captures(head)
                    .and_then(|c| c.name("authors"))
                else {
                    continue;
                };
                let (byline, literal) =
                    byline::complete(head, authors, &paragraph.text[end..], source.references);
                (authors.as_str(), byline, literal)
            };
        let mut match_abs_start = start - before.len() + head.len() - byline.len();
        let byline = if let Some((_, short)) = alias {
            if !source.references.iter().any(|r| {
                super::organization_at_end(byline, r) == Some(byline)
                    && super::printed_abbreviations(r).is_some_and(|v| v == [short.trim()])
            }) {
                continue;
            }
            paragraph.text[match_abs_start..start].trim_end()
        } else {
            byline
        };
        let mut prior = &paragraph.text[..match_abs_start];
        if part.nested {
            prior = prior
                .trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '，' | ',' | '、'));
        }
        let name = byline::in_context(
            byline,
            prior,
            &paragraph.text[end..],
            source.references,
            citations.iter().rev().filter_map(|c| c.span),
        );
        match_abs_start += byline.len() - name.len();
        let byline = name;
        if byline::date_label(byline, content, &paragraph.text[end..], source.references) {
            continue;
        }
        // 排除编号或单词中的尾缀，如 7420-135X、1X–Jones。中文行文可紧邻作者或用破折号引出。
        let prefix = &paragraph.text[..match_abs_start];
        let embedded = |ch: char| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_');
        if prefix.ends_with(embedded)
            || prefix
                .strip_suffix(NAME_DASHES)
                .is_some_and(|left| left.ends_with(embedded))
        {
            continue;
        }
        let names = narrative_names(byline, literal, source.references);
        if names.authors.is_empty()
            || !names.et_al && byline::field_list(&names.authors, source.references)
        {
            continue;
        }
        if years.len() > 1
            && year_range_label(before)
            && !byline::known(&names.authors, source.references)
        {
            continue;
        }
        // span 起点精确到“作者名”：剥除作者表达式内的前缀行文（中文连接词、
        // 引述语、冠词等），避免高亮扩展到“本文参考/正如/see”等非引文内容。
        let author_start = if literal {
            match_abs_start
        } else {
            match_abs_start + strip_author_prefix_len(byline)
        };
        // 相邻两条叙述式引文的报告保留原文连接词。定位和高亮从实际姓名开始。
        let reported = match printed.strip_suffix(byline) {
            Some("和" | "与" | "及" | "以及") if !part.nested => printed,
            _ => byline,
        };
        for year in years {
            current_id += 1;
            citations.push(Citation {
                citation_id: current_id,
                raw: normalize_text(&format!("{}{}", reported, &paragraph.text[start..end])),
                paragraph: source.shared(),
                kind: "叙述式".to_owned(),
                source_format: CitationFormat::AuthorYear,
                authors: names.authors.clone(),
                alternative_first: byline::alternative_first(printed, &names.authors, prefix),
                initials: names.initials.clone(),
                year: Some(year),
                et_al: names.et_al,
                number: None,
                status: CitationStatus::Unmatched,
                matched_reference_ids: Vec::new(),
                candidate_reference_ids: Vec::new(),
                message: String::new(),
                span: Some((author_start, end)),
                evidence: None,
                format_issue: false,
            });
        }
    }
    // 内嵌和叙述式都可能把题名截作姓名。只移交题名自己的年份，保留同括号的其他引文。
    for report in super::regexes::english_reports(&paragraph.text) {
        let year = report.name("report_year").unwrap().start();
        citations.retain(|c| !c.span.is_some_and(|(a, b)| a <= year && year < b));
    }
    (citations, current_id)
}

/// 只看紧邻单个编号的独立标签，避免把「地图」「列表」「格式」等词尾当成图表编号。
fn is_internal_label(before: &str, content: &str) -> bool {
    static LABEL: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(concat!(
            r"(?:(?:^|[\s，。；：、！？,.;:!?（(])[据由从按]?|[见如和与及或]|根据|依据|代入|参照)",
            r"(?:附?[图表]|公式|式)$",
            r"|(?:^|\W|\p{Han})(?i:fig(?:ure)?|table|eq(?:uation)?)\.?$",
        ))
        .unwrap()
    });
    // 只需容纳最长的 Equation. 和左边界，避免密集编号反复扫描整个段落。
    let before = before.trim_end();
    content.bytes().all(|b| b.is_ascii_digit())
        && LABEL.is_match(preceding_char_window(before, before.len(), 16))
}

pub(super) fn number_cue(before: &str) -> bool {
    ["文献", "参见", "详见", "另见", "引自", "引用"]
        .iter()
        .any(|word| before.ends_with(word))
}

fn publication(before: &str) -> bool {
    ["文献", "文章", "论文", "项研究"]
        .iter()
        .any(|noun| before.ends_with(noun))
}

/// 两个逗号分隔数字在明确的区间语境中不作为引文；普通 `[1,2]` 仍保留。
fn is_numeric_interval(paragraph: &Paragraph, whole: regex::Match<'_>, content: &str) -> bool {
    static CONFIDENCE: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(r"(?i)[0-9０-９]\s*[%％]\s*(?:CI|confidence\s+interval)(?:\s+(?:is|was))?$")
            .unwrap()
    });
    let parts: Vec<_> = content.split([',', '，']).collect();
    if parts.len() != 2 || parts.iter().any(|part| part.trim().parse::<i32>().is_err()) {
        return false;
    }
    let before = paragraph.text[..whole.start()]
        .trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '（' | '('));
    let after = paragraph.text[whole.end()..]
        .trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '）' | ')'));
    // 「两项研究[1,2]之间」在比较文献，单独的「研究」也可能是动词。
    if publication(before) {
        return false;
    }
    let label = value_label(before);
    (year_range_label(before) && parts.iter().all(|p| is_year_only_content(p)))
        || label.ends_with("the range")
        || CONFIDENCE.is_match(label)
        || (before.ends_with('共') && after.starts_with('人'))
        || label.ends_with("区间")
        || label.ends_with("范围")
        || label.ends_with("值域")
        || after.strip_prefix('内').is_some_and(|tail| {
            before.ends_with(['在', '于'])
                || tail
                    .chars()
                    .next()
                    .is_none_or(|c| c == '的' || !c.is_alphanumeric())
        })
        || after.starts_with("之间")
        || (paragraph.story.starts_with("表格")
            && after.is_empty()
            && !before.is_empty()
            && before.chars().all(|ch| ch.is_ascii_alphabetic()))
}

// [8 p. 52] 和 [p. 52, see also 8] 都指向第 8 条。其余文字随原文保留。
fn annotated_number(content: &str) -> Option<&str> {
    static NOTE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)^(?:(?:pp?\.\s*[0-9]+\s*,\s*)?see(?: also| here)?\s+)?",
            r"(?P<number>[1-9][0-9]*)(?:\s+pp?\.\s*[0-9]+(?:\s*[-–—]\s*[0-9]+)?)?$",
        ))
        .unwrap()
    });
    let number = NOTE.captures(content)?.name("number")?.as_str();
    (!is_year_only_content(number)).then_some(number)
}

fn page_only(content: &str) -> bool {
    static PAGE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^pp?\.\s*[0-9]+(?:\s*[-–—]\s*[0-9]+)?$").unwrap());
    PAGE.is_match(content)
}

// [一段说明; see 24] 只取末尾明确引述的单个编号，原文仍保留整组。
fn explanatory_number<'a>(content: &'a str, entries: &[ReferenceEntry]) -> Option<&'a str> {
    static SEE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^see(?: also| here)?\s+([1-9][0-9]*)$").unwrap());
    let (text, tail) = content.split_once(';')?;
    if !text.contains(char::is_alphabetic) || text.contains(char::is_numeric) {
        return None;
    }
    let digits = SEE.captures(tail.trim_start())?.get(1)?.as_str();
    let n = digits.parse::<i32>().ok()?;
    (!is_year_only_content(digits) && entries.iter().any(|r| r.number == Some(n))).then_some(digits)
}

// 即使末段是页码、图号或缺号，也不能把其中的局部上标当成另一条引文。
// 在原文中只取数字段，保留前后独立的上标，例如 see 24 in Smith²。
fn see_number_span(inner: regex::Match<'_>) -> Option<(usize, usize)> {
    static CUE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^see(?: also| here)?(?: (?:pp?|fig(?:ure)?|table|eq(?:uation)?)\.?)?$")
            .unwrap()
    });
    let (_, tail) = inner.as_str().split_once([';', '；', '﹔'])?;
    let first = tail.find(year_digit)?;
    if !CUE.is_match(&normalize_text(&tail[..first])) {
        return None;
    }
    let digits = &tail[first..];
    let rest = digits.trim_start_matches(|c: char| {
        year_digit(c) || c.is_whitespace() || ",，、-－–—".contains(c)
    });
    Some((inner.end() - digits.len(), inner.end() - rest.len()))
}

/// 解析段落中的数字编号制引文（括号内 + 上标），返回（引文列表, 下一引文 ID）。
fn parse_numeric_citations(
    source: &mut CitationSource<'_>,
    start_id: usize,
    delimiter: NumericDelimiter,
) -> (Vec<Citation>, usize) {
    let mut citations = Vec::new();
    let mut current_id = start_id;
    let paragraph = source.paragraph;
    let references = source.references;
    let mut add = |span: (usize, usize), format: CitationFormat, numbers: Vec<i32>| {
        for number in numbers {
            current_id += 1;
            citations.push(Citation {
                citation_id: current_id,
                raw: paragraph.text[span.0..span.1].to_owned(),
                paragraph: source.shared(),
                kind: format.label().to_owned(),
                source_format: format,
                authors: Vec::new(),
                initials: Vec::new(),
                alternative_first: None,
                year: None,
                et_al: false,
                number: Some(number),
                status: CitationStatus::Unmatched,
                matched_reference_ids: Vec::new(),
                candidate_reference_ids: Vec::new(),
                message: String::new(),
                span: Some(span),
                evidence: None,
                format_issue: false,
            });
        }
    };
    // [12] 的末位即使单独设成上标，仍属于整个编号。仅上标模式也需先看外框。
    let raised = if delimiter.allows_superscript() {
        paragraph.superscript_spans.as_slice()
    } else {
        &[]
    };
    let mut inside_number = vec![false; raised.len()];
    let scan = if raised.is_empty() {
        delimiter
    } else {
        NumericDelimiter::Both
    };
    for (pattern, format) in numeric_pattern_specs(scan) {
        for captures in pattern.captures_iter(&paragraph.text) {
            let inner = captures.name("content").unwrap();
            let whole = captures.get(0).unwrap();
            let before = paragraph.text[..whole.start()].trim_end();
            let mut content = normalize_text(inner.as_str());
            // 顿号也列举选项。只在明确引述的方括号内展开，原文和替换校验沿用原规则。
            let enumerated = format == CitationFormat::NumericBracket
                && content.contains('、')
                && (number_cue(before) || publication(before));
            if enumerated {
                content = content.replace('、', ",");
            }
            let (numbers, label) = if format == CitationFormat::NumericBracket {
                let item = explanatory_number(&content, references).unwrap_or(&content);
                let number = if item.chars().any(char::is_alphabetic) {
                    annotated_number(item).unwrap_or(item)
                } else {
                    item
                };
                (expand_numbers(number, references), item)
            } else {
                (expand_numeric_content(&content), content.as_str())
            };
            let excluded = (!raised.is_empty() && page_only(&content))
                || is_document_number(&paragraph.text, inner.range())
                || (format == CitationFormat::NumericParen && is_year_only_content(&content))
                || is_internal_label(before, label)
                || (format == CitationFormat::NumericBracket
                    && !enumerated
                    && is_numeric_interval(paragraph, whole, &content));
            let note_span = if !raised.is_empty() && format == CitationFormat::NumericBracket {
                see_number_span(inner)
            } else {
                None
            };
            if !raised.is_empty()
                && (note_span.is_some()
                    || numbers.is_ok()
                    || excluded
                    || content
                        .chars()
                        .all(|c| c.is_ascii_digit() || c.is_whitespace() || "、,;-–—".contains(c)))
            {
                let (start, end) = note_span.unwrap_or((inner.start(), inner.end()));
                let first = raised.partition_point(|&(a, _)| a < start);
                for (i, &(a, b)) in raised.iter().enumerate().skip(first) {
                    if b > end {
                        break;
                    }
                    // 仅上标模式允许整组数字都为上标，仍须排除图号、年份和区间。
                    inside_number[i] = excluded
                        || delimiter != NumericDelimiter::Superscript
                        || inner.as_str().trim() != paragraph.text[a..b].trim();
                }
            }
            if excluded || delimiter == NumericDelimiter::Superscript {
                continue;
            }
            let Ok(numbers) = numbers else { continue };
            add((whole.start(), whole.end()), format, numbers);
        }
    }
    for (&span, inside) in raised.iter().zip(inside_number) {
        if !inside {
            let chunk = &paragraph.text[span.0..span.1];
            if let Ok(numbers) = expand_numeric_content(&normalize_text(chunk)) {
                add(span, CitationFormat::NumericSuperscript, numbers);
            }
        }
    }
    (citations, current_id)
}

fn is_year_only_content(content: &str) -> bool {
    let normalized = normalize_text(content);
    let years = year_matches(&normalized);
    years.len() == 1 && years[0].start() == 0 && years[0].end() == normalized.len()
}

/// 解析全部正文段落的引文。
pub(crate) fn parse_citations<'a>(
    paragraphs: impl IntoIterator<Item = &'a Paragraph>,
    references: &[ReferenceEntry],
    style: CitationStyle,
    delimiter: NumericDelimiter,
    csl_delimiter: Option<NumericDelimiter>,
) -> Vec<Citation> {
    let mut output = Vec::new();
    let mut current_id = 0;
    for paragraph in paragraphs {
        if crate::text::is_blank(&paragraph.text) {
            continue;
        }
        let mut source = CitationSource::new(paragraph, references);
        match style {
            CitationStyle::Auto => {
                let (mut author_year, next_id) =
                    parse_author_year_citations(&mut source, current_id);
                let (mut numeric, next_id) =
                    parse_numeric_citations(&mut source, next_id, NumericDelimiter::Bracket);
                current_id = next_id;
                output.append(&mut author_year);
                if let Some(extra) = csl_delimiter {
                    let (mut other, next) = parse_numeric_citations(&mut source, current_id, extra);
                    current_id = next;
                    other.retain(|item| {
                        !numeric.iter().any(|n| {
                        matches!((item.span,n.span),(Some((a,b)),Some((l,r))) if a>=l && b<=r)
                    })
                    });
                    output.append(&mut other);
                }
                output.append(&mut numeric);
            }
            CitationStyle::AuthorYear => {
                let (mut citations, next_id) = parse_author_year_citations(&mut source, current_id);
                current_id = next_id;
                output.append(&mut citations);
            }
            CitationStyle::Numeric => {
                let (mut citations, next_id) =
                    parse_numeric_citations(&mut source, current_id, delimiter);
                current_id = next_id;
                output.append(&mut citations);
            }
        }
    }
    order_citations(&mut output);
    output
}

pub(super) fn order_citations(output: &mut [Citation]) {
    output.sort_by_key(|citation| {
        citation
            .span
            .map(|(start, end)| (citation.paragraph.block_index, start, end))
            .unwrap_or((usize::MAX, usize::MAX, usize::MAX))
    });
    for (index, citation) in output.iter_mut().enumerate() {
        citation.citation_id = index + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Paragraph;

    fn test_paragraph(text: &str) -> Paragraph {
        Paragraph {
            text: text.to_owned(),
            story: "正文".to_owned(),
            location: "正文段落 1".to_owned(),
            block_index: 1,
            root_order: Some(0),
            is_top_level: true,
            style_id: None,
            outline_level: None,
            auto_number: None,
            paragraph_id: String::new(),
            note_type: None,
            superscript_spans: Vec::new(),
            table_cell: None,
            field_codes: Vec::new(),
            section: String::new(),
        }
    }

    /// 文章编号 `7420-135X（2024）` 的尾缀 X 不应被当作叙述式引文作者。
    #[test]
    fn article_number_x_is_not_a_narrative_citation() {
        let paragraph =
            test_paragraph("[中图分类号] T421 [文献标识码] A [文章编号] 7420-135X（2024）");
        let (citations, _) =
            parse_author_year_citations(&mut CitationSource::new(&paragraph, &[]), 0);
        assert!(
            citations.is_empty(),
            "文章编号不应被解析为引文：{citations:?}"
        );
    }

    /// 英文作者名前直接是汉字（`当属Fox and Reed`）时必须保留；只拦 ASCII
    /// 编号尾缀（`480X`），汉字不属于 ASCII 字母数字。
    #[test]
    fn english_author_after_hanzi_is_kept() {
        let paragraph =
            test_paragraph("另一组实验中最详细的当属Fox and Reed（1997）对北岸潮汐的记录。");
        let (citations, _) =
            parse_author_year_citations(&mut CitationSource::new(&paragraph, &[]), 0);
        assert_eq!(citations.len(), 1, "应解析出一条叙述式引文：{citations:?}");
        assert_eq!(citations[0].authors, vec!["fox", "reed"]);
        assert_eq!(citations[0].year.as_deref(), Some("1997"));
    }

    /// 中文行文连接词（本文参考/我们参考/这与）在叙述式引文中与作者无标点
    /// 隔断，会被吞入作者表达式；解析作者前必须剥离，否则连接词并入作者键
    /// （回归：连接词用例 `本文参考李瑶和张远明（2019）` 等 3 处误报缺失）。
    #[test]
    fn chinese_connectors_are_stripped_from_author_expression() {
        assert_eq!(
            parse_author_expression("本文参考李瑶和张远明").0,
            vec!["李瑶", "张远明"]
        );
        assert_eq!(parse_author_expression("这与韩乐等").0, vec!["韩乐"]);
        assert_eq!(parse_author_expression("我们参考许泽等").0, vec!["许泽"]);
        assert_eq!(parse_author_expression("正如刘宇等").0, vec!["刘宇"]);
        assert_eq!(parse_author_expression("有鉴于此梁熙").0, vec!["梁熙"]);
        // 连续多个连接词（如"而本文参考"）也应一次剥净。
        assert_eq!(
            parse_author_expression("而本文参考Smith and Jones").0,
            vec!["smith", "jones"]
        );
    }

    /// 完整叙述式路径：`本文参考李瑶和张远明（2019）的做法` 应解析出
    /// 干净的作者键并成功匹配（连接词用例回归）。raw 保留原始行文（含
    /// 连接词）供界面展示，作者列表必须是剥离后的结果。
    #[test]
    fn narrative_citation_with_chinese_connector_parses_clean_authors() {
        let paragraph = test_paragraph("本文参考李瑶和张远明（2019）的方法设置观测点。");
        let (citations, _) =
            parse_author_year_citations(&mut CitationSource::new(&paragraph, &[]), 0);
        assert_eq!(citations.len(), 1, "应解析出一条叙述式引文：{citations:?}");
        assert_eq!(citations[0].authors, vec!["李瑶", "张远明"]);
        assert_eq!(citations[0].year.as_deref(), Some("2019"));
        assert!(citations[0].raw.contains("2019"));
    }

    /// 引用出处类引述词（如/见/参见/根据/据/引自…）在括号式与叙述式中都必须剥离。
    /// 回归：引述词用例 `（如Northman和Mills，2008）` 等 7 处把「如」并入首位
    /// 作者键（`如northman`），导致引文误报「缺失条目」且对应条目误报「未被引用」。
    #[test]
    fn quotation_lead_ins_are_stripped_from_author_expression() {
        // 括号式：作者串来自年份之前的分号片段，引述词与作者同样没有标点隔断。
        assert_eq!(
            parse_author_expression("如北岸湖泊研究中心星岛观测站课题组").0,
            vec!["北岸湖泊研究中心星岛观测站课题组"]
        );
        assert_eq!(
            parse_author_expression("如余青禾和罗南辰").0,
            vec!["余青禾", "罗南辰"]
        );
        assert_eq!(
            parse_author_expression("如Northman和Mills").0,
            vec!["northman", "mills"]
        );
        // 叙述式：`如Smith（2020）` 中引述词直接接英文作者。
        assert_eq!(parse_author_expression("如Smith").0, vec!["smith"]);
        // 中文前缀原先因 `\s+` 永不生效，现在应能剥离。
        assert_eq!(parse_author_expression("参见张三").0, vec!["张三"]);
        assert_eq!(
            parse_author_expression("根据李四和王五").0,
            vec!["李四", "王五"]
        );
        // 连续引述词一次剥净（`由此可见` 不在词表内，不得剥离）。
        assert_eq!(
            parse_author_expression("本文参考我们参考许泽等").0,
            vec!["许泽"]
        );
        assert_eq!(
            parse_author_expression("由此可见张三").0,
            vec!["由此可见张三"]
        );
    }

    /// 单字引述词必须加守卫：剥离后剩余部分仍须是作者材料（≥2 汉字或拉丁字母），
    /// 否则会把行文年份剥成残片（`如2020年` → `份`），或把罕见姓氏连名一起剥掉。
    /// 上例作者键里的「年」来自 `normalize_surname` 只保留汉字/字母，年份数字被丢弃；
    /// 关键是不得把「如」剥掉后冒充成作者「份」。
    #[test]
    fn single_character_lead_ins_do_not_over_strip() {
        assert_eq!(parse_author_expression("如2020年").0, vec!["如年"]);
        assert_eq!(parse_author_expression("见军").0, vec!["见军"]);
        assert_eq!(parse_author_expression("据伟").0, vec!["据伟"]);
    }

    /// 中文作者用半角/全角逗号分隔时必须拆开。回归：引述词用例
    /// `（如林文远,周晴,2014；…）` 因逗号不参与分隔而粘连成作者键 `林文远周晴`，
    /// 使该引文误报「缺失条目」、两条参考文献误报「未被引用」。
    #[test]
    fn comma_separated_chinese_authors_are_split() {
        assert_eq!(
            parse_author_expression("林文远,周晴").0,
            vec!["林文远", "周晴"]
        );
        // 全角逗号由 normalize_text 的 NFKC 归一化为半角。
        assert_eq!(
            parse_author_expression("余青禾，罗南辰").0,
            vec!["余青禾", "罗南辰"]
        );
        assert_eq!(
            parse_author_expression("如林文远,周晴").0,
            vec!["林文远", "周晴"]
        );
    }

    /// 逗号切分必须保守：英文「姓, 首字母」写法不能按逗号拆，否则 `Chen` 之后
    /// 会出现 `J.` 这类残片，第二作者比对随即失效；只有年份在后段的写法也不能切。
    #[test]
    fn comma_splitting_does_not_touch_english_or_year_only_segments() {
        assert_eq!(parse_author_expression("Chen, J.").0, vec!["chenj"]);
        assert_eq!(
            parse_author_expression("Chen and Roth").0,
            vec!["chen", "roth"]
        );
        assert_eq!(parse_author_expression("张三, 2020").0, vec!["张三"]);
    }

    #[test]
    fn narrative_after_a_reference_cue_starts_at_the_author() {
        let p = test_paragraph("参照许楠（2018）第3期的说明，参照周林和陆涛（2021）的估算。");
        let (citations, _) = parse_author_year_citations(&mut CitationSource::new(&p, &[]), 0);
        assert_eq!(citations.len(), 2);
        assert_eq!(citations[0].authors, ["许楠"]);
        assert_eq!(citations[1].authors, ["周林", "陆涛"]);
        for (c, expected) in citations.iter().zip(["许楠（2018）", "周林和陆涛（2021）"])
        {
            let (start, end) = c.span.unwrap();
            assert_eq!(&p.text[start..end], expected);
        }
    }

    /// 叙述式引述词后的高亮起点必须落在作者名上，不能把「如」涂进高亮区间。
    #[test]
    fn narrative_lead_in_is_excluded_from_span() {
        let paragraph = test_paragraph("如余青禾和罗南辰（2012）的研究发现该效应显著。");
        let (citations, _) =
            parse_author_year_citations(&mut CitationSource::new(&paragraph, &[]), 0);
        assert_eq!(citations.len(), 1, "应解析出一条叙述式引文：{citations:?}");
        assert_eq!(citations[0].authors, vec!["余青禾", "罗南辰"]);
        assert_eq!(citations[0].year.as_deref(), Some("2012"));
        let (start, end) = citations[0].span.expect("应记录 span");
        assert_eq!(&paragraph.text[start..end], "余青禾和罗南辰（2012）");
    }

    /// 全角分号分隔（`；` 占 3 字节）不应破坏 span 的字符边界。
    /// 回归：曾按“片段长度 + 1 字节”估算偏移，全角分号后 span 落在多字节
    /// 字符中间，高亮切分时 panic（end byte index not a char boundary）。
    #[test]
    fn citation_spans_respect_char_boundaries_with_fullwidth_semicolons() {
        let paragraph = test_paragraph("（张三，2020；李四，2019）的结论。");
        let (citations, _) =
            parse_author_year_citations(&mut CitationSource::new(&paragraph, &[]), 0);
        assert_eq!(citations.len(), 2);
        for citation in &citations {
            let (start, end) = citation.span.expect("应记录 span");
            assert!(
                paragraph.text.is_char_boundary(start) && paragraph.text.is_char_boundary(end),
                "span [{start}, {end}) 必须落在字符边界"
            );
            assert!(start < end);
        }
        let (start0, end0) = citations[0].span.unwrap();
        let (start1, end1) = citations[1].span.unwrap();
        assert_eq!(&paragraph.text[start0..end0], "张三，2020");
        assert_eq!(&paragraph.text[start1..end1], "李四，2019");
    }

    #[test]
    fn mixed_citations_share_only_their_source_paragraph() {
        let mut first = test_paragraph("（林远，2020）[1, 2] 和 3");
        let end = first.text.len();
        first.superscript_spans.push((end - 1, end));
        let mut second = first.clone();
        second.block_index = 2;
        second.root_order = Some(1);
        second.location = "正文段落 2".to_owned();

        let citations = parse_citations(
            [&first, &second],
            &[],
            CitationStyle::Auto,
            NumericDelimiter::Bracket,
            Some(NumericDelimiter::Superscript),
        );
        assert_eq!(citations.len(), 8);
        for (index, group) in citations.chunks_exact(4).enumerate() {
            assert_eq!(group[0].format(), CitationFormat::AuthorYear);
            assert_eq!(group[1].number, Some(1));
            assert_eq!(group[2].number, Some(2));
            assert_eq!(group[1].span, group[2].span);
            assert_eq!(group[3].format(), CitationFormat::NumericSuperscript);
            assert_eq!(group[3].span, Some((end - 1, end)));
            let source: &Paragraph = &group[0].paragraph;
            assert_eq!(source.block_index, index + 1);
            for (i, citation) in group.iter().enumerate() {
                assert_eq!(citation.citation_id, index * 4 + i + 1);
                let location: &Paragraph = &citation.paragraph;
                assert!(std::ptr::eq(source, location));
            }
        }
    }

    #[test]
    fn auto_parses_author_year_and_bracket_numbers_only() {
        let mut paragraph = test_paragraph("（张三，2020）[1]（2）3（2021）");
        paragraph.superscript_spans = vec![(29, 30)];
        let citations = parse_citations(
            &[paragraph],
            &[],
            CitationStyle::Auto,
            NumericDelimiter::Both,
            None,
        );
        assert_eq!(citations.len(), 2);
        assert_eq!(citations[0].format(), CitationFormat::AuthorYear);
        assert_eq!(citations[1].format(), CitationFormat::NumericBracket);
    }
}
