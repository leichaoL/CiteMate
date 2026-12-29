//! CSV 报告生成：AuditRow → UTF-8 BOM CSV，含防覆盖保护。

use crate::output::{PreparedOutput, REPORT};
use anyhow::Result;
use csv::WriterBuilder;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::model::{AuditRow, CandidateEvidence, RowCategory};

const CSV_FIELDS: &[&str] = &[
    "严重性",
    "类别",
    "本地核查状态",
    "位置",
    "核查对象",
    "关联参考文献/候选条目",
    "说明",
    "引文格式",
    "文档来源",
    "章节",
    "参考文献编号",
    "标准化键",
    "段落ID",
];

/// 在核查开始前预检报告路径，提前暴露防覆盖和扩展名错误。
pub fn preflight_report_path(output: &Path, input: &Path, overwrite: bool) -> Result<()> {
    REPORT.preflight(output, input, overwrite)
}

/// 核查前记录报告路径和允许替换的文件版本。核查后只提交一次。
pub struct ReportTarget(PreparedOutput);

impl ReportTarget {
    pub fn prepare(output: &Path, input: &Path, overwrite: bool) -> Result<Self> {
        REPORT.prepare(output, input, overwrite).map(Self)
    }

    /// 写入全部明细，成功后返回报告路径。
    pub fn write(self, rows: &[AuditRow]) -> Result<PathBuf> {
        self.0.write(|file| write_csv(rows, file))
    }
}

/// 立即预检并写入报告。核查任务跨越预检和写入时请使用 [ReportTarget]。
pub fn write_report(rows: &[AuditRow], output: &Path, input: &Path, overwrite: bool) -> Result<()> {
    ReportTarget::prepare(output, input, overwrite)?
        .write(rows)
        .map(drop)
}

fn write_csv(rows: &[AuditRow], mut file: impl Write) -> Result<()> {
    file.write_all(&[0xEF, 0xBB, 0xBF])?;
    let mut writer = WriterBuilder::new().has_headers(true).from_writer(file);
    writer.write_record(CSV_FIELDS)?;
    for row in rows {
        writer.write_record(report_record(row))?;
    }
    writer.flush()?;
    Ok(())
}

/// 面向人工处理的 CSV 单行：先给结论、对象与可操作信息，再保留追溯字段。
fn report_record(row: &AuditRow) -> Vec<String> {
    let related = if row.category() == Some(RowCategory::Citation) && !row.reference_text.is_empty()
    {
        let prefix = (!row.reference_id.is_empty()).then(|| format!("#{}: ", row.reference_id));
        format!("{}{}", prefix.unwrap_or_default(), row.reference_text)
    } else {
        row.candidates.clone()
    };
    vec![
        row.severity.clone(),
        row.category.clone(),
        row.status.clone(),
        row.location.clone(),
        row.raw_text.clone(),
        related,
        report_explanation(row),
        row.citation_style.clone(),
        row.story.clone(),
        row.section.clone(),
        row.reference_id.clone(),
        row.normalized_key.clone(),
        row.paragraph_id.clone(),
    ]
}

fn report_explanation(row: &AuditRow) -> String {
    let mut text = row.concise_message();
    if let Some(CandidateEvidence::Hints(items)) = row.candidate_evidence() {
        // 解释线索可能多于入选候选。只在说明中列明文献编号和依据。
        for (id, hint) in items {
            text.push_str(&format!("文献 #{id}　{hint}。"));
        }
    }
    text
}

/// 返回与 Word 文稿同目录、不会覆盖原稿的默认报告路径。
pub fn default_report_path(input: &Path) -> PathBuf {
    REPORT.default_path(input)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_row(category: &str) -> AuditRow {
        AuditRow {
            category: category.to_owned(),
            status: "缺失条目".to_owned(),
            severity: "错误".to_owned(),
            citation_style: "著者-出版年制".to_owned(),
            story: "正文".to_owned(),
            location: "正文段落 3".to_owned(),
            paragraph_id: "p-3".to_owned(),
            section: "引言".to_owned(),
            raw_text: "（Smith，2024）".to_owned(),
            normalized_key: "smith 2024".to_owned(),
            reference_id: "2".to_owned(),
            reference_text: "Smith J. (2024). A title.".to_owned(),
            candidates: "#2: Smith J. (2023). A title.".to_owned(),
            message: "请核对年份。".to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn report_record_prioritizes_actionable_columns_and_uses_concise_message() {
        let mut citation = test_row("文内引文");
        citation.reference_id.clear();
        citation.reference_text.clear();
        let record = report_record(&citation);
        assert_eq!(record[0], "错误");
        assert_eq!(record[3], "正文段落 3");
        assert_eq!(record[5], "#2: Smith J. (2023). A title.");
        assert_eq!(record[6], "请核对年份。");

        let mut reference = test_row("参考文献");
        reference.status = "已引用".to_owned();
        reference.candidates.clear();
        reference.message = "正文中没有对应引文。".to_owned();
        let record = report_record(&reference);
        assert!(record[5].is_empty(), "参考文献行不重复自身原文");
        assert_eq!(record[6], "正文未引用。");
    }

    #[test]
    fn quoted_multiline_cells_and_long_titles_round_trip_without_splitting_records() {
        let mut first = test_row("文内引文");
        first.reference_text.clear();
        first.reference_id.clear();
        first.raw_text = "“跨行”, \"quoted\"\r\n下一行".into();
        first.candidates = format!("#7: {} | #8: 末行\n含半角,逗号", "题名\"甲\"".repeat(1100));
        first.message = "需核对。\n正文与文末, 版本不同。".into();
        let second = test_row("参考文献");
        let mut bytes = Vec::new();
        write_csv(&[first.clone(), second.clone()], &mut bytes).unwrap();
        assert!(bytes.starts_with(&[0xef, 0xbb, 0xbf]));
        let mut reader = csv::Reader::from_reader(&bytes[..]);
        let records = reader.records().collect::<Result<Vec<_>, _>>().unwrap();
        assert_eq!(records.len(), 2);
        assert!(records.iter().all(|r| r.len() == 13));
        assert_eq!(&records[0][4], first.raw_text);
        assert_eq!(&records[0][5], first.candidates);
        assert_eq!(&records[0][6], first.message);
        assert_eq!(&records[1][4], second.raw_text);
    }

    #[test]
    fn write_report_keeps_bom_and_stable_header_order() {
        let root = std::env::temp_dir().join(format!("wrc-report-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let input = root.join("input.docx");
        let output = root.join("report.csv");
        std::fs::write(&input, b"not a real document").unwrap();
        write_report(&[test_row("文内引文")], &output, &input, true).unwrap();

        let bytes = std::fs::read(&output).unwrap();
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(true)
            .from_reader(&bytes[3..]);
        let headers = reader.headers().unwrap();
        assert_eq!(headers.iter().collect::<Vec<_>>(), CSV_FIELDS);
        assert_eq!(headers.len(), 13);
        assert!(!headers.iter().any(|header| header.contains("网络")));
        let row = reader.records().next().unwrap().unwrap();
        assert_eq!(row.get(0), Some("错误"));
        assert_eq!(row.get(3), Some("正文段落 3"));
        assert_eq!(row.get(5), Some("#2: Smith J. (2024). A title."));

        let _ = std::fs::remove_file(output);
        let _ = std::fs::remove_file(input);
        let _ = std::fs::remove_dir(root);
    }
}
