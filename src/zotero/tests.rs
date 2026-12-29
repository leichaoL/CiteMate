use super::*;
use std::io::Write;

const TITLE: &str = "住宅市场与公共交通的历史变迁";

#[test]
fn split_han_names_and_doi_supporting_the_citation_year() {
    let mut doc = sample(TITLE, ". 10.1234/test");
    let c = &mut doc.citations[0];
    c.status = CitationStatus::Missing;
    c.matched_reference_ids.clear();
    c.candidate_reference_ids = vec![1];
    c.year = Some("2019".into());
    let mut z = item(TITLE, &["王明"], "2019");
    z.doi = "10.1234/test".into();
    z.creators[0] = Creator {
        creator_type: "author".into(),
        last_name: "王".into(),
        first_name: "明".into(),
        ..Default::default()
    };
    let report = compare_library(&doc, 1, vec![z]);
    assert_eq!(report.references[0].status, Status::Doi);
    assert_eq!(report.references[0].evidence[0].fields.authors, "王明");
    let row = &report.questions[0];
    assert_eq!(row.status, Status::Suggestion);
    assert_eq!(row.evidence.len(), 1);
    assert!(row.evidence[0].differences.contains(&"年份"));
}

#[test]
fn a_number_or_conflicting_initial_does_not_identify_an_article() {
    let mut doc = sample(TITLE, "");
    let c = &mut doc.citations[1];
    c.number = Some(43);
    c.status = CitationStatus::Ambiguous;
    c.candidate_reference_ids = vec![1, 2];
    let mut z = item("另一个标题", &["Smith"], "2019");
    z.creators[0].first_name = "Alice".into();
    let c = &mut doc.citations[2];
    c.authors = vec!["smith".to_string()];
    c.initials = vec![(0, Some("j".to_string()))];
    let report = compare_library(&doc, 1, vec![item(TITLE, &["王明"], "2021"), z]);
    for row in report.questions {
        assert_eq!(row.status, Status::Unresolved);
        assert!(row.evidence.is_empty());
    }
}

