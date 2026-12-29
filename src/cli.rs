//! 命令行核查入口。

use crate::job::{Destination, Job, JobMessage, Outputs};
use citemate::{csl_catalog, default_report_path, CheckOptions, CslMode, APP_NAME};
use std::path::{Path, PathBuf};

fn report_destination(input: &Path, requested: Option<PathBuf>) -> Destination {
    Destination {
        overwrite: requested.is_some(),
        path: requested.unwrap_or_else(|| default_report_path(input)),
    }
}

fn list_styles(query: &str) -> Result<i32, String> {
    let mut out = csv::Writer::from_writer(std::io::stdout().lock());
    out.write_record([
        "样式键",
        "期刊或样式",
        "简称",
        "ISSN",
        "来源",
        "制式",
        "父样式",
        "仅索引原因",
        "署名",
        "原始文件",
        "许可",
    ])
    .map_err(|e| e.to_string())?;
    for entry in csl_catalog().search(query) {
        out.write_record([
            entry.key.as_str(),
            &entry.title,
            &entry.short,
            &entry.issn.join(" / "),
            entry.source(),
            entry.family_label(),
            entry.parent.as_deref().unwrap_or_default(),
            &entry.reason,
            &entry.authors,
            &entry.source_url(),
            "CC BY-SA 3.0",
        ])
        .map_err(|e| e.to_string())?;
    }
    out.flush().map_err(|e| e.to_string())?;
    Ok(0)
}

pub(crate) fn run_cli(arguments: &[String]) -> Result<i32, String> {
    if arguments.iter().any(|a| a == "--zotero") {
        let [flag, input] = arguments else {
            return Err("请单独使用 --zotero <文稿.docx>。".into());
        };
        if flag != "--zotero" || input.starts_with("--") {
            return Err("请在 --zotero 后指定 DOCX 文稿。".into());
        }
        let result = citemate::check_document(Path::new(input), &CheckOptions::default())
            .map_err(|e| format!("{e:#}"))?;
        let report = citemate::zotero::verify(&result).map_err(|e| format!("{e:#}"))?;
        serde_json::to_writer(std::io::stdout().lock(), &report).map_err(|e| e.to_string())?;
        return Ok(0);
    }
    if arguments.iter().any(|argument| argument == "--network") {
        return Err("联网校验已移除，本工具仅执行本地核查。".to_owned());
    }
    match arguments {
        [flag] if flag == "--list-csl" => return list_styles(""),
        [flag, query] if flag == "--search-csl" => return list_styles(query),
        _ if arguments
            .iter()
            .any(|a| matches!(a.as_str(), "--list-csl" | "--search-csl")) =>
        {
            return Err("请单独使用 --search-csl <期刊名或 ISSN> 或 --list-csl。".into())
        }
        _ => {}
    }
    let input_position = arguments
        .iter()
        .position(|argument| argument == "--check")
        .ok_or_else(|| "缺少 --check <文稿.docx> 参数。".to_owned())?;
    let input = arguments
        .get(input_position + 1)
        .ok_or_else(|| "缺少待检查 DOCX 路径。".to_owned())?;
    let input = PathBuf::from(input);
    let path_for = |flag: &str| -> Result<Option<PathBuf>, String> {
        let Some(i) = arguments.iter().position(|arg| arg == flag) else {
            return Ok(None);
        };
        let path = arguments
            .get(i + 1)
            .filter(|s| !s.trim().is_empty() && !s.starts_with("--"))
            .ok_or_else(|| format!("请在 {flag} 后指定输出文件路径。"))?;
        Ok(Some(PathBuf::from(path)))
    };
    let report = path_for("--report")?;
    let highlight = path_for("--highlight-docx")?;
    let comments = arguments.iter().any(|a| a == "--comments");
    if comments && highlight.is_none() {
        return Err("请配合 --highlight-docx <批注副本.docx> 使用 --comments。".into());
    }
    let mut review = citemate::ReviewOptions::from(comments);
    review.issues_only = arguments.iter().any(|a| a == "--issues-only");
    if let Some(i) = arguments.iter().position(|s| s == "--comment-scope") {
        use citemate::CommentScope;
        review.comments = match arguments.get(i + 1).map(String::as_str) {
            Some("links") => CommentScope::Links,
            Some("format") => CommentScope::Format,
            Some("all") => CommentScope::All,
            _ => return Err("批注范围可选 all、links、format".into()),
        };
    }
    if (review.issues_only || review.comments != citemate::CommentScope::Off) && highlight.is_none()
    {
        return Err("请指定 --highlight-docx 输出副本".into());
    }
    let outputs = Outputs {
        review,
        report: (!arguments.iter().any(|a| a == "--no-csv"))
            .then(|| report_destination(&input, report)),
        highlight: highlight.map(|path| Destination {
            path,
            overwrite: false,
        }),
        ..Outputs::default()
    };
    let mut options = CheckOptions::default();
    if let Some(index) = arguments.iter().position(|arg| arg == "--csl") {
        let name = arguments
            .get(index + 1)
            .ok_or("请在 --csl 后指定样式或 .csl 文件。")?;
        options.csl = CslMode::parse(name).map_err(|e| e.to_string())?;
    }
    let job = Job { input, options };
    let receiver = job.start(outputs).map_err(|error| format!("{error:#}"))?;
    let mut checked = None;
    let mut report = None;
    let mut errors = Vec::new();
    for message in receiver {
        match message {
            JobMessage::Checked(document, _) => checked = Some(document),
            JobMessage::Highlighted(Ok(summary)) => println!(
                "高亮 DOCX：{}（高亮 {} 条，跳过 {} 条，未被引用参考文献标红 {} 条，批注 {} 处，批注跳过 {} 处）",
                summary.output_path.display(),
                summary.highlighted,
                summary.skipped,
                summary.red_references,summary.comments,summary.comments_skipped
            ),
            JobMessage::Reported(Ok(path)) => report = Some(path),
            JobMessage::Highlighted(Err(error)) | JobMessage::Reported(Err(error)) => {
                errors.push(format!("{error:#}"))
            }
            JobMessage::Failed(error) => return Err(format!("{error:#}")),
            JobMessage::Completed(_) => {
                if !errors.is_empty() {
                    if let Some(path) = report {
                        errors.push(format!("CSV 明细已保存：{}",path.display()));
                    }
                    return Err(errors.join("\n"));
                }
                let document = checked.expect("任务完成前应已收到核查结果");
                println!("{}", document.result.summary());
                if let Some(summary) = document.result.csl_summary() {
                    println!("{summary}");
                }
                if let Some(path) = report {
                    println!("CSV 明细：{}", path.display());
                }
                return Ok(i32::from(document.result.has_errors()));
            }
        }
    }
    Err("核查任务意外结束。".to_owned())
}

