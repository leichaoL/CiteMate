//! 格式差异保存期望值和实际依据。复核分组、摘要和写法建议共用同一记录。
use super::{CitationFormat, CitationStyle};
use std::fmt::{self, Display};

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize)]
pub enum FormatRule {
    Mixed {
        primary: CitationStyle,
        formats: Vec<CitationFormat>,
    },
    OtherStyle {
        primary: CitationStyle,
        formats: Vec<CitationFormat>,
    },
    CitationFamily(CitationStyle, CitationFormat),
    Superscript(bool),
    NumberSequence(String),
    NarrativeYear,
    YearDelimiter(String),
    NameJoin(&'static str),
    YearSuffix {
        year: String,
        alternatives: Vec<String>,
    },
    TooFewForEtAl {
        count: u32,
        minimum: u32,
    },
    AbbreviateAuthors(u32),
    HangingIndent,
    ItalicJournal,
    Doi {
        prefix: String,
        doi: String,
    },
    EntryLabel {
        id: usize,
        label: String,
    },
    FinalPunctuation(char),
    AbbreviateByline {
        minimum: usize,
        keep: usize,
    },
    YearOrder {
        previous: String,
        current: String,
    },
    YearBeforeTitle(bool),
    YearAsciiParentheses,
    YearWideParentheses,
    YearWithoutParentheses,
    TitleBookMarks,
    TitleQuotes,
    TitleWithoutMarks,
    JournalMarker(bool),
    JournalBookMarks(bool),
    IssueOrdinal,
    IssueWideParentheses,
    IssueAsciiParentheses,
    PageRange(String),
    SpaceBeforePages(bool),
    MissingPages,
    Unnumbered,
}

pub(crate) fn format_labels(formats: &[CitationFormat]) -> String {
    formats
        .iter()
        .map(|f| f.label())
        .collect::<Vec<_>>()
        .join("、")
}

impl Display for FormatRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mixed { primary, formats } => {
                write!(
                    f,
                    "正文同时出现{}；按严格唯一匹配数量、匹配比例和出现数量",
                    format_labels(formats)
                )?;
                if *primary == CitationStyle::Auto {
                    f.write_str("仍无法推断唯一主格式")
                } else {
                    write!(f, "推断主格式为{}", primary.label())
                }
            }
            Self::OtherStyle { primary, formats } => {
                write!(f, "该引文使用{}", format_labels(formats))?;
                if *primary == CitationStyle::Auto {
                    f.write_str("；文档中存在多种格式，主格式不确定")
                } else {
                    write!(f, "，推断主格式为{}", primary.label())
                }
            }
            Self::CitationFamily(expected, actual) => write!(
                f,
                "要求{}，实际为{}",
                expected.report_value(),
                actual.label()
            ),
            Self::Superscript(true) => f.write_str("编号应设为上标"),
            Self::Superscript(false) => f.write_str("编号应使用常规基线"),
            Self::NumberSequence(expected) => write!(f, "按当前编号应写作 {expected}"),
            Self::NarrativeYear => f.write_str("作者应在年份的圆括号外"),
            Self::YearDelimiter(delim) => write!(f, "作者与年份的分隔应为“{delim}”"),
            Self::NameJoin(join) => write!(f, "两位作者之间应使用“{join}”"),
            Self::YearSuffix { year, alternatives } => write!(
                f,
                "年份 {year} 缺少消歧后缀，需核对 {}",
                alternatives.join("、")
            ),
            Self::TooFewForEtAl { count, minimum } => {
                write!(f, "条目有 {count} 位作者，样式从 {minimum} 位起省略作者")
            }
            Self::AbbreviateAuthors(keep) => {
                write!(f, "样式要求保留前 {keep} 位作者并使用省略标记")
            }
            Self::HangingIndent => f.write_str("按样式设置文末悬挂缩进"),
            Self::ItalicJournal => f.write_str("英文刊名应使用斜体"),
            Self::Doi { prefix, doi } => write!(f, "DOI 应写作 {prefix}{doi}"),
            Self::EntryLabel { id, label } => write!(f, "文末第 {id} 条应以 {label} 编号"),
            Self::FinalPunctuation(end) => write!(f, "句末应为“{end}”"),
            Self::AbbreviateByline { minimum, keep } => write!(
                f,
                "文末作者达到 {minimum} 位，按样式保留前 {keep} 位并省略其余作者"
            ),
            Self::YearOrder { previous, current } => write!(
                f,
                "同组作者的年份应升序，上一条为 {previous}，本条为 {current}"
            ),
            Self::YearBeforeTitle(true) => f.write_str("年份应置于题名前"),
            Self::YearBeforeTitle(false) => f.write_str("年份应置于题名后"),
            Self::YearAsciiParentheses => f.write_str("年份应用半角圆括号"),
            Self::YearWideParentheses => f.write_str("年份应用全角圆括号"),
            Self::YearWithoutParentheses => f.write_str("年份不加圆括号"),
            Self::TitleBookMarks => f.write_str("篇名应使用书名号"),
            Self::TitleQuotes => f.write_str("篇名应使用中文双引号"),
            Self::TitleWithoutMarks => f.write_str("篇名应去掉引号或书名号"),
            Self::JournalMarker(true) => f.write_str("篇名后应标注 [J]"),
            Self::JournalMarker(false) => f.write_str("该样式的期刊文章不标 [J]"),
            Self::JournalBookMarks(true) => f.write_str("刊名应使用书名号"),
            Self::JournalBookMarks(false) => f.write_str("刊名应去掉书名号"),
            Self::IssueOrdinal => f.write_str("期号应写成“第…期”"),
            Self::IssueWideParentheses => f.write_str("请使用全角期号括号，例如 16（3）"),
            Self::IssueAsciiParentheses => f.write_str("请核对卷号和期号，例如 16(3)"),
            Self::PageRange(sep) => write!(f, "页码范围应使用“{sep}”"),
            Self::SpaceBeforePages(true) => f.write_str("页码前冒号后应留一个空格"),
            Self::SpaceBeforePages(false) => f.write_str("页码前冒号后应去掉空格"),
            Self::MissingPages => f.write_str("样例列出起止页码，请核实页码或文章编号"),
            Self::Unnumbered => f.write_str("该样式的文末条目不标序号"),
        }
    }
}
