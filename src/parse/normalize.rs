//! 文本归一化与年份/作者键的基础工具。

use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

use super::regexes::{heading_prefix_re, trailing_et_al_re, year_re};

pub(super) use crate::text::normalize_text;

/// 归一化标题：去除“第X章/数字编号”前缀、统一小写、仅保留字母数字。
pub(crate) fn normalize_heading(value: &str) -> String {
    let mut value = normalize_text(value).to_lowercase();
    value = heading_prefix_re().replace(&value, "").into_owned();
    value
        .chars()
        .filter(|character| character.is_alphanumeric())
        .collect()
}

/// 归一化姓氏：去掉 et al./等、去重音符号、小写、仅保留字母。
pub(crate) fn normalize_surname(value: &str) -> String {
    let without_et_al = trailing_et_al_re().replace(value, "");
    without_et_al
        .nfkd()
        .filter(|character| !is_combining_mark(*character))
        .flat_map(char::to_lowercase)
        .filter(|character| character.is_alphabetic())
        .collect()
}

/// 归一化参考文献作者：先剥除条目开头的 `and` / `&` 连接词。
pub(crate) fn normalize_reference_author(value: &str) -> String {
    normalize_surname(&super::regexes::leading_author_connector_re().replace(value.trim(), ""))
}

pub(crate) fn is_han(character: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&character)
}

/// “陈和平和周宁”只有第二个“和”连接姓名。正文和文末从上一个分隔符后重新计字。
pub(super) fn separate_authors(text: &str) -> String {
    fn joins(left: &str, right: &str) -> bool {
        let other_letter = |c: char| c.is_alphabetic() && !is_han(c);
        left.ends_with(other_letter)
            || right.starts_with(other_letter)
            || (left.chars().rev().take(2).filter(|&c| is_han(c)).count() == 2
                && right.chars().take(2).filter(|&c| is_han(c)).count() == 2)
    }
    let mut result = String::with_capacity(text.len());
    let mut start = 0;
    for (i, word) in text.match_indices(['和', '与', '、', '&']) {
        let left = &text[start..i];
        let end = i + word.len();
        if matches!(word, "和" | "与") && !joins(left.trim_end(), text[end..].trim_start()) {
            continue;
        }
        result.push_str(left);
        result.push('|');
        start = end;
    }
    result.push_str(&text[start..]);
    result
}

pub(super) fn year_digit(ch: char) -> bool {
    ch.is_ascii_digit() || ('０'..='９').contains(&ch)
}

pub(super) fn year_key(raw: &str) -> String {
    raw.nfkc().map(|ch| ch.to_ascii_lowercase()).collect()
}

/// 返回不嵌在更长数字中的年份。不能使用 `\b`，否则年份紧挨中文时会漏掉。
pub(crate) fn year_matches(value: &str) -> Vec<regex::Match<'_>> {
    year_re()
        .find_iter(value)
        .filter(|matched| {
            !value[..matched.start()].ends_with(year_digit)
                && !value[matched.end()..].starts_with(year_digit)
        })
        .collect()
}

pub(crate) fn first_year(value: &str) -> Option<regex::Match<'_>> {
    year_matches(value).into_iter().next()
}

/// 去掉年份的字母后缀（2024a → 2024），用于跨后缀比较。
pub(crate) fn base_year(year: &str) -> String {
    year.trim_end_matches(|character: char| character.is_ascii_alphabetic())
        .to_owned()
}
