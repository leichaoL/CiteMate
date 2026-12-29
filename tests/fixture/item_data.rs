//! 仅让 Word 域为严格匹配且可在文末原文中核实的题名、刊名提供边界。
use super::*;
use serde_json::{json, Value};

const SMITH: &str = "Smith, J. (2020) | TIDAL Records | Coastal Review.";

fn item(name: &str, year: u32, title: &str, journal: &str) -> Value {
    json!({
        "author": [{"family": name}],
        "issued": {"date-parts": [[year]]},
        "title": title,
        "container-title": journal
    })
}

fn field(source: &str, visible: &str, items: &[Value]) -> String {
    let items: Vec<_> = items.iter().map(|data| json!({"itemData":data})).collect();
    let payload = json!({"citationItems":items});
    let instruction = format!("ADDIN {source} CSL_CITATION {payload}");
    format!("<w:p>{}</w:p>", word_field(&instruction, visible))
}

fn check(body: &str, references: &[&str]) -> CheckResult {
    let mut document = format!("{body}{}", paragraph("References"));
    for text in references {
        document.push_str(&paragraph(text));
    }
    let bytes = mini_docx(&document);
    let (result, path) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    result
}

#[test]
fn reordered_items_supply_verbatim_visible_text_for_their_own_matches() {
    let refs = [SMITH, "Jones, B. (2021) | New methods | Coastal Review."];
    let visible = "(Jones, 2021; Smith, 2020)";
    let plain = check(&paragraph(visible), &refs);
    assert!(plain.bibliography[0].title.is_none());
    assert!(plain.bibliography[0].container.is_none());
    let items = [
        item("Smith", 2020, "Tidal records", "Coastal Review"),
        item("Jones", 2021, "New methods", "Coastal Review"),
    ];
    let result = check(&field("ZOTERO_ITEM", visible, &items), &refs);
    assert_eq!(result.stats().matched, 2);
    assert_eq!(result.references[0].used_by, [2]);
    assert_eq!(result.references[1].used_by, [1]);
    assert_eq!(
        result.bibliography[0].title.as_deref(),
        Some("TIDAL Records")
    );
    assert_eq!(result.bibliography[1].title.as_deref(), Some("New methods"));
    for (record, raw) in result.bibliography.iter().zip(refs) {
        assert_eq!(record.raw, raw);
        assert_eq!(record.container.as_deref(), Some("Coastal Review"));
    }
    assert_eq!(count_status(&result.rows, "诊断", "引文字段"), 1);
}

#[test]
fn verified_container_and_printed_pages_enable_the_journal_suggestion() {
    let raw = "Smith, J. (2020) | Tidal records | Coastal Review, 12(2): 40–50. DOI:10.1234/tide.";
    let data = item("Smith", 2020, "Tidal records", "Coastal Review");
    let body = [
        field("ZOTERO_ITEM", "(Smith, 2020)", &[data]),
        paragraph("References"),
        paragraph(raw),
    ]
    .concat();
    let (result, _) = check_fixture(
        &mini_docx(&body),
        &CheckOptions {
            csl: citemate::CslMode::parse("apa").unwrap(),
            format_references: true,
            ..Default::default()
        },
    );
    let record = &result.bibliography[0];
    assert_eq!(record.raw, raw);
    assert_eq!(record.kind, citemate::ReferenceKind::Journal);
    assert_eq!(record.pages.as_deref(), Some("40–50"));
    let suggestion = record.suggestion.as_ref().unwrap().as_ref().unwrap();
    assert!(suggestion.text.contains("Coastal Review"));
    assert!(suggestion.text.contains("https://doi.org/10.1234/tide"));
}

#[test]
fn same_author_year_requires_a_unique_doi_even_for_a_strict_numeric_match() {
    let refs = [
        "[1] Smith, J. (2020) | Tidal records | Coastal Review. doi:10.1234/tide2.",
        "[2] Smith, J. (2020) | Tidal records | Coastal Review. doi:10.1234/TIDE.",
    ];
    let data = item("Smith", 2020, "Tidal records", "Coastal Review");
    let ambiguous = check(&field("", "[2]", &[data]), &refs);
    assert_eq!(ambiguous.stats().matched, 1);
    assert!(ambiguous.bibliography.iter().all(|r| r.title.is_none()));

    let with_doi =
        json!({"DOI":"10.1234/tide", "title":"Tidal records", "container-title":"Coastal Review"});
    let result = check(&field("", "[2]", std::slice::from_ref(&with_doi)), &refs);
    assert_eq!(result.stats().matched, 1);
    assert_eq!(result.citations[0].matched_reference_ids, [2]);
    assert!(result.bibliography[0].title.is_none());
    assert_eq!(
        result.bibliography[1].title.as_deref(),
        Some("Tidal records")
    );

    let duplicate = refs[0].replace("tide2", "tide");
    let repeated = check(
        &field("", "[2]", std::slice::from_ref(&with_doi)),
        &[&duplicate, refs[1]],
    );
    assert_eq!(repeated.stats().matched, 1);
    assert!(repeated.bibliography.iter().all(|r| r.title.is_none()));

    let conflict = check(&field("", "[1]", &[with_doi]), &refs);
    assert_eq!(count_status(&conflict.rows, "诊断", "字段冲突"), 1);
    assert_eq!(conflict.citations[0].matched_reference_ids, [1]);
    assert!(conflict.bibliography.iter().all(|r| r.title.is_none()));
}

