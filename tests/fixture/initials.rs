//! 带点的名字缩写与姓分开核对，不能把缩写拼成别人的姓。
use super::{author_lists::check, check_fixture, mini_docx, paragraph, CheckOptions};
use citemate::{AuditKind, CitationStatus, CslMode, Replacement};

#[test]
fn surname_particles_are_part_of_the_target_in_lists_and_page_hints() {
    let entries = [
        "van den Berg, P. (2021). Long.",
        "Berg, T. (2021). Short.",
        "Lin, E., de Vries, M., &amp; Cole, T. (2021). Full.",
        "de Vries, M., &amp; Cole, T. (2021). Pair.",
        "Santos, H. (2021). Solo.",
        "dos Santos, A. (2020). Earlier.",
    ];
    let r = check(
        &[
            "See van </w:t></w:r><w:r><w:t>den Berg (2021).",
            "Berg (2021).",
            "Lin, de Vries, and Cole (2021).",
            "(Lin, de Vries, and Cole, 2021).",
            "de Vries and Cole (2021).",
            "dos Santos (2021).",
            "van den Berg (2021, p. 2).",
            "dos Santos [2020].",
        ],
        &entries,
    );
    assert_eq!(r.citations.len(), 6);
    assert_eq!(r.references[0].used_by, [1]);
    assert_eq!(r.references[1].used_by, [2]);
    assert_eq!(r.references[2].used_by, [3, 4]);
    assert_eq!(r.references[3].used_by, [5]);
    assert_eq!(r.citations[5].authors, ["dossantos"]);
    assert!(r.citations[5].matched_reference_ids.is_empty());
    assert!(r.citations[5].candidate_reference_ids.contains(&6));
    assert!(r.references[4..].iter().all(|e| e.used_by.is_empty()));
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    assert_eq!(hints[0].candidate_ids, [1]);
    assert_eq!(hints[1].candidate_ids, [6]);
    let (a, b) = hints[0].span;
    assert_eq!(&r.body[6].text[a..b], "van den Berg (2021, p. 2)");
    let short = check(&["el Said (2021)."], &["Said, P. (2021). Other."]);
    assert_eq!(short.citations[0].authors, ["elsaid"]);
    assert!(short.references[0].used_by.is_empty());
}

#[test]
fn a_chinese_join_between_latin_surnames_preserves_both_authors_in_a_footnote() {
    let body = format!(
        r#"<w:p><w:r><w:footnoteReference w:id="1"/></w:r></w:p>{}{}{}"#,
        paragraph("参考文献"),
        paragraph("Miller M, Cole J., 2016, Joined."),
        paragraph("Cole J., 2016, Solo."),
    );
    let notes = r#"<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
        <w:footnote w:id="1"><w:p>
          <w:r><w:t xml:space="preserve">另见Miller 和 </w:t></w:r>
          <w:r><w:t>Cole (2016)，Miller与Cole（2016），Cole 和 Miller (2016)。</w:t></w:r>
        </w:p></w:footnote></w:footnotes>"#;
    let source = super::mini_docx_with_notes(&body, notes, super::MINIMAL_ENDNOTES);
    let (r, _) = check_fixture(&source, &CheckOptions::default());
    assert_eq!(r.citations.len(), 3);
    assert_eq!(r.references[0].used_by, [1, 2]);
    assert!(r.references[1].used_by.is_empty());
    for (c, text) in r.citations.iter().zip([
        "Miller 和 Cole (2016)",
        "Miller与Cole（2016）",
        "Cole 和 Miller (2016)",
    ]) {
        let (a, b) = c.span.unwrap();
        assert_eq!(&c.paragraph.text[a..b], text);
        assert_eq!(c.authors.len(), 2);
    }
    let only_second = check(
        &["Cole (2016) writes."],
        &["Miller M, Cole J., 2016, Joined."],
    );
    assert_eq!(only_second.citations[0].candidate_reference_ids, [1]);
    assert_eq!(only_second.stats().matched, 0);
    assert!(only_second.references[0].used_by.is_empty());
}

