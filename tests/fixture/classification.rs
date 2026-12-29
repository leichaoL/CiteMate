use super::*;
use citemate::{AuditKind, CitationStatus, CslMode, ReferenceStatus, RowCategory, RowSeverity};

#[test]
fn read_only_legacy_rows_keep_separate_status_and_severity() {
    let mut row = AuditRow {
        category: "文内引文".into(),
        status: "无法解析".into(),
        severity: "错误".into(),
        ..Default::default()
    };
    assert_eq!(row.engine_kind(), None);
    assert_eq!(
        row.kind(),
        Some(AuditKind::Citation(CitationStatus::Unparseable))
    );
    assert_eq!(row.level(), Some(RowSeverity::Error));
    row.category = "参考文献".into();
    assert_eq!(
        row.kind(),
        Some(AuditKind::Reference(ReferenceStatus::Unparseable))
    );
    assert!(row.needs_review());
    row.category = "诊断".into();
    row.status = "检查提示".into();
    row.severity = "警告".into();
    assert_eq!(row.category(), Some(RowCategory::Diagnostic));
    assert!(!row.needs_review());
    row.category = "文内引文".into();
    row.status = "缺失条目".into();
    assert!(!row.pending_confirmation());
    row.candidates = "#1: 某条目".into();
    assert!(row.pending_confirmation());
    assert_eq!(row.engine_kind(), None);
}

#[test]
fn candidate_text_comes_from_the_comparison_and_keeps_suffixes() {
    use citemate::{CandidateDifference, CandidateEvidence};
    let (mut r, _) = check_fixture(
        &mini_docx(
            &[
                "As shown (Miles, 2021).",
                "References",
                "Miles, R. (2021a). Article.",
            ]
            .map(paragraph)
            .concat(),
        ),
        &CheckOptions::default(),
    );
    let row = &mut r.rows[0];
    assert_eq!(
        row.engine_kind(),
        Some(AuditKind::Citation(CitationStatus::Approximate))
    );
    assert_eq!(
        row.candidate_evidence(),
        Some(&CandidateEvidence::Compared(vec![(
            1,
            vec![CandidateDifference::YearSuffix(
                "2021".into(),
                "2021a".into()
            )]
        )]))
    );
    row.message = "改写过的展示说明".into();
    row.candidates.clear();
    row.evidence = vec!["其他线索".into()];
    assert_eq!(
        row.candidate_reason().as_deref(),
        Some("候选 #1：年份后缀不一致（引文“2021”；条目“2021a”）。")
    );
    assert_eq!(
        row.concise_message(),
        "未找到严格匹配；候选 #1：年份后缀不一致（引文“2021”；条目“2021a”）。需人工核对。"
    );
}

#[test]
fn review_and_document_verdict_use_facts_even_after_relabeling() {
    let (mut r, _) = check_fixture(
        &mini_docx(
            &[
                "参见（陈禾，2018；林远，2021）。",
                "参考文献",
                "陈禾，2019，《甲》。",
                "林远，2021，《乙》。",
            ]
            .map(paragraph)
            .concat(),
        ),
        &CheckOptions {
            csl: CslMode::parse("gb-numeric").unwrap(),
            ..Default::default()
        },
    );
    let stats = r.stats();
    let summary = r.csl_summary().unwrap().to_owned();
    assert!(r.has_errors() && r.has_warnings());
    let missing = r
        .rows
        .iter()
        .position(|r| r.engine_kind() == Some(AuditKind::Citation(CitationStatus::Missing)))
        .unwrap();
    assert!(r.rows[missing].pending_confirmation());
    for row in &mut r.rows {
        let expected = (
            row.engine_kind(),
            row.level(),
            row.needs_review(),
            row.pending_confirmation(),
        );
        row.category = "其他名称".into();
        row.status = "检查提示".into();
        row.severity = "信息".into();
        row.candidates.clear();
        assert_eq!(
            expected,
            (
                row.kind(),
                row.level(),
                row.needs_review(),
                row.pending_confirmation()
            )
        );
    }
    assert_eq!(r.stats(), stats);
    assert!(r.has_errors() && r.has_warnings());
    assert_eq!(r.csl_summary(), Some(summary.as_str()));
    assert!(r.rows[missing].pending_confirmation());
    assert_eq!(
        r.rows[missing].candidate_reason().as_deref(),
        Some("作者接近但年份相差 1 年（引文 2018 vs 条目 2019）")
    );
    assert!(!r.rows[missing].reference_ids().contains(&1));
}

#[test]
fn one_and_many_reference_ids_do_not_depend_on_csv_text() {
    let (mut r, _) = check_fixture(
        &mini_docx(
            &["见文献[1–3]。", "参考文献", "[1] 甲", "[2] 乙", "[2] 丙"]
                .map(paragraph)
                .concat(),
        ),
        &CheckOptions::default(),
    );
    for row in &mut r.rows {
        row.reference_id = "9".into();
    }
    let by_kind = |kind| {
        r.rows
            .iter()
            .find(|r| r.engine_kind() == Some(kind))
            .unwrap()
    };
    let duplicate = by_kind(AuditKind::DuplicateKey);
    assert_eq!(duplicate.reference_ids().as_ref(), [2, 3]);
    assert_eq!(duplicate.single_reference_id(), None);
    assert_eq!(
        by_kind(AuditKind::Citation(CitationStatus::Matched)).single_reference_id(),
        Some(1)
    );
    assert!(by_kind(AuditKind::Citation(CitationStatus::Ambiguous))
        .reference_ids()
        .is_empty());
    assert_eq!(
        by_kind(AuditKind::Reference(ReferenceStatus::Uncited)).single_reference_id(),
        Some(2)
    );
}
