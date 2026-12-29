//! 只核对能由引文原文和本地 CSL 直接确定的规则。
mod bibliography;
mod catalog;
mod check;
#[cfg(windows)]
mod compiler;
mod definition;
mod journal;
mod render;
#[cfg(windows)]
pub mod update;
pub use catalog::{csl_catalog, CslCatalog};
pub use definition::StyleEntry;
use definition::{child, Profile, Syntax};
pub use render::FormattedReference;
mod recommend;
pub use recommend::CslRanking;

use crate::CitationStyle;
use anyhow::{bail, ensure, Context, Result};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CslPreset {
    pub key: &'static str,
    pub label: &'static str,
    xml: &'static str,
}

pub const CSL_PRESETS: &[CslPreset] = &[
    CslPreset {
        key: "apa",
        label: "APA 第 7 版",
        xml: include_str!("../../assets/csl/apa.csl"),
    },
    CslPreset {
        key: "gb-author-date",
        label: "GB/T 7714-2015 著者—出版年",
        xml: include_str!(
            "../../assets/csl/china-national-standard-gb-t-7714-2015-author-date.csl"
        ),
    },
    CslPreset {
        key: "gb-numeric",
        label: "GB/T 7714-2015 顺序编码",
        xml: include_str!("../../assets/csl/china-national-standard-gb-t-7714-2015-numeric.csl"),
    },
    CslPreset {
        key: "journal-of-finance",
        label: "Journal of Finance",
        xml: include_str!("../../assets/csl/journal-of-finance.csl"),
    },
    CslPreset {
        key: "the-quarterly-journal-of-economics",
        label: "The Quarterly Journal of Economics",
        xml: include_str!("../../assets/csl/the-quarterly-journal-of-economics.csl"),
    },
    CslPreset {
        key: "nature",
        label: "Nature",
        xml: include_str!("../../assets/csl/nature.csl"),
    },
    CslPreset {
        key: "science",
        label: "Science",
        xml: include_str!("../../assets/csl/science.csl"),
    },
    CslPreset {
        key: "ieee",
        label: "IEEE",
        xml: include_str!("../../assets/csl/ieee.csl"),
    },
];

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum CslMode {
    #[default]
    Off,
    Recommend,
    Builtin(CslPreset),
    Library(&'static StyleEntry),
    File(PathBuf),
}

impl CslMode {
    pub fn parse(value: &str) -> Result<Self> {
        if value == "recommend" {
            return Ok(Self::Recommend);
        }
        if let Some(style) = CSL_PRESETS.iter().find(|s| s.key == value) {
            return Ok(Self::Builtin(*style));
        }
        let path = PathBuf::from(value);
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("csl"))
        {
            return Ok(Self::File(path));
        }
        let style = csl_catalog().resolve(value)?;
        style.rules()?;
        Ok(Self::Library(style))
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Off => "关闭格式核对",
            Self::Recommend => "推荐相近的期刊样式",
            Self::Builtin(style) => style.label,
            Self::Library(style) => &style.title,
            Self::File(path) => path
                .file_name()
                .and_then(|x| x.to_str())
                .unwrap_or("本地 CSL 文件"),
        }
    }

    pub(crate) fn load(&self) -> Result<Plan> {
        let rules = match self {
            Self::Off => return Ok(Plan::Off),
            Self::Recommend => return Ok(Plan::Recommend),
            Self::Library(style) => Rules::from_entry(style.title.clone(), style)?,
            Self::Builtin(style) => Rules::parse(style.xml)
                .with_context(|| format!("内置样式 {} 读取失败", style.label))?,
            Self::File(path) => {
                let xml = std::fs::read_to_string(path)
                    .with_context(|| format!("无法读取 CSL 文件 {}", path.display()))?;
                Rules::parse(&xml)
                    .with_context(|| format!("无法解析 CSL 文件 {}", path.display()))?
            }
        };
        Ok(Plan::Check(Box::new(rules)))
    }
}

pub(crate) enum Plan {
    Off,
    Check(Box<Rules>),
    Recommend,
}

