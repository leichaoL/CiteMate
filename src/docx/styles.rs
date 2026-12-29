//! 样式目录：从 word/styles.xml 解析段落样式，解析标题层级与编号属性。

use anyhow::{Context, Result};
use roxmltree::Document;
use std::collections::{HashMap, HashSet};

use super::xml::{attr, collect_by_name, direct_child, parse_u8};

#[derive(Debug, Clone, Default)]
pub(crate) struct StyleDefinition {
    name: String,
    based_on: Option<String>,
    outline_level: Option<u8>,
    number_id: Option<String>,
    number_level: Option<u8>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct StyleCatalog {
    definitions: HashMap<String, StyleDefinition>,
}

impl StyleCatalog {
    pub(crate) fn from_xml(xml: Option<&str>) -> Result<Self> {
        let Some(xml) = xml else {
            return Ok(Self::default());
        };
        let document = Document::parse(xml).context("无法解析 word/styles.xml")?;
        let mut definitions = HashMap::new();
        for style in collect_by_name(&document, "style") {
            if attr(style, "type") != Some("paragraph") {
                continue;
            }
            let Some(style_id) = attr(style, "styleId") else {
                continue;
            };
            let ppr = direct_child(style, "pPr");
            let number_props = ppr.and_then(|node| direct_child(node, "numPr"));
            let definition = StyleDefinition {
                name: direct_child(style, "name")
                    .and_then(|node| attr(node, "val"))
                    .unwrap_or_default()
                    .to_owned(),
                based_on: direct_child(style, "basedOn")
                    .and_then(|node| attr(node, "val"))
                    .map(str::to_owned),
                outline_level: ppr
                    .and_then(|node| direct_child(node, "outlineLvl"))
                    .and_then(|node| attr(node, "val"))
                    .and_then(parse_u8),
                number_id: number_props
                    .and_then(|node| direct_child(node, "numId"))
                    .and_then(|node| attr(node, "val"))
                    .map(str::to_owned),
                number_level: number_props
                    .and_then(|node| direct_child(node, "ilvl"))
                    .and_then(|node| attr(node, "val"))
                    .and_then(parse_u8),
            };
            definitions.insert(style_id.to_owned(), definition);
        }
        Ok(Self { definitions })
    }

    pub(crate) fn outline_level(&self, style_id: Option<&str>) -> Option<u8> {
        let mut visited = HashSet::new();
        self.resolve_outline(style_id, &mut visited)
    }

    fn resolve_outline(&self, style_id: Option<&str>, visited: &mut HashSet<String>) -> Option<u8> {
        let style_id = style_id?;
        if !visited.insert(style_id.to_owned()) {
            return None;
        }
        let definition = self.definitions.get(style_id)?;
        if definition.outline_level.is_some() {
            return definition.outline_level;
        }
        super::xml::heading_level_from_name(&definition.name)
            .or_else(|| self.resolve_outline(definition.based_on.as_deref(), visited))
    }

    pub(crate) fn numbering_properties(&self, style_id: Option<&str>) -> Option<(String, u8)> {
        let mut visited = HashSet::new();
        self.resolve_numbering(style_id, &mut visited)
    }

    fn resolve_numbering(
        &self,
        style_id: Option<&str>,
        visited: &mut HashSet<String>,
    ) -> Option<(String, u8)> {
        let style_id = style_id?;
        if !visited.insert(style_id.to_owned()) {
            return None;
        }
        let definition = self.definitions.get(style_id)?;
        if let Some(number_id) = &definition.number_id {
            return Some((number_id.clone(), definition.number_level.unwrap_or(0)));
        }
        self.resolve_numbering(definition.based_on.as_deref(), visited)
    }
}