#[test]
fn a_dotted_given_name_does_not_create_another_surname() {
    let r = check(
        &[
            "See (C. Han, 2022; A. Li, 2023; M. A. Li, 2024).",
            "C. Han (2022) and A. Li (2023) agree.",
            "R. Han (2022) disagrees.",
        ],
        &[
            "Chan, S. (2022). Theory.",
            "Han, C. (2022). Markets.",
            "Ali, D. (2023). Survey.",
            "Li, A. (2023). Data.",
            "Mali, P. (2024). Methods.",
        ],
    );
    assert_eq!(r.citations.len(), 6);
    assert_eq!(r.references[1].used_by, [1, 4]);
    assert_eq!(r.references[3].used_by, [2, 5]);
    for i in [0, 2, 4] {
        assert!(r.references[i].used_by.is_empty());
    }
    assert_eq!(r.citations[2].authors, ["li"]);
    let conflict = &r.citations[5];
    assert_eq!(conflict.candidate_reference_ids, [2]);
    assert!(conflict.message.contains("首字母"), "{}", conflict.message);
    assert_eq!(r.stats().matched, 4);
}

#[test]
fn every_explicit_initial_needs_evidence_in_the_same_position() {
    let r = check(
        &[
            "A. Smith (2017) agrees with B. Smith (2017).",
            "Smith (2017) and K. Smith (2017) disagree.",
            "See (A. B. Lee, 2018; J.-L. King, 2019; J. Lee, 2018).",
            "J. B. Miller (2021) reports. C. Cole (2020) reports.",
            "J. B. Miller (2022) reports. J. Miller (2022) reports.",
        ],
        &[
            "Smith, A. (2017). Review.",
            "Smith, B. (2017). Review.",
            "Lee, A. (2018). Data.",
            "Lee, A. B. (2018). More data.",
            "King, J.-L. (2019). Methods.",
            "Miller, J. C. (2021). Results.",
            "Cole (2020). Survey.",
            "Miller, J. B. (2022). One.",
            "Miller, J. C. (2022). Two.",
        ],
    );
    assert_eq!(r.citations.len(), 11);
    assert_eq!(r.references[0].used_by, [1]);
    assert_eq!(r.references[1].used_by, [2]);
    assert_eq!(r.references[4].used_by, [6]);
    assert_eq!(r.references[7].used_by, [10]);
    assert_eq!(r.stats().matched, 4);
    assert_eq!(r.citations[2].candidate_reference_ids, [1, 2]);
    assert_eq!(r.citations[4].candidate_reference_ids, [3, 4]);
    assert_eq!(r.citations[7].candidate_reference_ids, [6]);
    assert_eq!(r.citations[8].candidate_reference_ids, [7]);
    assert_eq!(r.citations[10].candidate_reference_ids, [8, 9]);
    assert!(r.citations[8].message.contains("首字母"));
}

#[test]
fn an_initial_on_a_coauthor_never_links_the_solo_work() {
    let r = check(
        &[
            "See J. Miller and T. Cole (2019).",
            "See (Miller and T. Cole, 2019; J. Miller &amp; Cole, 2019).",
            "R. Miller and T. Cole (2019) disagree.",
            "Miller and Y. Cole (2019) disagree.",
            "J. Miller and T. Cole [2019].",
            "See also J. Miller and T. Cole (2019, p. 4).",
            "J. Huang and Z. Huang (2014) agree.",
            "Z. Huang and J. Huang (2014) disagree.",
            "A. Smith, R. Kelly and J. Bell (2002) report.",
        ],
        &[
            "Miller, J., &amp; Cole, T. (2019). Joined.",
            "Cole, T. (2019). Solo.",
            "Huang, J., &amp; Huang, Z. (2014). Joined.",
            "Huang, Z. (2014). Solo.",
            "Smith, A., Kelly, R., &amp; Bell, J. (2002). Report.",
            "Bell, J. (2002). Solo.",
        ],
    );
    assert_eq!(r.citations.len(), 8);
    assert_eq!(r.references[0].used_by, [1, 2, 3]);
    assert_eq!(r.references[2].used_by, [6]);
    assert_eq!(r.references[4].used_by, [8]);
    assert_eq!(r.stats().matched, 5);
    for c in &r.citations[3..5] {
        assert_eq!(c.authors, ["miller", "cole"]);
        assert_eq!(c.candidate_reference_ids, [1]);
    }
    let c = &r.citations[0];
    let (a, b) = c.span.unwrap();
    assert_eq!(&c.paragraph.text[a..b], "J. Miller and T. Cole (2019)");
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    for (hint, expected) in hints.iter().zip([
        "J. Miller and T. Cole [2019]",
        "J. Miller and T. Cole (2019, p. 4)",
    ]) {
        assert_eq!(hint.candidate_ids, [1]);
        let p = r
            .body
            .iter()
            .find(|p| p.block_index == hint.block_index)
            .unwrap();
        assert_eq!(&p.text[hint.span.0..hint.span.1], expected);
    }
}

