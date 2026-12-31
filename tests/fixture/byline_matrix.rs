//! 同一句在缺项、异年、重排和同年多篇时仍须保留原始署名。
use super::author_lists::check;
use citemate::CitationStatus::{Ambiguous, Matched, Missing};

#[test]
fn introductory_words_need_a_printed_team_before_extending_a_chinese_list() {
    let team = "林远、周宁、陈禾，2020，《三人》。";
    let pair = "周宁、陈禾，2020，《两人》。";
    for cue in ["特别是", "包括", "可参考", "基于"] {
        for list in ["林远，周宁和陈禾", "林远、周宁和陈禾"] {
            let text = format!("{cue}{list}（2020）");
            let r = check(&[&text], &[team, pair]);
            assert_eq!(r.citations.len(), 1);
            assert_eq!(r.citations[0].matched_reference_ids, [1], "{text}");
            assert_eq!(r.citations[0].span, Some((cue.len(), text.len())), "{text}");
            assert!(r.references[1].used_by.is_empty());
        }
    }
    let r = check(
        &[
            "研究发现，周宁和陈禾（2020）。",
            "基于调查，周宁和陈禾（2020）。",
        ],
        &[team, pair],
    );
    assert_eq!(r.citations.len(), 2);
    assert!(r.citations.iter().all(|c| c.matched_reference_ids == [2]));
    let r = check(&["特别是林远、周宁和陈禾（2020）。"], &[pair]);
    assert!(r.references[0].used_by.is_empty());
}

#[test]
fn nonstandard_joiners_cannot_turn_coauthors_into_a_solo_citation() {
    for (last, pair, solo) in [
        (
            "Riley",
            "褚妍、Riley，2019，《合著》。",
            "Riley, L. (2019). Canals.",
        ),
        (
            "姚夏",
            "褚妍、姚夏，2019，《合著》。",
            "姚夏，2019，《独著》。",
        ),
    ] {
        for join in ["／", " / ", "|", " ｜以及 ", "、和", "和| "] {
            let text = format!("褚妍{join}{last}（２０１９）");
            let r = check(&[&text], &[pair, solo]);
            assert_eq!(r.citations.len(), 1, "{text}");
            let c = &r.citations[0];
            assert_eq!(c.matched_reference_ids, [1], "{text}");
            assert_eq!(c.span, Some((0, text.len())));
            assert!(r.references[1].used_by.is_empty());
            let r = check(&[&text], &[solo]);
            assert_eq!(r.citations.len(), 1, "{text}");
            assert!(r.references[0].used_by.is_empty(), "{text}");
        }
    }
    let r = check(
        &[
            "尤其是余杉，金芳和姚夏（2017）。",
            "研究发现，金芳和姚夏（2017）。",
        ],
        &[
            "余杉、金芳、姚夏，2017，《三人》。",
            "金芳、姚夏，2017，《二人》。",
        ],
    );
    assert_eq!(r.citations[0].matched_reference_ids, [1]);
    assert_eq!(r.citations[0].span.unwrap().0, "尤其是".len());
    assert_eq!(r.citations[1].matched_reference_ids, [2]);
    let r = check(
        &[
            "张永和 / Riley（2019）。",
            "褚妍/和小雨（2019）。",
            "图表/数据见周宁（2019）。",
            "图表/参见周宁（2019）。",
            "褚妍／见天泉（2019）。",
        ],
        &[
            "张永和、Riley，2019，《甲》。",
            "张永、Riley，2019，《乙》。",
            "褚妍、和小雨，2019，《丙》。",
            "褚妍、小雨，2019，《丁》。",
            "周宁，2019，《戊》。",
            "褚妍、见天泉，2019，《己》。",
            "见天泉，2019，《庚》。",
            "和小雨，2019，《辛》。",
        ],
    );
    assert_eq!(r.citations.len(), 5);
    for (c, id) in r.citations.iter().zip([1, 3, 5, 5, 6]) {
        assert_eq!(c.matched_reference_ids, [id], "{}", c.raw);
    }
}

