//! 选定期刊后整批排版。CSL 可改变顺序和同年后缀，结果始终按条目 ID 回填。
use super::Rules;
use crate::{CheckResult, CitationStyle};
use anyhow::{anyhow, ensure, Context, Result};
use rquickjs::{CatchResultExt, Context as JsContext, Runtime};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::ops::Range;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use zip::ZipArchive;

pub(super) enum Source {
    Library(String, Option<String>),
    Xml(String, Option<String>),
}

#[derive(Debug, Clone, Default)]
pub struct FormattedReference {
    pub text: String,
    pub italics: Vec<Range<usize>>,
    pub bold: Vec<Range<usize>>,
    pub automatic_label: Option<String>,
}

#[cfg(windows)]
fn compare_chinese(a: String, b: String) -> i32 {
    use windows::core::w;
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::Globalization::{
        CompareStringEx, NORM_IGNORECASE, NORM_IGNORENONSPACE, NORM_IGNORESYMBOLS,
        SORT_DIGITSASNUMBERS,
    };
    let a: Vec<_> = a.encode_utf16().collect();
    let b: Vec<_> = b.encode_utf16().collect();
    // QuickJS 默认按码位比较，中文样式使用 Windows 简体中文的拼音排序。
    unsafe {
        CompareStringEx(
            w!("zh-CN"),
            NORM_IGNORECASE | NORM_IGNORENONSPACE | NORM_IGNORESYMBOLS | SORT_DIGITSASNUMBERS,
            &a,
            &b,
            None,
            None,
            LPARAM(0),
        )
        .0 - 2
    }
}

#[derive(Deserialize)]
struct Entry {
    ids: Vec<String>,
    html: String,
}

type Bundle = ZipArchive<Cursor<&'static [u8]>>;

fn styles() -> Bundle {
    static STYLES: OnceLock<Bundle> = OnceLock::new();
    STYLES
        .get_or_init(|| {
            let bytes = include_bytes!("../../assets/csl/styles.zip").as_slice();
            ZipArchive::new(Cursor::new(bytes)).expect("已核验的排版样式存档有效")
        })
        .clone()
}

pub(super) const BLOCK_BYTES: usize = 1 << 20;
pub(super) type Locations = HashMap<String, (u32, usize, usize)>;

fn locations() -> &'static Locations {
    static INDEX: OnceLock<Locations> = OnceLock::new();
    INDEX
        .get_or_init(|| serde_json::from_str(&read(&mut styles(), "styles.json").unwrap()).unwrap())
}

fn read_block(bundle: &mut Bundle, number: u32) -> Result<Vec<u8>> {
    let mut compressed = Vec::new();
    bundle
        .by_name(&format!("blocks/{number}.zst"))?
        .read_to_end(&mut compressed)?;
    Ok(zstd::bulk::decompress(&compressed, BLOCK_BYTES)?)
}

// 只在排版时解压样式所在的单个块，保留原始 XML 的字节边界。
fn style_xml(key: &str) -> Result<String> {
    let &(number, start, size) = locations()
        .get(key)
        .with_context(|| format!("缺少排版样式 {key}"))?;
    let bytes = read_block(&mut styles(), number)?;
    let xml = bytes
        .get(start..start + size)
        .context("样式索引超出数据块")?;
    Ok(std::str::from_utf8(xml)?.to_owned())
}

// 一次更新比对中，每个内置块只解压一次。
#[cfg(windows)]
#[derive(Default)]
pub(super) struct Originals(HashMap<u32, Vec<u8>>);

#[cfg(windows)]
impl Originals {
    pub(super) fn get(&mut self, key: &str) -> Result<&str> {
        let &(number, start, size) = locations().get(key).context("缺少内置样式")?;
        let block = match self.0.entry(number) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(read_block(&mut styles(), number)?)
            }
        };
        Ok(std::str::from_utf8(&block[start..start + size])?)
    }
}

pub(super) fn dependent_language(key: &str) -> Option<String> {
    static LANGUAGES: OnceLock<HashMap<String, String>> = OnceLock::new();
    LANGUAGES
        .get_or_init(|| {
            serde_json::from_str(&read(&mut styles(), "languages.json").unwrap()).unwrap()
        })
        .get(key)
        .cloned()
}

fn read(bundle: &mut Bundle, key: &str) -> Result<String> {
    let mut content = String::new();
    bundle
        .by_name(key)
        .with_context(|| key.to_owned())?
        .read_to_string(&mut content)?;
    Ok(content)
}

