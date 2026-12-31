//! 分句和署名都可能用逗号。正文与查漏共用起点，文末名单只帮助分词，匹配时另核对年份。
use super::{is_han, normalize_surname, parse_author_expression, strip_author_prefix_len};
use crate::parse::regexes::{
    author_prefix_re, leading_the_re, narrative_author_re, review_position_re,
};
use crate::ReferenceEntry;
use regex::Regex;
use std::sync::LazyLock;

pub(super) fn name_group(text: &str) -> bool {
    super::separate_authors(text)
        .split('|')
        .map(str::trim)
        .all(|part| (2..=6).contains(&part.chars().count()) && part.chars().all(is_han))
}

pub(in crate::parse) fn known(names: &[String], entries: &[ReferenceEntry]) -> bool {
    entries.iter().any(|e| e.authors.starts_with(names))
}

// 只在跨逗号回看顿号组时区分话题、序数和人名。
fn preceding_clause(text: &str, entries: &[ReferenceEntry]) -> bool {
    let (terms, _) = parse_author_expression(text);
    let topic = terms.first().is_some_and(|word| {
        (word.starts_with("关于") || word.starts_with("考虑")) && word.chars().count() > 2
    });
    let ordinals = terms.iter().all(|word| {
        word.strip_prefix('第').is_some_and(|n| {
            !n.is_empty()
                && n.chars()
                    .all(|c| "一二三四五六七八九十百千万零〇两".contains(c))
        })
    });
    (topic || ordinals || fields(&terms)) && !known(&terms, entries)
}

// “J. Miller、Cole, King” 可以从末位回看到明确的署名起点。
// “However, T. Cole” 前的普通单词只在文末有同序名单时算作姓。
fn english<'a>(
    clause: &'a str,
    end: usize,
    mut best: &'a str,
    entries: &[ReferenceEntry],
) -> &'a str {
    static PREVIOUS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?:\b|\p{{Han}})({}|{})$",
            crate::parse::regexes::initialed_surname(),
            crate::parse::regexes::surname()
        ))
        .unwrap()
    });
    let mut before = clause[..end - best.len()].trim_end();
    let mut words = Vec::new();
    let mut has_cue = best.contains('、') || super::INITIALS.is_match(best);
    while let Some(head) = before.strip_suffix([',', '，', '、']) {
        let head = head.trim_end();
        let piece = head.rsplit([',', '，', '、']).next().unwrap();
        // 汉字和英文之间没有正则词界，紧排时只取捕获的姓名。
        let Some(m) = PREVIOUS.captures(piece).and_then(|c| c.get(1)) else {
            break;
        };
        let name = super::after_label(&head[..head.len() - m.len()], m.as_str());
        let start = head.len() - name.len();
        let explicit = before.ends_with('、') || super::INITIALS.is_match(name);
        before = clause[..start].trim_end();
        if explicit
            || has_cue
                && ["参见", "详见", "另见", "又见", "参考"]
                    .iter()
                    .any(|s| before.ends_with(s))
        {
            best = &clause[start..end];
            has_cue = true;
            words.clear();
        } else {
            words.push((start, name));
        }
    }
    if words.is_empty() || !has_cue {
        return best;
    }
    // 只拆一次后段，再用各前缀的切片核对文末，避免逐次重读长名单。
    words.reverse();
    let mut names: Vec<_> = words
        .iter()
        .map(|(_, word)| normalize_surname(word))
        .collect();
    names.extend(parse_author_expression(best).0);
    for (i, (start, _)) in words.into_iter().enumerate() {
        if known(&names[i..], entries) {
            return &clause[start..end];
        }
    }
    best
}

fn listed_first(text: &str, entries: &[ReferenceEntry]) -> bool {
    super::name_list(super::normalize_text(text))
        .authors
        .first()
        .is_some_and(|n| known(std::slice::from_ref(n), entries))
}

// “模型（2022）年”在说明日期；普通人名和文末确实印出的姓名仍参与核对。
pub(in crate::parse) fn date_label(
    name: &str,
    year: &str,
    tail: &str,
    entries: &[ReferenceEntry],
) -> bool {
    matches!(name, "模型" | "版本")
        && tail.trim_start().starts_with('年')
        && year.trim().chars().all(super::year_digit)
        && !listed_first(name, entries)
}

