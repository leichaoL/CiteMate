use super::*;
use citemate::{
    check_with_corrections,
    corrections::{Corrections, ReferenceChange::*, ReferenceFields},
    CitationStatus, CitationStyle,
};

const MERGED: &str = "研究（林远，2019；周宁，2021）。\n参考文献\n林远，2019，《春山》。\n【作者】周宁 【出版】2021，《旧城》。\n徐风，2018，《新街》。";

fn draft(text: &str) -> PathBuf {
    let body: String = text.lines().map(paragraph).collect();
    check_fixture(&mini_docx(&body), &Default::default()).1
}

fn run(path: &std::path::Path, data: &mut Corrections) -> CheckResult {
    check_with_corrections(path, &Default::default(), data)
        .unwrap()
        .0
}

#[test]
fn global_memory_retains_independent_fields_and_respects_new_numbered_entries() {
    let without = "研究（林远，2019）。\n参考文献\n林远，2019，《春山》。\n周宁，2021，《旧城》。";
    let first = draft(without);
    let mut data = Corrections::default();
    run(&first, &mut data);
    data = data.correct_reference(0, MergeNext).unwrap();
    let listed =
        draft("研究[1][2]。\n参考文献\n[1] 林远，2019，《春山》。\n[2] 周宁，2021，《旧城》。");
    let result = run(&listed, &mut data);
    assert_eq!(result.references.len(), 2);
    assert_eq!(result.references[1].number, Some(2));
    let body = [
        paragraph("研究[7][8]。"),
        paragraph("参考文献"),
        numbered_paragraph("林远，2019，《春山》。"),
        numbered_paragraph("周宁，2021，《旧城》。"),
    ]
    .concat();
    let (_, automatic) = check_fixture(&numbered_docx(&body), &Default::default());
    assert_eq!(run(&automatic, &mut data).references.len(), 2);
    let source = draft("研究[12]。\n参考文献\n【12】【作者】周宁 【出版】2021，《旧城》。");
    let mut fields = ReferenceFields::from(&run(&source, &mut data).references[0]);
    fields.number = "12".into();
    data = data.correct_reference(0, Fields(fields)).unwrap();
    let plain = draft("研究（周宁，2021）。\n参考文献\n【作者】周宁 【出版】2021，《旧城》。");
    let mut fields = ReferenceFields::from(&run(&plain, &mut data).references[0]);
    fields.authors = "周宁".into();
    fields.year = "2021".into();
    data = data.correct_reference(0, Fields(fields)).unwrap();
    let numbered = run(&source, &mut data);
    assert_eq!(numbered.references[0].number, Some(12));
    assert_eq!(numbered.references[0].authors, ["周宁"]);
    let options = CheckOptions {
        citation_style: CitationStyle::Numeric,
        ..Default::default()
    };
    let additional =
        draft("研究[5]。\n参考文献\n[5] 【作者】周宁 【出版】2021，《旧城》。\n[6] 其他。");
    let result = check_with_corrections(&additional, &options, &mut data)
        .unwrap()
        .0;
    let mut fields = ReferenceFields::from(&result.references[0]);
    fields.number.clear();
    data = data.correct_reference(0, Fields(fields)).unwrap();
    assert_eq!(run(&plain, &mut data).references[0].authors, ["周宁"]);
}

#[test]
fn global_memory_loads_an_old_space_separated_number() {
    let source = draft("研究[12]。\n参考文献\n12 林远，2019，《春山》。\n周宁，2021，《旧城》。");
    let mut data = Corrections::default();
    let mut fields = ReferenceFields::from(&run(&source, &mut data).references[0]);
    fields.number = "12".into();
    data = data.correct_reference(0, MergeNext).unwrap();
    run(&source, &mut data);
    let mut plan = serde_json::to_value(&data.references.saved).unwrap();
    plan["groups"] = serde_json::json!([{"range":{"start":0,"end":1},"fields":fields},{"range":{"start":1,"end":2},"fields":null}]);
    data.references.memory =
        serde_json::from_value(serde_json::json!({"references":{"old":plan}})).unwrap();
    assert_eq!(run(&source, &mut data).references[0].number, Some(12));
}

#[test]
fn global_memory_does_not_remove_last_number_from_numeric_check() {
    let source = draft("研究[1]。\n参考文献\n[1] 林远，2019，《春山》。");
    let mut data = Corrections::default();
    let mut keys = ReferenceFields::from(&run(&source, &mut data).references[0]);
    keys.number.clear();
    data = data.correct_reference(0, Fields(keys)).unwrap();
    assert_eq!(run(&source, &mut data).references[0].number, None);
    let options = CheckOptions {
        citation_style: CitationStyle::Numeric,
        ..Default::default()
    };
    let actual = check_with_corrections(&source, &options, &mut data)
        .unwrap()
        .0;
    assert_eq!(actual.references[0].number, Some(1));
    assert_eq!(actual.references[0].used_by, [1]);
}