pub(crate) fn print_help() {
    println!("  --zotero <文稿.docx>　独立只读核验本机 Zotero 个人库，向标准输出写入 JSON");
    println!("{APP_NAME}\n\n直接运行将启动图形界面。\n\n自动化检查：\n  {APP_NAME}.exe --check <文稿.docx> [--report <报告.csv>] [--highlight-docx <高亮稿.docx>] [--no-csv] [--csl <样式>]\n  --report 指定 CSV 时可替换预检时已有的同名报告，自动命名只新建\n  --search-csl <期刊名或 ISSN>  离线搜索并输出 CSV。--list-csl 列出全部样式\n  --csl 可使用 zh:金融研究 或 intl:apa 等样式键，也可用 recommend、apa、gb-author-date、gb-numeric、journal-of-finance、the-quarterly-journal-of-economics、nature、science、ieee 或本地 .csl 文件\n  --highlight-docx 生成分色高亮 DOCX（绿=已匹配，黄=近似/歧义/候选，红=缺失或未被引用）\n  --issues-only    仅高亮问题引文\n  --comment-scope <all|links|format>  选择全部、对应或格式批注\n  --comments       在高亮副本中为正文引文和文末问题加入 Word 批注\n  --no-csv         不生成 CSV，仅输出高亮 DOCX（需配合 --highlight-docx）");
}

#[cfg(test)]
mod tests {
    use super::{report_destination, run_cli, Path};

    #[test]
    fn zotero_never_falls_through_to_exports() {
        for args in [
            vec!["--zotero"],
            vec!["--zotero", "--check"],
            vec!["--check", "--zotero"],
            vec!["--zotero", "a.docx", "--report", "a.csv"],
            vec!["--check", "a.docx", "--zotero", "b.docx"],
        ] {
            assert!(
                run_cli(&args.into_iter().map(str::to_owned).collect::<Vec<_>>())
                    .unwrap_err()
                    .contains("--zotero")
            );
        }
    }

    #[test]
    fn only_an_explicit_report_path_allows_overwrite() {
        let input = Path::new("sample.docx");
        let automatic = report_destination(input, None);
        assert!(!automatic.overwrite);
        let explicit = report_destination(input, Some(automatic.path.clone()));
        assert!(explicit.overwrite);
        assert_eq!(explicit.path, automatic.path);
    }

    #[test]
    fn missing_output_value_is_reported_before_check_or_default_export() {
        for flag in ["--report", "--highlight-docx"] {
            for value in [None, Some(""), Some("  "), Some("--no-csv")] {
                let args = ["citemate.exe", "--check", "sample.docx", flag]
                    .into_iter()
                    .chain(value)
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                assert_eq!(
                    run_cli(&args).unwrap_err(),
                    format!("请在 {flag} 后指定输出文件路径。")
                );
            }
        }
    }

    #[test]
    fn removed_network_flag_returns_local_only_message() {
        let arguments = vec!["citemate.exe", "--check", "sample.docx", "--network"]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        assert_eq!(
            run_cli(&arguments).unwrap_err(),
            "联网校验已移除，本工具仅执行本地核查。"
        );
    }
}
