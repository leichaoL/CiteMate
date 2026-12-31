//! 核查引擎的数据模型与枚举。
//!
//! 这些类型在解析、匹配、报告各阶段之间传递，保持与拆分前一致的字段与序列化字符串。

use std::sync::Arc;

mod candidate;
mod format;
mod row;
pub use candidate::{CandidateDifference, CandidateEvidence, CandidateHint, ComparedField};
pub(crate) use format::format_labels;
pub use format::FormatRule;
pub use row::{AuditFacts, AuditKind, RowCategory};

pub(crate) struct FieldCode {
    pub instruction: String,
    pub span: Option<(usize, usize)>,
}

#[derive(Default)]
pub(crate) struct ParagraphLayout {
    pub hanging: Option<bool>,
    pub italic: Vec<(usize, usize, bool)>,
}
pub(crate) struct ExtractedDocument {
    pub layouts: std::collections::HashMap<usize, ParagraphLayout>,
    pub citation_fields: std::collections::HashMap<usize, Vec<FieldCode>>,
    pub paragraphs: Vec<Paragraph>,
    pub warnings: Vec<String>,
}

pub(crate) struct ReviewHint {
    pub paragraph: Paragraph,
    pub text: String,
    pub reason: &'static str,
    pub candidate_ids: Vec<usize>,
}

/// 独立查漏线索。span 是所在段落可见文本的 UTF-8 字节范围。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingCitation {
    pub block_index: usize,
    pub span: (usize, usize),
    pub candidate_ids: Vec<usize>,
    pub reason: &'static str,
}

pub(crate) struct ParsedDocument {
    pub body: Vec<Paragraph>,
    pub bibliography: Vec<crate::BibliographicRecord>,
    pub review_hints: Vec<ReviewHint>,
    pub reference_heading: Paragraph,
    pub references: Vec<ReferenceEntry>,
    pub citations: Vec<Citation>,
    pub recommendation_samples: Vec<Citation>,
    pub citation_fields: Vec<(Paragraph, Vec<FieldCode>)>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CitationStyle {
    Auto,
    AuthorYear,
    Numeric,
}

impl CitationStyle {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "作者-年份 / 数字（自动）",
            Self::AuthorYear => "作者—年份制",
            Self::Numeric => "数字编号制",
        }
    }

    pub fn report_value(self) -> &'static str {
        match self {
            Self::Auto => "自动",
            Self::AuthorYear => "著者-出版年制",
            Self::Numeric => "数字编号制",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum RevisionView {
    Final,
    Original,
    All,
}

impl RevisionView {
    pub fn label(self) -> &'static str {
        match self {
            Self::Final => "最终稿（接受修订）",
            Self::Original => "原稿",
            Self::All => "全部修订",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum NumericDelimiter {
    Bracket,
    Paren,
    Superscript,
    Both,
}

impl NumericDelimiter {
    pub fn label(self) -> &'static str {
        match self {
            Self::Bracket => "方括号 [1]",
            Self::Paren => "圆括号 (1)",
            Self::Superscript => "上标 ¹",
            Self::Both => "方括号、圆括号和上标",
        }
    }

    pub(crate) fn allows_paren(self) -> bool {
        matches!(self, Self::Paren | Self::Both)
    }

    pub(crate) fn allows_superscript(self) -> bool {
        matches!(self, Self::Superscript | Self::Both)
    }
}

/// 正文表面上实际出现的引文格式。作者—年份制的叙述式与括号式
/// 归为同一类；三种数字外观分别保留，供格式识别和诊断明细使用。主格式
/// 推断时三种数字外观共享数字编号匹配族。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
pub enum CitationFormat {
    AuthorYear,
    NumericBracket,
    NumericParen,
    NumericSuperscript,
}

impl CitationFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::AuthorYear => "作者—年份制",
            Self::NumericBracket => "方括号数字制",
            Self::NumericParen => "圆括号数字制",
            Self::NumericSuperscript => "上标数字制",
        }
    }

    pub fn citation_style(self) -> CitationStyle {
        match self {
            Self::AuthorYear => CitationStyle::AuthorYear,
            Self::NumericBracket | Self::NumericParen | Self::NumericSuperscript => {
                CitationStyle::Numeric
            }
        }
    }
}

