//! 解析层：参考区识别、参考文献条目解析、文内引文解析。

mod bibliography;
pub(crate) use bibliography::bibliography_label;
pub use bibliography::BibliographicRecord;
mod citation;
pub mod corrections;
pub(crate) mod doi;
mod normalize;
mod reference;
mod regexes;
mod review;

use anyhow::{Context, Result};

use crate::model::{CheckOptions, CitationStyle, ExtractedDocument, ParsedDocument};

pub(crate) use regexes::{english_et_al_re, lowercase_initial_first_author_re, NAME_DASHES};

#[cfg(test)]
pub(crate) use citation::{
    balanced_parentheses, looks_like_author_expression, parse_author_expression,
};
pub(crate) use citation::{expand_numeric_content, parse_citations};
pub(crate) use normalize::{base_year, first_year, normalize_surname};
#[cfg(test)]
pub(crate) use reference::parse_author_year_reference;
pub(crate) use reference::{
    build_reference_entries, find_reference_end, find_reference_heading, organization_at_end,
    printed_abbreviations, printed_full_name, reference_initials,
};

/// 顶层段落用于划分参考区，正文保留嵌套段落及所选的注释。
pub(crate) fn parse_document(
    document: ExtractedDocument,
    options: &CheckOptions,
    target: Option<&crate::csl::Rules>,
    edits: &mut corrections::Corrections,
) -> Result<ParsedDocument> {
    let ExtractedDocument {
        layouts,
        paragraphs,
        mut citation_fields,
        mut warnings,
    } = document;
    let top_level: Vec<_> = paragraphs.iter().filter(|p| p.is_top_level).collect();
    let heading = find_reference_heading(&top_level, options.reference_heading.as_deref())?;
    let (end, warning) = find_reference_end(
        &top_level,
        &heading,
        options.reference_end_heading.as_deref(),
    )?;
    warnings.extend(warning);
    if !options.include_notes {
        warnings.push("已排除脚注和尾注。".to_owned());
    }

    let start = heading.root_order.context("参考文献标题缺少主文档位置。")?;
    let bibliography: Vec<_> = top_level
        .into_iter()
        .filter(|p| {
            p.root_order
                .is_some_and(|order| order > start && order < end)
        })
        .collect();
    let body = paragraphs
        .iter()
        .filter(|p| p.root_order.is_some_and(|order| order < start));
    let mut references =
        build_reference_entries(bibliography.iter().copied(), options.citation_style)?;
    edits
        .references
        .prepare(&bibliography, &mut references, options.citation_style)?;
    if edits.references.ambiguous {
        warnings
            .push("文末有重复或冲突的原段，无法唯一定位的历史纠错已跳过。请核对相应条目。".into());
    }
    // 自动模式仅在参考区有编号时解析方括号数字，保留两种制式的混用诊断。
    let style = match options.citation_style {
        CitationStyle::Auto
            if !references.iter().any(|entry| entry.number.is_some())
                && !target.is_some_and(|t| t.family == CitationStyle::Numeric) =>
        {
            CitationStyle::AuthorYear
        }
        style => style,
    };
    let mut citations = parse_citations(
        body.clone(),
        &references,
        style,
        options.numeric_delimiter,
        target.and_then(|t| t.extra_delimiter()),
    );
    edits.apply(
        body.clone(),
        &mut citations,
        &references,
        options.citation_style,
    );
    // 纯上标与圆括号也可能是公式。仅为推荐收集已有编号，保持常规匹配和计数不变。
    let mut recommendation_samples = Vec::new();
    if options.csl == crate::CslMode::Recommend
        && style == CitationStyle::Auto
        && citations.is_empty()
    {
        let numbers: std::collections::HashSet<_> =
            references.iter().filter_map(|r| r.number).collect();
        recommendation_samples = parse_citations(
            body.clone(),
            &references,
            CitationStyle::Numeric,
            crate::NumericDelimiter::Both,
            None,
        );
        recommendation_samples.retain(|c| {
            c.number.is_some_and(|n| numbers.contains(&n))
                && !edits.excluded(c.paragraph.block_index, c.span.unwrap())
        });
    }
    let mut review_hints = Vec::new();
    let bibliography = bibliography::collect(
        &bibliography,
        &mut references,
        &mut review_hints,
        &layouts,
        &edits.references,
    );
    if style != CitationStyle::Numeric {
        let mut body_hints = review::find_hints(
            body.clone(),
            &citations,
            &references,
            &citation_fields,
            edits,
        );
        body_hints.append(&mut review_hints);
        review_hints = body_hints;
    }
    let citation_fields = body
        .filter_map(|p| {
            citation_fields
                .remove(&p.block_index)
                .map(|fields| (p.clone(), fields))
        })
        .collect();
    let mut body: Vec<_> = paragraphs
        .into_iter()
        .filter(|p| p.root_order.is_some_and(|order| order < start) && !p.text.trim().is_empty())
        .collect();
    // OOXML 注释另存于独立部件。通读时将它们排回对应锚点，保留原核查编号。
    body.sort_by_key(|p| p.root_order);
    Ok(ParsedDocument {
        body,
        bibliography,
        review_hints,
        citation_fields,
        recommendation_samples,
        reference_heading: heading,
        references,
        citations,
        warnings,
    })
}
