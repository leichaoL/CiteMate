use std::collections::HashMap;

use super::{bibliography::Evidence, Rules, Syntax};
use crate::parse::{first_year, normalize_surname};
use crate::text::normalize_text;
use crate::{AuditKind, AuditRow, Citation, CitationStyle, FormatRule, ReferenceEntry};
use unicode_normalization::UnicodeNormalization;

pub(super) fn has_han(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch,'\u{3400}'..='\u{9fff}'|'\u{20000}'..='\u{2fa1f}'))
}

fn render_numbers(numbers: &mut [i32], style: &Syntax, rules: &Rules) -> String {
    if rules.profile.ascending {
        numbers.sort_unstable();
    }
    let mut parts = Vec::new();
    let mut i = 0;
    while i < numbers.len() {
        let mut end = i;
        while rules.profile.collapse
            && end + 1 < numbers.len()
            && numbers[end].checked_add(1) == Some(numbers[end + 1])
        {
            end += 1;
        }
        if end >= i + 2 {
            parts.push(format!("{}–{}", numbers[i], numbers[end]));
            i = end + 1;
        } else {
            parts.push(numbers[i].to_string());
            i += 1;
        }
    }
    if style.separate_numbers {
        return parts
            .iter()
            .map(|n| format!("{}{}{}", style.prefix, n, style.suffix))
            .collect::<Vec<_>>()
            .join(&style.delimiter);
    }
    format!(
        "{}{}{}",
        style.prefix,
        parts.join(&style.delimiter),
        style.suffix
    )
}

fn author_text(before_year: &str) -> &str {
    before_year.trim_end_matches(|ch: char| {
        ch.is_whitespace() || matches!(ch, ',' | '，' | ':' | '：' | '(' | '（')
    })
}

#[derive(Default)]
pub(super) struct Differences<'a> {
    pub(super) reasons: Vec<FormatRule>,
    pub(super) author: Evidence,
    delimiter: Option<&'a str>,
    join: Option<&'static str>,
}

impl Differences<'_> {
    // 同一位置的所有问题都可用纯文本解决时，才给出可复制的完整写法。
    fn suggestion(&self, c: &Citation) -> Option<String> {
        if let [FormatRule::NumberSequence(expected)] = self.reasons.as_slice() {
            return Some(expected.clone());
        }
        if !self
            .reasons
            .iter()
            .all(|r| matches!(r, FormatRule::YearDelimiter(_) | FormatRule::NameJoin(_)))
        {
            return None;
        }
        let (start, end) = c.span?;
        let original = &c.paragraph.text[start..end];
        let (before, years) = original.split_at(first_year(original)?.start());
        let names = author_text(before);
        let delimiter = self.delimiter.unwrap_or(&before[names.len()..]);
        let mut result = String::new();
        if let Some(join) = self.join {
            let ((first, last), replacement) = match join {
                "、" => (names.rsplit_once(['和', '与', ',', '，'])?, "、"),
                "和" => (names.rsplit_once(['、', ',', '，'])?, "和"),
                "&" => (names.rsplit_once(" and ")?, " & "),
                "and" => (names.rsplit_once('&')?, " and "),
                _ => unreachable!(),
            };
            if !normalize_surname(first).ends_with(&c.authors[0])
                || normalize_surname(last) != c.authors[1]
            {
                return None;
            }
            result.push_str(first.trim_end());
            result.push_str(replacement);
            result.push_str(last.trim_start());
        } else {
            result.push_str(names);
        }
        result.push_str(delimiter);
        result.push_str(years);
        (result != original).then_some(result)
    }
}

impl Rules {
    pub(super) fn differences(
        &self,
        group: &[Citation],
        refs: &HashMap<usize, &ReferenceEntry>,
    ) -> Differences<'_> {
        let mut diff = Differences::default();
        let c = &group[0];
        if c.format().citation_style() != self.family {
            diff.reasons
                .push(FormatRule::CitationFamily(self.family, c.format()));
            return diff;
        }
        let (start, end) = c.span.expect("样式核查只处理有位置的引文");
        let chinese = if self.profile.numeric {
            c.matched_reference_ids
                .first()
                .is_some_and(|id| has_han(&refs[id].text))
        } else {
            c.authors.first().is_some_and(|s| has_han(s))
        };
        let syntax = self.syntax(chinese);
        if self.family == CitationStyle::Numeric {
            let sup = c
                .paragraph
                .superscript_spans
                .iter()
                .any(|&(a, b)| a <= start && end <= b);
            if syntax.superscript != sup {
                diff.reasons
                    .push(FormatRule::Superscript(syntax.superscript));
            }
            // 单纯重排编号会丢掉 [8 p. 52] 的页码或 [see 8] 的引述语。
            if c.raw.chars().any(char::is_alphabetic) {
                return diff;
            }
            let mut numbers: Vec<_> = group.iter().filter_map(|item| item.number).collect();
            let expected = render_numbers(&mut numbers, syntax, self);
            if normalize_text(&expected) != normalize_text(&c.raw) {
                diff.reasons.push(FormatRule::NumberSequence(expected));
            }
            return diff;
        }

