//! 从虚构稿同时核对双向关联、复核分组和实际导出行。
use super::*;
use citemate::{citation_color, CitationStatus};

pub(super) fn check(paragraphs: &[&str], csl: CslMode) -> CheckedDocument {
    let xml = paragraphs
        .iter()
        .map(|p| format!("<w:p><w:r><w:t>{p}</w:t></w:r></w:p>"))
        .collect::<String>();
    check_xml(&xml, csl)
}

pub(super) fn check_xml(xml: &str, csl: CslMode) -> CheckedDocument {
    let input = test_frame::manuscript(xml);
    let options = CheckOptions {
        csl,
        ..Default::default()
    };
    let version = crate::job::version(&input).unwrap();
    let result = citemate::check_document(&input, &options).unwrap();
    CheckedDocument {
        input,
        options,
        result,
        version,
    }
}

fn export(doc: &CheckedDocument) -> Vec<csv::StringRecord> {
    let path = doc.input.with_extension("csv");
    citemate::write_report(&doc.result.rows, &path, &doc.input, false).unwrap();
    assert_eq!(crate::job::version(&doc.input).unwrap(), doc.version);
    let bytes = std::fs::read(path).unwrap();
    assert!(bytes.starts_with(&[0xef, 0xbb, 0xbf]));
    let mut csv = csv::Reader::from_reader(&bytes[..]);
    assert_eq!(
        csv.headers().unwrap().iter().collect::<Vec<_>>(),
        [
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
            "段落ID"
        ]
    );
    csv.records().collect::<Result<_, _>>().unwrap()
}

#[test]
fn table_counts_colors_copy_and_export_survive_display_changes() {
    let mut doc = check(
        &[
            "参见（陈禾，2018；林远，2021）。",
            "参考文献",
            "陈禾，2019，《甲》。",
            "林远，2021，《乙》。",
        ],
        CslMode::Off,
    );
    for row in &mut doc.result.rows {
        row.category = "另一个名称".into();
        row.status = "检查提示".into();
        row.severity = "信息".into();
        row.message = "自定义说明".into();
        row.evidence.clear();
    }
    let rows = &doc.result.rows;
    let mut cache = ResultViewCache::from_result(&doc.result);
    assert_eq!(cache.visible_indices, [0, 1]);
    assert_eq!(
        cache.filter_count(rows, DetailFilter::NeedsAttention, "", None),
        2
    );
    for category in [
        None,
        Some(RowCategory::Citation),
        Some(RowCategory::Reference),
        Some(RowCategory::Diagnostic),
    ] {
        for filter in DetailFilter::VALUES {
            cache.sync_filters(rows, "", filter, category);
            assert_eq!(
                cache.filter_count(rows, filter, "", category),
                cache.visible_indices.len()
            );
        }
    }
    cache.sync_filters(
        rows,
        "陈禾",
        DetailFilter::Pending,
        Some(RowCategory::Citation),
    );
    assert_eq!(cache.visible_indices, [0]);
    assert_eq!(
        widgets::status_color(&theme::DARK, &rows[0]),
        theme::DARK.warning
    );
    assert_eq!(widgets::audit_copy_label(&rows[0]), "复制缺失引文");
    assert_eq!(widgets::audit_copy_label(&rows[1]), "复制未引用参考文献");
    let exported = export(&doc);
    assert_eq!(rows[2].engine_kind(), Some(AuditKind::CheckNotice));
    assert_eq!(&exported[3][5], "#2: 林远,2021,《乙》。");
    assert!(exported[0][6].contains("文献 #1　作者接近但年份相差 1 年"));
    assert!(!exported[0][6].contains("自定义说明"));
}