impl Source {
    fn definition(&self) -> Result<(Value, bool)> {
        let xml = match self {
            Self::Xml(xml, _) => xml.clone(),
            Self::Library(key, _) => style_xml(key)?,
        };
        let doc = roxmltree::Document::parse(xml.trim_start_matches('\u{feff}'))?;
        ensure!(
            super::child(doc.root_element(), "bibliography").is_some(),
            "样式未定义文末参考文献"
        );
        let mut definition = style_node(doc.root_element());
        let language = match self {
            Self::Library(_, lang) | Self::Xml(_, lang) => lang.as_ref(),
        };
        if let Some(lang) = language {
            definition["attrs"]["default-locale"] = json!(lang);
        }
        let prints_doi = doc
            .descendants()
            .any(|node| node.has_tag_name("text") && node.attribute("variable") == Some("DOI"));
        Ok((definition, prints_doi))
    }
}

struct Processor {
    code: String,
    locales: HashMap<String, String>,
}

impl Processor {
    fn load() -> Self {
        let mut zip = ZipArchive::new(Cursor::new(
            include_bytes!("../../assets/csl/processor.zip").as_slice(),
        ))
        .expect("内置 CSL 引擎存档有效");
        let code = read(&mut zip, "citeproc_commonjs.js").unwrap();
        let mut locales = HashMap::new();
        for index in 0..zip.len() {
            let mut file = zip.by_index(index).unwrap();
            if let Some(tag) = file
                .name()
                .expect("内置 CSL 文件名有效")
                .strip_prefix("locales-")
                .and_then(|s| s.strip_suffix(".xml"))
            {
                let tag = tag.to_owned();
                let mut xml = String::new();
                file.read_to_string(&mut xml).unwrap();
                locales.insert(tag, xml);
            }
        }
        Self { code, locales }
    }

    fn bibliography(
        &self,
        style: Value,
        prints_doi: bool,
        mut items: Vec<Value>,
    ) -> Result<(Vec<Entry>, HashSet<String>)> {
        let entries = self.render(&style, &items)?;
        let mut required = HashSet::new();
        if prints_doi {
            // 只用另一次排版判断缺少编号的条目会走哪条样式分支。探测文字不进入建议。
            const MARKER: &str = "citematedoiprobe";
            items.retain(|item| item.get("DOI").is_none());
            if !items.is_empty() {
                for item in &mut items {
                    item["DOI"] = json!(MARKER);
                }
                for entry in self.render(&style, &items)? {
                    if entry.html.to_ascii_lowercase().contains(MARKER) {
                        required.extend(entry.ids);
                    }
                }
            }
        }
        Ok((entries, required))
    }

    fn render(&self, definition: &Value, items: &[Value]) -> Result<Vec<Entry>> {
        let rt = Runtime::new()?;
        rt.set_max_stack_size(4 * 1024 * 1024);
        rt.set_memory_limit(384 * 1024 * 1024);
        let start = Instant::now();
        rt.set_interrupt_handler(Some(Box::new(move || {
            start.elapsed() > Duration::from_secs(20)
        })));
        let ctx = JsContext::full(&rt)?;
        let input = json!({"style": definition, "items": items}).to_string();
        let output = ctx.with(|ctx| -> Result<String> {
            let globals = ctx.globals();
            globals.set("module", rquickjs::Object::new(ctx.clone())?)?;
            globals.set("input", input)?;
            #[cfg(windows)]
            globals.set(
                "compareChinese",
                rquickjs::Function::new(ctx.clone(), compare_chinese)?,
            )?;
            let locales = rquickjs::Object::new(ctx.clone())?;
            for (tag, xml) in &self.locales {
                locales.set(tag.as_str(), xml.as_str())?;
            }
            globals.set("locales", locales)?;
            ctx.eval::<(), _>(self.code.as_bytes())
                .catch(&ctx)
                .map_err(|e| anyhow!("{e}"))?;
            ctx.eval::<String, _>(include_str!("render.js"))
                .catch(&ctx)
                .map_err(|e| anyhow!("{e}"))
        })?;
        Ok(serde_json::from_str(&output)?)
    }
}

fn style_node(node: roxmltree::Node<'_, '_>) -> Value {
    let attrs = node
        .attributes()
        .map(|a| {
            let name = if a.namespace() == Some("http://www.w3.org/XML/1998/namespace") {
                format!("xml:{}", a.name())
            } else {
                a.name().to_string()
            };
            (name, Value::String(a.value().to_owned()))
        })
        .collect::<serde_json::Map<_, _>>();
    let mut children: Vec<_> = node
        .children()
        .filter(|n| n.is_element())
        .map(style_node)
        .collect();
    if children.is_empty() {
        // 空分支中的缩进和注释不是排版指令。空术语本身仍有含义。
        let text = node.text().unwrap_or("");
        if node.has_tag_name("term") || !text.trim().is_empty() {
            children.push(json!(text));
        }
    }
    json!({"name": node.tag_name().name(), "attrs":attrs, "children":children})
}

