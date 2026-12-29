//! 机构简称只有署名和年份同时支持时才提供复核候选。
use super::{check_fixture, mini_docx, paragraph, CheckOptions};

#[test]
fn a_split_run_alias_must_belong_to_the_printed_organization() {
    let body = "<w:p><w:r><w:t>查阅 The Sky Union [T</w:t></w:r>\
                <w:r><w:t>SU] (2018) 的报告。</w:t></w:r></w:p>";
    let rest = [
        "The Sky Union (2018).",
        "The Sky Union [TSU] (2019).",
        "TSU (2018).",
        "Timber Survey Unit [TSU] (2018).",
        "The Sky Union [2] (2018).",
        "References",
        "The Sky Union [TSU]. (2018). First.",
        "The Sky Union. (2018). Second.",
        "Timber Survey Unit (TSU). (2018). Third.",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(
        &mini_docx(&format!("{body}{rest}")),
        &CheckOptions::default(),
    );
    let first = &r.citations[0];
    let (a, b) = first.span.unwrap();
    assert_eq!(&first.paragraph.text[a..b], "The Sky Union [TSU] (2018)");
    assert_eq!(r.references[0].used_by, [1]);
    assert!(r.references[1].used_by.is_empty());
    assert_eq!(r.references[2].used_by, [5]);
    assert_eq!(r.citations[1].candidate_reference_ids, [1, 2]);
    assert!(r.citations[2].matched_reference_ids.is_empty());
    assert_eq!(r.citations[3].candidate_reference_ids, [1, 3]);
}

#[test]
fn spaces_in_a_printed_full_name_do_not_select_a_shorter_name() {
    let r = super::author_lists::check(
        &[
            "The Sky  Union (2019).",
            "(The Sky  Union, 2019).",
            "The Sky  Union (2018).",
            "The Sky\u{202f}Union [2019].",
            "The Sky\u{a0}Union [2018].",
            "Sky Union (2019).",
            "The Sky Union [TSU] (2018).",
            "The Sky Union [J] (2018).",
            "The Sky Union [BAD] (2018).",
        ],
        &[
            "The Sky Union [TSU]. (2018). Team.",
            "Sky Union. (2019). Other.",
            "Union, E. (2019). Shorter.",
        ],
    );
    assert_eq!(r.citations.len(), 5);
    assert_eq!(r.references[0].used_by, [3, 5]);
    assert_eq!(r.references[1].used_by, [4]);
    assert!(r.references[2].used_by.is_empty());
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    assert!(hints[0].candidate_ids.is_empty());
    assert_eq!(hints[1].candidate_ids, [1]);
    assert!(hints.iter().all(|h| h.span.0 == 0));
}

#[test]
fn an_organization_at_the_end_of_a_joint_byline_cannot_match_alone() {
    let r = super::author_lists::check(
        &[
            "Cole and Council on Parks (2018).",
            "Cole &amp; Council on Parks (2018).",
            "Institute for Water and Council on Parks (2018).",
            "林远与 Council on Parks (2018).",
            "Council on Parks (2018).",
            "Cole &amp; Council on Parks [2018].",
        ],
        &[
            "Council on Parks. (2018). Solo.",
            "Cole and Council on Parks. (2018). Joint.",
        ],
    );
    assert_eq!(r.citations.len(), 5);
    assert_eq!(r.references[0].used_by, [5]);
    assert_eq!(r.references[1].used_by, [1, 2]);
    assert_eq!(
        r.citations[2].authors,
        ["instituteforwater", "councilonparks"]
    );
    let hints = r.missing_citations();
    assert_eq!(hints[0].span.0, 0);
    assert_eq!(hints[0].candidate_ids, [2]);
}

#[test]
fn printed_full_name_resolves_but_the_abbreviation_stays_a_hint() {
    let first = "Eastern Sky Union [ESU]. (2017). Pilot.";
    let r = super::author_lists::check(
        &[
            "(Eastern Sky Union, 2017).",
            "Western Sky Union (2017).",
            "ESU (2017).",
            "Eastern Sky Union (2018).",
            "(Eastern Sky Union [ESU], 2017).",
            "Eastern Sky Union [2017].",
            "Western Sky Union (2017, p. 5).",
            "The Sky Union (2018).",
            "The Sky Union (2019).",
            "EasternSkyUnion (2017).",
        ],
        &[
            first,
            "Western Sky Union (WSU). (2017). Report.",
            "The Sky Union [TSU]. (2018). The team.",
            "Sky Union. (2019). Short.",
        ],
    );
    assert_eq!(r.citations.len(), 8);
    assert_eq!(r.references[0].used_by, [1, 5]);
    assert_eq!(r.references[1].used_by, [2]);
    assert_eq!(r.references[2].used_by, [6]);
    assert!(r.references[3].used_by.is_empty());
    assert_eq!(r.citations[2].candidate_reference_ids, [1]);
    assert!(r.citations[2].matched_reference_ids.is_empty());
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    assert_eq!(hints[0].candidate_ids, [1]);
    assert_eq!(hints[1].candidate_ids, [2]);
    assert!(hints.iter().all(|h| h.span.0 == 0));

    let r = super::author_lists::check(
        &["Eastern Sky Union (2017).", "(Eastern Sky Union, 2017)."],
        &[first, "Eastern Sky Union. (2017). Other."],
    );
    for c in &r.citations {
        assert_eq!(c.status, citemate::CitationStatus::Ambiguous);
        assert_eq!(c.candidate_reference_ids, [1, 2]);
    }
    assert!(r.references.iter().all(|v| v.used_by.is_empty()));
}

#[test]
fn printed_the_is_part_of_a_known_organization_even_in_another_year() {
    let r = super::author_lists::check(
        &[
            "(The Harbor Research Team, 2018).",
            "The Harbor Research Team (2018).",
            "Harbor Research Team (2018).",
            "The Harbor Research Team (2019).",
            "See The Harbor Research Team (2018, p. 2).",
            "The Council on Rivers (2018).",
            "The Council on Rivers (2019).",
            "The Stone (2020).",
            "We follow the Stone (2020) example.",
        ],
        &[
            "The Harbor Research Team. (2018). Notes.",
            "Harbor Research Team. (2018). Essay.",
            "Harbor Research Team. (2019). Reports.",
            "The Council on Rivers. (2018). Water.",
            "Council on Rivers. (2019). River.",
            "Stone, D. (2020). Plan.",
        ],
    );
    assert_eq!(r.citations.len(), 8);
    assert_eq!(r.references[0].used_by, [1, 2]);
    assert_eq!(r.references[1].used_by, [3]);
    assert!(r.references[2].used_by.is_empty());
    assert_eq!(r.references[3].used_by, [5]);
    assert!(r.references[4].used_by.is_empty());
    assert_eq!(r.references[5].used_by, [7, 8]);
    assert_eq!(r.citations[7].raw, "Stone(2020)");
    let (a, b) = r.citations[1].span.unwrap();
    assert_eq!(&r.body[1].text[a..b], "The Harbor Research Team (2018)");
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 1);
    assert_eq!(hints[0].candidate_ids, [1]);
    let (a, b) = hints[0].span;
    assert_eq!(
        &r.body[4].text[a..b],
        "The Harbor Research Team (2018, p. 2)"
    );
}