#[test]
fn repeated_single_candidate_joins_only_its_uncited_entry() {
    let doc = check(
        &[
            "已有文献（林远，2021；陈禾，2018；周宁等，2020；陈禾，2018）。",
            "参考文献",
            "林远，2021，《甲》。",
            "陈禾，2019，《乙》。",
            "周宁、秦溪，2020，《丙》。",
            "周宁、许清，2020，《丁》。",
        ],
        CslMode::Off,
    );
    let r = &doc.result;
    let [exact, first, ambiguous, second] = &r.citations[..] else {
        panic!("应逐处提取四条引文");
    };
    assert_eq!(exact.status, CitationStatus::Matched);
    assert_eq!(exact.matched_reference_ids, [1]);
    assert!(exact.candidate_reference_ids.is_empty());
    assert_eq!(r.references[0].used_by, [1]);
    assert!(r.references[1..].iter().all(|e| e.used_by.is_empty()));
    assert_ne!(first.span, second.span);
    for c in [first, second] {
        assert_eq!(c.status, CitationStatus::Missing);
        assert_eq!(c.candidate_reference_ids, [2]);
        assert!(c.matched_reference_ids.is_empty());
    }
    assert_eq!(ambiguous.status, CitationStatus::Ambiguous);
    assert_eq!(ambiguous.candidate_reference_ids, [3, 4]);
    assert!(ambiguous.matched_reference_ids.is_empty());

    let mut desk = Desk::default();
    desk.update(&doc);
    assert_eq!(desk.now.issues.len(), 6);
    assert_eq!(desk.groups.len(), 4);
    assert_eq!(desk.groups[0].members, [0, 2, 3]);
    assert_eq!(desk.groups[1].members, [1]);
    assert_eq!(desk.groups[2].members, [4]);
    assert_eq!(desk.groups[3].members, [5]);
    assert_eq!(r.stats().needs_review, 6);
    let counts = DetailFilter::VALUES.map(|f| r.rows.iter().filter(|row| f.matches(row)).count());
    assert_eq!(counts, [6, 9, 1, 3, 2, 3, 1]);
    desk.toggle(&[0]);
    desk.update(&doc);
    assert!(desk.now.issues[0].checked);
    assert!(!desk.now.issues[2].checked);

    let rows = export(&doc);
    assert_eq!(
        rows.iter()
            .map(|row| (&row[2], &row[10]))
            .collect::<Vec<_>>(),
        [
            ("缺失条目", ""),
            ("歧义", ""),
            ("缺失条目", ""),
            ("未被引用", "2"),
            ("未被引用", "3"),
            ("未被引用", "4"),
            ("检查提示", ""),
            ("已匹配", "1"),
            ("已引用", "1"),
        ]
    );
    assert_eq!(rows[0], rows[2]);
    assert_eq!(&rows[0][5], "#2: 陈禾,2019,《乙》。");
    assert_eq!(
        &rows[0][6],
        "未找到严格匹配，需确认。文献 #2　作者接近但年份相差 1 年（引文 2018 vs 条目 2019）。"
    );
    assert_eq!(
        &rows[1][5],
        "#3: 周宁、秦溪,2020,《丙》。 | #4: 周宁、许清,2020,《丁》。"
    );
    assert_eq!(&rows[7][5], "#1: 林远,2021,《甲》。");
}

#[test]
fn a_used_candidate_does_not_join_a_missing_citation() {
    let doc = check(
        &[
            "（林远，2021；林远，2020）",
            "参考文献",
            "林远，2021，《甲》。",
        ],
        CslMode::Off,
    );
    let r = &doc.result;
    assert_eq!(r.citations[1].candidate_reference_ids, [1]);
    assert_eq!(r.references[0].used_by, [1]);
    let groups = groups::collect(r);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].members, [0]);
    assert_eq!(r.rows[0].citation_id, Some(2));
    assert!(r.rows[0].pending_confirmation());
    assert_eq!(r.stats().uncited, 0);
}

