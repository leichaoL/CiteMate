//! 记录命中规则和比较值，保留候选条目与仅用于说明的线索之间的区别。
use std::fmt::{self, Display};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
pub enum ComparedField {
    FirstAuthor,
    Year,
    SecondAuthor,
    ThirdAuthor,
    /// 从第 4 位开始，序号与文稿中的位置一致。
    LaterAuthor(usize),
}

impl Display for ComparedField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::FirstAuthor => "首位作者",
            Self::Year => "年份",
            Self::SecondAuthor => "第二作者",
            Self::ThirdAuthor => "第三作者",
            Self::LaterAuthor(n) => return write!(f, "第 {n} 位作者"),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub enum CandidateDifference {
    Different(ComparedField, String, String),
    OnlyInCitation(ComparedField, String),
    OnlyInReference(ComparedField, String),
    SimilarFirstAuthor(String, String),
    YearSuffix(String, String),
    DifferentInitials(usize, String, String),
    UnconfirmedInitials(usize),
    UnclearByline,
    EtAlCount(usize),
    AdditionalAuthors(usize),
    UnconfirmedKey,
}

impl Display for CandidateDifference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Different(field, cited, found) => {
                write!(f, "{field}不一致（引文“{cited}”；条目“{found}”）")
            }
            Self::OnlyInCitation(field, cited) => {
                write!(f, "参考文献条目缺少{field}（引文为“{cited}”）")
            }
            Self::OnlyInReference(field, found) => {
                write!(f, "正文引文缺少{field}（条目为“{found}”）")
            }
            Self::SimilarFirstAuthor(cited, found) => write!(
                f,
                "首位作者写法近似但不完全一致（引文“{cited}”；条目“{found}”）"
            ),
            Self::YearSuffix(cited, found) => {
                write!(f, "年份后缀不一致（引文“{cited}”；条目“{found}”）")
            }
            Self::DifferentInitials(position, cited, found) => write!(
                f,
                "第 {position} 位作者的名字首字母不一致（引文“{cited}”，条目“{}”）",
                found.to_uppercase()
            ),
            Self::UnconfirmedInitials(position) => write!(
                f,
                "第 {position} 位作者的名字首字母无法核实，请对照完整署名"
            ),
            Self::UnclearByline => f.write_str("无法区分作者的姓和名字缩写，请对照完整署名"),
            Self::EtAlCount(count) => write!(
                f,
                "作者数量不一致，文末仅识别出 {count} 位作者，无法核实“等”或“et al.”所指的其他作者"
            ),
            Self::AdditionalAuthors(count) => write!(
                f,
                "作者数量不一致，正文列出 {count} 位作者且未用“等”或“et al.”，文末还有其他作者"
            ),
            Self::UnconfirmedKey => f.write_str("作者—年份键接近，但仍存在未能自动确认的差异"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub enum CandidateHint {
    AdjacentYear(i32, i32),
    SingleAuthor,
    SimilarSecondAuthor(String, String),
    FewerAuthors(usize),
    LowercaseInitial(String),
    OrganizationAbbreviations(Vec<String>),
}

impl Display for CandidateHint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AdjacentYear(cited, found) => {
                write!(f, "作者接近但年份相差 1 年（引文 {cited} vs 条目 {found}）")
            }
            Self::SingleAuthor => {
                f.write_str("引文写“等/et al.”但条目仅列出 1 位作者，请确认是否漏列")
            }
            Self::SimilarSecondAuthor(cited, found) => {
                write!(f, "第二作者近似（{cited} ≈ {found}）")
            }
            Self::FewerAuthors(count) => write!(f, "条目作者数少于引文（引文 {count} 位作者）"),
            Self::OrganizationAbbreviations(names) => write!(
                f,
                "文末署名列出机构简称（{}），年份和顺序一致，请核对机构全称",
                names.join("、")
            ),
            Self::LowercaseInitial(surname) => write!(
                f,
                "条目首作者为小写首字母写法（{surname}），未被自动解析为作者，需人工核对"
            ),
        }
    }
}