#[test]
fn organization_with_a_preposition_cannot_become_a_person_or_a_shorter_agency() {
    let r = super::author_lists::check(
        &[
            "The Council on Parks (2015) reports.",
            "(Council on Parks, 2015).",
            "Council on Parks (2016) reports.",
            "The work of Parks (2015).",
            "Based on Parks (2016).",
            "Institute for Coastal Studies (2015).",
            "National Centre for Coastal Studies (2015).",
            "Bureau of Coastal Studies (2015).",
            "Coastal Studies (2015).",
            "Council on Parks (2015, p. 44).",
        ],
        &[
            "Council on Parks. (2015). City Plan.",
            "Parks, A. (2015). Press.",
            "Parks, B. (2016). Plans.",
            "Coastal Studies. (2015). Reports.",
            "National Centre for Coastal Studies. (2015). Tide.",
        ],
    );
    assert_eq!(r.citations.len(), 9);
    assert_eq!(r.references[0].used_by, [1, 2]);
    assert_eq!(r.references[1].used_by, [4]);
    assert_eq!(r.references[2].used_by, [5]);
    assert_eq!(r.references[3].used_by, [9]);
    assert_eq!(r.references[4].used_by, [7]);
    for index in [2, 5, 7] {
        assert!(r.citations[index].matched_reference_ids.is_empty());
    }
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 1);
    assert_eq!(hints[0].candidate_ids, [1]);
    let (a, b) = hints[0].span;
    assert_eq!(&r.body[9].text[a..b], "Council on Parks (2015, p. 44)");
}

