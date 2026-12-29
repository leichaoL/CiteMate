//! GUI 和 CLI 共用的统计口径。引文与条目按判定计数，诊断按明细行计数。
use crate::model::{CheckResult, CitationStatus, ReferenceStatus, RowCategory};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SummaryStats {
    pub total_citations: usize,
    pub total_references: usize,
    pub matched: usize,
    pub missing: usize,
    pub approximate: usize,
    pub ambiguous: usize,
    pub unparseable_citations: usize,
    pub cited: usize,
    pub uncited: usize,
    pub unparseable_references: usize,
    pub tips: usize,
    pub needs_review: usize,
}

impl CheckResult {
    pub fn stats(&self) -> SummaryStats {
        let mut stats = SummaryStats {
            total_citations: self.citations.len(),
            total_references: self.references.len(),
            ..SummaryStats::default()
        };
        for citation in &self.citations {
            match citation.status {
                CitationStatus::Matched => stats.matched += 1,
                CitationStatus::Missing => stats.missing += 1,
                CitationStatus::Approximate => stats.approximate += 1,
                CitationStatus::Ambiguous => stats.ambiguous += 1,
                CitationStatus::Unparseable => stats.unparseable_citations += 1,
                CitationStatus::Unmatched => {}
            }
        }
        for reference in &self.references {
            match reference.status() {
                ReferenceStatus::Cited => stats.cited += 1,
                ReferenceStatus::Uncited => stats.uncited += 1,
                ReferenceStatus::Unparseable => stats.unparseable_references += 1,
            }
        }
        for row in &self.rows {
            stats.tips += usize::from(row.category() == Some(RowCategory::Diagnostic));
            stats.needs_review += usize::from(row.needs_review());
        }
        stats
    }

    pub fn summary(&self) -> String {
        let stats = self.stats();
        format!(
            "引文格式：{}\n参考文献标题：{}（{}）\n\n文内引文：{} 条；已匹配 {}，缺失 {}，近似 {}，歧义 {}，无法解析 {}。\n参考文献：{} 条；已引用 {}，未引用 {}，无法解析 {}。",
            self.citation_style.report_value(),
            self.reference_heading.text,
            self.reference_heading.location,
            stats.total_citations,
            stats.matched,
            stats.missing,
            stats.approximate,
            stats.ambiguous,
            stats.unparseable_citations,
            stats.total_references,
            stats.cited,
            stats.uncited,
            stats.unparseable_references,
        )
    }
}
