//! 以原稿能证实的字段核对整条建议。每段文字只归属一个字段。
use crate::parse::{bibliography_label, expand_numeric_content, first_year};
use crate::text::normalize_text;
use crate::{BibliographicRecord, ReferenceEntry, ReferenceKind};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

fn numbers(text: &str) -> Result<Vec<i32>, String> {
    // 分组编号 [1][2] 与 [12] 含义不同。
    static GROUPS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\]\s*\[|\)\s*\(").unwrap());
    let normalized = GROUPS
        .replace_all(&normalize_text(text), ",")
        .replace(['[', ']', '(', ')'], " ");
    let mut values = expand_numeric_content(&normalized)?;
    values.sort_unstable();
    Ok(values)
}

fn name_key(text: &str) -> String {
    static JOIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\band\b").unwrap());
    JOIN.replace_all(text, "")
        .chars()
        .filter(|c| !c.is_whitespace() && !",，.．。;；、&:：（(《“\"".contains(*c))
        .collect::<String>()
        .to_lowercase()
}

fn cited_names(prefix: &str) -> (&str, &str) {
    let names = prefix.trim_end_matches(|c: char| c.is_whitespace() || ",，:：（(".contains(c));
    match names
        .rsplit_once(" and ")
        .or_else(|| names.rsplit_once(['、', '和', '与', ',', '，', '&']))
    {
        Some((first, last)) => (first.trim_end(), last.trim_start()),
        None => (names, ""),
    }
}

pub(super) fn citation(original: &str, proposed: &str, numeric: bool) -> Result<(), String> {
    if numeric {
        if numbers(original)? != numbers(proposed)? {
            return Err("建议会改变引文编号，请核对。".into());
        }
    } else {
        let split = |text: &str| first_year(text).map(|y| y.start());
        let (Some(a), Some(b)) = (split(original), split(proposed)) else {
            return Err("无法确认引文年份。".into());
        };
        if cited_names(&original[..a]) != cited_names(&proposed[..b])
            || original[a..] != proposed[b..]
        {
            return Err("建议会改变作者、年份或附加文字，请核对。".into());
        }
    }
    Ok(())
}

fn byline(text: &str, authors: &[Value], changes: &mut Vec<String>) -> Result<(), String> {
    if authors[0]["literal"].is_string() {
        let names = text
            .split([',', '、', '和', '与', ';'])
            .map(name_key)
            .filter(|s| !s.is_empty());
        if !names.eq(authors
            .iter()
            .map(|name| name_key(name["literal"].as_str().unwrap())))
        {
            return Err("建议中的作者或署名顺序有变化。".into());
        }
        return Ok(());
    }
    let key = name_key(text);
    let mut rest = key.as_str();
    for name in authors {
        let family = name_key(name["family"].as_str().unwrap());
        let given = name["given"].as_str().unwrap();
        let full = name_key(given);
        let initials = given
            .split([' ', '-', '.'])
            .filter_map(|word| word.chars().next())
            .collect::<String>()
            .to_lowercase();
        let consume = |g: &str| {
            rest.strip_prefix(&family)
                .and_then(|s| s.strip_prefix(g))
                .or_else(|| rest.strip_prefix(g).and_then(|s| s.strip_prefix(&family)))
        };
        if let Some(tail) = consume(&full) {
            rest = tail;
        } else if let Some(tail) = consume(&initials) {
            check_abbreviation(given, name["family"].as_str().unwrap())?;
            changes.push(format!("名字缩写 {given} → {}", initials.to_uppercase()));
            rest = tail;
        } else {
            return Err("建议中的作者、姓名或署名顺序有变化。".into());
        }
    }
    if !rest.is_empty() {
        return Err("署名中还有未能核实的内容。".into());
    }
    Ok(())
}

fn check_abbreviation(given: &str, family: &str) -> Result<(), String> {
    static ORGANIZATION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:universit\p{L}*|institute|foundation|college|bank|organi[zs]ation|committee)\b").unwrap()
    });
    if ORGANIZATION.is_match(given) || ORGANIZATION.is_match(family) {
        return Err(format!(
            "署名「{given} {family}」可能是机构，请先核对再缩写。"
        ));
    }
    static JOINED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{Ll}\p{Lu}+$").unwrap());
    if JOINED.is_match(given) {
        return Err(format!(
            "署名「{given}」可能含有紧连的首字母，请先核对姓名。"
        ));
    }
    if given.chars().all(|c| c.is_ascii_uppercase()) {
        return Err(format!("署名「{given}」可能已是首字母缩写，请核对姓名。"));
    }
    Ok(())
}