impl CheckResult {
    /// 只切换额外补上的编号，保持期刊原有的格式、编号和斜体范围。
    pub fn set_optional_doi(&mut self, append: bool) {
        for rec in &mut self.bibliography {
            let (Some(false), Some(Ok(s))) = (rec.doi_required, &mut rec.suggestion) else {
                continue;
            };
            let Some(suffix) = crate::parse::doi::addition(&rec.raw) else {
                continue;
            };
            if let Some(base) = s.text.strip_suffix(&suffix) {
                if !append {
                    s.text.truncate(base.len());
                }
            } else if append {
                s.text.push_str(&suffix);
            }
        }
    }
}

impl FormattedReference {
    pub fn has_doi(&self) -> bool {
        crate::parse::doi::start(&self.text).is_some()
    }

    fn parse(html: &str, automatic_number: bool) -> Result<Self> {
        let doc = roxmltree::Document::parse(html)?;
        let mut out = Self::default();
        for node in doc.descendants().filter(|n| n.is_text()) {
            let text = node.text().unwrap();
            if text.contains('\n') && text.trim().is_empty() {
                continue;
            }
            if node.parent_element().is_some_and(|n| {
                n.attribute("class") == Some("csl-right-inline") && n.first_child() == Some(node)
            }) && !out.text.ends_with(char::is_whitespace)
                && !text.starts_with(char::is_whitespace)
            {
                out.text.push(' ');
            }
            let start = out.text.len();
            out.text.push_str(text);
            for (tag, spans) in [("i", &mut out.italics), ("b", &mut out.bold)] {
                if node.ancestors().any(|n| n.has_tag_name(tag)) {
                    spans.push(start..out.text.len());
                }
            }
        }
        if automatic_number {
            if let Some(label) = crate::parse::bibliography_label(&out.text) {
                let end = label.len();
                out.automatic_label = Some(label.trim().to_owned());
                out.text.drain(..end);
                for spans in [&mut out.italics, &mut out.bold] {
                    spans.retain_mut(|range| {
                        if range.end <= end {
                            return false;
                        }
                        *range = range.start.saturating_sub(end)..range.end - end;
                        true
                    });
                }
            }
        }
        ensure!(
            !out.text.trim().is_empty() && !out.text.contains("CSL STYLE ERROR"),
            "样式未生成有效条目"
        );
        Ok(out)
    }
}