#[test]
fn a_comma_before_the_join_does_not_drop_the_first_author() {
    let r = check(
        &[
            "J. Miller, and T. Cole (2019) agree.",
            "See (J. Miller, &amp; T. Cole, 2019).",
            "J. Miller和T. Cole（2019）提出。",
            "J. Miller，＆T. Cole（2019）提出。",
            "参见J. Miller与T. Cole［2019］。",
            "J. Miller, and T. Cole (2019, p. 10).",
            "J. Miller, T. Cole (2019) report.",
            "Chen, J., Lee, Y., and T. Cole (2019) report.",
        ],
        &[
            "Miller, J., &amp; Cole, T. (2019). Joined.",
            "Cole, T. (2019). Solo.",
        ],
    );
    assert_eq!(r.citations.len(), 6);
    assert_eq!(r.references[0].used_by, [1, 2, 3, 4]);
    assert!(r.references[1].used_by.is_empty());
    assert_eq!(
        r.missing_citations()
            .iter()
            .map(|h| h.candidate_ids.clone())
            .collect::<Vec<_>>(),
        [vec![1], vec![1]]
    );
    for c in &r.citations[4..] {
        let (start, _) = c.span.unwrap();
        assert_eq!(start, 0, "{}", c.raw);
        assert!(c.matched_reference_ids.is_empty());
    }
}

#[test]
fn an_unconfirmed_pair_does_not_resolve_another_et_al_or_split_a_surname() {
    let r = check(
        &[
            "B. Chen and Li (2020) report.",
            "Chen et al. (2020) report.",
            "B. Chen-Li (2020) and B. Chen et al. (2020) report.",
            "See (R. A. O., 2019).",
            "Chen, J., and J. Roth (2015) report.",
        ],
        &[
            "Chen, A., &amp; Li, J. (2020). Data.",
            "Chen, K., Hu, D., &amp; Lam, T. (2020). Data.",
            "Rao, Y. (2019). Data.",
            "Chen, K., &amp; Roth, T. (2015). Sample data.",
            "Roth, J. (2015). Solo.",
        ],
    );
    assert_eq!(r.citations.len(), 6);
    assert_eq!(r.citations[1].status, CitationStatus::Ambiguous);
    assert_eq!(r.citations[1].candidate_reference_ids, [1, 2]);
    assert_eq!(r.stats().matched, 0);
    assert!(r.references.iter().all(|e| e.used_by.is_empty()));
}

#[test]
fn a_label_or_an_abbreviation_before_a_surname_is_not_a_given_name() {
    let r = check(
        &[
            "We covered Group A. Miller (2019) analyzed Group B.",
            "Part I. Miller (2019) agrees.",
            "This is from the U.S. Miller (2019) agrees.",
            "See e.g. Miller (2019).",
            "It is in Table A. Miller (2019) agrees.",
        ],
        &["Miller, J. (2019). Results."],
    );
    assert_eq!(r.references[0].used_by, [1, 2, 3, 4, 5]);
    for c in &r.citations {
        let (a, b) = c.span.unwrap();
        assert_eq!(&c.paragraph.text[a..b], "Miller (2019)");
    }
}