/// 同一引文的候选依据。编号是本次核查的文献 ID。入选范围以
/// `Citation.candidate_reference_ids` 为准，说明可提到额外的文献。
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub enum CandidateEvidence<R = usize> {
    SameAuthorYear(Vec<R>),
    AuthorBoundary(Vec<R>),
    /// 未带后缀的条目可能是唯一入选项，说明仍列出同一基础年份的前三条例子。
    MissingSuffix {
        selected: Vec<R>,
        examples: Vec<R>,
    },
    JoinedAuthors(Vec<R>),
    RepeatedNumber(i32, Vec<R>),
    Compared(Vec<(R, Vec<CandidateDifference>)>),
    /// 按触发顺序保存，单篇文献可对应多条提示。
    Hints(Vec<(R, CandidateHint)>),
}

fn numbers(ids: &[usize], limit: usize) -> String {
    ids.iter()
        .take(limit)
        .map(|id| format!("#{id}"))
        .collect::<Vec<_>>()
        .join("、")
}

fn comparisons(items: &[(usize, Vec<CandidateDifference>)]) -> String {
    items
        .iter()
        .map(|(id, reasons)| {
            let details = reasons
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("；");
            format!("候选 #{id}：{details}")
        })
        .collect::<Vec<_>>()
        .join("；")
}

impl CandidateEvidence {
    /// 跨次核查时可把本次文献 ID 置换为条目内容，保留逐条关联的证据。
    pub fn map_references<R>(&self, get: impl Fn(usize) -> R) -> CandidateEvidence<R> {
        use CandidateEvidence::*;
        let list = |ids: &[usize]| ids.iter().copied().map(&get).collect();
        match self {
            SameAuthorYear(ids) => SameAuthorYear(list(ids)),
            AuthorBoundary(ids) => AuthorBoundary(list(ids)),
            MissingSuffix { selected, examples } => MissingSuffix {
                selected: list(selected),
                examples: list(examples),
            },
            JoinedAuthors(ids) => JoinedAuthors(list(ids)),
            RepeatedNumber(number, ids) => RepeatedNumber(*number, list(ids)),
            Compared(data) => Compared(
                data.iter()
                    .map(|(id, why)| (get(*id), why.clone()))
                    .collect(),
            ),
            Hints(data) => Hints(
                data.iter()
                    .map(|(id, why)| (get(*id), why.clone()))
                    .collect(),
            ),
        }
    }

    pub(crate) fn hint_lines(&self) -> Vec<String> {
        match self {
            Self::Hints(items) => items
                .iter()
                .map(|(id, reason)| format!("候选 #{id}：{reason}"))
                .collect(),
            _ => Vec::new(),
        }
    }

    pub(crate) fn message(&self) -> String {
        match self {
            Self::SameAuthorYear(ids) => format!("多个参考文献与该引文的首位作者和年份相同（候选：{}），无法确定唯一条目。", numbers(ids, ids.len())),
            Self::AuthorBoundary(ids) => format!("首字可能是姓氏或引述词，两种读法都有同年文献。请核对署名和题名（候选：{}）。", numbers(ids, ids.len())),
            Self::MissingSuffix { examples, .. } => format!("同一首位作者同年存在多个带 a/b 后缀的条目（候选：{}），引文未提供年份后缀，无法确定唯一条目。", numbers(examples, 3)),
            Self::JoinedAuthors(ids) => format!("连字符并列作者写法对应多个同年参考文献条目（候选：{}），无法确定唯一条目。", numbers(ids, 3)),
            Self::RepeatedNumber(number, ids) => format!("参考文献编号 [{number}] 重复（对应条目：{}），无法确定唯一参考文献。", numbers(ids, 3)),
            Self::Compared(items) => format!("未找到严格匹配；{}。需人工核对。", comparisons(items)),
            Self::Hints(_) => format!("未在参考文献列表中找到严格匹配；{}。需人工核对。", self.hint_lines().join("；")),
        }
    }

    pub(crate) fn reason(&self) -> String {
        match self {
            Self::Hints(items) => items
                .iter()
                .map(|(_, h)| h.to_string())
                .collect::<Vec<_>>()
                .join("；"),
            Self::Compared(items) => format!("{}。", comparisons(items)),
            _ => self.message(),
        }
    }
}