#[test]
fn unusual_joiners_keep_surnames_and_exclude_introductory_words() {
    for surname in ["见", "如", "据", "和"] {
        let full = format!("{surname}小汐");
        let pair = format!("杨南、{full}，2019，《合著》。");
        let solo = format!("{full}，2019，《独著》。");
        let lead = format!("{full}、李多，2019，《甲》。");
        let shorter = "小汐、李多，2019，《乙》。";
        for join in ["／", " ｜以及 ", "、和"] {
            let text = format!("{full}{join}李多（2019）");
            let r = check(&[&text], &[&lead, shorter]);
            assert_eq!(r.citations[0].matched_reference_ids, [1], "{text}");
            assert_eq!(r.citations[0].span, Some((0, text.len())));
            for prefix in ["", "参考", "尤其是", "参见"] {
                let text = format!("{prefix}杨南{join}{full}（2019）");
                let r = check(&[&text], &[&solo, &pair]);
                assert_eq!(r.citations[0].matched_reference_ids, [2], "{text}");
                assert_eq!(
                    r.citations[0].span,
                    Some((prefix.len(), text.len())),
                    "{text}"
                );
                let r = check(&[&text], &[&solo]);
                assert_eq!(r.citations.len(), 1, "{text}");
                assert!(r.references[0].used_by.is_empty(), "{text}");
            }
        }
    }
}

#[test]
fn a_leading_surname_or_cue_needs_unambiguous_evidence() {
    for cue in ["见", "如", "据"] {
        let text = format!("{cue}天泉（2015）");
        let long = format!("{cue}天泉，2015，《甲》。");
        let short = "天泉，2015，《乙》。";
        let r = check(&[&text], &[&long, short]);
        assert_eq!(r.citations[0].status, Ambiguous, "{text}");
        assert_eq!(r.citations[0].candidate_reference_ids, [1, 2]);
        assert!(r.references.iter().all(|e| e.used_by.is_empty()));
        assert_eq!(r.citations[0].span, Some((0, text.len())));
        let r = check(&[&text], &[&long]);
        assert_eq!(r.citations[0].matched_reference_ids, [1]);
        let r = check(&[&text], &[short]);
        assert_eq!(r.citations[0].matched_reference_ids, [1]);
        let r = check(
            &[
                &format!("详见{text}"),
                &format!("例如{text}"),
                "参见天泉（2015）。",
            ],
            &[&long, short],
        );
        assert_eq!(r.citations[0].matched_reference_ids, [1]);
        assert_eq!(r.citations[1].matched_reference_ids, [1]);
        assert_eq!(r.citations[2].matched_reference_ids, [2]);
    }
}

#[test]
fn printed_organization_numbers_survive_in_both_citation_forms() {
    for (name, other, short) in [
        (
            "1000 Rivers Consortium",
            "2000 Rivers Consortium",
            "Rivers Consortium",
        ),
        (
            "Census 13 Consortium",
            "Census 15 Consortium",
            "Census Consortium",
        ),
        (
            "River Study Number 4",
            "River Study Number 5",
            "River Study Number",
        ),
    ] {
        let numbered = format!("{name}. (2018). Maps.");
        let plain = format!("{short}. (2018). Guide.");
        let narrative = format!("We follow {name} (2018).");
        let group = format!("({name}, 2018).");
        let wrong = format!("({other}, 2018).");
        let plain_cite = format!("({short}, 2018).");
        let r = check(
            &[&narrative, &group, &wrong, &plain_cite],
            &[&numbered, &plain],
        );
        assert_eq!(r.citations.len(), 4, "{name}");
        assert_eq!(
            r.citations[0].span,
            Some(("We follow ".len(), narrative.len() - 1)),
            "{name}"
        );
        assert_eq!(r.citations[0].matched_reference_ids, [1], "{name}");
        assert_eq!(r.citations[1].matched_reference_ids, [1], "{name}");
        assert!(r.citations[2].matched_reference_ids.is_empty(), "{other}");
        assert_eq!(r.citations[3].matched_reference_ids, [2], "{short}");
        assert_eq!(r.references[0].used_by.len(), 2);
        assert_eq!(r.references[1].used_by.len(), 1);
        let missing = check(&[&narrative, &group], &[&plain]);
        assert!(missing.references[0].used_by.is_empty(), "{name}");
    }
    let r = check(
        &["Table 2 (2018). Study 1 (2018)."],
        &["River Study Number 4 (2018). Report."],
    );
    assert!(r.citations.is_empty());
}