/// 参考文献条目类型（GB/T 7714 文献类型标识）。
///
/// 参考 TaShan-PaperChecker 的 `extract_doc_type_marker`（`[J]/[M]/[N]/[D]/[S]/[P]/[EB/OL]`）
/// 与 anystyle 的 CSL 类型分类，识别常见文献种类。类型主要用于：
/// 1. 年份定位——出版年份优先取类型标识**之后**（出版信息区）的年份，
///    避免标题内年份（如年度报告标题）抢走出版年；
/// 2. 未来报告分级/格式诊断的扩展点（当前 CSV 列保持稳定，不新增列）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceKind {
    /// [J] 期刊文章（含 [J/OL] 在线期刊）
    Journal,
    /// [M] 专著/书籍
    Book,
    /// [C] 论文集/会议录（含析出文献 `//` 连接母体）
    Conference,
    /// [D] 学位论文
    Thesis,
    /// [R] 报告（含 [R/OL] 在线报告）
    Report,
    /// [N] 报纸文章（日期格式 YYYY-MM-DD）
    Newspaper,
    /// [S] 标准（标准编号，多为机构作者/无作者）
    Standard,
    /// [P] 专利
    Patent,
    /// [EB/OL]、[DB/OL]、[CP/OL] 等在线电子载体
    Electronic,
    /// [A] 析出文献
    Analytic,
    /// [Z] 其他类型
    Other,
    /// 未识别到类型标识
    Unknown,
}

#[derive(Debug, Clone)]
pub struct CheckOptions {
    pub citation_style: CitationStyle,
    pub csl: crate::CslMode,
    /// 按指定样式生成文末建议，不参与核查判定或 CSV 导出。
    pub format_references: bool,
    /// 仅对期刊样式未列 DOI 的条目，在末尾补上已确认的原文 DOI。
    pub append_optional_doi: bool,
    pub reference_heading: Option<String>,
    pub reference_end_heading: Option<String>,
    pub revision_view: RevisionView,
    pub numeric_delimiter: NumericDelimiter,
    pub include_notes: bool,
}

impl Default for CheckOptions {
    fn default() -> Self {
        Self {
            citation_style: CitationStyle::Auto,
            csl: crate::CslMode::Off,
            format_references: false,
            append_optional_doi: false,
            reference_heading: None,
            reference_end_heading: None,
            revision_view: RevisionView::Final,
            numeric_delimiter: NumericDelimiter::Bracket,
            include_notes: true,
        }
    }
}

/// 全文阅读使用的表格网格坐标。行列从 1 开始，列号包含空格及横向合并占位。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableCell {
    pub table: usize,
    pub row: usize,
    pub column: usize,
    pub span: usize,
    pub columns: usize,
}

#[derive(Debug, Clone)]
pub struct Paragraph {
    pub table_cell: Option<TableCell>,
    pub text: String,
    pub story: String,
    pub location: String,
    pub block_index: usize,
    pub root_order: Option<usize>,
    pub is_top_level: bool,
    pub style_id: Option<String>,
    pub outline_level: Option<u8>,
    pub auto_number: Option<i32>,
    pub paragraph_id: String,
    pub note_type: Option<String>,
    /// 上标文字在段落可见文本（`Paragraph.text`）中的字节范围，按文本顺序排列。
    /// 数字制上标引文据此定位，供高亮 DOCX 输出使用。
    pub superscript_spans: Vec<(usize, usize)>,
    pub field_codes: Vec<String>,
    pub section: String,
}

#[derive(Debug, Clone)]
pub struct ReferenceEntry {
    pub entry_id: usize,
    pub text: String,
    pub location: String,
    pub paragraph_ids: Vec<String>,
    pub number: Option<i32>,
    pub authors: Vec<String>,
    pub year: Option<String>,
    /// 条目作者列表末尾带 `等` / `et al.`：列表被截断，实际作者可能更多。
    /// 正文用 `等` 引用这类条目时应视为匹配（保守策略见 `match_author_year_citations`）。
    pub authors_more: bool,
    pub used_by: Vec<usize>,
}

impl ReferenceEntry {
    pub fn status(&self) -> ReferenceStatus {
        if self.number.is_none() && (self.authors.is_empty() || self.year.is_none()) {
            ReferenceStatus::Unparseable
        } else if self.used_by.is_empty() {
            ReferenceStatus::Uncited
        } else {
            ReferenceStatus::Cited
        }
    }

    pub(crate) fn key(&self) -> String {
        if let Some(number) = self.number {
            return number.to_string();
        }
        match (self.authors.first(), self.year.as_deref()) {
            (Some(author), Some(year)) => format!("{author} {year}"),
            _ => String::new(),
        }
    }
}

/// 文内引文的匹配状态。序列化字符串与拆分前逐字一致，保证 CSV 内容不变。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
pub enum CitationStatus {
    /// 未匹配（解析后、匹配前的初始状态）
    Unmatched,
    Matched,
    Missing,
    Approximate,
    Ambiguous,
    Unparseable,
}

