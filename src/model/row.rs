//! 核查明细的分类和判定依据。展示字段只在生成行时填写。
use super::{
    AuditRow, CandidateEvidence, Citation, CitationStatus, FormatRule, ReferenceStatus, RowSeverity,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowCategory {
    Citation,
    Reference,
    Diagnostic,
}

impl RowCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Citation => "文内引文",
            Self::Reference => "参考文献",
            Self::Diagnostic => "诊断",
        }
    }
}

/// 引文和文献分别保留各自的状态，包括各自的“无法解析”。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
pub enum AuditKind {
    Citation(CitationStatus),
    Reference(ReferenceStatus),
    DuplicateKey,
    MixedFormat,
    StyleUncertain,
    StyleDeviation,
    PossibleMiss,
    FieldConsistent,
    FieldConflict,
    FieldPending,
    CslCitation,
    CslBibliography,
    CslSummary,
    CslRecommendation,
    CheckNotice,
}

impl AuditKind {
    pub fn category(self) -> RowCategory {
        match self {
            Self::Citation(_) => RowCategory::Citation,
            Self::Reference(_) => RowCategory::Reference,
            _ => RowCategory::Diagnostic,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Citation(status) => status.as_str(),
            Self::Reference(status) => status.as_str(),
            Self::DuplicateKey => "重复参考键",
            Self::MixedFormat => "格式混用",
            Self::StyleUncertain => "主格式不确定",
            Self::StyleDeviation => "偏离主格式",
            Self::PossibleMiss => "疑似漏识别",
            Self::FieldConsistent => "引文字段",
            Self::FieldConflict => "字段冲突",
            Self::FieldPending => "字段待核对",
            Self::CslCitation => "CSL 格式",
            Self::CslBibliography => "文末格式",
            Self::CslSummary => "CSL 规范",
            Self::CslRecommendation => "CSL 推荐",
            Self::CheckNotice => "检查提示",
        }
    }

    pub fn is_format(self) -> bool {
        matches!(
            self,
            Self::MixedFormat
                | Self::StyleUncertain
                | Self::StyleDeviation
                | Self::CslCitation
                | Self::CslBibliography
        )
    }

    pub fn severity(self) -> RowSeverity {
        match self {
            Self::Citation(CitationStatus::Matched)
            | Self::Reference(ReferenceStatus::Cited)
            | Self::FieldConsistent
            | Self::CslSummary
            | Self::CslRecommendation => RowSeverity::Info,
            Self::PossibleMiss | Self::FieldPending | Self::CslBibliography | Self::CheckNotice => {
                RowSeverity::Warning
            }
            Self::Citation(_)
            | Self::Reference(_)
            | Self::DuplicateKey
            | Self::MixedFormat
            | Self::StyleUncertain
            | Self::StyleDeviation
            | Self::FieldConflict
            | Self::CslCitation => RowSeverity::Error,
        }
    }

    /// 仅供外部调用者手工填写的旧式展示行使用。
    fn from_labels(category: &str, status: &str) -> Option<Self> {
        if status == CitationStatus::Unparseable.as_str() {
            return Some(if category == RowCategory::Reference.label() {
                Self::Reference(ReferenceStatus::Unparseable)
            } else {
                Self::Citation(CitationStatus::Unparseable)
            });
        }
        [
            Self::Citation(CitationStatus::Unmatched),
            Self::Citation(CitationStatus::Matched),
            Self::Citation(CitationStatus::Missing),
            Self::Citation(CitationStatus::Approximate),
            Self::Citation(CitationStatus::Ambiguous),
            Self::Reference(ReferenceStatus::Cited),
            Self::Reference(ReferenceStatus::Uncited),
            Self::DuplicateKey,
            Self::MixedFormat,
            Self::StyleUncertain,
            Self::StyleDeviation,
            Self::PossibleMiss,
            Self::FieldConsistent,
            Self::FieldConflict,
            Self::FieldPending,
            Self::CslCitation,
            Self::CslBibliography,
            Self::CslSummary,
            Self::CslRecommendation,
            Self::CheckNotice,
        ]
        .into_iter()
        .find(|k| k.label() == status)
    }
}

/// 引擎生成的分类、关联和证据。报告中的编号字符串仅供显示。
#[derive(Debug, Clone)]
pub struct AuditFacts {
    kind: AuditKind,
    reference_ids: Box<[usize]>,
    diagnostic_citations: Box<[usize]>,
    evidence: Option<std::sync::Arc<CandidateEvidence>>,
    rules: Box<[FormatRule]>,
    field: Option<Box<crate::FieldEvidence>>,
}

impl AuditRow {
    pub(crate) fn new(kind: AuditKind) -> Self {
        Self::default().classified(kind)
    }