fn normalized(text: &str) -> String {
    normalize_text(text).replace(['–', '—', '−'], "-")
}

const QUOTES: [(char, char); 5] = [('‘', '’'), ('“', '”'), ('"', '"'), ('《', '》'), ('«', '»')];

fn journal_marker(s: &str) -> bool {
    let s = s.trim_start();
    s.starts_with("[J]") || s.starts_with("[J/OL]")
}

// 缺少明确题名标记时，句点可能把缩写刊名的前半截留在题名里。
fn uncertain_title_end(title: &str, journal: &str, raw: &str) -> bool {
    let Some((left, right)) = raw.split_once(title) else {
        return false;
    };
    let marked = QUOTES
        .iter()
        .any(|&(l, r)| left.ends_with(l) && right.starts_with(r))
        || journal_marker(right);
    if marked {
        return false;
    }
    // 省去题名的 “Appl. Opt., 32, 4051” 中，不能把刊名的首个缩写当成题名。
    static SHORT_WORD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\p{Lu}\p{Ll}{0,3}$").unwrap());
    if SHORT_WORD.is_match(title) && SHORT_WORD.is_match(journal) && right.starts_with(". ") {
        return true;
    }
    // 短词前的逗号、长词后的连续缩写都可能使刊名多出或少掉一段。
    static COMMA: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r",\s+\p{Lu}\p{Ll}{1,3}$").unwrap());
    static PREFIX: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\p{L}{5,}\.\s+\p{L}+\.\s").unwrap());
    if PREFIX.is_match(journal)
        || (COMMA.is_match(title)
            && right.starts_with(". ")
            && (journal.chars().all(char::is_alphabetic) || journal.contains(". ")))
    {
        return true;
    }
    static ABBREV: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^(?:[a-z]|(?:\p{L}+-)?(?:[a-z]\.)+[a-z]|no|vs|pp|mr|dr|vol|st|et|al|jr|sr|inc|spp?|fig|eq)$",
        )
        .unwrap()
    });
    title.match_indices(". ").any(|(i, _)| {
        title[..i]
            .split_whitespace()
            .next_back()
            .is_some_and(|stem| {
                !ABBREV.is_match(stem)
                    && (stem.chars().any(char::is_alphabetic) || stem.ends_with(')'))
            })
    })
}