impl Plan {
    pub(crate) fn target(&self) -> Option<&Rules> {
        if let Self::Check(rules) = self {
            Some(rules)
        } else {
            None
        }
    }
}

pub(crate) struct Rules {
    title: String,
    pub family: CitationStyle,
    profile: Profile,
    bib: Option<definition::BibStyle>,
    source: Option<render::Source>,
}

impl Rules {
    fn new(title: String, profile: Profile) -> Self {
        let family = if profile.numeric {
            CitationStyle::Numeric
        } else {
            CitationStyle::AuthorYear
        };
        Self {
            title,
            family,
            profile,
            bib: None,
            source: None,
        }
    }

    fn from_entry(title: String, s: &StyleEntry) -> Result<Self> {
        let mut rules = Self::new(title, s.rules()?.clone());
        rules.source = Some(render::Source::Library(
            s.parent.as_ref().unwrap_or(&s.key).clone(),
            s.parent
                .as_ref()
                .and_then(|_| render::dependent_language(&s.key)),
        ));
        #[cfg(windows)]
        if let Some(source) = update::source(&s.key) {
            rules.source = Some(source);
        }
        rules.bib = s
            .bib
            .map(|idx| csl_catalog().data.bibliographies[idx].clone());
        Ok(rules)
    }

    fn syntax(&self, chinese: bool) -> &Syntax {
        if chinese {
            if let Some(zh) = &self.profile.chinese {
                return zh;
            }
        }
        &self.profile.latin
    }

    pub(crate) fn extra_delimiter(&self) -> Option<crate::NumericDelimiter> {
        use crate::NumericDelimiter;
        if !self.profile.numeric {
            return None;
        }
        match self.profile.latin.prefix.as_str() {
            "(" | "（" => Some(NumericDelimiter::Paren),
            "" => Some(NumericDelimiter::Superscript),
            _ => None,
        }
    }

    fn parse(xml: &str) -> Result<Self> {
        let doc = roxmltree::Document::parse(xml.trim_start_matches('\u{feff}'))
            .context("CSL XML 无效")?;
        let root = doc.root_element();
        ensure!(
            root.has_tag_name(("http://purl.org/net/xbiblio/csl", "style")),
            "CSL 根元素无效"
        );
        let info = child(root, "info").context("缺少 CSL 样式信息")?;
        let title = child(info, "title")
            .and_then(|t| t.text())
            .context("缺少 CSL 标题")?
            .to_owned();
        if let Some(href) = definition::parent_id(info) {
            let Some(slug) = href
                .strip_prefix("http://www.zotero.org/styles/")
                .or_else(|| href.strip_prefix("https://www.zotero.org/styles/"))
            else {
                bail!("从属样式的父样式不在本地国际库中，请导入独立样式。");
            };
            let parent = csl_catalog()
                .resolve(&format!("intl:{slug}"))
                .context("找不到本地父样式")?;
            let mut rules = Self::from_entry(title, parent)?;
            if let Some(render::Source::Library(_, language) | render::Source::Xml(_, language)) =
                &mut rules.source
            {
                *language = root.attribute("default-locale").map(str::to_owned);
            }
            return Ok(rules);
        }
        let mut rules = Self::new(title, definition::compile(root)?);
        rules.source = Some(render::Source::Xml(
            xml.trim_start_matches('\u{feff}').into(),
            None,
        ));
        rules.bib = definition::bibliography(root);
        Ok(rules)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_bundled_and_local_styles() {
        for style in CSL_PRESETS {
            let rules = CslMode::parse(style.key).unwrap().load().unwrap();
            assert!(!rules.target().unwrap().title.is_empty());
        }
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/csl/apa.csl");
        assert_eq!(
            CslMode::File(path)
                .load()
                .unwrap()
                .target()
                .unwrap()
                .profile
                .latin
                .et_al,
            Some((3, 1))
        );
        assert!(Rules::parse("<style/>").is_err());
        assert!(CslMode::parse("bad.docx").is_err());
    }
}