#[test]
fn organization_numbers_that_look_like_years_preserve_real_year_lists() {
    let plain = [
        "River Study Number. (2010). Atlas.",
        "River Study Number. (2018). Guide.",
    ];
    let r = check(
        &[
            "(Census 2000 Consortium, 2018).",
            "(River Study Number 2010, 2018).",
            "(River Study Number, 2010, 2018).",
            "(Census 2001 Consortium, 2018).",
        ],
        &[
            "Census 2000 Consortium. (2018). Maps.",
            "Census, T. (2000). Lakes.",
            "River Study Number 2010. (2018). Rivers.",
            plain[0],
            plain[1],
        ],
    );
    assert_eq!(r.citations.len(), 5);
    for (c, id) in r.citations.iter().zip([1, 3, 4, 5]) {
        assert_eq!(c.matched_reference_ids, [id], "{}", c.raw);
    }
    assert!(r.citations[4].matched_reference_ids.is_empty());
    assert!(r.references[1].used_by.is_empty());
    let r = check(&["(River Study Number 2010, 2018)."], &plain);
    assert_eq!(r.citations.len(), 2);
    assert_eq!(r.citations[0].matched_reference_ids, [1]);
    assert_eq!(r.citations[1].matched_reference_ids, [2]);
}

#[test]
fn plain_publication_years_start_entries_after_a_complete_byline() {
    let first = "Smith, T. (2019). The reading hall. Example Reports, 6(1), 1-9.";
    let last = "Miller, M. (2021). Library hours.";
    for (middle, year, author) in [
        ("Sharp C. 1772. Forest walks.", "1772", "sharp"),
        ("Lake Study 7. 2013. 20-year survey.", "2013", "lakestudy7"),
        (
            "Sharp C. 1772. Forest walks (2018). Reprinted.",
            "1772",
            "sharp",
        ),
        ("Firth, G. L. 1680a. Maps.", "1680a", "firth"),
        (
            "Census 13 Consortium. 2013. Village maps.",
            "2013",
            "census13consortium",
        ),
        (
            "River Study Group 4. 2013. A survey.",
            "2013",
            "riverstudygroup4",
        ),
        (
            "Census 2000 Consortium, 2013. Lands.",
            "2013",
            "census2000consortium",
        ),
    ] {
        let r = check(&["Smith (2019). Miller (2021)."], &[first, middle, last]);
        assert_eq!(r.references.len(), 3, "{middle}");
        let e = &r.references[1];
        assert_eq!(e.year.as_deref(), Some(year), "{middle}");
        assert_eq!(e.authors, [author], "{middle}");
        assert!(e.used_by.is_empty());
        assert!(r.references.iter().all(|e| e.paragraph_ids.len() == 1));
        assert_eq!(r.references[2].used_by, [2]);
    }
    let r = check(
        &[
            "Census 2000 Consortium (2013).",
            "(Census 13 Consortium, 2013).",
            "Sharp (1772).",
        ],
        &[
            first,
            "Census 13 Consortium. 2013. Maps.",
            "Census 2000 Consortium. 2013. A survey.",
            "Sharp C. 1772. Forest walks.",
            last,
        ],
    );
    assert_eq!(r.citations.len(), 2);
    assert_eq!(r.references[1].used_by, [2]);
    assert_eq!(r.references[2].used_by, [1]);
    assert!(r.references[3].used_by.is_empty());
}