// 即使逐字都在，题名、刊名或卷号切错也会使期刊排版把文字移入另一个字段。
fn journal_boundaries(
    title: &str,
    journal: &str,
    volume: Option<&str>,
    raw: &str,
) -> Result<(), String> {
    let outside_quotes = QUOTES.iter().any(|&(open, close)| {
        title
            .strip_prefix(open)
            .and_then(|s| s.rsplit_once(close))
            .is_some_and(|(_, tail)| tail.chars().any(char::is_alphanumeric))
    });
    let marked = raw
        .split_once(title)
        .is_some_and(|(_, right)| journal_marker(right));
    if (outside_quotes && !marked)
        || title.matches('“').count() != title.matches('”').count()
        || title.matches('《').count() != title.matches('》').count()
        || !title.matches('"').count().is_multiple_of(2)
    {
        return Err("题名的引号或书名号分界不明，请核对题名与刊名。".into());
    }
    if title.matches('(').count() != title.matches(')').count() {
        return Err("题名的括号不成对，请核对出版日期和题名的分界。".into());
    }
    // 题名开头仍是作者后缀或姓氏与紧连的首字母，如 Turner AB, Lee D. …
    static BYLINE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?x)^(
            (?:Jr|Sr)\.[\s,;] |
            (?:[A-Z]\.)+[;,] | [A-Z]\.[A-Z]\s+(?:and\b|&) |
            [A-Z][a-z]\.\s+[A-Z]\.\s+\p{L}+$ |
            (?:and|y|e|&)\s+[A-Z]\.\s+\p{Lu} |
            (?:(?:\p{Lu}[\p{L}\p{M}’'\p{Pd}]*|de|da|do|van|von|la|del|d[’']\p{L}+|Jr\.|Sr\.)\s+){1,5}
                [A-Z](?:\s?[A-Z]){0,3}[.,][\s,;] |
            [\p{L}’'–\s-]+(?:[,;]|\sand|\s&)\s+\p{Lu}[\p{L}’'-]+,?\s+[A-Z]{1,3}\. |
            \p{Pd},\s+\p{Lu}
        )",
        )
        .unwrap()
    });
    if BYLINE.is_match(title) {
        return Err("题名开头可能包含署名，请核对作者和题名的分界。".into());
    }
    static PLACEHOLDER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^(?:no\s+title[^\p{Latin}]*|无标题|题名不详)$").unwrap());
    if PLACEHOLDER.is_match(title) || journal.ends_with(['…', '⋯']) || journal.ends_with("...")
    {
        return Err("题名或刊名可能缺失或被截断，请先补全原文。".into());
    }
    if title.ends_with("[Chapter]") {
        return Err("题名标注为书中章节，请核对文献类型。".into());
    }
    if title
        .strip_prefix(journal)
        .is_some_and(|tail| tail.trim_start().to_ascii_lowercase().starts_with("vol."))
    {
        return Err("题名开头重复了刊名和卷号，请核对原文。".into());
    }
    // 如 U.S. Markets. Journal … 或 A. Miller. Journal …。
    let initial = title
        .rsplit([' ', '.'])
        .next()
        .is_some_and(|s| s.len() == 1 && s.starts_with(|c: char| c.is_ascii_uppercase()));
    if initial && journal.contains(". ") {
        return Err(format!("题名可能在缩写处截断，请核对刊名「{journal}」。"));
    }
    if journal.contains(". Journal of ") || journal.contains(". The Journal of ") {
        return Err(format!("刊名「{journal}」开头可能含有题名文字，请核对。"));
    }
    // 会议、报纸的日期可能被拆成刊名末尾的月份、卷号和页码。
    static DATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)\b(jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|jun(?:e)?|jul(?:y)?|",
            r"aug(?:ust)?|sep(?:t(?:ember)?)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)\.?\s+",
            r"(0?[1-9]|[12]\d|3[01])(?:st|nd|rd|th)?,?\s+(?:18|19|20)\d{2}\b"
        ))
        .unwrap()
    });
    if DATE.captures_iter(raw).any(|date| {
        volume == Some(&date[2])
            && raw[..date.get(1).unwrap().end()].ends_with(journal.trim_end_matches('.'))
    }) {
        return Err("出版日期可能被误作卷号和页码，请先核对文献类型。".into());
    }
    static ACCESS_DATE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(?:retrieved|accessed)(?:\s+on)?\s+\d{1,2}$").unwrap());
    if ACCESS_DATE.is_match(journal) {
        return Err("检索日期可能被误作卷号和页码，请先核对原文。".into());
    }
    static VOLUME_OR_SUPPLEMENT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)[,.]\s*(?:(?:\d+\s*,?\s*)?sup?pl(?:ement)?\b|(?:vol|v)\.?\s*\d+)").unwrap()
    });
    static MISPLACED_VOLUME: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?:,\s*[IVXLCDM]+|\s+\d+)$").unwrap());
    if VOLUME_OR_SUPPLEMENT.is_match(journal)
        || (volume.is_none() && MISPLACED_VOLUME.is_match(journal))
    {
        return Err(format!(
            "刊名「{journal}」中可能包含卷号或增刊信息，请核对卷期。"
        ));
    }
    if uncertain_title_end(title, journal, raw) {
        return Err(format!(
            "题名和刊名「{journal}」之间有多处分隔，请先核对分界。"
        ));
    }
    // “Journal 20,72” 中 20 可能是卷、72 是期。刊名自带的数字和明确的系列号应保留。
    static SERIES: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(?:série|series|ser\.)\s+\d+$").unwrap());
    if journal.ends_with(|c: char| c.is_ascii_digit())
        && volume.is_some_and(|v| {
            raw.contains(&format!("{journal}.{v}"))
                || (MISPLACED_VOLUME.is_match(journal)
                    && !SERIES.is_match(journal)
                    && raw.split_once(journal).is_some_and(|(_, rest)| {
                        rest.trim_start()
                            .strip_prefix([',', '，', '.', '．'])
                            .is_some_and(|tail| tail.trim_start().starts_with(v))
                    }))
        })
    {
        return Err(format!(
            "刊名「{journal}」末尾的数字可能是卷号，请核对卷期。"
        ));
    }
    if let Some(v) = volume.filter(|v| first_year(v).is_some()) {
        return Err(format!("卷号「{v}」也可能是年份，请核对出版年和卷期。"));
    }
    Ok(())
}

