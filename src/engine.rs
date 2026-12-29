//! 只读核查流程。按阶段传递数据，计时与业务规则分离。

use std::path::Path;
use std::time::Instant;

use crate::{audit, docx, matching, parse, CheckOptions, CheckResult};
use anyhow::{bail, Result};

/// 本地核查各阶段耗时，仅供 GUI 开发期性能日志使用。
#[derive(Debug, Clone, Copy, Default)]
pub struct CheckTiming {
    pub extraction_ms: f64,
    pub parsing_ms: f64,
    pub matching_ms: f64,
    pub assembly_ms: f64,
    pub total_ms: f64,
}

/// 对指定 DOCX 执行只读检查。该函数不会修改原始 Word 文件。
pub fn check_document(path: &Path, options: &CheckOptions) -> Result<CheckResult> {
    check_document_with_timing(path, options).map(|(result, _)| result)
}

/// 执行只读检查并返回本地核查阶段耗时。
///
/// `check_document` 保持原有 API；该辅助接口供 GUI 性能日志和回归基准使用。
pub fn check_document_with_timing(
    path: &Path,
    options: &CheckOptions,
) -> Result<(CheckResult, CheckTiming)> {
    check_with_corrections(path, options, &mut Default::default())
}

/// 仅使用调用方明确传入的纠错。常规核查与命令行不加载桌面偏好。
pub fn check_with_corrections(
    path: &Path,
    options: &CheckOptions,
    edits: &mut crate::corrections::Corrections,
) -> Result<(CheckResult, CheckTiming)> {
    let total_start = Instant::now();
    if path
        .extension()
        .is_none_or(|extension| !extension.eq_ignore_ascii_case("docx"))
    {
        bail!("输入文件必须是 .docx。")
    }
    if !path.is_file() {
        bail!("找不到输入文件：{}", path.display())
    }
    let style = options.csl.load()?;
    let document = docx::extract_docx(&mut docx::open_archive(path)?, options)?;
    let extraction_ms = elapsed_ms(total_start);

    let start = Instant::now();
    let mut parsed = parse::parse_document(document, options, style.target(), edits)?;
    let parsing_ms = elapsed_ms(start);

    let start = Instant::now();
    matching::match_citations(
        &mut parsed.citations,
        &mut parsed.references,
        options.citation_style,
    );
    let matching_ms = elapsed_ms(start);

    let start = Instant::now();
    let mut result = audit::assemble(parsed, options.citation_style, &style);
    if options.format_references {
        if let Some(rules) = style.target() {
            rules.format_references(&mut result);
            for (i, record) in result.bibliography.iter_mut().enumerate() {
                if edits.references.changed(i) {
                    record.suggestion =
                        Some(Err("此条已手动纠错，请对照原文核对期刊写法。".into()));
                }
            }
            if options.append_optional_doi {
                result.set_optional_doi(true);
            }
        }
    }
    let timing = CheckTiming {
        extraction_ms,
        parsing_ms,
        matching_ms,
        assembly_ms: elapsed_ms(start),
        total_ms: elapsed_ms(total_start),
    };
    Ok((result, timing))
}

fn elapsed_ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}