#[test]
fn global_memory_replays_split_then_byline_with_current_printed_or_word_number() {
    let path = draft(MERGED);
    let mut data = Corrections::default();
    run(&path, &mut data);
    data = data.correct_reference(0, Split(1)).unwrap();
    run(&path, &mut data);
    let fields = ReferenceFields {
        authors: "周宁".into(),
        year: "2021".into(),
        more: false,
        number: String::new(),
    };
    data = data.correct_reference(1, Fields(fields)).unwrap();
    let other = draft(
        &MERGED
            .replace("参考文献", "参考文献\n谢红，2017，《前言》。")
            .replace("新街", "新街修订"),
    );
    let result = run(&other, &mut data);
    assert_eq!(result.references.len(), 4);
    assert_eq!(result.references[2].used_by, [2]);
    assert_eq!(result.references[2].authors, ["周宁"]);
    let item = MERGED.lines().nth(3).unwrap();
    let other = draft(&format!("周宁（2021）[32]。\n参考文献\n[32] {item}"));
    let result = run(&other, &mut data);
    assert_eq!(result.references[0].number, Some(32));
    assert_eq!(result.references[0].authors, ["周宁"]);
    assert_eq!(result.stats().matched, 2);
    let body = [
        paragraph("研究[7]。"),
        paragraph("参考文献"),
        numbered_paragraph(item),
    ]
    .concat();
    let (_, automatic) = check_fixture(&numbered_docx(&body), &Default::default());
    let result = run(&automatic, &mut data);
    assert_eq!(result.references[0].number, Some(7));
    assert_eq!(result.references[0].authors, ["周宁"]);
    assert_eq!(result.references[0].used_by, [1]);
    let changed = draft(&MERGED.replace("旧城", "另一题名"));
    assert_eq!(run(&changed, &mut data).references.len(), 2);
    assert!(data.references.saved.is_none());
    let repeat = draft(&format!(
        "研究（周宁，2021）。\n参考文献\n[1] {item}\n[2] {item}"
    ));
    let result = run(&repeat, &mut data);
    assert!(data.references.ambiguous);
    assert!(result.references.iter().all(|r| r.used_by.is_empty()));
}

#[test]
fn global_memory_reads_renumbered_labels_and_respects_intervening_paragraphs() {
    let source = draft("研究[12]。\n参考文献\n【12】林远，2019，《春山》。");
    let mut data = Corrections::default();
    let mut keys = ReferenceFields::from(&run(&source, &mut data).references[0]);
    keys.number = "12".into();
    data = data.correct_reference(0, Fields(keys)).unwrap();
    let moved = draft("研究[34]。\n参考文献\n【34】林远，2019，《春山》。");
    let result = run(&moved, &mut data);
    assert_eq!(result.references[0].number, Some(34));
    assert_eq!(result.references[0].used_by, [1]);
    let plain = draft("研究[12]。\n参考文献\n林远，2019，《春山》。");
    assert_eq!(run(&plain, &mut data).references[0].number, None);
    let pair = "研究（林远，2019）。\n参考文献\n林远，2019，《春山》。\n周宁，2021，《旧城》。";
    let first = draft(pair);
    run(&first, &mut data);
    data = data.correct_reference(0, MergeNext).unwrap();
    let middle = draft(&pair.replace("\n周宁", "\n徐风，2020，《中间》。\n周宁"));
    assert_eq!(run(&middle, &mut data).references.len(), 3);
    let reversed =
        draft("研究（林远，2019）。\n参考文献\n周宁，2021，《旧城》。\n林远，2019，《春山》。");
    assert_eq!(run(&reversed, &mut data).references.len(), 2);
    assert_eq!(run(&first, &mut data).references.len(), 1);
    data = data.correct_reference(0, Reset).unwrap();
    assert_eq!(run(&moved, &mut data).references[0].number, Some(34));
}