struct Fields {
    text: String,
    positions: Vec<(usize, &'static str)>,
}

impl Fields {
    fn new(
        text: &str,
        other: &str,
        record: &BibliographicRecord,
    ) -> Result<(String, Self), String> {
        let text = &text[bibliography_label(text).map_or(0, str::len)..];
        // 仅在比对时把完整的 DOI 标签与解析网址还原为编号，保留相邻备注。
        let text = if let Some(doi) = crate::parse::doi::printed_token(text) {
            if let Some(url) = doi.link.filter(|url| url.contains(['%', '?', '#'])) {
                let paired = crate::parse::doi::printed_token(other);
                if paired.and_then(|d| d.link) != Some(url) {
                    return Err("DOI 链接含转义、参数或锚点，须保留完整网址。".into());
                }
            }
            let mut plain = text.to_owned();
            plain.replace_range(doi.span, &doi.id);
            normalized(&plain)
        } else {
            normalized(text)
        };
        // ASCII 大小写转换不改变原文字节位置。
        let lower = text.to_ascii_lowercase();
        let boundary = [&record.title, &record.year]
            .into_iter()
            .flatten()
            .filter_map(|s| lower.find(&normalized(s).to_ascii_lowercase()))
            .min()
            .ok_or("无法定位署名与出版信息。")?;
        let (names, fields) = text.split_at(boundary);
        Ok((
            names.to_owned(),
            Self {
                text: fields.to_owned(),
                positions: Vec::new(),
            },
        ))
    }

    // 按原位置遮去已核实的字段，避免把题名、页码或 DOI 里的数字用作卷期。
    fn take(&mut self, label: &'static str, value: &str) -> Option<String> {
        let value = normalized(value);
        let lower = self.text.to_ascii_lowercase();
        let (start, _) = lower
            .match_indices(&value.to_ascii_lowercase())
            .find(|&(start, _)| {
                let left = &lower[..start];
                let right = &lower[start + value.len()..];
                !(value.starts_with(|c: char| c.is_ascii_digit())
                    && left.ends_with(|c: char| c.is_ascii_digit())
                    || value.ends_with(|c: char| c.is_ascii_digit())
                        && right.starts_with(|c: char| c.is_ascii_digit())
                    || label == "卷号"
                        && (right.trim_start().starts_with('期') || left.trim_end().ends_with('('))
                    || label == "期号" && right.trim_start().starts_with('卷'))
            })?;
        let end = start + value.len();
        let actual = self.text[start..end].to_owned();
        self.positions.push((start, label));
        let (prefixes, suffix): (&[&str], &str) = match label {
            "年份" => (&[], "年"),
            "页码" => (&["第", "pp.", "p."], "页"),
            "卷号" => (&["第", "vol.", "vol"], "卷"),
            "期号" => (&["第", "no.", "no"], "期"),
            _ => (&[], ""),
        };
        let left = lower[..start].trim_end();
        let right = lower[end..].trim_start();
        let from = prefixes
            .iter()
            .find_map(|p| left.strip_suffix(p))
            .map_or(start, str::len);
        let to = right
            .strip_prefix(suffix)
            .map_or(end, |rest| lower.len() - rest.len());
        let range = from..to;
        self.text
            .replace_range(range.clone(), &" ".repeat(range.len()));
        Some(actual)
    }

    fn order(mut self, side: &str) -> Result<Vec<&'static str>, String> {
        let extra = self
            .text
            .trim_matches(|c: char| c.is_whitespace() || ".,;:。、《》“”‘’\"()[]".contains(c));
        if !extra.is_empty() {
            return Err(format!(
                "{side}含未核实的文字「{}」，请核对备注及条目边界。",
                extra.chars().take(48).collect::<String>()
            ));
        }
        self.positions.sort_unstable();
        Ok(self.positions.into_iter().map(|(_, label)| label).collect())
    }
}