#[test]
fn dated_entries_stay_separate_from_the_previous_journal_article() {
    let first = "Smith, T. (2019). The reading hall. Example Reports, 6(1), 1-9.";
    let last = "Miller, M. (2021). Library hours. Example Reports, 7(3), 11-18.";
    for (middle, year) in [
        ("Clark, J. (1799). A rural catalogue. Sample Press.", "1799"),
        ("Parr, C. K. (1650a). Early observations.", "1650a"),
        ("River Study Number 4 (1994). A report.", "1994"),
        (
            "Library Service - Official 12x Survey Support (2022). Guide.",
            "2022",
        ),
        ("1000 Rivers Consortium. (2018). Annual report.", "2018"),
    ] {
        let r = check(&["Smith (2019). Miller (2021)."], &[first, middle, last]);
        assert_eq!(r.references.len(), 3, "{middle}");
        assert_eq!(r.references[1].year.as_deref(), Some(year));
        assert!(r.references[1].used_by.is_empty());
        assert_eq!(r.references[0].paragraph_ids.len(), 1);
        assert_eq!(r.references[2].used_by.len(), 1);
        assert_eq!(r.citations[1].matched_reference_ids, [3]);
    }
    for continuation in [
        "Proceedings, 4(2), 1788-1799.",
        "18(5): 1788–1799.",
        "Part 2. (1799).",
        "Volume 12 (2020). Supplement.",
        "Part 12 of the series (2018). Revised edition.",
        "Journal of Finance 12 (2020). 31-45.",
        "Part 2 Volume 3 (2020). Revised edition.",
        "Volume 12. 1772. Supplement.",
        "Volume II. 1772. Supplement.",
        "Part I. 1772. Appendix.",
        "Chapter IV. 1772. Observations.",
        "Model A. 1772. Notes.",
        "Journal of River Study 12. 2013. Maps.",
        "Journal of Finance 12. 2013. 31–45.",
        "River Study Group 4. 2013. 31–45.",
        "River Study Group 4. 2013.",
        "See Figure 4. 2013. Another paragraph.",
        "Sharp C. 1772–1781. Supplement.",
        "Sharp C. 1772. 1784–1791.",
    ] {
        let r = check(
            &["Smith (2019). Miller (2021)."],
            &[first, continuation, last],
        );
        assert_eq!(r.references.len(), 2, "{continuation}");
        assert_eq!(r.references[0].paragraph_ids.len(), 2);
    }
}

fn competition(lead: &str, name: &str, key: &str, entry: &str, short: &str, solo: &str) {
    let prior = entry.replace("2021", "2020");
    let other = entry.replace("Long", "Second");
    let split = name.chars().next().unwrap().len_utf8();
    let runs = format!(
        "{}</w:t></w:r><w:r><w:t xml:space=\"preserve\">{}",
        &name[..split],
        &name[split..]
    );
    let line = format!("{lead}{runs}（２０２１）。");
    let group = format!("（{lead}{name}，2021）。");
    let review = format!("{lead}{name}［2021］。");
    let ordinary = format!("{short}（2021）。");
    for (entries, matched, candidates, status) in [
        (vec![entry, solo], vec![1], vec![], Matched),
        (vec![solo, entry], vec![2], vec![], Matched),
        (vec![&prior, solo], vec![], vec![1], Missing),
        (vec![solo], vec![], vec![], Missing),
        (vec![entry, &other, solo], vec![], vec![1, 2], Ambiguous),
    ] {
        let r = check(&[&line, &group, &review, &ordinary], &entries);
        let case = format!("{lead}{name} {entries:?}");
        assert_eq!(r.citations.len(), 3, "{case}");
        assert_eq!(r.references.len(), entries.len(), "{case}");
        let spans = [format!("{name}（２０２１）"), format!("{lead}{name}，2021")];
        for (c, span) in r.citations.iter().zip(spans) {
            assert_eq!(c.authors, [key], "{case}");
            let (a, b) = c.span.unwrap();
            assert_eq!(c.paragraph.text[a..b], span, "{case}");
            assert_eq!(c.status, status, "{case}");
            assert_eq!(c.matched_reference_ids, matched, "{case}");
            assert_eq!(c.candidate_reference_ids, candidates, "{case}");
        }
        let hints = r.missing_citations();
        assert_eq!(hints.len(), 1, "{case}");
        let h = &hints[0];
        assert_eq!(h.block_index, 3);
        assert_eq!(
            &r.body[2].text[h.span.0..h.span.1],
            format!("{name}［2021］"),
            "{case}"
        );
        let expected = if status == Missing {
            vec![]
        } else if status == Matched {
            matched.clone()
        } else {
            candidates.clone()
        };
        assert_eq!(h.candidate_ids, expected, "{case}");
        let short_id = entries.iter().position(|s| *s == solo).unwrap() + 1;
        assert_eq!(r.citations[2].matched_reference_ids, [short_id]);
        for item in &r.references {
            let uses: &[usize] = if item.entry_id == short_id {
                &[3]
            } else if matched.contains(&item.entry_id) {
                &[1, 2]
            } else {
                &[]
            };
            assert_eq!(item.used_by, uses, "{case}");
        }
    }
}