// “过街时间见周宁”中的“见”引出姓名。“常见”“可见”和书名号内的文字保留原状。
pub(in crate::parse) fn after_see<'a>(
    text: &'a str,
    entries: &[ReferenceEntry],
) -> Option<&'a str> {
    let (lead, rest) = text.split_once('见')?;
    if !lead.chars().all(is_han)
        || lead.contains(['和', '与'])
        || ![
            "详", "参", "另", "又", "时间", "数据", "来源", "资料", "记录", "口径", "详情", "作者",
        ]
        .iter()
        .any(|word| lead.ends_with(word))
    {
        return None;
    }
    // 完整首位姓名的年份即使不同，也不能退回同年的短名。
    Some(if listed_first(text, entries) {
        text
    } else {
        rest.trim_start()
    })
}

static INTRO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?:本文|本研究|我们|同时|还可)?(?:参考(?:文献)?|借鉴|引用|依据|来源于|另据|尤其是)了?\s*",
    )
    .unwrap()
});

// “最后林远”既可能是行文，也可能是完整署名。先查完整姓名，不凭年份截短。
pub(super) fn introduced<'a>(text: &'a str, entries: &[ReferenceEntry]) -> Option<&'a str> {
    if protected_surname(text) && listed_first(text, entries) {
        return Some(text);
    }
    if let Some(name) = text.strip_prefix("例如").map(str::trim_start) {
        if protected_surname(name) && listed_first(name, entries) {
            return Some(name);
        }
    }
    // 括号内外都只取一次引述语。“详见见周宁”中的第二个“见”属于署名。
    if let Some(first) = after_see(text, entries) {
        if first == text || protected_surname(first) {
            return Some(first);
        }
        if strip_author_prefix_len(text) != text.len() - first.len() && listed_first(first, entries)
        {
            return Some(first);
        }
    }
    // 机构正式署名中的 The 优先于省略冠词的短名，年份不同也保留原文。
    let named = author_prefix_re()
        .find(text)
        .map_or(text, |p| &text[p.end()..]);
    if leading_the_re().is_match(named)
        && (listed_first(named, entries)
            || entries
                .iter()
                .any(|entry| crate::parse::organization_at_end(named, entry) == Some(named)))
    {
        return Some(named);
    }
    // 只有文末确有同序名单才把行文逗号看作姓名分隔符。这里不使用年份。
    if text.contains([',', '，', '、']) {
        static LIST_INTRO: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^(?:特别是|包括|可参考|基于)\s*").unwrap());
        if let Some(prefix) = INTRO.find(text).or_else(|| LIST_INTRO.find(text)) {
            if listed_first(text, entries) {
                return Some(text);
            }
            let rest = &text[prefix.end()..];
            let names = super::narrative_names(rest, true, entries);
            return (names.authors.len() >= 2 && known(&names.authors, entries)).then_some(rest);
        }
    }
    if let Some((_, name)) = text.rsplit_once("采用") {
        if name_group(name) && listed_first(name, entries) && !listed_first(text, entries) {
            return Some(name);
        }
    }
    let lead = text
        .strip_prefix("借鉴")
        .or_else(|| text.strip_prefix("参考"))
        .or_else(|| text.strip_prefix("不同于"));
    let rest = lead
        .or_else(|| text.strip_prefix("最后"))
        .or_else(|| text.strip_prefix("另据"))
        .or_else(|| text.rsplit_once("涉及").map(|(_, s)| s))
        .or_else(|| text.rsplit_once("提及").map(|(_, s)| s))?
        .trim_start();
    if listed_first(text, entries) {
        return Some(text);
    }
    if lead.is_some() && name_group(rest) {
        return Some(rest);
    }
    let names = super::narrative_names(rest, true, entries);
    (!names.authors.is_empty() && known(&names.authors, entries)).then_some(rest)
}

fn protected_surname(text: &str) -> bool {
    text.starts_with(['见', '据', '如']) && text.chars().take_while(|&c| is_han(c)).count() >= 2
}