// 备注可能已经被并入题名或刊名，逐字段比对时仍会原样通过。
fn field_annotations(label: &str, text: &str, changes: &mut Vec<String>) -> Result<(), String> {
    static RETRACTION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)(?:^(?:retracted(?: by the authors)?|(?:partial )?retraction|withdrawn|撤稿(?:声明)?)\s*:",
            r"|[\[【(]\s*(?:retracted|withdrawn|(?:已)?撤稿)\s*[\]】)])"
        )).unwrap()
    });
    static NOTE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)[\[【(]\s*(?:(?:作者|编者)?(?:校注|注|备注|附注|批注)|待核对|待核实|待查|",
            r"(?:(?:author|editor)(?:['’]s)?\s+)?note|sic)\s*[:\]】)]"
        ))
        .unwrap()
    });
    if RETRACTION.is_match(text) {
        return Err(format!("{label}含撤稿相关标记，请先核对原文和文献状态。"));
    }
    if NOTE.is_match(text) || text.contains('【') {
        return Err(format!("{label}中可能混入了备注，请先核对条目边界。"));
    }
    // 正式题名也可能包含译名或脚注符号。保留标记，要求逐条确认。
    let edge = text.trim_matches(['"', '“', '”', '‘', '’', '《', '》', ' ']);
    static NOTE_STAR: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[*∗](?:[\s,;*∗]|$)").unwrap());
    if text.contains(['[', '†', '‡', '※'])
        || edge.starts_with(['*', '∗'])
        || NOTE_STAR.is_match(edge)
    {
        changes.push(format!("{label}含附加标记，请核对是否属于{label}"));
    }
    Ok(())
}

