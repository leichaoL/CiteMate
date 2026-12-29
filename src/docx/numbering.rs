//! 编号解析：从 word/numbering.xml 解析多级编号，按出现顺序生成十进制标签。

use anyhow::{Context, Result};
use roxmltree::Document;
use std::collections::HashMap;

use super::xml::{attr, collect_by_name, direct_child, is_named, parse_u8};

#[derive(Debug, Clone)]
pub(crate) struct NumberingDefinition {
    start: i32,
    number_format: String,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct NumberingResolver {
    numbering: HashMap<String, (String, HashMap<u8, i32>)>,
    abstract_levels: HashMap<String, HashMap<u8, NumberingDefinition>>,
    counters: HashMap<(String, u8), i32>,
}

impl NumberingResolver {
    pub(crate) fn from_xml(xml: Option<&str>) -> Result<Self> {
        let Some(xml) = xml else {
            return Ok(Self::default());
        };
        let document = Document::parse(xml).context("无法解析 word/numbering.xml")?;
        let mut abstract_levels = HashMap::new();
        for abstract_number in collect_by_name(&document, "abstractNum") {
            let Some(abstract_id) = attr(abstract_number, "abstractNumId") else {
                continue;
            };
            let mut levels = HashMap::new();
            for level in abstract_number
                .children()
                .filter(|node| is_named(*node, "lvl"))
            {
                let Some(level_index) = attr(level, "ilvl").and_then(parse_u8) else {
                    continue;
                };
                let start = direct_child(level, "start")
                    .and_then(|node| attr(node, "val"))
                    .and_then(|value| value.parse::<i32>().ok())
                    .unwrap_or(1);
                let number_format = direct_child(level, "numFmt")
                    .and_then(|node| attr(node, "val"))
                    .unwrap_or("decimal")
                    .to_owned();
                levels.insert(
                    level_index,
                    NumberingDefinition {
                        start,
                        number_format,
                    },
                );
            }
            abstract_levels.insert(abstract_id.to_owned(), levels);
        }

        let mut numbering = HashMap::new();
        for number in collect_by_name(&document, "num") {
            let Some(number_id) = attr(number, "numId") else {
                continue;
            };
            let Some(abstract_id) =
                direct_child(number, "abstractNumId").and_then(|node| attr(node, "val"))
            else {
                continue;
            };
            let mut overrides = HashMap::new();
            for override_node in number
                .children()
                .filter(|node| is_named(*node, "lvlOverride"))
            {
                let Some(level) = attr(override_node, "ilvl").and_then(parse_u8) else {
                    continue;
                };
                if let Some(start) = direct_child(override_node, "startOverride")
                    .and_then(|node| attr(node, "val"))
                    .and_then(|value| value.parse::<i32>().ok())
                {
                    overrides.insert(level, start);
                }
            }
            numbering.insert(number_id.to_owned(), (abstract_id.to_owned(), overrides));
        }
        Ok(Self {
            numbering,
            abstract_levels,
            counters: HashMap::new(),
        })
    }

    pub(crate) fn next_label(&mut self, number_id: Option<&str>, level: Option<u8>) -> Option<i32> {
        let number_id = number_id?;
        let level = level?;
        let (abstract_id, overrides) = self.numbering.get(number_id)?;
        let definition = self.abstract_levels.get(abstract_id)?.get(&level)?;
        if definition.number_format != "decimal" {
            return None;
        }
        let key = (number_id.to_owned(), level);
        let current = self
            .counters
            .entry(key)
            .and_modify(|value| *value += 1)
            .or_insert_with(|| overrides.get(&level).copied().unwrap_or(definition.start));
        Some(*current)
    }
}