// 仅当原文直接从姓名开始，首字才有两种读法。“详见见天泉”已明确引出了全名。
pub(super) fn alternative_first(text: &str, authors: &[String], before: &str) -> Option<String> {
    let [first] = authors else { return None };
    let short = text.strip_prefix(['见', '如', '据'])?;
    (first == text && name_group(short) && !explicit_intro(before)).then(|| short.to_owned())
}

fn explicit_intro(before: &str) -> bool {
    ["详见", "参见", "另见", "又见", "例如"]
        .iter()
        .any(|s| before.trim_end().ends_with(s))
}

// 只在紧邻年份的一对姓名间接受异形连接符，保留原文切片作定位。
pub(super) fn unusual_pair(text: &str) -> Option<(&str, &str)> {
    static PAIR: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"^(\p{Han}{2,6})\s*(?:[/／|｜]|、\s*(?:和|与|及))\s*",
            r"((?:以及|和|与|及)?\s*(?:\p{Han}{2,6}|\p{Lu}[\p{Latin}’'-]+))$",
        ))
        .unwrap()
    });
    if !text.contains(['/', '／', '|', '｜', '、']) {
        return None;
    }
    let (_, [first, last]) = PAIR.captures(text)?.extract();
    Some((first, last))
}

// 先保留“和小雨”等完整姓名，再尝试去掉第二位作者前多写的连接词。
pub(super) fn listed_pair(
    first: &str,
    last: &str,
    entries: &[ReferenceEntry],
) -> Option<Vec<String>> {
    let mut names = vec![normalize_surname(first), normalize_surname(last)];
    if known(&names, entries) {
        return Some(names);
    }
    let following = super::groups::following(last);
    if following != last {
        names[1] = normalize_surname(following);
        if known(&names, entries) {
            return Some(names);
        }
    }
    None
}

// 文末的同名机构只帮助确定起点。正文的编号必须原样保留，即便文末只有无编号的一条。
pub(super) fn numbered_at_end<'a>(head: &'a str, entries: &[ReferenceEntry]) -> Option<&'a str> {
    let mut tail = head
        .rsplit(|c: char| {
            is_han(c)
                || !(c.is_alphanumeric()
                    || c.is_whitespace()
                    || matches!(c, '-' | '&' | '’' | '\''))
        })
        .next()?
        .trim_start();
    while tail.contains(|c: char| c.is_ascii_digit()) {
        if let Some(key) = crate::parse::reference::numbered_group(tail) {
            let letters = key.chars().filter(|c| c.is_alphabetic());
            if entries.iter().any(|r| {
                matches!(r.authors.as_slice(), [first] if first.chars().filter(|c| c.is_alphabetic()).eq(letters.clone()))
            }) {
                return Some(tail);
            }
        }
        tail = tail.split_once(char::is_whitespace)?.1.trim_start();
    }
    None
}

// 文末逐词印出的长署名优先于末词。英文 do 也可能是助动词，只在明确起点回看。
fn printed_byline<'a>(lead: &'a str, short: &str, entries: &[ReferenceEntry]) -> Option<&'a str> {
    let before = lead[..lead.len() - short.len()].trim_end();
    if !short.starts_with(char::is_uppercase) || !before.ends_with(char::is_alphabetic) {
        return None;
    }
    let suffix = normalize_surname(short);
    let full = entries
        .iter()
        .filter_map(|r| {
            let first = r.authors.first()?;
            if first.len() <= suffix.len() || !first.ends_with(&suffix) {
                return None;
            }
            let text = crate::parse::regexes::explicit_number_re().replace(&r.text, "$initial");
            let name = text.split([',', '.', '(', '，']).next()?.trim();
            if !name.contains(' ') || normalize_surname(name) != *first {
                return None;
            }
            crate::parse::reference::name_at_end(lead, name)
        })
        .max_by_key(|s| s.len())?;
    let head = &lead[..lead.len() - full.len()];
    if full.starts_with("do ")
        && !head.trim().is_empty()
        && !author_prefix_re()
            .find(head)
            .is_some_and(|m| m.end() == head.len())
    {
        return None;
    }
    // 全称前若另有明确的并列作者，不能只保留机构。
    let left = head.trim_end();
    if let Some(previous) = left
        .strip_suffix(" and")
        .or_else(|| left.strip_suffix(['&', '＆', '、', '与', '和', '及']))
    {
        let first = narrative_author_re().captures(previous)?.name("authors")?;
        return Some(&lead[first.start()..]);
    }
    Some(full)
}