#[test]
fn a_label_consumes_only_its_own_initial() {
    let r = check(
        &[
            "Group B. J. Miller (2019) reports.",
            "In Model A. T. Miller (2019) writes.",
            "However, T. Miller (2019) disagrees.",
            "Roland and J. Miller (2018) agree.",
            "From the U.S. J. Miller (2019) reports.",
        ],
        &[
            "Miller, T. (2019). Results.",
            "Miller, J. (2019). Data.",
            "Roland, C. and Miller, J. (2018). Joint.",
        ],
    );
    assert_eq!(r.references[0].used_by, [2, 3]);
    assert_eq!(r.references[1].used_by, [1, 5]);
    assert_eq!(r.references[2].used_by, [4]);
    for (c, prefix) in
        r.citations
            .iter()
            .zip(["J. Miller", "T. Miller", "T. Miller", "Roland", "J. Miller"])
    {
        let (start, _) = c.span.unwrap();
        assert!(c.paragraph.text[start..].starts_with(prefix), "{}", c.raw);
    }
}

#[test]
fn a_pure_comma_list_with_initials_needs_review_even_if_the_byline_exists() {
    let r = check(
        &[
            "See Miller, T. Cole (2018).",
            "J. Miller, T. Cole (2018).",
            "See (Miller, T. Cole, 2018).",
            "Miller, T. Cole [2018].",
            "However, T. Cole (2018) reports.",
            "Furthermore, T. Cole (2018) reports.",
        ],
        &[
            "Miller, J., &amp; Cole, T. (2018). Joint.",
            "Cole, T. (2018). Solo.",
        ],
    );
    assert_eq!(r.citations.len(), 5);
    assert_eq!(r.references[1].used_by, [4, 5]);
    assert!(r.references[0].used_by.is_empty());
    for c in &r.citations[..3] {
        assert!(c.raw.contains("Miller, T. Cole"));
        assert_eq!(c.candidate_reference_ids, [1]);
        assert!(c.message.contains("区分"), "{}", c.message);
    }
    assert_eq!(r.missing_citations()[0].candidate_ids, [1]);
    for c in &r.citations[3..] {
        let (a, b) = c.span.unwrap();
        assert_eq!(&c.paragraph.text[a..b], "T. Cole (2018)");
    }
}

#[test]
fn chinese_list_marks_between_latin_names_preserve_the_byline() {
    let r = check(
        &[
            "J. Miller，和 T. Cole (2019) report.",
            "J. Miller,与T. Cole (2019) report.",
            "J. Miller、T. Cole (2019) report.",
            "See (J. Miller、Cole, 2019).",
            "J. Miller、T. Cole、K. Smith (2019) report.",
            "J. Miller、R. Cole (2019) report.",
            "J. Miller、T. Cole［2019］。",
            "J. Miller、Cole (2019, p. 2).",
        ],
        &[
            "Miller, J., &amp; Cole, T. (2019). Joint.",
            "Cole, T. (2019). Solo.",
            "Miller, J., Cole, T., &amp; Smith, K. (2019). Three.",
            "Smith, K. (2019). Solo.",
        ],
    );
    assert_eq!(r.citations.len(), 6);
    assert_eq!(r.references[0].used_by, [1, 2, 3, 4]);
    assert_eq!(r.references[2].used_by, [5]);
    assert!(r.references[1].used_by.is_empty() && r.references[3].used_by.is_empty());
    assert_eq!(r.citations[5].candidate_reference_ids, [1, 3]);
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    for (i, h) in hints.iter().enumerate() {
        assert_eq!(h.candidate_ids, [1, 3]);
        assert!(r.body[i + 6].text[h.span.0..h.span.1].starts_with("J. Miller、"));
    }
}