#[test]
fn square_abbreviation_keeps_the_entry_separate_and_is_only_a_hint() {
    use citemate::{CandidateEvidence, CandidateHint, CitationStatus};
    for line in [
        "World Air Board [WAB]. (2019). Rainfall.",
        "World Air Board［ＷＡＢ］，２０1９． Rainfall.",
        "[2] World Air Board [ WAB ]. 2019. Rainfall.",
        "[2018] World Air Board [WAB]. (2019). Rainfall[R]. Paris.",
        "2018. World Air Board [WAB]. 2019. Rainfall.",
    ] {
        let xml = [
            "(Smith, 2019; WAB, 2019; Jones, 2021).",
            "References",
            "Smith, J. (2019). Roads.",
            line,
            "Jones, L. (2021). Ports.",
        ]
        .map(paragraph)
        .concat();
        let (r, _) = check_fixture(&mini_docx(&xml), &CheckOptions::default());
        assert_eq!(r.references.len(), 3, "{line}");
        assert_eq!(r.bibliography[0].raw, "Smith, J. (2019). Roads.");
        assert_eq!(r.bibliography[1].raw, line);
        assert_eq!(r.bibliography[2].raw, "Jones, L. (2021). Ports.");
        assert_eq!(r.references[0].used_by, [1]);
        assert!(r.references[1].used_by.is_empty());
        assert_eq!(r.references[2].used_by, [3]);
        let c = &r.citations[1];
        assert_eq!(c.status, CitationStatus::Missing);
        assert!(c.matched_reference_ids.is_empty());
        assert_eq!(c.candidate_reference_ids, [2]);
        assert_eq!(
            c.candidate_evidence(),
            Some(&CandidateEvidence::Hints(vec![(
                2,
                CandidateHint::OrganizationAbbreviations(vec!["WAB".into()])
            )]))
        );
        assert_eq!((r.stats().matched, r.stats().cited), (2, 2));
    }
}

#[test]
fn square_abbreviation_uses_the_printed_year_and_all_same_year_candidates() {
    let xml = [
        "(WAB, 2019; WAB, 2019a; WAB, 2020; Wab, 2019; WAB et al., 2019).",
        "References",
        "World Air Board [WAB]. (2019). Rainfall.",
        "Western Agriculture Bureau [WAB], 2019. Farming.",
        "World Air Board [WAB]. 2019a. Temperature.",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&xml), &CheckOptions::default());
    assert_eq!(r.references.len(), 3);
    let expected: [&[usize]; 5] = [&[1, 2], &[3], &[], &[], &[]];
    assert_eq!(r.citations.len(), expected.len());
    for (c, ids) in r.citations.iter().zip(expected) {
        assert_eq!(c.candidate_reference_ids, ids, "{}", c.raw);
        assert!(c.matched_reference_ids.is_empty());
    }
    assert!(r.references.iter().all(|entry| entry.used_by.is_empty()));
}

#[test]
fn square_abbreviation_does_not_hide_a_real_type_or_a_later_publication_year() {
    use citemate::ReferenceKind;
    for byline in ["World Air Board [WAB]", "World Air Board (WAB)"] {
        for (tail, kind, expected) in [
            ("[R]. Paris.", ReferenceKind::Report, "2019"),
            (
                "[J/OL]. Example Journal, 2020, 12(3): 2–8.",
                ReferenceKind::Journal,
                "2020",
            ),
        ] {
            let raw = format!("{byline}. (2019). Rainfall in 2018{tail}");
            let xml = ["(WAB, 2019; WAB, 2020).", "References", &raw]
                .map(paragraph)
                .concat();
            let (r, _) = check_fixture(&mini_docx(&xml), &CheckOptions::default());
            let rec = &r.bibliography[0];
            assert_eq!(rec.raw, raw);
            assert_eq!(rec.kind, kind, "{raw}");
            assert_eq!(rec.title.as_deref(), Some("Rainfall in 2018"), "{raw}");
            assert_eq!(rec.year.as_deref(), Some(expected), "{raw}");
            assert_eq!(r.references[0].year, rec.year);
            assert!(r.references[0].used_by.is_empty());
            assert!(r.citations[1].candidate_reference_ids.is_empty());
            assert_eq!(
                r.citations[0].candidate_reference_ids == [1],
                expected == "2019"
            );
        }
    }
}