#[test]
fn split_fix_and_merge_preserve_source_and_recompute_both_directions() {
    let path = draft(MERGED);
    let before = std::fs::read(&path).unwrap();
    let mut data = Corrections::default();
    let original = run(&path, &mut data);
    assert_eq!(
        (original.references.len(), original.stats().matched),
        (2, 1)
    );
    assert!(data.correct_reference(0, Split(0)).is_err());
    assert!(data.correct_reference(0, Split(2)).is_err());
    assert!(data.correct_reference(1, MergeNext).is_err());
    data = data.correct_reference(0, Split(1)).unwrap();
    let split = run(&path, &mut data);
    assert_eq!(split.references.len(), 3);
    assert_eq!(split.bibliography[1].raw, MERGED.lines().nth(3).unwrap());
    assert_eq!(split.references[2].entry_id, 3);
    assert_eq!(
        split.references[1].paragraph_ids,
        original.references[0].paragraph_ids[1..]
    );
    let mut keys = ReferenceFields::from(&split.references[1]);
    keys.authors = "周宁".into();
    keys.year = "2021".into();
    data = data.correct_reference(1, Fields(keys)).unwrap();
    let fixed = run(&path, &mut data);
    assert_eq!(fixed.stats().matched, 2);
    assert_eq!(fixed.references[1].used_by, [2]);
    assert_eq!(fixed.bibliography[1].authors, ["周宁"]);
    assert_eq!(fixed.bibliography[1].year.as_deref(), Some("2021"));
    assert_eq!(
        fixed.references[2].location,
        original.references[1].location
    );
    let csv = path.with_extension("csv");
    write_report(&fixed.rows, &csv, &path, false).unwrap();
    let report = std::fs::read_to_string(csv).unwrap();
    assert!(report
        .lines()
        .any(|l| l.contains("已引用") && l.contains("周宁 2021") && !l.contains("林远")));
    let highlighted = path.with_extension("highlight.docx");
    let summary = write_highlighted_docx(
        &path,
        &highlighted,
        &fixed.citations,
        &fixed.references,
        RevisionView::Final,
    )
    .unwrap();
    assert_eq!((summary.highlighted, summary.red_references), (2, 1));
    let copy = run(&highlighted, &mut data.clone());
    assert_eq!(copy.references[1].used_by, [2]);
    let options = CheckOptions {
        csl: citemate::CslMode::parse("apa").unwrap(),
        format_references: true,
        ..Default::default()
    };
    let styled = check_with_corrections(&path, &options, &mut data.clone())
        .unwrap()
        .0;
    assert!(
        matches!(styled.bibliography[1].suggestion,Some(Err(ref reason)) if reason.contains("手动纠错"))
    );
    assert!(citemate::Replacement::reference(&styled, &styled.bibliography[1]).is_err());
    assert_eq!(
        run(
            &path,
            &mut data.correct_reference(1, RestoreFields).unwrap()
        )
        .stats()
        .matched,
        1
    );
    assert_eq!(
        check_document(&path, &Default::default())
            .unwrap()
            .stats()
            .matched,
        1
    );
    data = data.correct_reference(0, MergeNext).unwrap();
    let merged = run(&path, &mut data);
    assert_eq!(merged.references.len(), 2);
    assert_eq!(merged.stats().matched, 1);
    assert_eq!(merged.bibliography[0].raw, original.bibliography[0].raw);
    assert!(data.references.saved.is_none());
    assert_eq!(std::fs::read(path).unwrap(), before);
}

#[test]
fn reference_corrections_keep_unrelated_keys_through_several_boundaries() {
    let path = draft("研究（周宁，2021a；周宁，2021b）。\n参考文献\n林远，2019，《春山》。\n续页 11–19。\n【作者】周宁 【出版】２０２１ａ，《旧城》。\n徐风，2018，《新街》。");
    let mut data = Corrections::default();
    let auto = run(&path, &mut data);
    assert_eq!(auto.references[0].paragraph_ids.len(), 3);
    data = data.correct_reference(0, Split(2)).unwrap();
    let split = run(&path, &mut data);
    let mut fields = ReferenceFields::from(&split.references[1]);
    fields.authors = "周宁".into();
    fields.year = "2021".into();
    assert!(data.correct_reference(1, Fields(fields.clone())).is_err());
    fields.year = "2021A".into();
    data = data.correct_reference(1, Fields(fields)).unwrap();
    let fixed = run(&path, &mut data);
    assert_eq!(fixed.references[1].used_by, [1]);
    assert_eq!(fixed.stats().matched, 1);
    data = data.correct_reference(0, Split(1)).unwrap();
    let more = run(&path, &mut data);
    assert_eq!(more.references[2].used_by, [1]);
    assert_eq!(more.references[2].entry_id, 3);
    assert_eq!(more.references[2].year.as_deref(), Some("2021a"));
    data = data.correct_reference(0, MergeNext).unwrap();
    assert_eq!(run(&path, &mut data).references[1].used_by, [1]);
}