#[test]
fn the_last_join_never_discards_an_earlier_author() {
    let tail = "Cole, T., &amp; Smith, K. (2019). Pair.";
    let solo = "Smith, K. (2019). Solo.";
    let team = "Miller, J., Cole, T., &amp; Smith, K. (2019). Three.";
    let body = [
        "J. Miller、T. Cole和K. Smith（2019）同意。",
        "However, J. Miller、T. Cole 和 K. Smith (2019) agree.",
        "J. Miller、T. Cole 与 K. Smith (2019) agree.",
        "J. Miller、T. Cole and K. Smith (2019) agree.",
        "J. Miller、T. Cole, &amp; K. Smith (2019) agree.",
        "See (J. Miller、T. Cole 和 K. Smith, 2019).",
        "Q. Miller、T. Cole &amp; K. Smith (2019) disagree.",
        "J. Miller、T. Cole 和 K. Smith［2019］。",
        "J. Miller、T. Cole 和 K. Smith（2019，第5页）。",
    ];
    let r = check(&body, &[team, tail, solo]);
    assert_eq!(r.citations.len(), 7);
    assert_eq!(r.references[0].used_by, [1, 2, 3, 4, 5, 6]);
    assert_eq!(r.citations[6].candidate_reference_ids, [1]);
    assert!(r.references[1..].iter().all(|e| e.used_by.is_empty()));
    let c = &r.citations[1];
    let (a, b) = c.span.unwrap();
    assert_eq!(
        &c.paragraph.text[a..b],
        "J. Miller、T. Cole 和 K. Smith (2019)"
    );
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    for (h, text) in hints.iter().zip(&body[7..]) {
        assert_eq!(h.candidate_ids, [1]);
        let p = r
            .body
            .iter()
            .find(|p| p.block_index == h.block_index)
            .unwrap();
        assert_eq!(&p.text[h.span.0..h.span.1], text.trim_end_matches('。'));
    }
    let absent = check(&body, &[tail, solo]);
    assert_eq!(absent.citations.len(), 7);
    assert!(absent
        .citations
        .iter()
        .all(|c| c.authors == ["miller", "cole", "smith"]));
    assert!(absent.references.iter().all(|r| r.used_by.is_empty()));
}

#[test]
fn comma_and_list_mark_preserve_all_names_even_without_the_team() {
    let body = [
        "However, J. Miller、Cole, King (2019) agree.",
        "J. Miller，Cole、King（2019）。",
        "Miller、T. Cole，L. King（2019）。",
        "Likewise, J． Miller、Cole, King (2019) agree.",
        "See (J. Miller、Cole, King, 2019).",
        "See (J. Miller, Cole、King, 2019).",
        "Miller、Cole, King (2019) agree.",
        "R. Miller、Cole, King (2019) disagree.",
        "J. Miller，Cole、Q. King (2019) disagree.",
        "See J. Miller，Cole、King［2019］。",
        "J. Miller、T. Cole，King（2019，第 5 页）。",
    ];
    let team = "Miller, J., Cole, T., &amp; King, L. (2019). Team.";
    let tail = "Cole, T., &amp; King, L. (2019). Pair.";
    let solo = "King, L. (2019). Solo.";
    let r = check(&body, &[team, solo, tail]);
    assert_eq!(r.citations.len(), 9);
    assert_eq!(r.references[0].used_by, [1, 2, 3, 4, 5, 6, 7]);
    assert!(r.references[1..].iter().all(|e| e.used_by.is_empty()));
    for c in &r.citations[7..] {
        assert_eq!(c.candidate_reference_ids, [1]);
    }
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    for (i, h) in hints.iter().enumerate() {
        assert_eq!(h.candidate_ids, [1]);
        let text = &r.body[i + 9].text;
        assert_eq!(
            &text[h.span.0..h.span.1],
            text.trim_start_matches("See ").trim_end_matches('。')
        );
    }
    let absent = check(&body, &[solo, tail]);
    assert_eq!(absent.citations.len(), 9);
    assert!(absent.references.iter().all(|e| e.used_by.is_empty()));
    for c in r.citations.iter().chain(&absent.citations) {
        assert_eq!(c.authors, ["miller", "cole", "king"], "{}", c.raw);
        let (a, b) = c.span.unwrap();
        let span = &c.paragraph.text[a..b];
        assert!(!span.contains("However") && !span.contains("Likewise"));
    }
    assert!(absent
        .missing_citations()
        .iter()
        .all(|h| h.candidate_ids.is_empty()));
}