fn sample(title: &str, tail: &str) -> CheckResult {
    let mut file = tempfile::NamedTempFile::with_suffix(".docx").unwrap();
    let mut zip = zip::ZipWriter::new(&mut file);
    zip.start_file(
        "word/document.xml",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    write!(zip,r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
    <w:p><w:r><w:t>已有研究（王明，2021；陈禾和吴江，2022；周宁，2019）。</w:t></w:r></w:p>
    <w:p><w:r><w:t>参考文献</w:t></w:r></w:p>
    <w:p><w:r><w:t>王明. {title}[J]. 甲学报, 2021, 16(1):23-30{tail}.</w:t></w:r></w:p>
    <w:p><w:r><w:t>周宁. 农业保险研究[J]. 乙学报, 2020, 12(2):11-23.</w:t></w:r></w:p>
    </w:body></w:document>"#).unwrap();
    zip.finish().unwrap();
    crate::check_document(file.path(), &Default::default()).unwrap()
}
fn item(title: &str, authors: &[&str], date: &str) -> Item {
    Item {
        title: title.into(),
        kind: "journalArticle".into(),
        date: date.into(),
        creators: authors
            .iter()
            .map(|a| Creator {
                name: a.to_string(),
                creator_type: "author".into(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn manuscript_links_are_independent_of_library_evidence() {
    let doc = sample(TITLE, "");
    let mut z = item(TITLE, &["王明"], "2021-03-02");
    z.doi = "10.1234/alpha".into();
    z.issue = "2".into();
    z.pages = "23–35".into();
    z.publication_title = "甲学报".into();
    let check = compare_library(
        &doc,
        1,
        vec![
            z,
            item("农村经济", &["陈禾", "吴江"], "2022"),
            item("农业保险研究", &["周宁"], "2020"),
        ],
    );
    assert_eq!(check.references.len(), 2);
    let row = &check.references[0];
    assert_eq!(row.status, Status::Title);
    assert!(row.doi_available);
    assert_eq!(row.evidence[0].differences, ["期", "页码 / 文章号"]);
    assert_eq!(check.questions.len(), 2);
    assert_eq!(check.questions[0].status, Status::Suggestion);
    assert_eq!(check.questions[1].status, Status::Corroboration);
    assert_eq!(
        doc.citations
            .iter()
            .filter(|c| c.status == CitationStatus::Matched)
            .count(),
        1
    );
    assert!(doc.references[1].used_by.is_empty() && doc.bibliography[0].doi.is_none());
}

#[test]
fn selection_uses_only_the_personal_library_item_key() {
    let doc = sample(TITLE, "");
    let mut entry = item(TITLE, &["王明"], "2021");
    entry.key = "A23BC45D".into();
    let mut report = compare_library(&doc, 1, vec![entry]);
    let json = serde_json::to_string(&report).unwrap();
    assert!(!json.contains("A23BC45D") && !json.contains("item_key"));
    let evidence = &mut report.references[0].evidence[0];
    assert_eq!(
        evidence.select_uri().as_deref(),
        Some("zotero://select/library/items/A23BC45D")
    );
    for key in [
        "",
        "SHORT",
        "12345678",
        "ABCDOE23",
        "ABC/DE23",
        "ABCD?E23",
        "ABCD#E23",
        "abcdef23",
        "ABCDEF23?x",
    ] {
        evidence.item_key = key.into();
        assert!(evidence.select_uri().is_none());
    }
}

#[test]
fn versions_duplicate_ids_and_different_titles_require_review() {
    let doc = sample(TITLE, ". https://doi.org/10.1234/ALPHA");
    let mut z = item(TITLE, &["王明"], "2021");
    z.doi = "10.1234/alpha".into();
    let first = |items| compare_library(&doc, 1, items).references.remove(0);
    let same = || item(TITLE, &["王明"], "2021");
    assert_eq!(first(vec![same(), z]).status, Status::Doi);
    let duplicate = || Item {
        doi: "10.1234/alpha".into(),
        ..same()
    };
    for items in [
        vec![duplicate(), duplicate()],
        vec![Item {
            doi: "10.1234/beta".into(),
            ..same()
        }],
        vec![Item {
            kind: "preprint".into(),
            ..same()
        }],
        vec![Item {
            kind: "book".into(),
            ..same()
        }],
        vec![Item {
            title: "同一编号下另一文献".into(),
            ..duplicate()
        }],
        vec![item(TITLE, &["周松"], "2021")],
        vec![item(TITLE, &["王明"], "2020")],
        vec![item("住宅市场与公共交通的历史变迁史", &["王明"], "2021")],
    ] {
        let row = first(items);
        assert_eq!(row.status, Status::Candidate, "{row:?}");
        assert!(!row.doi_available);
    }
    assert_eq!(
        first(vec![item("公共交通", &["王明"], "2021")]).status,
        Status::NotFound
    );
    assert_eq!(
        first(vec![item("不同题名", &["王明"], "2021")]).status,
        Status::NotFound
    );
}

#[test]
fn ambiguous_doi_and_multiple_page_ranges() {
    let doc = sample(TITLE, ". 10.1234/aaa 10.1234/bbb");
    let z = Item {
        doi: "10.1234/aaa".into(),
        ..item(TITLE, &["王明"], "2021")
    };
    let row = &compare_library(&doc, 1, vec![z]).references[0];
    assert_eq!(row.status, Status::Candidate);
    assert!(!row.doi_available);
    let doc = sample(TITLE, ", 99, 31-33");
    let z = Item {
        publication_title: "甲学报".into(),
        volume: "16".into(),
        issue: "1".into(),
        pages: "23–30+99+31-33".into(),
        ..item(TITLE, &["王明"], "2021")
    };
    let row = &compare_library(&doc, 1, vec![z]).references[0];
    assert!(row.evidence[0].differences.is_empty(), "{row:?}");
    assert_eq!(row.fields.pages, "23-30, 99, 31-33");
}