#[test]
fn manual_fields_need_evidence_and_do_not_force_a_match() {
    let path = draft("研究（周宁，2021）。\n参考文献\n周宁，2021，《第一》。\n【作者】周宁 【出版】2021，《第二》。");
    let mut data = Corrections::default();
    run(&path, &mut data);
    data = data.correct_reference(0, Split(1)).unwrap();
    let split = run(&path, &mut data);
    let mut keys = ReferenceFields::from(&split.references[1]);
    for (authors, year) in [
        ("徐风", "2021"),
        ("周宁", "2022"),
        ("周宁", "2021a"),
        ("周宁、周宁", "2021"),
    ] {
        keys.authors = authors.into();
        keys.year = year.into();
        assert!(data.correct_reference(1, Fields(keys.clone())).is_err());
    }
    keys.authors = "周宁".into();
    data = data.correct_reference(1, Fields(keys)).unwrap();
    let result = run(&path, &mut data);
    assert_eq!(result.citations[0].status, CitationStatus::Ambiguous);
    assert!(result.references.iter().all(|r| r.used_by.is_empty()));
    let changed = draft(&MERGED.replace("旧城", "旧城修订"));
    let other = run(&changed, &mut data);
    assert!(data.references.saved.is_none());
    assert_eq!(other.references.len(), 2);
    assert!(data.correct_reference(0, MergeNext).is_ok());
    data = data.correct_reference(0, Reset).unwrap();
    assert_eq!(
        run(&path, &mut data).citations[0].status,
        CitationStatus::Ambiguous
    );
}

#[test]
fn reference_corrections_exclude_title_words_surname_fragments_links_and_pages() {
    for (byline, author, year, more) in [
        ("林远，2019，《机会平等》。", "林远", "2019", true),
        ("林远. 2021年度报告[R]. 北京, 2019.", "林远", "2021", false),
        ("林远，2019，《周宁研究》。", "周宁", "2019", false),
        ("林远，2019，《2021 年度报告》。", "林远", "2021", false),
        ("林远，2019，“2021 年度报告”。", "林远", "2021", false),
        ("林远，2019，\"2021 年度报告\"。", "林远", "2021", false),
        ("林远，2019，《春山》，2017-2021。", "林远", "2021", false),
        ("Smithson, J. (2019). A title.", "Smith", "2019", false),
        (
            "Smith, J. Brown and Lee. Journal, 2019.",
            "Lee",
            "2019",
            false,
        ),
        (
            "Smith, J. (2019). Title. https://example.org/Brown",
            "Brown",
            "2019",
            false,
        ),
    ] {
        let path = draft(&format!("研究（林远等，2019）。\n参考文献\n{byline}"));
        let mut data = Corrections::default();
        run(&path, &mut data);
        let fields = ReferenceFields {
            authors: author.into(),
            year: year.into(),
            more,
            number: String::new(),
        };
        assert!(
            data.correct_reference(0, Fields(fields)).is_err(),
            "{byline}"
        );
    }
    for (byline, authors) in [
        ("【作者】周宁等 【出版】2021，《旧城》。", "周宁"),
        (
            "Smith, J., van der Meer, L., et al. (2021). Title.",
            "Smith、van der Meer",
        ),
    ] {
        let path = draft(&format!("研究（林远，2019）。\n参考文献\n{byline}"));
        let mut data = Corrections::default();
        run(&path, &mut data);
        let fields = ReferenceFields {
            authors: authors.into(),
            year: "2021".into(),
            more: true,
            number: String::new(),
        };
        data = data.correct_reference(0, Fields(fields)).unwrap();
        assert!(run(&path, &mut data).references[0].authors_more);
    }
}

#[test]
fn manual_number_precedes_auto_style_and_respects_whole_labels() {
    let path = draft("已有研究[12]。\n参考文献\n【12】林远，2019，《春山》，23-29。");
    let mut data = Corrections::default();
    let original = run(&path, &mut data);
    let mut keys = ReferenceFields::from(&original.references[0]);
    for n in ["2", "1", "0", "2019", "23"] {
        keys.number = n.into();
        assert!(data.correct_reference(0, Fields(keys.clone())).is_err());
    }
    keys.number = "12".into();
    data = data.correct_reference(0, Fields(keys)).unwrap();
    let result = run(&path, &mut data);
    assert_eq!(result.references[0].number, Some(12));
    assert_eq!(result.references[0].used_by, [1]);
    let options = CheckOptions {
        citation_style: CitationStyle::AuthorYear,
        ..Default::default()
    };
    let other = check_with_corrections(&path, &options, &mut data)
        .unwrap()
        .0;
    assert!(data.references.saved.is_none());
    assert_eq!(other.references[0].number, None);
}