#[test]
fn comma_only_initials_keep_a_three_author_candidate_without_a_link() {
    let body = [
        "J. Miller, Cole, King (2019).",
        "J. Miller, T. Cole, King (2019).",
        "Group A. J. Miller，Cole, L. King（2019）。",
        "See (J. Miller, Cole, L. King, 2019).",
        "Miller, Cole, L. King (2019).",
        "J. Miller, Cole, King [2019].",
    ];
    let team = "Miller, J., Cole, T., &amp; King, L. (2019). Team.";
    let tail = "Cole, T., &amp; King, L. (2019). Pair.";
    let solo = "King, L. (2019). Solo.";
    let r = check(&body, &[team, tail, solo]);
    assert_eq!(r.citations.len(), 5);
    for c in &r.citations {
        assert_eq!(c.authors, ["miller", "cole", "king"], "{}", c.raw);
        assert_eq!(c.candidate_reference_ids, [1]);
        assert!(c.message.contains("区分"), "{}", c.message);
    }
    assert!(r.references.iter().all(|e| e.used_by.is_empty()));
    let (a, b) = r.citations[2].span.unwrap();
    assert_eq!(&r.body[2].text[a..b], "J. Miller，Cole, L. King（2019）");
    assert_eq!(r.missing_citations()[0].candidate_ids, [1]);
    let absent = check(&body[..4], &[tail, solo]);
    assert_eq!(absent.citations.len(), 4);
    assert!(absent.references.iter().all(|e| e.used_by.is_empty()));
}

#[test]
fn ordinary_commas_still_end_the_leading_clause_before_a_pair() {
    let r = check(
        &[
            "However, T. Cole、L. King (2019) agree.",
            "Furthermore, Cole、King (2019) agree.",
            "In contrast, Cole、King (2019) agree.",
            "研究发现，Cole、King（2019）同意。",
        ],
        &["Cole, T., &amp; King, L. (2019). Pair."],
    );
    assert_eq!(r.references[0].used_by, [1, 2, 3, 4]);
    for c in &r.citations {
        let (a, b) = c.span.unwrap();
        let text = &c.paragraph.text[a..b];
        assert!(
            text.starts_with("Cole") || text.starts_with("T. Cole"),
            "{text}"
        );
    }
}

#[test]
fn a_han_intro_touches_the_surname_without_changing_the_byline() {
    let team = "Miller, J., Cole, T., &amp; King, L. (2019). Team.";
    let tail = "Cole, T., &amp; King, L. (2019). Pair.";
    let solo = "King, L. (2019). Solo.";
    let body = [
        "参见Miller、Cole, King (2019).",
        "另见Miller、T. Cole, King (2019).",
        "详见Miller，Cole、King（2019）。",
        "参见 Miller，T. Cole、King (2019).",
        "参考Miller、Cole, L. King (2019).",
        "参见Miller，T. Cole, King（2019）。",
        "参见Miller、Cole, King［2019］。",
        "另见Miller、T. Cole，King（2019，第 5 页）。",
    ];
    let r = check(&body, &[team, tail, solo]);
    assert_eq!(r.references[0].used_by, [1, 2, 3, 4, 5]);
    assert_eq!(r.citations[5].candidate_reference_ids, [1]);
    assert!(r.references[1..].iter().all(|e| e.used_by.is_empty()));
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    for (i, hint) in hints.iter().enumerate() {
        assert_eq!(hint.candidate_ids, [1]);
        let text = &r.body[i + 6].text;
        assert_eq!(
            &text[hint.span.0..hint.span.1],
            &text[text.find("Miller").unwrap()..text.trim_end_matches('。').len()]
        );
    }
    let absent = check(&body, &[tail, solo]);
    assert!(absent.references.iter().all(|e| e.used_by.is_empty()));
    for result in [&r, &absent] {
        assert_eq!(result.citations.len(), 6);
        for c in &result.citations {
            assert_eq!(c.authors, ["miller", "cole", "king"], "{}", c.raw);
            let (a, b) = c.span.unwrap();
            assert!(c.paragraph.text[a..b].starts_with("Miller"));
        }
    }
}

#[test]
fn an_embedded_capital_and_a_discourse_word_do_not_supply_an_author() {
    let r = check(
        &[
            "miniMiller、Cole, King (2019).",
            "可见However, Cole、King（2019）。",
            "意见Furthermore，Cole、King（2019）。",
            "Group A. Miller, Cole (2019).",
        ],
        &[
            "Miller, J., Cole, T., &amp; King, L. (2019). Team.",
            "Cole, T., &amp; King, L. (2019). Pair.",
            "Cole, T. (2019). Solo.",
        ],
    );
    assert!(r.references[0].used_by.is_empty());
    assert_eq!(r.references[1].used_by.len(), 2);
    assert!(r.references[2].used_by.is_empty());
    let label = r.citations.last().unwrap();
    assert_eq!(label.authors, ["cole"]);
    assert_eq!(label.status, CitationStatus::Ambiguous);
    assert_eq!(label.candidate_reference_ids, [2, 3]);
    assert!(r.citations.iter().all(|c| c.authors[0] != "miller"));
}