#[test]
fn one_number_range_keeps_three_verdicts_and_one_visible_span() {
    let doc = check(
        &["见文献[1–3]。", "参考文献", "[1] 甲", "[2] 乙", "[2] 丙"],
        CslMode::Off,
    );
    let r = &doc.result;
    let [one, two, three] = &r.citations[..] else {
        panic!("应逐项展开编号范围");
    };
    let (start, end) = one.span.unwrap();
    assert_eq!(&one.paragraph.text[start..end], "[1–3]");
    assert_eq!(one.span, two.span);
    assert_eq!(two.span, three.span);
    assert_eq!(one.matched_reference_ids, [1]);
    assert_eq!(two.candidate_reference_ids, [2, 3]);
    assert!(three.candidate_reference_ids.is_empty());
    assert_eq!(
        [one, two, three].map(citation_color),
        ["green", "yellow", "red"]
    );
    assert_eq!(r.references[0].used_by, [1]);
    assert!(r.references[1..].iter().all(|e| e.used_by.is_empty()));
    assert!(r.rows[0].pending_confirmation());
    assert!(!r.rows[1].pending_confirmation());
    let groups = groups::collect(r);
    assert_eq!(groups.len(), 5);
    for (i, g) in groups.iter().enumerate() {
        assert_eq!(g.members, [i]);
        assert!(!g.format);
    }
    let rows = export(&doc);
    assert_eq!(rows.len(), 8);
    assert_eq!(
        rows.iter()
            .filter(|r| &r[1] == "文内引文")
            .map(|r| (&r[2], &r[4], &r[5], &r[11]))
            .collect::<Vec<_>>(),
        [
            ("歧义", "[1–3]", "#2: [2] 乙 | #3: [2] 丙", "2"),
            ("缺失条目", "[1–3]", "", "3"),
            ("已匹配", "[1–3]", "#1: [1] 甲", "1"),
        ]
    );
    assert_eq!((&rows[4][2], &rows[4][10]), ("重复参考键", "2;3"));
}

#[test]
fn mixed_formats_keep_the_primary_style_and_visible_family_separate() {
    use citemate::FormatRule;
    for (body, primary, expected) in [
        (
            "作者研究（张三，2020），数字引用[2]。",
            CitationStyle::Auto,
            AuditKind::StyleUncertain,
        ),
        (
            "作者研究（张三，2020），数字引用[2]。再见[1]。",
            CitationStyle::Numeric,
            AuditKind::StyleDeviation,
        ),
    ] {
        let doc = check(
            &[
                body,
                "参考文献",
                "[1] 张三：《示例标题》，《示例期刊》2020年第1期。",
                "[2] 李四：《第二篇》，《示例期刊》2019年第2期。",
            ],
            CslMode::Off,
        );
        let result = &doc.result;
        assert_eq!(result.citation_style, primary);
        let count = if primary == CitationStyle::Auto { 3 } else { 2 };
        let groups = groups::collect(result);
        assert_eq!(groups.len(), count);
        assert!(groups.iter().all(|g| g.format && g.members.len() == 1));
        let rows = result
            .rows
            .iter()
            .filter(|r| r.needs_review())
            .collect::<Vec<_>>();
        assert_eq!(rows[0].kind(), Some(AuditKind::MixedFormat));
        assert!(
            matches!(rows[0].format_rules(), [FormatRule::Mixed { primary: p, formats }] if *p == primary && formats.len() == 2)
        );
        for r in &rows[1..] {
            assert_eq!(r.kind(), Some(expected));
            assert!(
                matches!(r.format_rules(), [FormatRule::OtherStyle { primary: p, formats }] if *p == primary && formats.len() == 1)
            );
        }
    }
}