const SURNAMES: &str = concat!(
    "王李张刘陈杨黄赵吴周徐孙马朱胡郭何林高罗郑梁谢宋唐许韩冯邓曹彭曾肖田董袁潘于蒋蔡余",
    "杜叶程苏魏吕丁任沈姚卢姜崔钟谭陆汪范金石廖贾夏韦傅方白邹孟熊秦邱江尹薛闫段雷侯龙史",
    "陶黎贺顾毛郝龚邵万钱严武戴莫孔向常温康施易乔赖文"
);

// “本文采用的方案依据甲”中，离姓名最近的完整引述词才决定起点。
// “还可见”可引出文献，不能把“由此可见”或姓名中的“见”一并剥去。
fn prose_start(text: &str) -> Option<&str> {
    static LEAD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"^(?:\p{Han}*(?:沿用|使用|采用|按照|支持|对比|包括|依据|根据|不同于|还可见|",
            r"(?:发现|结论|结果|观点)[与和])了?|(?:本文|本研究|我们)?在)\s*",
        ))
        .unwrap()
    });
    if let Some(lead) = LEAD.find(text) {
        return Some(&text[lead.end()..]);
    }
    let rest = ["本文", "本研究", "我们"]
        .iter()
        .find_map(|s| text.strip_prefix(s))?;
    let skip = super::multi_char_connector_words()
        .iter()
        .find_map(|s| rest.strip_prefix(s))
        .or_else(|| rest.strip_prefix("基于"))
        .or_else(|| INTRO.find(rest).map(|m| &rest[m.end()..]))?;
    Some(skip.strip_prefix('了').unwrap_or(skip).trim_start())
}

const COMPOUND: &[&str] = &[
    "欧阳", "司马", "上官", "诸葛", "东方", "皇甫", "司徒", "夏侯", "公孙", "慕容", "令狐", "宇文",
    "长孙", "尉迟", "南宫", "闻人", "司空", "端木", "西门", "钟离",
];

fn prose_prefix(lead: &str) -> bool {
    let lead = lead.trim_end();
    lead.chars().count() >= 2
        && lead.chars().all(is_han)
        && !lead.contains(['和', '与', '及'])
        && !COMPOUND.iter().any(|s| lead.ends_with(s))
        && (!lead.ends_with(|c| SURNAMES.contains(c))
            || ["基于", "源于", "始于", "来自于"]
                .iter()
                .any(|s| lead.ends_with(s)))
        && !lead.ends_with(['见', '如', '据'])
}

// 在第一段姓名中反查文末印出的完整名字。长名即使只在另一篇合著中出现，
// 也不能被同年的短姓名挤掉。只定位原文，作者顺序、人数和年份由匹配器判断。
fn printed_start<'a>(text: &'a str, entries: &[ReferenceEntry]) -> Option<&'a str> {
    let head = text.split([',', '，', '、']).next()?.trim_end();
    if head.chars().count() < 4 {
        return None;
    }
    let first = head
        .strip_suffix("等人")
        .or_else(|| head.strip_suffix('等'))
        .unwrap_or(head);
    let (start, name) = entries
        .iter()
        .flat_map(|r| &r.authors)
        .filter_map(|name| {
            if !name.starts_with(is_han) || name.chars().count() < 2 {
                return None;
            }
            let (lead, rest) = first.split_once(name)?;
            let rest = rest.trim_start();
            (rest.is_empty() || rest.starts_with(['和', '与', '及']) || rest.starts_with("以及"))
                .then_some((lead.len(), name))
        })
        .min_by_key(|(start, _)| *start)?;
    // “司马明月”可能只在正文出现。即便文末印有“马明月”，也要保留完整复姓。
    let start = match text[..start].char_indices().next_back() {
        Some((i, _)) if COMPOUND.iter().any(|s| text[i..].starts_with(s)) => i,
        _ => start,
    };
    // 只从人名推断行文边界，避免把“北京市统计局”拆成“北京市”和“统计局”。
    if !(plausible_name(name) || protected_surname(name) || name.starts_with('和')) {
        return None;
    }
    // 不能把“张林远”截成“林远”，也不能越过另一位合著者。
    (prose_prefix(&text[..start]) && strip_author_prefix_len(text) != start)
        .then_some(&text[start..])
}