#[test]
fn explicit_introduction_protects_the_next_surname() {
    for lead in ["详见", "参见", "另见", "又见", "详见 "] {
        for surname in ["见", "据"] {
            let name = format!("{surname}周宁");
            competition(
                lead,
                &name,
                &name,
                &format!("{name}，2021，《Long》。"),
                "周宁",
                "周宁，2021，《Short》。",
            );
        }
    }
}

#[test]
fn organization_and_short_name_are_distinct() {
    for head in [
        "Department of",
        "Office of",
        "Commission on",
        "Society for",
        "Ministry of",
        "Division of",
        "United States Department of",
        "Council on",
    ] {
        let name = format!("{head} Parks");
        let key = name.replace(' ', "").to_lowercase();
        competition(
            "",
            &name,
            &key,
            &format!("{name}. (2021). Long."),
            "Parks",
            "Parks, S. (2021). Short.",
        );
    }
}

#[test]
fn particle_and_short_name_are_distinct() {
    for prefix in [
        "das", "della", "dalla", "de los", "de las", "van den", "dos",
    ] {
        let name = format!("{prefix} Silva");
        competition(
            "",
            &name,
            &name.replace(' ', "").to_lowercase(),
            &format!("{name}, J. (2021). Long."),
            "Silva",
            "Silva, P. (2021). Short.",
        );
    }
}

#[test]
fn look_back_only_across_a_supported_list() {
    let short = "金芳、姚夏，2017，《两人》。";
    for intro in [
        "借鉴",
        "参考",
        "本文参考了",
        "依据",
        "引用了",
        "来源于",
        "另据",
        "还可参考",
        "同时参考",
        "参考文献",
    ] {
        for year in ["2017", "2016"] {
            let group = format!("余杉、金芳、姚夏，{year}，《三人》。");
            let r = check(
                &[
                    &format!("{intro}余杉，金芳和姚夏（2017）。"),
                    &format!("（{intro}余杉，金芳和姚夏，2017）。"),
                    &format!("{intro}余杉，金芳和姚夏［2017］。"),
                    &format!("{intro}统计，金芳和姚夏（2017）。"),
                ],
                &[short, &group],
            );
            assert_eq!(r.citations.len(), 3, "{intro}");
            for c in &r.citations[..2] {
                assert_eq!(c.authors, ["余杉", "金芳", "姚夏"], "{intro}");
                assert_eq!(c.status, if year == "2017" { Matched } else { Missing });
            }
            let hints = r.missing_citations();
            let h = &hints[0];
            assert_eq!(
                &r.body[2].text[h.span.0..h.span.1],
                "余杉，金芳和姚夏［2017］"
            );
            let (uses, ids): (&[usize], &[usize]) = if year == "2017" {
                (&[1, 2], &[2])
            } else {
                (&[], &[])
            };
            assert_eq!(h.candidate_ids, ids);
            assert_eq!(r.references[0].used_by, [3], "{intro}");
            assert_eq!(r.references[1].used_by, uses, "{intro}");
        }
    }
}

