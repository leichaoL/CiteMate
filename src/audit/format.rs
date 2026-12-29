//! 在严格匹配之后判断格式。匹配状态和引用关系不随格式诊断改变。
use std::cmp::Ordering;

use crate::model::{Citation, CitationFormat, CitationStatus, CitationStyle};

pub(super) struct FormatAnalysis {
    pub style: CitationStyle,
    pub mixed: Vec<CitationFormat>,
}

#[derive(Default)]
struct Counts {
    matched: usize,
    total: usize,
}

impl Counts {
    fn compare(&self, other: &Self) -> Ordering {
        self.matched
            .cmp(&other.matched)
            .then_with(|| (self.matched * other.total).cmp(&(other.matched * self.total)))
            .then_with(|| self.total.cmp(&other.total))
    }
}

pub(super) fn analyze(citations: &mut [Citation], requested: CitationStyle) -> FormatAnalysis {
    use CitationStyle::{AuthorYear, Auto, Numeric};
    if requested != Auto || citations.is_empty() {
        return FormatAnalysis {
            style: requested,
            mixed: Vec::new(),
        };
    }
    let mut author_year = Counts::default();
    let mut numeric = Counts::default();
    let mut formats = Vec::new();
    for citation in citations.iter() {
        let format = citation.format();
        if !formats.contains(&format) {
            formats.push(format);
        }
        let counts = if format == CitationFormat::AuthorYear {
            &mut author_year
        } else {
            &mut numeric
        };
        counts.total += 1;
        counts.matched += usize::from(citation.status == CitationStatus::Matched);
    }
    let style = match author_year.compare(&numeric) {
        Ordering::Greater => AuthorYear,
        Ordering::Less => Numeric,
        Ordering::Equal => Auto,
    };
    if author_year.total == 0 || numeric.total == 0 {
        return FormatAnalysis {
            style,
            mixed: Vec::new(),
        };
    }
    formats.sort_by_key(|format| *format as usize);
    for citation in citations {
        citation.format_issue = citation.format().citation_style() != style;
    }
    FormatAnalysis {
        style,
        mixed: formats,
    }
}