    pub(crate) fn classified(mut self, kind: AuditKind) -> Self {
        self.status = kind.label().into();
        self.category = kind.category().label().into();
        self.severity = kind.severity().as_str().into();
        self.facts = Some(AuditFacts {
            kind,
            reference_ids: Box::default(),
            diagnostic_citations: Box::default(),
            evidence: None,
            rules: Box::default(),
            field: None,
        });
        self
    }

    // 仅在本次核查中关联诊断与实际受影响的引文，不改变公开的 citation_id。
    pub(crate) fn with_diagnostic_citations(mut self, group: &[Citation]) -> Self {
        self.facts.as_mut().unwrap().diagnostic_citations =
            group.iter().map(|c| c.citation_id).collect();
        self
    }

    pub(crate) fn diagnostic_citations(&self) -> &[usize] {
        self.facts.as_ref().map_or(&[], |f| &f.diagnostic_citations)
    }

    pub(crate) fn with_field_evidence(mut self, evidence: crate::FieldEvidence) -> Self {
        self.facts.as_mut().unwrap().field = Some(Box::new(evidence));
        self
    }

    pub fn field_evidence(&self) -> Option<&crate::FieldEvidence> {
        self.facts.as_ref()?.field.as_deref()
    }

    pub(crate) fn with_rules(mut self, title: Option<&str>, rules: Vec<FormatRule>) -> Self {
        self.facts.as_mut().unwrap().rules = rules.into();
        self.message = match title {
            Some(name) => format!("{name}。{}", self.format_description()),
            None => self.format_description(),
        };
        self
    }

    pub fn format_rules(&self) -> &[FormatRule] {
        self.facts.as_ref().map_or(&[], |f| &f.rules)
    }

    pub fn format_description(&self) -> String {
        let mut text = self
            .format_rules()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("，");
        if !text.is_empty() {
            text.push('。');
        }
        text
    }

    pub(crate) fn with_references(mut self, ids: impl Into<Box<[usize]>>) -> Self {
        let ids = ids.into();
        self.reference_id = ids
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(";");
        self.facts.as_mut().unwrap().reference_ids = ids;
        self
    }

    pub(crate) fn for_citation(citation: &Citation) -> Self {
        let mut row = Self::new(AuditKind::Citation(citation.status))
            .with_references(citation.matched_reference_ids.as_slice());
        row.citation_id = Some(citation.citation_id);
        row.facts
            .as_mut()
            .unwrap()
            .evidence
            .clone_from(&citation.evidence);
        row
    }

    /// 仅返回引擎的判定。写入资格必须使用此方法。
    pub fn engine_kind(&self) -> Option<AuditKind> {
        self.facts.as_ref().map(|f| f.kind)
    }

    /// 展示和只读筛选兼容旧式手工行。
    pub fn kind(&self) -> Option<AuditKind> {
        self.engine_kind()
            .or_else(|| AuditKind::from_labels(&self.category, &self.status))
    }

    pub fn category(&self) -> Option<RowCategory> {
        if let Some(kind) = self.engine_kind() {
            return Some(kind.category());
        }
        [
            RowCategory::Citation,
            RowCategory::Reference,
            RowCategory::Diagnostic,
        ]
        .into_iter()
        .find(|c| c.label() == self.category)
    }

    pub fn level(&self) -> Option<RowSeverity> {
        if let Some(kind) = self.engine_kind() {
            return Some(kind.severity());
        }
        [RowSeverity::Error, RowSeverity::Warning, RowSeverity::Info]
            .into_iter()
            .find(|s| s.as_str() == self.severity)
    }

    pub fn candidate_evidence(&self) -> Option<&CandidateEvidence> {
        self.facts.as_ref()?.evidence.as_deref()
    }

    /// 引擎行直接借用实际编号。旧式手工行沿用只读检索的多编号格式。
    pub fn reference_ids(&self) -> std::borrow::Cow<'_, [usize]> {
        match &self.facts {
            Some(f) => std::borrow::Cow::Borrowed(&f.reference_ids),
            None => std::borrow::Cow::Owned(
                self.reference_id
                    .split(';')
                    .filter_map(|s| s.parse().ok())
                    .collect(),
            ),
        }
    }

    pub fn single_reference_id(&self) -> Option<usize> {
        match self.reference_ids().as_ref() {
            [id] => Some(*id),
            _ => None,
        }
    }

    pub fn needs_review(&self) -> bool {
        self.level() != Some(RowSeverity::Info) && self.kind() != Some(AuditKind::CheckNotice)
    }

    pub fn pending_confirmation(&self) -> bool {
        match self.kind() {
            Some(AuditKind::Citation(CitationStatus::Approximate | CitationStatus::Ambiguous)) => {
                true
            }
            Some(AuditKind::Citation(CitationStatus::Missing)) => self.facts.as_ref().map_or_else(
                || !self.candidates.trim().is_empty(),
                |f| f.evidence.is_some(),
            ),
            _ => false,
        }
    }
}