#[test]
fn a_comma_after_an_initialed_author_cannot_link_the_final_surname_alone() {
    let r = check(
        &[
            "J. Miller, Cole (2019) report.",
            "According to J. Miller，Cole (2019).",
            "See (J. Miller, Cole, 2019).",
            "J. Miller, Cole [2019].",
            "J. Miller, and Cole (2019) report.",
            "However, Cole (2019) reports.",
            "Group A. Miller, Cole (2019).",
        ],
        &[
            "Miller, J., &amp; Cole, T. (2019). Joint.",
            "Cole, T. (2019). Solo.",
        ],
    );
    assert_eq!(r.citations.len(), 6);
    for c in &r.citations[..3] {
        assert_eq!(c.authors, ["miller", "cole"]);
        assert_eq!(c.candidate_reference_ids, [1]);
        assert!(c.message.contains("区分"), "{}", c.message);
    }
    assert_eq!(r.references[0].used_by, [4]);
    assert_eq!(r.references[1].used_by, [5, 6]);
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 1);
    let h = &hints[0];
    assert_eq!(h.candidate_ids, [1]);
    assert_eq!(
        &r.body[3].text[h.span.0..h.span.1],
        "J. Miller, Cole [2019]"
    );
}

#[test]
fn a_comma_before_et_al_requires_other_authors() {
    let r = check(
        &[
            "J. Miller and T. Cole, et al. (2019) report.",
            "J. Miller and T. Cole, et al. (2020) report.",
            "J. Miller and T. Cole et al. (2020) report.",
            "J. Miller and T. Cole, et al. [2019].",
            "J. Miller and T. Cole,et al. (2019) report.",
            "J. Miller &amp; T. Cole，et al. (2020) report.",
            "J. Miller and T. Cole,et al. [2019].",
        ],
        &[
            "Miller, J., Cole, T., &amp; Lee, N. (2019). Joined.",
            "Miller, J., &amp; Cole, T. (2020). Pair.",
        ],
    );
    assert_eq!(r.citations.len(), 5);
    assert_eq!(r.references[0].used_by, [1, 4]);
    assert_eq!(r.references[1].used_by, [3]);
    assert_eq!(r.citations[1].candidate_reference_ids, [2]);
    assert_eq!(r.citations[4].candidate_reference_ids, [2]);
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    assert_eq!(hints[1].candidate_ids, [1]);
    let h = &hints[0];
    assert_eq!(h.candidate_ids, [1]);
    assert_eq!(
        &r.body[3].text[h.span.0..h.span.1],
        "J. Miller and T. Cole, et al. [2019]"
    );
}

#[test]
fn a_csl_delimiter_edit_preserves_the_initial_and_requires_a_unique_link() {
    let opts = CheckOptions {
        csl: CslMode::parse("apa").unwrap(),
        ..Default::default()
    };
    for initial in ["A", "B"] {
        let body = [
            paragraph(&format!("See ({initial}. Smith 2021).")),
            paragraph("参考文献"),
            paragraph("Smith, A. (2021). Data."),
        ]
        .concat();
        let source = mini_docx(&body);
        let (r, path) = check_fixture(&source, &opts);
        let row = r
            .rows
            .iter()
            .find(|row| row.engine_kind() == Some(AuditKind::CslCitation))
            .unwrap();
        let edit = Replacement::citation(&r, row);
        if initial == "A" {
            let edit = edit.unwrap();
            assert_eq!(edit.original, "A. Smith 2021");
            assert_eq!(row.citation_suggestion.as_deref(), Some("A. Smith, 2021"));
            assert_eq!(
                citemate::preflight_replacements(&path, opts.revision_view, &[edit]).unwrap(),
                [Ok(())]
            );
        } else {
            assert!(edit.unwrap_err().contains("未唯一匹配"));
        }
        assert_eq!(std::fs::read(path).unwrap(), source);
    }
}