fn plausible_name(first: &str) -> bool {
    let len = first.chars().count();
    if COMPOUND.iter().any(|s| first.starts_with(s)) {
        return (3..=4).contains(&len);
    }
    (2..=3).contains(&len)
        && first.starts_with(|c| SURNAMES.contains(c))
        && !first.ends_with('法')
        && !first.ends_with("标准")
        && !matches!(first, "文本" | "方言")
}

// 首位未在文末出现，只在后两人确有合著时保留疑似的完整名单，避免误连短名单。
fn unlisted_team<'a>(text: &'a str, entries: &[ReferenceEntry]) -> Option<&'a str> {
    let (head, rest) = text.split_once([',', '，', '、'])?;
    let head = head.trim_end();
    let start = head
        .char_indices()
        .rev()
        .skip(1)
        .take(3)
        .filter_map(|(i, _)| plausible_name(&head[i..]).then_some(i))
        .min()?;
    if !prose_prefix(&head[..start])
        || entries
            .iter()
            .any(|r| r.authors.iter().any(|n| n == &head[start..]))
    {
        return None;
    }
    let tail = super::narrative_names(rest.trim_start(), true, entries);
    (tail.authors.len() >= 2 && known(&tail.authors, entries)).then_some(&text[start..])
}

fn in_prose<'a>(text: &'a str, after: &str, entries: &[ReferenceEntry]) -> Option<&'a str> {
    let located = prose_start(text).or_else(|| printed_start(text, entries));
    let list = located.or_else(|| unlisted_team(text, entries))?;
    if !list.starts_with(is_han) || listed_first(text, entries) {
        return None;
    }
    let names = super::narrative_names(list, true, entries);
    if !names.authors.is_empty() && known(&names.authors, entries) {
        return Some(list);
    }
    // “沿用甲，乙和丙（年份）提出的方法”即使缺合著，也不能把后两人判成已匹配。
    // “按照规定，乙和丙（年份）公布了数据”则仍按分句处理。
    let predicate = text[..text.len() - list.len()]
        .trim_end()
        .trim_end_matches('了');
    let after = after.trim_start();
    let continues = if predicate.ends_with('在') {
        after.starts_with("的基础上")
    } else if predicate.ends_with("按照") {
        after.starts_with("的划分") || after.starts_with("的分类")
    } else if predicate.ends_with(['与', '和']) {
        after.starts_with("的结论") || after.starts_with("的观点")
    } else {
        after.starts_with('的') || after.starts_with("提出的") || after.starts_with("提供的")
    };
    if located.is_none() && !continues {
        return None;
    }
    if !list.contains([',', '，']) {
        return (name_group(list) && !field_list(&names.authors, entries)).then_some(list);
    }
    let [first, _, _, ..] = names.authors.as_slice() else {
        return None;
    };
    if !continues || !names.authors.iter().all(|n| name_group(n) && !field(n)) {
        return None;
    }
    // 普通逗号也会结束“本文使用问卷”这样的分句。缺少完整合著时，
    // 首位须在其他文献中署过名，或形似常见姓名。顿号和已有名单不受此限。
    if list
        .split_once([',', '，'])
        .is_some_and(|(head, _)| head.trim() == first)
        && !plausible_name(first)
        && !entries.iter().any(|r| r.authors.contains(first))
    {
        return None;
    }
    Some(list)
}

// “本文 与 周宁”在比较两项研究。文末若确实列出同名作者，仍核对整组。
fn after_subject<'a>(text: &'a str, entries: &[ReferenceEntry]) -> &'a str {
    let Some((left, right)) = text
        .split_once("以及")
        .or_else(|| text.split_once(['和', '与', '及']))
    else {
        return text;
    };
    if left.is_empty() && !text.starts_with('和') && !listed_first(text, entries) {
        return super::groups::following(text);
    }
    if ["本文", "本研究", "我们", "结果", "结论", "观点"]
        .iter()
        .any(|word| left.trim_end().ends_with(word))
        && !listed_first(left, entries)
    {
        return right.trim_start();
    }
    text
}