impl CitationStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unmatched => "未匹配",
            Self::Matched => "已匹配",
            Self::Missing => "缺失条目",
            Self::Approximate => "近似匹配",
            Self::Ambiguous => "歧义",
            Self::Unparseable => "无法解析",
        }
    }
}

/// 参考文献条目的引用状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
pub enum ReferenceStatus {
    Cited,
    Uncited,
    Unparseable,
}

impl ReferenceStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cited => "已引用",
            Self::Uncited => "未被引用",
            Self::Unparseable => "无法解析",
        }
    }
}

/// 报告行的严重性。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowSeverity {
    Info,
    Error,
    Warning,
}

impl RowSeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "信息",
            Self::Error => "错误",
            Self::Warning => "警告",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Citation {
    pub citation_id: usize,
    pub raw: String,
    /// 同段引文共享只读快照。需要独立的段落值时使用 `paragraph.as_ref().clone()`。
    pub paragraph: Arc<Paragraph>,
    /// 原有的展示用名称，区分叙述式与括号式。
    pub kind: String,
    pub(crate) source_format: CitationFormat,
    pub authors: Vec<String>,
    /// 仅登记带点的名字缩写。位置从 0 开始，无法分清姓和缩写时保留 None 供核对。
    pub(crate) initials: Vec<(usize, Option<String>)>,
    /// 同一个首字既可能是姓氏，也可能是引述词。
    pub(crate) alternative_first: Option<String>,
    pub year: Option<String>,
    pub et_al: bool,
    pub number: Option<i32>,
    pub status: CitationStatus,
    pub matched_reference_ids: Vec<usize>,
    pub candidate_reference_ids: Vec<usize>,
    pub message: String,
    /// 引文在段落可见文本（`paragraph.text`）中的字节范围 [start, end)。
    /// 括号式仅含当前分号片段；叙述式从作者名到闭括号；数字制含外框或上标范围。
    /// 无位置信息（如测试构造的引文）为 None，高亮时跳过该引文。
    pub span: Option<(usize, usize)>,
    pub(crate) evidence: Option<std::sync::Arc<CandidateEvidence>>,
    /// 自动格式推断发现该表面引文偏离主格式，或主格式无法确定。
    /// 该标记不改变 `status`，仅供高亮层按格式问题标红。
    pub(crate) format_issue: bool,
}

impl Citation {
    pub fn candidate_evidence(&self) -> Option<&CandidateEvidence> {
        self.evidence.as_deref()
    }

    pub(crate) fn explain(&mut self, evidence: CandidateEvidence) {
        self.message = evidence.message();
        self.evidence = Some(evidence.into());
    }

    /// 返回正文中该引文的实际表面格式。
    pub fn format(&self) -> CitationFormat {
        self.source_format
    }

    pub(crate) fn key(&self) -> String {
        if let Some(number) = self.number {
            return number.to_string();
        }
        match (self.authors.first(), self.year.as_deref()) {
            (Some(first), Some(year)) => {
                let second = self
                    .authors
                    .get(1)
                    .map(|value| format!("、{value}"))
                    .unwrap_or_default();
                format!("{first}{second} {year}")
            }
            _ => String::new(),
        }
    }
}

/// 复核时保留候选来源，避免把同名文献的 DOI 或语言归到另一条。
#[derive(Debug, Clone)]
pub enum LookupSource {
    Reference(usize),
    Field {
        title: Option<String>,
        doi: Option<String>,
    },
}

/// 引擎返回的明细行保留显示字段。手工行请用 `..Default::default()` 补齐
/// 包括 `facts` 在内的新增字段，旧式手工行仅用于只读展示、筛选和导出。
#[derive(Debug, Clone, Default)]
pub struct AuditRow {
    pub facts: Option<AuditFacts>,
    /// 对应关系明细指向原始引文，可取回完整候选集合。
    pub citation_id: Option<usize>,
    pub category: String,
    pub status: String,
    pub severity: String,
    pub citation_style: String,
    pub story: String,
    pub location: String,
    pub paragraph_id: String,
    pub section: String,
    pub raw_text: String,
    pub normalized_key: String,
    pub reference_id: String,
    pub reference_text: String,
    pub candidates: String,
    pub message: String,
    /// 匹配规则触发的证据（仅供界面展示，不写入 CSV）。
    pub evidence: Vec<String>,
    /// 域和疑似漏识别项的检索依据，不写入报告。
    pub lookup_sources: Vec<LookupSource>,
    /// 对应 citation_id 所指原文范围的完整 CSL 建议，仅供复核和复制。
    pub citation_suggestion: Option<String>,
}

