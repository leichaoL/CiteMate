//! 在新进程中测量一次核查与两项串行导出。由 scripts/measure-check.py 调用。

use std::{collections::HashSet, env, fs, path::Path, time::Instant};

use anyhow::{bail, Result};
use citemate::{
    check_document_with_timing, write_highlighted_docx, write_report, CheckOptions, CitationStyle,
    NumericDelimiter, Paragraph,
};
use serde_json::json;

#[cfg(windows)]
fn peak_working_set() -> std::io::Result<Option<usize>> {
    use std::mem::{size_of, zeroed};
    use winapi::um::{
        processthreadsapi::GetCurrentProcess,
        psapi::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
    };

    // 只读取当前进程，结构体完全由整数构成。返回值为进程启动以来的峰值字节数。
    unsafe {
        let mut counters: PROCESS_MEMORY_COUNTERS = zeroed();
        let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Some(counters.PeakWorkingSetSize))
    }
}

#[cfg(not(windows))]
fn peak_working_set() -> std::io::Result<Option<usize>> {
    Ok(None)
}

// 仅统计可变长度内容，排除分配器开销、预留容量和容器本身。
fn payload(p: &Paragraph) -> usize {
    p.text.len()
        + p.story.len()
        + p.location.len()
        + p.style_id.as_ref().map_or(0, String::len)
        + p.paragraph_id.len()
        + p.note_type.as_ref().map_or(0, String::len)
        + std::mem::size_of_val(p.superscript_spans.as_slice())
        + p.field_codes.iter().map(String::len).sum::<usize>()
        + p.section.len()
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [input, mode, output] = args.as_slice() else {
        bail!("用法：measure_check <输入.docx> <auto|superscript> <新输出目录>")
    };
    let options = match mode.to_str() {
        Some("auto") => CheckOptions::default(),
        Some("superscript") => CheckOptions {
            citation_style: CitationStyle::Numeric,
            numeric_delimiter: NumericDelimiter::Superscript,
            ..CheckOptions::default()
        },
        _ => bail!("模式应为 auto 或 superscript"),
    };
    let input = Path::new(input);
    let output = Path::new(output);
    fs::create_dir(output)?;
    let csv = output.join("report.csv");
    let docx = output.join("highlight.docx");

    let before = peak_working_set()?;
    let start = Instant::now();
    let (result, timing) = check_document_with_timing(input, &options)?;
    let checked = peak_working_set()?;
    let csv_start = Instant::now();
    write_report(&result.rows, &csv, input, false)?;
    let csv_ms = csv_start.elapsed().as_secs_f64() * 1000.0;
    let reported = peak_working_set()?;
    let highlight_start = Instant::now();
    let summary = write_highlighted_docx(
        input,
        &docx,
        &result.citations,
        &result.references,
        options.revision_view,
    )?;
    let highlight_ms = highlight_start.elapsed().as_secs_f64() * 1000.0;
    let total_ms = start.elapsed().as_secs_f64() * 1000.0;
    let highlighted = peak_working_set()?;

    let stats = result.stats();
    let mut storage = HashSet::new();
    let mut origins = HashSet::new();
    let (mut repeated, mut stored, mut unique) = (0, 0, 0);
    for citation in &result.citations {
        let p: &Paragraph = &citation.paragraph;
        let bytes = payload(p);
        repeated += bytes;
        if storage.insert(std::ptr::from_ref(p)) {
            stored += bytes;
        }
        if origins.insert(p.block_index) {
            unique += bytes;
        }
    }
    println!(
        "{}",
        json!({
            "counts": {
                "body": result.body.len(),
                "text_bytes": result.body.iter().map(|p| p.text.len()).sum::<usize>(),
                "citations": stats.total_citations, "matched": stats.matched,
                "references": stats.total_references, "highlighted": summary.highlighted,
                "skipped": summary.skipped, "cited_paragraphs": origins.len(),
            },
            "payload": {"per_occurrence": repeated, "per_source": unique, "stored": stored},
            "ms": {
                "extract": timing.extraction_ms, "parse": timing.parsing_ms,
                "match": timing.matching_ms, "assemble": timing.assembly_ms,
                "check": timing.total_ms, "csv": csv_ms,
                "highlight": highlight_ms, "total": total_ms,
            },
            "peak": {"start": before, "check": checked, "csv": reported, "total": highlighted}
        })
    );
    Ok(())
}