pub(super) fn reference(
    record: &BibliographicRecord,
    entry: &ReferenceEntry,
    proposed: &str,
) -> Result<Vec<String>, String> {
    if record.doi_required == Some(true) {
        let doi = record
            .doi
            .as_deref()
            .ok_or("期刊样式要求 DOI，请核实并补充。")?;
        if !crate::parse::doi::printed(proposed).is_some_and(|id| id.eq_ignore_ascii_case(doi)) {
            return Err("期刊样式要求保留完整 DOI，请核对。".into());
        }
    }
    let (item, missing) = record.render_item(entry);
    if !missing.is_empty() {
        return Err(format!("请先核对{}。", missing.join("、")));
    }
    if record.kind == ReferenceKind::Journal {
        journal_boundaries(
            record.title.as_deref().unwrap(),
            record.container.as_deref().unwrap(),
            record.volume.as_deref(),
            &record.raw,
        )?;
    }
    if record.raw.contains(['\t', '\n', '\r']) {
        return Err("条目含制表符或手动换行，整条替换无法保留原排版，请手动调整。".into());
    }
    if record.kind == ReferenceKind::Book {
        // 英文图书的题名可能一直取到出版地之前，把编者和分卷也包进书名。
        static EDITION: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)\((?:eds?|editors?|vols?|volumes?)(?:\.|\s|\))").unwrap()
        });
        let title = record.title.as_deref().unwrap();
        if EDITION.is_match(title) {
            return Err("书名中可能含有编者或分卷信息，请核对书名边界。".into());
        }
        if title.starts_with('*') && title.ends_with('*') {
            return Err("书名两侧含星号，请先核对原稿的排版标记。".into());
        }
    }
    let (old_names, mut old) = Fields::new(&record.raw, proposed, record)?;
    let (new_names, mut new) = Fields::new(proposed, &record.raw, record)?;
    let mut changes = Vec::new();
    if record.chinese || name_key(&old_names) != name_key(&new_names) {
        byline(&new_names, item["author"].as_array().unwrap(), &mut changes)?;
        if !record.chinese && changes.is_empty() {
            changes.push("调整姓名书写顺序".into());
        }
    }
    let mut omitted = Vec::new();
    for (label, value, optional) in [
        ("题名", record.title.as_deref(), false),
        ("刊名", record.container.as_deref(), false),
        ("出版机构", item["publisher"].as_str(), false),
        ("出版地", item["publisher-place"].as_str(), false),
        ("DOI", record.doi.as_deref(), true),
        ("年份", record.year.as_deref(), false),
        ("页码", record.pages.as_deref(), true),
        ("卷号", record.volume.as_deref(), true),
        ("期号", record.issue.as_deref(), true),
    ] {
        let Some(value) = value else { continue };
        if label == "DOI" && value.matches('(').count() != value.matches(')').count() {
            return Err(format!("DOI 的括号不成对，请核对条目边界「{value}」。"));
        }
        let from = old
            .take(label, value)
            .ok_or_else(|| format!("无法在原文中单独确认{label}「{value}」。"))?;
        if matches!(label, "题名" | "刊名" | "出版机构" | "出版地") {
            field_annotations(label, &from, &mut changes)?;
        }
        match new.take(label, value) {
            Some(to) if to != from => changes.push(format!("调整{label}大小写")),
            Some(_) => (),
            None if optional => {
                let field = if label == "DOI" { " DOI" } else { label };
                changes.push(format!("省略{field} {value}"));
                omitted.push(label);
            }
            None => return Err(format!("建议未保留{label}「{value}」，请核对。")),
        }
    }
    let (marker, online) = match record.kind {
        ReferenceKind::Journal => ("[J]", "[J/OL]"),
        ReferenceKind::Book => ("[M]", "[M/OL]"),
        ReferenceKind::Thesis => ("[D]", "[D/OL]"),
        ReferenceKind::Report => ("[R]", "[R/OL]"),
        _ => return Err("请先核对文献类型。".into()),
    };
    let take_marker = |fields: &mut Fields| {
        fields
            .take("类型", marker)
            .or_else(|| fields.take("类型", online))
    };
    match (take_marker(&mut old), take_marker(&mut new)) {
        (Some(from), Some(to)) if from != to => {
            changes.push(format!("类型标识 {from} → {to}，请核对载体"));
        }
        (Some(from), None) => {
            changes.push(format!("省略类型标识 {from}"));
            omitted.push("类型");
        }
        (None, Some(to)) => {
            changes.push(format!("增加类型标识 {to}"));
            new.positions.pop();
        }
        _ => (),
    }
    if record.kind != ReferenceKind::Journal
        && new.take("年份", record.year.as_deref().unwrap()).is_some()
    {
        new.positions.pop();
        changes.push("重复列出出版年".into());
    }
    let mut before = old.order("原文")?;
    let after = new.order("建议")?;
    before.retain(|label| !omitted.contains(label));
    if before != after {
        changes.push(format!(
            "字段顺序 {} → {}",
            before.join("、"),
            after.join("、")
        ));
    }
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::{byline, field_annotations, journal_boundaries};

    #[test]
    fn annotation_labels_are_distinct_from_research_topics() {
        for title in [
            "Publication misconduct and plagiarism retractions: a survey",
            "Why are petitions withdrawn?",
            "Evidence from Italy (Sicily)",
            "Pricing (Notes on the method)",
            "C*-algebras and their representations",
            "市场研究（修订版）",
        ] {
            let mut changes = Vec::new();
            field_annotations("题名", title, &mut changes).unwrap();
            assert!(changes.is_empty(), "{title}");
        }
        for label in ["题名", "刊名", "出版机构", "出版地"] {
            for text in [
                "Example (Retracted)",
                "Partial Retraction: Example",
                "RETRACTED BY THE AUTHORS: Example",
                "Example [Editor's note: verify]",
                "示例(已撤稿)",
                "示例【保留这段手工备注】",
                "示例(编者注: 待核)",
            ] {
                let error = field_annotations(label, text, &mut Vec::new()).unwrap_err();
                assert!(error.contains(label), "{text}");
            }
        }
    }

    #[test]
    fn institutions_and_glued_initials_are_not_given_names_to_abbreviate() {
        for (given, family, new_name, issue) in [
            ("Universitat Nova", "Europa", "U. N. Europa", "机构"),
            ("ReedKG", "LeeAB", "LeeAB, R.", "首字母"),
        ] {
            let author = serde_json::json!({"given":given, "family":family});
            let reason = byline(new_name, &[author], &mut Vec::new()).unwrap_err();
            assert!(reason.contains(issue), "{reason}");
        }
    }

    #[test]
    fn keep_abbreviations_and_explicit_title_markers() {
        for title in ["U.S. Markets", "Non-U.S. vs. U. S. Markets", "Study No. 3"] {
            let raw = format!("Fox, J. (2020). {title}. J. Fin. Res. 3:1-8.");
            journal_boundaries(title, "J. Fin. Res", Some("3"), &raw).unwrap();
        }
        for raw in [
            "Fox, J. (2020). “Prices. Policy”. Journal of Trade, 3:1-8.",
            "Fox, J. Prices. Policy[J]. Journal of Trade, 2020, 3:1-8.",
        ] {
            journal_boundaries("Prices. Policy", "Journal of Trade", Some("3"), raw).unwrap();
        }
    }

    #[test]
    fn a_date_is_only_suspect_at_the_journal_volume_boundary() {
        for month in ["February", "Mar.", "May", "July", "Sept.", "December"] {
            let journal = format!("Annual Meeting, Riverside, {month}");
            let raw = format!("Marlow, J. (2021). Market Tests. {journal} 28, 2021.");
            assert!(
                journal_boundaries("Market Tests", &journal, Some("28"), &raw)
                    .unwrap_err()
                    .contains("日期")
            );
        }
        let title = "Markets on July 28, 2021";
        let raw = format!("Marlow, J. (2021). {title}. Review of July, 28, 120-140.");
        journal_boundaries(title, "Review of July", Some("28"), &raw).unwrap();
    }

    #[test]
    fn a_second_number_may_be_an_issue_but_a_series_is_part_of_the_journal() {
        for sep in [",", ", ", "，", " ． ", "."] {
            let raw = format!("Reed, J. (2020). Trade. Markets 20{sep}72: 1-8.");
            let reason = journal_boundaries("Trade", "Markets 20", Some("72"), &raw).unwrap_err();
            assert!(reason.contains("卷号"), "{raw}");
        }
        for journal in [
            "Kidney360",
            "History 1918-2018",
            "Archives, série 9",
            "Markets Series 3",
            "IEEE Access",
        ] {
            let raw = format!("Reed, J. (2020). Trade. {journal}, 72: 1-8.");
            journal_boundaries("Trade", journal, Some("72"), &raw).unwrap();
        }
        for marker in ["Retrieved", "accessed on"] {
            let journal = format!("Markets {marker} 01");
            let raw = format!("Reed, J. Trade. {journal} 12, 2015 (2014).");
            let reason = journal_boundaries("Trade", &journal, Some("12"), &raw).unwrap_err();
            assert!(reason.contains("检索日期"));
        }
    }

    #[test]
    fn multiple_possible_field_breaks_require_manual_correction() {
        for (title, journal) in [
            ("Fox K, Lee A. Prices", "Markets"),
            ("Jr., and Fox, H. Prices", "Markets"),
            ("G and West, A. Prices", "Markets"),
            ("Rose d’Or C. Prices", "Markets"),
            ("Regional prices, Curr", "Sci"),
            ("Regional prices. Remote Res", "Environ"),
            ("Regional prices", "Lakeford. Arch. Geogr"),
            ("Regional prices", "Markets, Vol. 15"),
            ("Regional prices", "Markets, 15, Suppl"),
            ("Regional prices", "Markets, v.15, supl"),
            ("Econ", "Res"),
            ("School finance [Chapter]", "Studies in Education"),
            ("Income in the “Northern", "Region.” Markets"),
            ("Income and “Education", "Markets"),
            ("y J. West", "Trade and growth?, Markets"),
            ("de Silva Ramos J D. Trade", "Markets"),
            ("No Title", "Markets"),
            ("Trade", "Markets …"),
            ("Markets Vol. 19 No. 2 Trade", "Markets"),
        ] {
            let raw = format!("Reed, J. (2020). {title}. {journal}. 3:1-8.");
            assert!(
                journal_boundaries(title, journal, Some("3"), &raw).is_err(),
                "{raw}"
            );
        }
        for journal in ["Markets 119", "Markets, XXIV"] {
            let raw = format!("Reed, J. (2020). Trade. {journal}, no. 3:1-8.");
            let reason = journal_boundaries("Trade", journal, None, &raw).unwrap_err();
            assert!(reason.contains("卷号"));
        }
    }
}