#[test]
fn numeric_format_groups_follow_the_rule_and_preserve_each_number() {
    use citemate::FormatRule;
    let mut doc = check(
        &[
            "研究[1, 2, 3]。另见[2, 3, 4]。还有[2]。",
            "参考文献",
            "[1] 甲",
            "[2] 乙",
            "[3] 丙",
            "[4] 丁",
        ],
        CslMode::parse("gb-numeric").unwrap(),
    );
    let r = &doc.result;
    assert_eq!(r.stats().matched, 7);
    assert_eq!(r.references[1].used_by, [2, 4, 7]);
    assert_eq!(r.stats().needs_review, 7);
    let groups = groups::collect(r);
    assert_eq!(groups.len(), 3);
    assert!(groups.iter().all(|g| g.format));
    assert_eq!(groups[0].members, [0, 1]);
    assert_eq!(groups[1].members, [2]);
    assert_eq!(groups[2].members, [3, 4, 5, 6]);
    assert_eq!(
        r.rows[..3]
            .iter()
            .map(|r| r.citation_id)
            .collect::<Vec<_>>(),
        [Some(1), Some(4), Some(7)]
    );
    let rows = export(&doc);
    assert_eq!(rows.len(), 20);
    assert_eq!(&rows[0][4], "[1, 2, 3]");
    assert!(rows[0][6].ends_with("编号应设为上标，按当前编号应写作 [1–3]。"));
    assert_eq!(&rows[1][4], "[2, 3, 4]");
    assert!(rows[1][6].ends_with("编号应设为上标，按当前编号应写作 [2–4]。"));
    assert!(rows[2][6].ends_with("编号应设为上标。"));
    assert!(rows[3..7].iter().all(|r| &r[2] == "文末格式"));
    assert_eq!(
        r.rows[0].format_rules(),
        &[
            FormatRule::Superscript(true),
            FormatRule::NumberSequence("[1–3]".into())
        ]
    );
    assert_eq!(
        r.rows[1].format_rules(),
        &[
            FormatRule::Superscript(true),
            FormatRule::NumberSequence("[2–4]".into())
        ]
    );
    assert_eq!(r.rows[2].format_rules(), &[FormatRule::Superscript(true)]);
    for (i, row) in doc.result.rows.iter_mut().enumerate() {
        row.status = "其他标签".into();
        row.message = format!("第 {i} 处新说明");
    }
    let changed = groups::collect(&doc.result);
    assert_eq!(changed.len(), groups.len());
    for (old, new) in groups.iter().zip(changed) {
        assert!(new.format);
        assert_eq!(new.members, old.members);
    }
}

#[test]
fn ambiguous_and_near_year_candidates_have_distinct_limits() {
    let doc = check(
        &[
            "对照（宁远等，2020；许山，2018）。",
            "参考文献",
            "宁远、周甲，2020，《甲》。",
            "宁远、周乙，2020，《乙》。",
            "宁远、周丙，2020，《丙》。",
            "宁远、周丁，2020，《丁》。",
            "许山、秦戊，2019，《戊》。",
            "许山、秦己，2019，《己》。",
            "许山、秦庚，2019，《庚》。",
            "许山、秦辛，2019，《辛》。",
        ],
        CslMode::Off,
    );
    let r = &doc.result;
    assert_eq!(r.citations[0].candidate_reference_ids, [1, 2, 3, 4]);
    assert_eq!(r.citations[1].candidate_reference_ids, [5, 6, 7]);
    let hint = "候选 #8：作者接近但年份相差 1 年（引文 2018 vs 条目 2019）";
    assert!(r.rows[1].message.contains(hint));
    assert_eq!(r.rows[1].evidence.last().unwrap(), hint);
    assert_eq!(groups::collect(r).len(), 10);
    assert!(r.references.iter().all(|e| e.used_by.is_empty()));
    let mut desk = Desk::default();
    desk.update(&doc);
    let mut cache = ResultViewCache::from_result(r);
    let fourth = &r.references[3].text;
    let extra = &r.references[7].text;
    assert!(desk.now.issues[0].related.contains(fourth));
    assert_eq!(desk.now.issues[0].related.lines().count(), 4);
    assert!(!desk.now.issues[1].related.contains(extra));
    assert!(desk.visible_issue(0, "周丁"));
    assert!(!desk.visible_issue(1, "秦辛"));
    assert!(cache.rows[0].detail.contains(fourth));
    assert!(cache.rows[0].tooltip.contains(fourth));
    cache.sync_filters(
        &r.rows,
        "周丁",
        DetailFilter::Pending,
        Some(RowCategory::Citation),
    );
    assert_eq!(cache.visible_indices, [0]);
    cache.sync_filters(
        &r.rows,
        "秦辛",
        DetailFilter::Pending,
        Some(RowCategory::Citation),
    );
    assert!(cache.visible_indices.is_empty());
    let rows = export(&doc);
    for (row, ids) in rows[..2]
        .iter()
        .zip([&["#1", "#2", "#3", "#4"][..], &["#5", "#6", "#7"][..]])
    {
        let shown = row[5]
            .split(" | ")
            .map(|s| s.split_once(':').unwrap().0)
            .collect::<Vec<_>>();
        assert_eq!(shown, ids);
    }
    assert!(rows[0][6].contains("#1、#2、#3、#4"));
    for id in 5..=8 {
        assert!(rows[1][6].contains(&format!("文献 #{id}　作者接近但年份相差 1 年")));
    }
    assert!(!rows[1][5].contains("#8"));
    assert_eq!(&rows[1][10], "");
}