#[test]
fn printed_long_names_keep_their_prefix_and_neighbors() {
    let r = check(
        &[
            "American Department of Parks (2021).",
            "See American Department of Parks (2020).",
            "World Organization of Parks (2020).",
            "Global Alliance for Parks (2020).",
            "Santos and Global Alliance for Parks (2020).",
            "Walker and American Department of Parks (2021).",
            "do Silva (2021).",
            "See do Silva (2021).",
            "What do Silva (2021) and others say?",
            "da Costa de Silva (2021).",
            "Walker and da Costa de Silva (2021).",
            "J. da Costa de Silva (2021).",
            "R. da Costa de Silva (2021).",
            "American  Department of Parks [2021].",
            "do Silva [2021].",
            "Santos and Global Alliance for Parks (2022).",
        ],
        &[
            "American Department of Parks. (2021). Report.",
            "Department of Parks. (2020). Short.",
            "World Organization of Parks. (2021). Institution.",
            "Global Alliance for Parks. (2020). Title.",
            "Parks, A. (2020). Person.",
            "do Silva, S. (2021). Full.",
            "Silva, S. (2021). Shorter.",
            "da Costa de Silva, J. (2021). Compound.",
            "de Silva, K. (2021). Another.",
            "Santos and Global Alliance for Parks. (2022). Joint.",
        ],
    );
    assert_eq!(r.citations.len(), 14);
    for (entry, uses) in r.references.iter().zip([
        &[1][..],
        &[],
        &[],
        &[4],
        &[],
        &[7, 8],
        &[9],
        &[10, 12],
        &[],
        &[14],
    ]) {
        assert_eq!(entry.used_by, uses, "{}", entry.text);
    }
    assert_eq!(r.citations[1].candidate_reference_ids, [1]);
    assert_eq!(r.citations[2].candidate_reference_ids, [3]);
    assert_eq!(r.citations[4].authors, ["santos", "globalallianceforparks"]);
    assert_eq!(
        r.citations[5].authors,
        ["walker", "americandepartmentofparks"]
    );
    assert_eq!(r.citations[10].authors, ["walker", "dacostadesilva"]);
    assert_eq!(r.citations[12].candidate_reference_ids, [8]);
    let h = r.missing_citations();
    assert_eq!(h.len(), 2);
    assert_eq!(h[0].candidate_ids, [1]);
    assert_eq!(h[1].candidate_ids, [6]);
}

#[test]
fn a_long_name_in_a_team_does_not_require_a_separate_solo_entry() {
    let r = check(
        &[
            "The American Department of Parks (2021).",
            "See The American Department of Parks (2021).",
            "The American Department of Parks [2021].",
            "Santos and Global Alliance for Parks (2020).",
            "Walker and do Silva (2021).",
            "What do Silva (2021) and others say?",
            "Santos and Global Alliance for Parks (2019).",
            "The American Department of Parks (2020).",
        ],
        &[
            "The American Department of Parks. (2021). Full.",
            "American Department of Parks. (2021). Short.",
            "Alliance for Parks. (2020). Short.",
            "Santos and Global Alliance for Parks. (2020). Joint.",
            "do Silva, A. (2021). Long.",
            "Silva, G. (2021). Short.",
            "Walker, A., and do Silva, B. (2021). Joint.",
            "Alliance for Parks. (2019). Solo.",
            "American Department of Parks. (2020). Earlier.",
        ],
    );
    assert_eq!(r.citations.len(), 7);
    assert_eq!(r.references.len(), 9);
    for (r, ids) in
        r.references
            .iter()
            .zip([&[1, 2][..], &[], &[], &[3], &[], &[5], &[4], &[], &[]])
    {
        assert_eq!(r.used_by, ids, "{}", r.text);
    }
    assert_eq!(r.citations[5].authors, ["santos", "globalallianceforparks"]);
    assert_eq!(r.citations[6].authors, ["theamericandepartmentofparks"]);
    assert_eq!(r.citations[6].status, Missing);
    // 已有同年近似姓名时沿用常规候选，异年提示仅在常规候选为空时启用。
    assert_eq!(r.citations[6].candidate_reference_ids, [9]);
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 1);
    assert_eq!(hints[0].candidate_ids, [1]);
    assert_eq!(hints[0].span.0, 0);
}

#[test]
fn ordinary_phrases_and_joint_byline_remain_distinct() {
    let r = check(
        &[
            "The work of Parks (2021).",
            "Based on Parks (2021).",
            "See Department of Parks (2021).",
            "Lee and Department of Parks (2021).",
            "The Office of Parks (2021).",
            "What do Silva (2021) and others say?",
            "见周宁（2021）。",
            "据统计，周宁（2021）。",
            "附图[2]。样本量（2021）。",
            "Lee 与 周宁（2021）。",
        ],
        &[
            "Parks, S. (2021). First.",
            "Department of Parks. (2021). Second.",
            "Silva, J. (2021). Third.",
            "周宁，2021，《第四》。",
        ],
    );
    assert_eq!(r.references[0].used_by, [1, 2]);
    assert_eq!(r.references[1].used_by, [3]);
    assert_eq!(r.references[2].used_by, [6]);
    assert_eq!(r.references[3].used_by, [7, 8]);
    assert_eq!(r.citations.len(), 9);
    assert_eq!(r.citations[3].authors, ["lee", "departmentofparks"]);
    assert_eq!(r.citations[8].authors, ["lee", "周宁"]);
}