// 带页码的叙述式只进查漏。它也能分开两处署名，但不能据此产生匹配。
fn ends_with_page_hint(before: &str, entries: &[ReferenceEntry]) -> bool {
    let Some(open) = before.rfind(['（', '(']) else {
        return false;
    };
    let (lead, note) = before.split_at(open);
    let Some(years) = review_position_re()
        .captures(note)
        .filter(|m| m.get(0).unwrap().range() == (0..note.len()))
        .and_then(|m| m.name("pages_year"))
    else {
        return false;
    };
    if super::valid_years_only(years.as_str()).is_empty() {
        return false;
    }
    let Some(author) = narrative_author_re()
        .captures(lead)
        .and_then(|m| m.name("authors"))
    else {
        return false;
    };
    let names = super::narrative_names(author.as_str(), false, entries);
    !names.authors.is_empty()
        && !field_list(&names.authors, entries)
        && (!super::year_range_label(lead) || known(&names.authors, entries))
}

// “（一）和小雨”保留全名。“林远（2020）和小雨”中的“和”连接两条引文。
pub(in crate::parse) fn in_context<'a>(
    text: &'a str,
    before: &str,
    after: &str,
    entries: &[ReferenceEntry],
    mut spans: impl Iterator<Item = (usize, usize)>,
) -> &'a str {
    let name = super::groups::following(text);
    if name == text {
        return text;
    }
    static COMPARISON: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:的(?:结论|观点|结果|判断))?(?:相比|比较|不同|一致|相同|相似|相反)")
            .unwrap()
    });
    // 叙述式范围包括右括号，括号式在右括号内结束。版本说明里的年份不算前一条引文。
    let before = before.trim_end();
    let adjacent = before.strip_suffix(['）', ')']).is_some_and(|inner| {
        let end = inner.trim_end().len();
        spans.any(|(_, b)| b == before.len() || b == end) || ends_with_page_hint(before, entries)
    });
    if adjacent
        || text.starts_with('和')
            && (statistical_field(name) || COMPARISON.is_match(after.trim_start()))
            && !listed_first(text, entries)
    {
        name
    } else {
        text
    }
}