#[test]
fn doi_wrappers_and_url_escapes_preserve_the_complete_field_identity() {
    let refs = [
        "[1] Smith, J. (2020) | Tidal records | Coastal Review. (doi:10.1234/Tide+East).",
        "[2] Smith, J. (2020) | Tidal records | Coastal Review. https://doi.org/10.1234/Tide%2BWest.",
    ];
    for (n, id) in ["10.1234/Tide+East", "10.1234/Tide+West"]
        .iter()
        .enumerate()
    {
        let data = json!({"DOI":id.to_lowercase(), "title":"Tidal records", "container-title":"Coastal Review"});
        let result = check(
            &field("", &format!("[{}]", n + 1), std::slice::from_ref(&data)),
            &refs,
        );
        assert_eq!(count_status(&result.rows, "诊断", "字段冲突"), 0);
        assert_eq!(result.bibliography[n].doi.as_deref(), Some(*id));
        assert_eq!(
            result.bibliography[n].title.as_deref(),
            Some("Tidal records")
        );
        assert!(result.bibliography[1 - n].title.is_none());
        let other = check(&field("", &format!("[{}]", 2 - n), &[data]), &refs);
        assert_eq!(count_status(&other.rows, "诊断", "字段冲突"), 1);
        assert_eq!(other.citations[0].matched_reference_ids, [2 - n]);
    }
}

#[test]
fn stale_or_unmatched_items_never_supply_missing_values() {
    let data = item("Smith", 2020, "Tidal records", "Coastal Review");
    let wrong_year = check(&field("", "(Smith, 2021)", &[data]), &[SMITH]);
    assert_eq!(wrong_year.stats().matched, 0);
    assert!(wrong_year.references[0].used_by.is_empty());
    assert!(wrong_year.bibliography[0].title.is_none());

    for (title, journal) in [
        ("A different work", "Coastal Review"),
        ("Coastal Review", "Tidal records"),
        ("Tidal records", "Tidal records"),
    ] {
        let stale = item("Smith", 2020, title, journal);
        let result = check(&field("", "(Smith, 2020)", &[stale]), &[SMITH]);
        assert_eq!(result.stats().matched, 1);
        assert!(result.bibliography[0].title.is_none());
        assert!(result.bibliography[0].container.is_none());
    }
}

#[test]
fn chinese_literal_author_can_restore_visible_names_but_not_a_partial_title() {
    let refs = ["林远，2022｜潮汐记录｜海岸学报。"];
    for (title, expected) in [("潮汐记录", Some("潮汐记录")), ("潮汐", None)] {
        let data = json!({
            "author":[{"literal":"林远"}],
            "issued":{"date-parts":[["2022"]]},
            "title":title, "container-title":"海岸学报"
        });
        let result = check(&field("", "（林远，2022）", &[data]), &refs);
        assert_eq!(result.stats().matched, 1);
        assert_eq!(result.bibliography[0].title.as_deref(), expected);
        assert_eq!(
            result.bibliography[0].container.as_deref(),
            expected.map(|_| "海岸学报")
        );
    }
}

#[test]
fn preserve_existing_title_and_decline_conflicting_evidence_across_fields() {
    let refs = ["Smith, J. (2020) | “Tidal records” | Coastal Review."];
    let original = check(&paragraph("(Smith, 2020)"), &refs);
    assert_eq!(
        original.bibliography[0].title.as_deref(),
        Some("Tidal records")
    );
    let valid = field(
        "ZOTERO_ITEM",
        "(Smith, 2020)",
        &[item("Smith", 2020, "Tidal records", "Coastal Review")],
    );
    let stale = field(
        "",
        "(Smith, 2020)",
        &[item("Smith", 2020, "Other work", "Coastal Review")],
    );
    for body in [format!("{valid}{stale}"), format!("{stale}{valid}")] {
        let result = check(&body, &refs);
        assert_eq!(result.stats().matched, 2);
        assert_eq!(result.bibliography[0].title, original.bibliography[0].title);
        assert_eq!(
            result.bibliography[0].container,
            original.bibliography[0].container
        );
    }
}