#[test]
fn square_abbreviation_separates_a_marked_title_with_a_later_year_without_a_hint() {
    use citemate::ReferenceKind;
    for (raw, title, kind) in [
        (
            "World Air Board [WAB]. Cities in 2018[R]. Paris, 2022.",
            "Cities in 2018",
            ReferenceKind::Report,
        ),
        (
            "World Air Board ［ＷＡＢ］． ２０１９ Census［Ｒ］． Paris, ２０２２.",
            "２０１９ Census",
            ReferenceKind::Report,
        ),
        (
            "World Air Board [WAB]. 2019–2021 survey[J/OL]. Example Journal, 2022, 5:1–9.",
            "2019–2021 survey",
            ReferenceKind::Journal,
        ),
        (
            "World Air Board [WAB]. 2019.02.01 observations[R]. Paris, 2022.",
            "2019.02.01 observations",
            ReferenceKind::Report,
        ),
        (
            "World Air Board [WAB]. ２０１９．０２．０１ observations[R]. Paris, ２０２２.",
            "２０１９．０２．０１ observations",
            ReferenceKind::Report,
        ),
        (
            "World Air Board [WAB]. Rainfall[J]. Small Journal, 2022, 12(3), 2019.",
            "Rainfall",
            ReferenceKind::Journal,
        ),
        (
            "World Air Board [WAB]. Rainfall[J]. Small Journal, 2022: 2019.",
            "Rainfall",
            ReferenceKind::Journal,
        ),
        (
            "World Air Board [WAB]. Rainfall[J]. Small Journal, 12(3) (2022): 2019.",
            "Rainfall",
            ReferenceKind::Journal,
        ),
        (
            "World Air Board [WAB]. Rainfall[J]. Small Journal, 12(3): 2019, 2022.",
            "Rainfall",
            ReferenceKind::Journal,
        ),
    ] {
        let xml = [
            "(Smith, 2019; WAB, 2019; WAB, 2022; Jones, 2021).",
            "References",
            "Smith, J. (2019). Roads.",
            raw,
            "Jones, L. (2021). Ports.",
        ]
        .map(paragraph)
        .concat();
        let (r, _) = check_fixture(&mini_docx(&xml), &CheckOptions::default());
        assert_eq!(r.references.len(), 3, "{raw}");
        let b = &r.bibliography[1];
        assert_eq!(b.raw, raw);
        assert_eq!(b.kind, kind);
        assert_eq!(b.title.as_deref(), Some(title));
        assert_eq!(b.year.as_deref(), Some("2022"));
        assert_eq!(r.references[1].year, b.year);
        assert!(r
            .citations
            .iter()
            .all(|c| c.candidate_reference_ids.is_empty()));
        assert_eq!(r.references[0].used_by, [1]);
        assert!(r.references[1].used_by.is_empty());
        assert_eq!(r.references[2].used_by, [4]);
    }
}

#[test]
fn square_abbreviation_needs_a_publication_year_outside_pages_and_links() {
    for tail in [
        "12(3), 2019.",
        "１２(３), ２０１９.",
        "12(3), 2019~2022.",
        "12(3): 17–19. DOI:10.1234/2019",
        "12(3): 17–19. [cited 2019 May 1].",
    ] {
        let line = format!("World Air Board [WAB]. Rainfall[J]. Small Journal, {tail}");
        let xml = [
            "(Smith, 2019; WAB, 2019; Jones, 2021).",
            "References",
            "Smith, J. (2019). Roads.",
            &line,
            "Jones, L. (2021). Ports.",
        ]
        .map(paragraph)
        .concat();
        let (r, _) = check_fixture(&mini_docx(&xml), &CheckOptions::default());
        assert_eq!(r.references.len(), 2, "{line}");
        assert!(r.citations[1].matched_reference_ids.is_empty());
        assert!(r.citations[1].candidate_reference_ids.is_empty());
        assert_eq!(r.references[0].used_by, [1]);
        assert_eq!(r.references[1].used_by, [3]);
    }
}

