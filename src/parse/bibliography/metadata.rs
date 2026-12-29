//! 排版使用文末原始署名，保留大小写、重音和名字首字母。匹配键只供双向核查。
use super::{BibliographicRecord, ReferenceEntry, ReferenceKind};
use regex::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;

static LABEL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(?:[\[［（(]\s*\d+\s*[\]］）)]|\d+[.．)])\s*").unwrap());
pub(crate) fn bibliography_label(text: &str) -> Option<&str> {
    LABEL.find(text).map(|m| m.as_str())
}
static TRUNCATED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:等|et\s+al\.?|…|\.\.\.)\s*[,，.。]*$").unwrap());
static PUBLISHER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[\[［](?:M|D|R)[\]］][.。．]\s*([^：:，,]+)[：:]\s*([^，,]+)[，,]").unwrap()
});
pub(super) static PRESS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\d{4}\)\.\s+(.+)\.\s+([^.]+(?:Press|Publishers))\.?$").unwrap()
});
fn authors(prefix: &str, chinese: bool) -> Option<Vec<Value>> {
    let prefix = LABEL.replace(prefix, "");
    let prefix =
        prefix.trim_matches(|c: char| c.is_whitespace() || "，,。．:：（(《“\"".contains(c));
    if prefix.is_empty() || TRUNCATED.is_match(prefix) {
        return None;
    }
    if chinese {
        return prefix
            .trim_end_matches('.')
            .split(['，', ',', '、', '和', '与', ';', '；'])
            .map(|part| {
                let name = part.trim();
                (name.chars().count() >= 2
                    && name
                        .chars()
                        .all(|c| c.is_alphabetic() || matches!(c, '·' | ' ' | '-')))
                .then(|| json!({"literal":name}))
            })
            .collect();
    }
    let (end, names) = super::latin_byline(prefix)?;
    prefix[end..]
        .trim_matches(['.', '．', '。', ' '])
        .is_empty()
        .then_some(names)
}

impl BibliographicRecord {
    pub(crate) fn render_item(&self, reference: &ReferenceEntry) -> (Value, Vec<&'static str>) {
        let mut data = self.csl_json();
        data["id"] = json!(self.id.to_string());
        data["language"] = json!(if self.chinese { "zh-CN" } else { "en" });
        if let Some(pages) = &self.pages {
            data["page"] = json!(pages.replace(['－', '–', '—', '~', '～', '至'], "-"));
        }
        let mut missing = Vec::new();
        let boundary = self
            .year_span()
            .map(|m| m.start)
            .into_iter()
            .chain(self.title.as_ref().and_then(|title| self.raw.find(title)))
            .min();
        let names = boundary.and_then(|end| authors(&self.raw[..end], self.chinese));
        match names {
            Some(names) if !reference.authors_more => data["author"] = Value::Array(names),
            _ => missing.push("完整作者署名"),
        }
        if self.year.is_none() {
            missing.push("年份");
        }
        if self.title.as_deref().is_none_or(str::is_empty) {
            missing.push("题名");
        }
        if self.doi.is_none() && crate::parse::doi::start(&self.raw).is_some() {
            missing.push("DOI 的边界或内容");
        }
        match self.kind {
            ReferenceKind::Journal => {
                if self.container.is_none() {
                    missing.push("刊名");
                }
                if self.volume.is_none() && self.issue.is_none() && self.pages.is_none() {
                    missing.push("卷期或页码");
                }
            }
            ReferenceKind::Book | ReferenceKind::Thesis | ReferenceKind::Report => {
                if let Some(c) = PUBLISHER.captures(&self.raw) {
                    data["publisher-place"] = json!(c[1].trim());
                    data["publisher"] = json!(c[2].trim());
                } else if let Some(c) = PRESS.captures(&self.raw) {
                    data["publisher"] = json!(c[2].trim());
                } else {
                    missing.push("出版地和出版机构");
                }
            }
            _ => missing.push("文献类型及出版信息"),
        }
        (data, missing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_initials_from_the_first_letter_of_each_family_name() {
        let parsed = authors(
            "Zhang, X., G. Wang, C.W. Zhou, T. J. Smith, and D.Wu.",
            false,
        )
        .unwrap();
        assert_eq!(
            parsed,
            vec![
                json!({"family":"Zhang","given":"X."}),
                json!({"family":"Wang","given":"G."}),
                json!({"family":"Zhou","given":"C.W."}),
                json!({"family":"Smith","given":"T. J."}),
                json!({"family":"Wu","given":"D."}),
            ]
        );
        let parsed = authors("Chen Q., I. Goldstein and W. Jiang.", false).unwrap();
        assert_eq!(parsed[1]["family"], "Goldstein");
        assert_eq!(parsed[2]["family"], "Jiang");
    }
}