impl AuditRow {
    /// 面向界面和 CSV 的简短结论；`message` 始终保留完整底层说明供悬停和追溯。
    pub fn concise_message(&self) -> String {
        match self.engine_kind() {
            Some(AuditKind::DuplicateKey) => "参考文献键重复。".into(),
            Some(AuditKind::MixedFormat) => "文档使用多种引文格式。".into(),
            Some(AuditKind::StyleUncertain) => "主格式不确定，需确认。".into(),
            Some(AuditKind::StyleDeviation) => "偏离推断主格式。".into(),
            Some(AuditKind::Citation(_)) => match self.candidate_evidence() {
                Some(CandidateEvidence::Hints(_)) => "未找到严格匹配，需确认。".into(),
                Some(evidence) => evidence.message(),
                None => self.message.clone(),
            },
            Some(_) => self.message.clone(),
            None => legacy_concise_message(&self.message),
        }
    }

    /// 候选条目为何只作提示而未自动匹配；没有候选条目时返回 `None`。
    pub fn candidate_reason(&self) -> Option<String> {
        if let Some(kind) = self.engine_kind() {
            return match kind {
                AuditKind::Citation(_) => self.candidate_evidence().map(CandidateEvidence::reason),
                _ => (!self.candidates.trim().is_empty() && !self.message.is_empty())
                    .then(|| self.message.clone()),
            };
        }
        self.legacy_candidate_reason()
    }

    fn legacy_candidate_reason(&self) -> Option<String> {
        if self.candidates.trim().is_empty() {
            return None;
        }
        if !self.evidence.is_empty() {
            let reasons = self
                .evidence
                .iter()
                .map(|evidence| {
                    evidence
                        .strip_prefix("候选 ")
                        .and_then(|value| value.split_once('：'))
                        .map(|(_, reason)| reason)
                        .unwrap_or(evidence)
                })
                .filter(|reason| !reason.trim().is_empty())
                .collect::<Vec<_>>();
            if !reasons.is_empty() {
                return Some(reasons.join("；"));
            }
        }

        let message = self.message.trim();
        let candidate_reason = message
            .strip_prefix("未在参考文献列表中找到严格匹配；")
            .or_else(|| message.strip_prefix("未找到严格匹配；"))
            .and_then(|value| value.strip_suffix("需人工核对。"));
        if let Some(reason) = candidate_reason {
            let reason = reason
                .trim()
                .trim_end_matches('。')
                .trim_end_matches('，')
                .trim();
            if !reason.is_empty() {
                return Some(format!("{reason}。"));
            }
        }
        if let Some(reason) = message.strip_suffix("；未自动视为匹配。") {
            return Some(format!("{reason}。"));
        }
        if !message.is_empty() {
            return Some(message.to_owned());
        }
        None
    }
}

fn legacy_concise_message(message: &str) -> String {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed == "引文缺少可比较的作者或年份。" {
        return "缺少作者或年份。".to_owned();
    }
    if trimmed == "多个参考文献具有相同的作者—年份键。" {
        return "作者—年份键重复。".to_owned();
    }
    if trimmed == "首位作者和年份相近，但第二作者不一致；未自动视为匹配。"
    {
        return "作者或年份近似，需确认。".to_owned();
    }
    if trimmed.starts_with("首位作者和年份相近")
        || trimmed.starts_with("同一首位作者同年存在多个")
        || trimmed.starts_with("未找到严格匹配；")
    {
        return trimmed.to_owned();
    }
    if trimmed == "未在参考文献列表中找到匹配条目。" {
        return "未找到对应文献。".to_owned();
    }
    if trimmed.starts_with("未在参考文献列表中找到严格匹配") {
        return "未找到严格匹配，需确认。".to_owned();
    }
    if trimmed == "数字引文缺少编号。" {
        return "缺少编号。".to_owned();
    }
    if trimmed == "参考文献列表存在重复编号。" {
        return "参考文献编号重复。".to_owned();
    }
    if trimmed == "参考文献列表中不存在该编号。" {
        return "未找到对应编号。".to_owned();
    }
    if trimmed == "无法从该条目提取作者—年份键或数字编号。" {
        return "无法提取匹配键。".to_owned();
    }
    if trimmed == "正文中没有对应引文。" {
        return "正文未引用。".to_owned();
    }
    if trimmed == "多个参考文献条目具有相同的可比较键。" {
        return "参考文献键重复。".to_owned();
    }
    if trimmed.starts_with("正文同时出现") {
        return "文档使用多种引文格式。".to_owned();
    }
    if trimmed.starts_with("该引文使用") && trimmed.contains("主格式不确定") {
        return "主格式不确定，需确认。".to_owned();
    }
    if trimmed.starts_with("该引文使用") {
        return "偏离推断主格式。".to_owned();
    }
    message.to_owned()
}