#[test]
fn square_abbreviation_requires_an_intact_byline_and_exact_initials() {
    for line in [
        "World Air Board [Wab]. 2019. Study.",
        "World Board Air [WAB]. 2019. Study.",
        "Watch. Air Board [WAB]. 2019. Study.",
        "World Air Board [WAB] et al. 2019. Study.",
        "West, A. (2019). World Air Board [WAB]. Example Journal, 3, 1–8.",
        "World Air Board [WAB]. Study. 2019.",
        "W A B [WAB]. (2019). Study.",
        "World Air Board [WAB]. 2019–2021 survey. London, 2022.",
        "World Air Board [WAB]. 2019.02.01. London, 2022.",
        "World Air Board [WAB]. (2019. Study.",
        "World Air Board [WAB]. Cities[R]. Paris. [2019.05.01].",
        "World Air Board [WAB]. Cities[R]. Paris. 10.1234/2019.",
        "Data Bank [DB]. 2019. Study.",
        "Electronic Bulletin [EB]. 2019. Study.",
        "Research Group [J]. 2019. Study.",
    ] {
        let xml = [
            "(WAB, 2019; DB, 2019; EB, 2019).",
            "References",
            "Smith, J. (2019). Rainfall.",
            line,
        ]
        .map(paragraph)
        .concat();
        let (r, _) = check_fixture(&mini_docx(&xml), &CheckOptions::default());
        assert!(r.citations.iter().all(|c|c.matched_reference_ids.is_empty() && c.candidate_reference_ids.is_empty()),"{line}");
        assert!(r.references.iter().all(|v| v.used_by.is_empty()));
    }
}

#[test]
fn printed_abbreviations_need_a_matching_year_order_and_complete_byline() {
    use citemate::{CandidateEvidence, CandidateHint, CitationStatus};
    let body = [
        "Reports (GEC 2014; RFA and TIB 2021; MTC 2020).",
        "Compare (TIB and RFA 2021; RFA 2021; GEC 2022; MTA 2021).",
        "Other names (Gec 2014; MEC 2012; EOA 2014).",
        "More (GEC 2014a; GEC et al. 2014; ARD 2011; GFW 2018).",
        "References",
        "Global Energy Council (GEC). 2014. Renewable supply.",
        "Regional Forest Agency (RFA) and Timber Industry Board (TIB). 2021. Reports.",
        "Marine Trade Committee (MTC). 2020. Ports.",
        "Market Trends Council (MTC). 2020. Transport.",
        "Briggs, L. (2021). Model Trade Association (MTA).",
        "Marine Ecology Council. 2012. Biodiversity.",
        "Reed, F. Energy Outlook Agency (EOA). Industry, 2014.",
        "City Commission. Annual Regional Data (ARD). 2011. Records.",
        "Global Fresh Water (Gfw). 2018. Reports.",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&body), &CheckOptions::default());
    assert_eq!(r.citations.len(), 14);
    let expected: [&[usize]; 14] = [
        &[1],
        &[2],
        &[3, 4],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
        &[],
    ];
    for (c, ids) in r.citations.iter().zip(expected) {
        assert_eq!(c.status, CitationStatus::Missing, "{}", c.raw);
        assert!(c.matched_reference_ids.is_empty());
        assert_eq!(c.candidate_reference_ids, ids, "{}", c.raw);
    }
    let joined = &r.citations[1];
    assert_eq!(
        joined.candidate_evidence(),
        Some(&CandidateEvidence::Hints(vec![(
            2,
            CandidateHint::OrganizationAbbreviations(vec!["RFA".into(), "TIB".into()])
        )]))
    );
    assert!(joined.message.contains("RFA") && joined.message.contains("TIB"));
    assert!(r.references.iter().all(|v| v.used_by.is_empty()));
    assert_eq!(
        r.rows
            .iter()
            .filter(|row| row.pending_confirmation())
            .count(),
        3
    );
}