impl Rules {
    pub(crate) fn format_references(&self, result: &mut CheckResult) {
        let records = &mut result.bibliography;
        let mut items = Vec::new();
        for (rec, reference) in records.iter_mut().zip(&result.references) {
            let (item, missing) = rec.render_item(reference);
            if !missing.is_empty() {
                rec.suggestion = Some(Err(format!("请核对或补充{}。", missing.join("、"))));
            }
            items.push(item);
        }
        if records.is_empty() {
            return;
        }
        if self.family == CitationStyle::Numeric {
            items.sort_by_key(|item| {
                let id = item["id"].as_str().unwrap().parse::<usize>().unwrap();
                result.references[id - 1]
                    .used_by
                    .first()
                    .copied()
                    .unwrap_or(usize::MAX)
            });
        }
        static PROCESSOR: OnceLock<Processor> = OnceLock::new();
        // APA 等样式的嵌套宏需要比 Windows 默认工作线程更大的栈。
        let rendered =
            self.source
                .as_ref()
                .unwrap()
                .definition()
                .and_then(|(style, prints_doi)| {
                    std::thread::Builder::new()
                        .stack_size(8 * 1024 * 1024)
                        .spawn(move || {
                            PROCESSOR
                                .get_or_init(Processor::load)
                                .bibliography(style, prints_doi, items)
                        })?
                        .join()
                        .expect("CSL 排版线程")
                });
        match rendered {
            Ok((entries, missing_doi)) => {
                for entry in entries {
                    let [key] = entry.ids.as_slice() else {
                        continue;
                    };
                    let Ok(id) = key.parse::<usize>() else {
                        continue;
                    };
                    let Some(rec) = id.checked_sub(1).and_then(|i| records.get_mut(i)) else {
                        continue;
                    };
                    if missing_doi.contains(key) {
                        rec.doi_required = Some(true);
                        let mut reason =
                            "期刊样式要求 DOI，原文未识别到完整编号。请核实并补充后重新核查。"
                                .to_owned();
                        if let Some(Err(other)) = &rec.suggestion {
                            reason.push_str(other);
                        }
                        rec.suggestion = Some(Err(reason));
                    } else {
                        let formatted = FormattedReference::parse(
                            &entry.html,
                            rec.automatic_number,
                        )
                        .and_then(|formatted| {
                            let required = formatted.has_doi()
                                || rec.doi.as_ref().is_some_and(|d| formatted.text.contains(d));
                            rec.doi_required = Some(required);
                            if required {
                                let original =
                                    rec.doi.as_deref().context("请核对原稿中的 DOI。")?;
                                ensure!(
                                    formatted.text.matches(original).nth(1).is_none(),
                                    "同一条建议多次列出 DOI，请核对期刊的双语著录要求和原文。"
                                );
                                let rendered = crate::parse::doi::printed(&formatted.text)
                                    .context("建议中的 DOI 边界不清，请核对。")?;
                                ensure!(
                                    rendered.eq_ignore_ascii_case(original),
                                    "建议中的 DOI 与原文不同，请核对。"
                                );
                            }
                            Ok(formatted)
                        });
                        rec.suggestion.get_or_insert_with(|| {
                            formatted.map_err(|e| format!("请核对排版结果。{e}"))
                        });
                    }
                }
                for rec in records {
                    rec.suggestion
                        .get_or_insert_with(|| Err("样式未生成独立条目，请核对原文。".into()));
                }
            }
            Err(e) => {
                let reason = format!("此样式无法生成文末写法。{e:#}");
                for rec in records {
                    rec.suggestion.get_or_insert_with(|| Err(reason.clone()));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn journal_doi_is_decided_by_the_branch_for_each_entry() {
        let xml = r#"<style xmlns="http://purl.org/net/xbiblio/csl" version="1.0" class="in-text">
        <info><title>示例</title><id>https://example.org/mixed</id></info>
        <macro name="link"><choose><if type="article-journal" variable="DOI" match="all">
        <text variable="DOI" prefix="https://doi.org/"/></if></choose></macro>
        <citation><layout><text variable="title"/></layout></citation>
        <bibliography><sort><key variable="title"/></sort><layout delimiter=". ">
        <text variable="title"/><text macro="link"/></layout></bibliography></style>"#;
        let (style, prints_doi) = Source::Xml(xml.to_owned(), None).definition().unwrap();
        let items = vec![
            json!({"id":"1","type":"book","title":"Some book"}),
            json!({"id":"2","type":"article-journal","title":"Any article"}),
            json!({"id":"3","type":"book","title":"Other book","DOI":"10.1234/book"}),
            json!({"id":"4","type":"article-journal","title":"Last article","DOI":"10.1234/paper"}),
        ];
        let (entries, missing) = Processor::load()
            .bibliography(style, prints_doi, items)
            .unwrap();
        assert_eq!(missing, HashSet::from(["2".to_owned()]));
        assert_eq!(entries.len(), 4);
        for e in entries {
            assert!(!e.html.contains("citematedoiprobe"));
            assert!(!e.html.contains("10.1234/book"));
            assert_eq!(
                e.html.contains("https://doi.org/10.1234/paper"),
                e.ids[0] == "4"
            );
        }
    }

    #[test]
    fn automatic_number_is_not_copied_twice() {
        let entry = FormattedReference::parse(r#"<div><div class="csl-left-margin">[12]</div><div class="csl-right-inline">王林. <i>Journal</i>.</div></div>"#, true).unwrap();
        assert_eq!(entry.automatic_label.as_deref(), Some("[12]"));
        assert_eq!(entry.text, "王林. Journal.");
        assert_eq!(&entry.text[entry.italics[0].clone()], "Journal");
    }

    #[test]
    fn every_available_style_has_an_embedded_original_or_parent() {
        let mut bundle = styles();
        let mut entries: Vec<_> = locations().iter().collect();
        entries.sort_by_key(|(_, location)| **location);
        let mut loaded = None;
        let mut block = Vec::new();
        for (key, &(number, start, size)) in entries {
            if loaded != Some(number) {
                block = read_block(&mut bundle, number).unwrap();
                loaded = Some(number);
            }
            let xml = std::str::from_utf8(&block[start..start + size])
                .unwrap()
                .trim_start_matches('\u{feff}');
            let doc = roxmltree::Document::parse(xml).unwrap_or_else(|e| panic!("{key} {e}"));
            assert!(doc.root_element().has_tag_name("style"), "{key}");
        }
        for style in crate::csl_catalog()
            .entries()
            .iter()
            .filter(|s| s.available())
        {
            let key = style.parent.as_ref().unwrap_or(&style.key);
            assert!(locations().contains_key(key), "{key}");
        }
        assert!(dependent_language("intl:2d-materials").is_some());
    }
}