#[derive(Debug, Clone)]
pub struct CheckResult {
    /// 文献区之前、核查范围内的全部非空段落，沿用原稿阅读顺序。
    pub body: Vec<Paragraph>,
    pub bibliography: Vec<crate::BibliographicRecord>,
    pub csl_ranking: Option<crate::CslRanking>,
    pub citation_style: CitationStyle,
    pub reference_heading: Paragraph,
    pub references: Vec<ReferenceEntry>,
    pub citations: Vec<Citation>,
    pub rows: Vec<AuditRow>,
    pub warnings: Vec<String>,
}

impl CheckResult {
    pub fn csl_summary(&self) -> Option<&str> {
        self.rows
            .iter()
            .find(|r| {
                matches!(
                    r.kind(),
                    Some(AuditKind::CslSummary | AuditKind::CslRecommendation)
                )
            })
            .map(|r| r.message.as_str())
    }

    pub fn has_errors(&self) -> bool {
        self.rows
            .iter()
            .any(|row| row.level() == Some(RowSeverity::Error))
    }

    pub fn has_warnings(&self) -> bool {
        self.rows
            .iter()
            .any(|row| row.level() == Some(RowSeverity::Warning))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(message: &str) -> AuditRow {
        AuditRow {
            category: "诊断".to_owned(),
            status: "检查提示".to_owned(),
            severity: "警告".to_owned(),
            citation_style: "自动".to_owned(),
            story: String::new(),
            location: String::new(),
            paragraph_id: String::new(),
            section: String::new(),
            raw_text: String::new(),
            normalized_key: String::new(),
            reference_id: String::new(),
            reference_text: String::new(),
            candidates: String::new(),
            message: message.to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn concise_message_maps_known_templates_and_preserves_unknown_text() {
        assert_eq!(
            row("引文缺少可比较的作者或年份。").concise_message(),
            "缺少作者或年份。"
        );
        assert_eq!(
            row("首位作者和年份相近，但第二作者不一致；未自动视为匹配。").concise_message(),
            "作者或年份近似，需确认。"
        );
        assert_eq!(
            row("未在参考文献列表中找到匹配条目。").concise_message(),
            "未找到对应文献。"
        );
        assert_eq!(
            row("参考文献列表中不存在该编号。").concise_message(),
            "未找到对应编号。"
        );
        assert_eq!(
            row("一条未来新增的诊断说明。").concise_message(),
            "一条未来新增的诊断说明。"
        );
        assert_eq!(
            row(
                "未找到严格匹配；候选 #2：第二作者不一致（引文“brown”；条目“jones”）。需人工核对。"
            )
            .concise_message(),
            "未找到严格匹配；候选 #2：第二作者不一致（引文“brown”；条目“jones”）。需人工核对。"
        );
    }

    #[test]
    fn candidate_reason_prefers_evidence_and_extracts_normal_candidate_reason() {
        let mut evidence_row = row("未在参考文献列表中找到严格匹配；需人工核对。");
        evidence_row.candidates = "#2: Smith J. (2023). A title.".to_owned();
        evidence_row.evidence = vec![
            "候选 #2：作者接近但年份相差 1 年（引文 2024 vs 条目 2023）".to_owned(),
            "候选 #2：引文写 et al. 但条目仅 2 位作者".to_owned(),
        ];
        assert_eq!(
            evidence_row.candidate_reason().as_deref(),
            Some("作者接近但年份相差 1 年（引文 2024 vs 条目 2023）；引文写 et al. 但条目仅 2 位作者")
        );

        let mut normal_row =
            row("未在参考文献列表中找到严格匹配；已列出作者或年份接近的候选条目，需人工核对。");
        normal_row.candidates = "#2: Smith J. (2023). A title.".to_owned();
        assert_eq!(
            normal_row.candidate_reason().as_deref(),
            Some("已列出作者或年份接近的候选条目。")
        );

        let mut detailed_row = row(
            "未找到严格匹配；候选 #2：第二作者不一致（引文“brown”；条目“jones”）。需人工核对。",
        );
        detailed_row.candidates = "#2: Smith J. and Jones P. (2020).".to_owned();
        assert_eq!(
            detailed_row.candidate_reason().as_deref(),
            Some("候选 #2：第二作者不一致（引文“brown”；条目“jones”）。")
        );
    }
}