        let text = &c.paragraph.text[start..end];
        let before_year = first_year(text).map_or(text, |year| &text[..year.start()]);
        // 括号内的叙述式引文可能在年份之后还有页码。
        let narrative = before_year.trim_end().ends_with(['(', '（']);
        if !narrative && syntax.year_in_parens {
            diff.reasons.push(FormatRule::NarrativeYear);
        } else if !narrative {
            if let (Some(delim), Some(year)) = (&syntax.author_delimiter, &c.year) {
                let raw = normalize_text(text);
                if let Some((before, _)) = raw.split_once(year) {
                    let normalized: String = delim.nfkc().collect();
                    if !before.ends_with(&normalized)
                        || (normalized == " " && before.trim_end().ends_with([',', '，']))
                    {
                        diff.reasons.push(FormatRule::YearDelimiter(delim.clone()));
                    }
                    // 另一处格式问题触发建议时，也使用样式指定的全角或半角标点。
                    diff.delimiter = Some(delim);
                }
            }
        }
        if !c.et_al && c.authors.len() == 2 {
            let named = author_text(before_year);
            let mismatch = match (syntax.name_join.as_deref(), chinese, narrative) {
                (Some("、"), true, _) if named.contains(['和', '与', ',', '，']) => Some("、"),
                (Some("text"), true, _) if named.contains(['、', ',', '，']) => Some("和"),
                (Some("&"), false, false) if named.contains(" and ") => Some("&"),
                (Some("text"), false, false) if named.contains('&') => Some("and"),
                _ => None,
            };
            if syntax.name_join.is_some() && (chinese || !narrative) {
                diff.author.checked += 1;
                diff.author.passed += usize::from(mismatch.is_none());
            }
            if let Some(expected) = mismatch {
                diff.reasons.push(FormatRule::NameJoin(expected));
                diff.join = Some(expected);
            }
        }
        if self.profile.year_suffix {
            for item in group {
                let Some(year) = item.year.as_deref().filter(|y| y.len() == 4) else {
                    continue;
                };
                let mut alternatives: Vec<_> = item
                    .candidate_reference_ids
                    .iter()
                    .map(|id| refs[id])
                    .filter(|r| r.authors.starts_with(&item.authors))
                    .filter_map(|r| r.year.as_deref())
                    .filter(|y| y.starts_with(year) && y.len() == 5)
                    .collect();
                alternatives.sort_unstable();
                alternatives.dedup();
                if alternatives.len() >= 2 {
                    diff.reasons.push(FormatRule::YearSuffix {
                        year: year.to_owned(),
                        alternatives: alternatives.into_iter().map(str::to_owned).collect(),
                    });
                }
            }
        }
        if let (Some((min, keep)), [id]) = (syntax.et_al, c.matched_reference_ids.as_slice()) {
            let item = refs[id];
            let count = item.authors.len() as u32;
            let previous = diff.reasons.len();
            if !item.authors_more && count < min && c.et_al {
                diff.reasons.push(FormatRule::TooFewForEtAl {
                    count,
                    minimum: min,
                });
            } else if count >= min
                && !c.et_al
                && !refs.values().any(|r| {
                    r.entry_id != *id
                        && r.authors.first() == item.authors.first()
                        && r.year == item.year
                })
            {
                diff.reasons.push(FormatRule::AbbreviateAuthors(keep));
            }
            if !item.authors_more && count >= 2 {
                diff.author.checked += 1;
                diff.author.passed += usize::from(previous == diff.reasons.len());
            }
        }
        diff
    }

    pub(crate) fn check(
        &self,
        citations: &mut [Citation],
        refs: &HashMap<usize, &ReferenceEntry>,
        rows: &mut Vec<AuditRow>,
    ) {
        let mut checked = 0;
        let mut problems = 0;
        for group in citations.chunk_by_mut(same_position) {
            if group[0].span.is_none() {
                continue;
            }
            checked += 1;
            let diff = self.differences(group, refs);
            if diff.reasons.is_empty() {
                continue;
            }
            problems += 1;
            for c in group.iter_mut() {
                c.format_issue = true;
            }
            let c = &group[0];
            let p = &c.paragraph;
            let mut row = AuditRow {
                citation_id: Some(c.citation_id),
                citation_suggestion: diff.suggestion(c),
                citation_style: self.family.report_value().into(),
                ..AuditRow::new(AuditKind::CslCitation)
                    .with_diagnostic_citations(group)
                    .with_rules(Some(&self.title), diff.reasons)
            };
            row.story.clone_from(&p.story);
            row.location.clone_from(&p.location);
            row.paragraph_id.clone_from(&p.paragraph_id);
            row.section.clone_from(&p.section);
            row.raw_text.clone_from(&c.raw);
            row.normalized_key = c.key();
            rows.push(row);
        }
        rows.push(diagnostic(
            AuditKind::CslSummary,
            self.family,
            format!(
                "{}。核对 {checked} 处引文，发现 {problems} 处格式差异。",
                self.title
            ),
        ));
    }
}

pub(super) fn same_position(a: &Citation, b: &Citation) -> bool {
    a.paragraph.block_index == b.paragraph.block_index && a.span == b.span
}

pub(super) fn diagnostic(kind: AuditKind, family: CitationStyle, message: String) -> AuditRow {
    AuditRow {
        citation_style: family.report_value().to_owned(),
        location: "全文".to_owned(),
        message,
        ..AuditRow::new(kind)
    }
}