#[test]
fn journal_example_preserves_evidence_and_accounts_for_every_issue() {
    let path = test_frame::journal_example();
    let version = crate::job::version(&path).unwrap();
    let plain = citemate::check_document(&path, &CheckOptions::default()).unwrap();
    let options = CheckOptions {
        csl: CslMode::parse("金融研究").unwrap(),
        ..Default::default()
    };
    let result = citemate::check_document(&path, &options).unwrap();
    for r in [&plain, &result] {
        let stats = r.stats();
        assert_eq!(
            (stats.total_citations, stats.matched, stats.missing),
            (81, 77, 4)
        );
        assert_eq!(
            (stats.total_references, stats.cited, stats.uncited),
            (58, 54, 4)
        );
    }
    assert_eq!(plain.stats().needs_review, 8);
    assert_eq!(result.stats().needs_review, 57);
    for (a, b) in plain.citations.iter().zip(&result.citations) {
        assert_eq!(a.matched_reference_ids, b.matched_reference_ids);
        assert_eq!(a.candidate_reference_ids, b.candidate_reference_ids);
    }
    for (a, b) in plain.references.iter().zip(&result.references) {
        assert_eq!(a.used_by, b.used_by);
    }
    let doc = CheckedDocument {
        input: path,
        options,
        result,
        version,
    };
    let mut desk = Desk::default();
    desk.update(&doc);
    let sizes = |format| {
        let mut v: Vec<_> = desk
            .groups
            .iter()
            .filter(|g| g.format == format)
            .map(|g| g.members.len())
            .collect();
        v.sort_unstable();
        v
    };
    assert_eq!(sizes(false), [1, 2, 2, 3]);
    assert_eq!(sizes(true), [1, 1, 13, 34]);
    let mut ids: Vec<_> = desk
        .groups
        .iter()
        .flat_map(|g| g.members.iter().copied())
        .collect();
    ids.sort_unstable();
    assert_eq!(ids, (0..57).collect::<Vec<_>>());
    let visible = desk.filtered_list(&doc.result, "年份不一致", false);
    let first = &desk.groups[visible.first().unwrap().0];
    assert!(first
        .members
        .iter()
        .any(|&i| doc.result.rows[desk.now.issues[i].row_index]
            .citation_id
            .is_some()));
    assert_eq!(crate::job::version(&doc.input).unwrap(), version);
    assert_eq!(
        std::fs::read_dir(doc.input.parent().unwrap())
            .unwrap()
            .count(),
        1
    );
}
