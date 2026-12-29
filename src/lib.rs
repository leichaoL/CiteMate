//! Word 正文引文与参考文献列表的只读核查引擎。
//! 核查只生成内存结果，文件输出由调用方显式选择。

mod audit;
mod csl;
mod docx;
mod engine;
mod highlight;
mod matching;
mod model;
mod output;
mod parse;
pub mod portable;
mod replace;
mod report;
mod text;
pub mod zotero;

#[cfg(test)]
mod tests;

/// 窗口标题、命令行帮助和新增 Word 批注共用的名称。
pub const APP_NAME: &str = "引文助手";

pub use audit::{FieldEvidence, SummaryStats};
#[cfg(windows)]
pub use csl::update as csl_update;
pub use csl::FormattedReference;
pub use csl::{csl_catalog, CslCatalog, CslMode, CslPreset, CslRanking, StyleEntry, CSL_PRESETS};
pub use docx::preview_document;
pub use engine::check_with_corrections;
pub use engine::{check_document, check_document_with_timing, CheckTiming};
pub use highlight::{
    citation_color, default_highlight_path, preflight_highlight_path, write_highlighted_docx,
    write_highlighted_docx_with_palette, write_highlighted_docx_with_palette_and_overwrite,
    write_review_docx, CommentScope, HighlightPalette, HighlightSummary, ReviewOptions,
};
pub use model::{
    AuditFacts, AuditKind, AuditRow, CandidateDifference, CandidateEvidence, CandidateHint,
    CheckOptions, CheckResult, Citation, CitationFormat, CitationStatus, CitationStyle,
    ComparedField, FormatRule, LookupSource, NumericDelimiter, Paragraph, ReferenceEntry,
    ReferenceStatus, RevisionView, RowCategory, RowSeverity,
};
pub use model::{MissingCitation, ReferenceKind, TableCell};
pub use parse::corrections;
pub use parse::BibliographicRecord;
pub use replace::{preflight_replacements, replace_docx, Replacement, ReplacementResult};
pub use report::{default_report_path, preflight_report_path, write_report, ReportTarget};