/// 返回原文和署名起点是否已经确定。正文和查漏使用同一边界。
pub(in crate::parse) fn complete<'a>(
    clause: &'a str,
    name: regex::Match<'a>,
    after: &str,
    entries: &[ReferenceEntry],
) -> (&'a str, bool) {
    let mut before = clause[..name.start()].trim_end();
    let mut best = super::after_label(&clause[..name.start()], name.as_str());
    let phrase = clause[..name.end()]
        .rsplit([',', '，', ':', '：'])
        .next()
        .unwrap()
        .trim_start();
    if let Some((first, last)) = unusual_pair(phrase) {
        // “褚妍／见天泉”的完整署名优先于把“见”当作引述语。
        if listed_pair(first, last, entries).is_some() {
            return (phrase, true);
        }
        let skip = INTRO
            .find(first)
            .map_or_else(|| strip_author_prefix_len(first), |p| p.end());
        if skip > 0 && listed_pair(&first[skip..], last, entries).is_some() {
            return (&phrase[skip..], true);
        }
        // “图表/数据见周宁”里的斜线属于行文，保留后面的引述语。
        if protected_surname(last)
            || introduced(last, entries).is_none() && strip_author_prefix_len(last) == 0
        {
            return (phrase, false);
        }
    }
    if let Some(full) = printed_byline(&clause[..name.end()], best, entries) {
        best = full;
    }
    if best.starts_with(is_han) {
        if let Some(list) = in_prose(best, after, entries) {
            return (list, true);
        }
        best = after_subject(best, entries);
        if protected_surname(best) && explicit_intro(before) {
            return (best, true);
        }
    }
    if let Some(first) = introduced(best, entries) {
        return (first, true);
    }
    if let Some(article) = leading_the_re().find(best) {
        best = &best[article.end()..];
    }
    if !before.ends_with([',', '，', '、']) || best.len() != name.len() {
        return (best, false);
    }
    if !best.starts_with(is_han) {
        // 中文逗号也会结束一句话。文末确有整组名单才向前取中文姓名。
        if let Some(head) = before.strip_suffix([',', '，']) {
            let head = head.trim_end();
            let first = head.rsplit(|c: char| !is_han(c)).next().unwrap();
            if name_group(first) {
                let full = &clause[head.len() - first.len()..name.end()];
                let (names, _) = parse_author_expression(full);
                if names.len() >= 3 && known(&names, entries) {
                    return (full, false);
                }
            }
        }
        return (english(clause, name.end(), best, entries), false);
    }
    let longest = entries.iter().map(|r| r.authors.len()).max().unwrap_or(0);
    // “研究发现，周宁” 保持分句。“林远、周宁，程海” 即使缺少合著条目也保留整组。
    let mut count = 1;
    while let Some(head) = before.strip_suffix([',', '，']) {
        let head = head.trim_end();
        let piece = head
            .rsplit(|c: char| !(is_han(c) || c == '、' || c.is_whitespace()))
            .next()
            .unwrap()
            .trim_start();
        let piece = if piece.starts_with(['和', '与', '及']) && listed_first(piece, entries) {
            piece
        } else {
            super::groups::following(piece)
        };
        let list = &clause[head.len() - piece.len()..name.end()];
        if let Some(names) = in_prose(list, after, entries).or_else(|| introduced(list, entries)) {
            return (names, true);
        }
        let named = after_see(piece, entries);
        let first = named.unwrap_or_else(|| &piece[strip_author_prefix_len(piece)..]);
        let skip = piece.len() - first.len();
        if !name_group(first) {
            break;
        }
        // “详见下表，周宁”仍以逗号分句。文末确有此姓名时优先核对署名。
        if matches!(first, "上表" | "下表" | "上图" | "下图" | "附录")
            && !listed_first(first, entries)
        {
            break;
        }
        if first.contains('、') && preceding_clause(first, entries) {
            break;
        }
        let candidate = &clause[head.len() - first.len()..name.end()];
        if named.is_some() {
            return (candidate, true);
        }
        // “据统计”“这表明” 也能剥出短词，只有明确的“参见、详见”等才单独作为证据。
        count += 1;
        if piece[..skip].ends_with('见') || first.contains('、') {
            best = candidate;
        } else if count <= longest {
            let (names, _) = parse_author_expression(candidate);
            if known(&names, entries) {
                best = candidate;
            }
        }
        // 文末可能没有这篇合著，仍应向前读到明确的署名起点。
        if skip > 0 {
            break;
        }
        before = head[..head.len() - piece.len()].trim_end();
    }
    (best, false)
}

pub(super) const STATISTICAL_PERIODS: [&str; 4] = ["统计期", "统计期间", "统计年度", "报告期"];

fn statistical_field(word: &str) -> bool {
    STATISTICAL_PERIODS.contains(&word)
        || matches!(word, "样本量" | "统计时间" | "统计年份" | "营业收入")
}

fn field(word: &str) -> bool {
    statistical_field(word)
        || matches!(
            word,
            "时间"
                | "地点"
                | "地区"
                | "省份"
                | "年份"
                | "年度"
                | "日期"
                | "样本"
                | "数据"
                | "销售"
                | "收入"
                | "成本"
                | "利润"
                | "作者"
                | "题名"
                | "页码"
        )
}

fn fields(authors: &[String]) -> bool {
    let Some((first, others)) = authors.split_first() else {
        return false;
    };
    if others.is_empty() {
        statistical_field(first)
            || first.ends_with("截至")
            || first.ends_with("截止")
            || matches!(
                first.as_str(),
                "年份" | "日期" | "时间" | "年度" | "按时间" | "图表"
            )
    } else {
        (field(first)
            || first.strip_prefix("区分").is_some_and(field)
            || first
                .rsplit_once(['按', '以', '选', '由'])
                .is_some_and(|(_, word)| field(word)))
            && others.iter().all(|part| field(part))
    }
}

/// “按地区、年份分组” 与 “年份、年丰” 不同。文末确实有这些姓名时保留核查机会。
pub(in crate::parse) fn field_list(authors: &[String], entries: &[ReferenceEntry]) -> bool {
    fields(authors) && !known(authors, entries)
}
