//! 用固定样式排版的中文期刊样例提取可观察特征。书籍等文献不套用期刊文章格式。
use super::bibliography::Evaluation;
use crate::{BibliographicRecord, FormatRule, ReferenceKind};

pub(super) fn compare(e: &mut Evaluation, sample: &str, rec: &BibliographicRecord) {
    if rec.kind != ReferenceKind::Journal {
        return;
    }
    let raw = &rec.raw;
    let (Some(title), Some(year)) = (&rec.title, rec.year_span()) else {
        return;
    };
    let Some(t) = raw.find(title) else {
        return;
    };
    let y = year.start;
    let before = sample.find("2021") < sample.find("市场定价");
    e.test(0, (y < t) == before, || FormatRule::YearBeforeTitle(before));
    if before && y < t {
        let expected = sample.contains("(2021)");
        let parens = sample.contains("（2021）") || expected;
        let (open, close) = if expected { ('(', ')') } else { ('（', '）') };
        e.test(
            4,
            (raw[..y].ends_with(open) && raw[year.end..].starts_with(close)) == parens,
            || {
                if expected {
                    FormatRule::YearAsciiParentheses
                } else if parens {
                    FormatRule::YearWideParentheses
                } else {
                    FormatRule::YearWithoutParentheses
                }
            },
        );
    }
    let quoted = sample.contains("《市场定价》");
    let double = sample.contains("“市场定价”");
    let actual = (&raw[..t], &raw[t + title.len()..]);
    let book = actual.0.ends_with('《') && actual.1.starts_with('》');
    let quote = actual.0.ends_with('“') && actual.1.starts_with('”');
    e.test(4, (book, quote) == (quoted, double), || {
        if quoted {
            FormatRule::TitleBookMarks
        } else if double {
            FormatRule::TitleQuotes
        } else {
            FormatRule::TitleWithoutMarks
        }
    });
    let marker = sample.contains("[J]");
    e.test(
        0,
        raw.contains("[J]") == marker || raw.contains("[J/OL]"),
        || FormatRule::JournalMarker(marker),
    );
    if let Some(container) = &rec.container {
        let expected = sample.contains("《示例学报》");
        e.test(
            4,
            raw.contains(&format!("《{container}》")) == expected,
            || FormatRule::JournalBookMarks(expected),
        );
    }
    if sample.contains("第3期") {
        e.test(
            0,
            rec.issue
                .as_ref()
                .is_some_and(|i| raw.contains(&format!("第{i}期"))),
            || FormatRule::IssueOrdinal,
        );
    }
    if sample.contains("16（3）") {
        e.test(
            0,
            rec.volume
                .as_ref()
                .zip(rec.issue.as_ref())
                .is_some_and(|(v, i)| raw.contains(&format!("{v}（{i}）"))),
            || FormatRule::IssueWideParentheses,
        );
    }
    if sample.contains("16(3)") {
        e.test(
            0,
            rec.volume
                .as_ref()
                .zip(rec.issue.as_ref())
                .is_some_and(|(v, i)| raw.contains(&format!("{v}({i})"))),
            || FormatRule::IssueAsciiParentheses,
        );
    }
    if let Some(sep) = sample
        .split_once("42")
        .and_then(|(_, s)| s.split_once("58"))
        .map(|(s, _)| s)
    {
        if let Some(pages) = &rec.pages {
            e.test(0, pages.contains(sep), || {
                FormatRule::PageRange(sep.to_owned())
            });
            if sample.contains("):") {
                let space = sample.contains("): ");
                e.test(
                    4,
                    raw.find(pages)
                        .is_some_and(|i| raw[..i].ends_with(if space { "): " } else { "):" })),
                    || FormatRule::SpaceBeforePages(space),
                );
            }
        } else {
            e.test(0, false, || FormatRule::MissingPages);
        }
    }
    if !rec.automatic_number && sample.starts_with("张三") {
        e.test(3, !raw.starts_with(['[', '［', '（', '(']), || {
            FormatRule::Unnumbered
        });
    }
}
