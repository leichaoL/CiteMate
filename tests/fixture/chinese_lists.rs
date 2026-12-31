//! 中文逗号同时用于分句和署名。已知名单或明确列举标志决定起点。
use super::author_lists::check;

const PAIR: &str = "林远、周宁，2021，《合著》。";
const SOLO: &str = "周宁，2021，《独著》。";
const TEAM: &str = "林远、周宁、程海，2018，《合著》。";

#[test]
fn narrative_prose_keeps_every_printed_author_and_their_original_span() {
    let pair = "周宁、程海，2018，《二人》。";
    for lead in [
        "本文沿用",
        "本文使用",
        "按照",
        "在",
        "这一发现与",
        "这一结果支持",
        "本文在",
        "在此基础上本文沿用",
    ] {
        for list in ["林远、周宁和程海", "林远，周宁和程海", "林远, 周宁和程海"]
        {
            let text = format!("{lead}{list}（2018）的研究。");
            for (refs, id) in [([TEAM, pair], 1), ([pair, TEAM], 2)] {
                let r = check(&[&text], &refs);
                assert_eq!(r.citations.len(), 1, "{text}");
                let c = &r.citations[0];
                assert_eq!(c.authors, ["林远", "周宁", "程海"], "{text}");
                assert_eq!(c.matched_reference_ids, [id], "{text}");
                let (a, b) = c.span.unwrap();
                assert_eq!(&text[a..b], format!("{list}（2018）"));
                assert_eq!(r.references[id - 1].used_by, [1]);
                assert!(r.references[2 - id].used_by.is_empty());
            }
        }
    }
}

#[test]
fn narrative_prose_does_not_award_a_missing_team_to_the_trailing_pair() {
    let pair = "周宁、程海，2018，《二人》。";
    let body = [
        "本文沿用林远，周宁和程海（2018）提出的方法。",
        "本文沿用林远、周宁和程海（2018）提出的方法。",
        "本文沿用林远，周宁和程海（2018）的研究。",
        "本文使用林远，周宁和程海（2018）的模型。",
        "在林远，周宁和程海（2018）的基础上继续。",
        "按照林远，周宁和程海（2018）的划分，样本分为两组。",
        "这一发现与林远，周宁和程海（2018）的结论一致。",
    ];
    let r = check(&body, &[pair]);
    assert_eq!(r.citations.len(), body.len());
    assert!(r.references[0].used_by.is_empty());
    for c in &r.citations {
        assert_eq!(c.authors, ["林远", "周宁", "程海"], "{}", c.raw);
    }
    let prior = TEAM.replace("2018", "2017");
    let r = check(&body, &[pair, &prior]);
    assert_eq!(r.citations.len(), body.len());
    for c in &r.citations {
        assert!(c.matched_reference_ids.is_empty());
        assert!(c.candidate_reference_ids.contains(&2));
    }
    assert!(r.references.iter().all(|e| e.used_by.is_empty()));
    let r = check(&body, &[pair, TEAM, "林远、周宁、程海，2018，《再论》。"]);
    assert_eq!(r.citations.len(), body.len());
    for c in &r.citations {
        assert_eq!(c.status, citemate::CitationStatus::Ambiguous);
        assert_eq!(c.candidate_reference_ids, [2, 3]);
    }
}

#[test]
fn narrative_prose_requires_name_evidence_before_crossing_a_sentence_comma() {
    let pair = "周宁、程海，2018，《二人》。";
    for clause in [
        "本文采用固定效应模型",
        "本文使用问卷",
        "本文采用回归法",
        "本文沿用原方案",
        "本文使用统一标准",
        "本文采用新指标",
    ] {
        let text = format!("{clause}，周宁和程海（2018）的研究仅作对照。");
        let r = check(&[&text], &[pair]);
        let c = &r.citations[0];
        assert_eq!(c.matched_reference_ids, [1], "{text}");
        let (a, b) = c.span.unwrap();
        assert_eq!(&text[a..b], "周宁和程海（2018）");
    }
    let text = "本文沿用郗晴，周宁和程海（2018）提出的方法。";
    let r = check(&[text], &[pair, "郗晴、周宁、程海，2018，《三人》。"]);
    assert_eq!(r.citations[0].matched_reference_ids, [2]);
    let r = check(&[text], &[pair, "林远、郗晴，2021，《另一篇》。"]);
    assert_eq!(r.citations[0].authors, ["郗晴", "周宁", "程海"]);
    assert!(r.references.iter().all(|e| e.used_by.is_empty()));
    let r = check(&["本文沿用郗晴、周宁和程海（2018）提出的方法。"], &[pair]);
    assert_eq!(r.citations[0].authors, ["郗晴", "周宁", "程海"]);
    assert!(r.references[0].used_by.is_empty());
}

#[test]
fn narrative_prose_distinguishes_a_sentence_break_and_preserves_surnames() {
    let r = check(
        &[
            "本文沿</w:t></w:r><w:r><w:t>用林远（2019）的模型。",
            "在林远和周宁（2021）的基础上，我们加入控制项。",
            "本文使用林远等（2018）的样本。",
            "按照规定，周宁和程海（2018）公布了数据。",
            "在此基础上，周宁和程海（2018）继续研究。",
            "本文沿用见小溪（2018）的结论。",
            "在和小雨（2018）的基础上继续讨论。",
            "按照林远，周宁和程海［2018］的划分。",
            "在此基础上，周宁和程海（2018）的结论受到质疑。",
            "按照规定，周宁和程海（2018）的数据已公开。",
            "本文使用数据，周宁和程海（2018）提出的方法仅作对照。",
            "在此基础上，周宁和程海（2018）提出的方法得到广泛应用。",
            "按照规定，周宁和程海（2018）提出的方法不得使用。",
            "本文使用面板数据，周宁和程海（2018）的数据仅用于检验。",
            "本文使用面板数据，周宁和程海（2018）提出的方法仅作对照。",
            "本文采用随机样本，周宁和程海（2018）提供的方法仅作对照。",
        ],
        &[
            "林远，2019，《独著》。",
            PAIR,
            TEAM,
            "周宁、程海，2018，《二人》。",
            "见小溪，2018，《甲》。",
            "小溪，2018，《乙》。",
            "和小雨，2018，《丙》。",
        ],
    );
    assert_eq!(r.citations.len(), 15);
    for (c, id) in r.citations.iter().zip([1, 2, 3, 4, 4, 5, 7]) {
        assert_eq!(c.matched_reference_ids, [id], "{}", c.raw);
    }
    for c in &r.citations[7..] {
        assert_eq!(c.authors, ["周宁", "程海"], "{}", c.raw);
        assert_eq!(c.matched_reference_ids, [4]);
    }
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 1);
    let h = &hints[0];
    assert_eq!(
        &r.body[7].text[h.span.0..h.span.1],
        "林远，周宁和程海［2018］"
    );
    assert_eq!(h.candidate_ids, [3]);
    let r = check(
        &["在林远（2018）认为。", "存在林远（2018）的数据。"],
        &["在林远，2017，《甲》。", "林远，2018，《乙》。"],
    );
    assert!(r.references[1].used_by.is_empty());
    assert!(r.citations[0].candidate_reference_ids.contains(&1));
}

#[test]
fn an_explicit_comma_list_preserves_the_first_author_before_a_mixed_pair() {
    let body = [
        "Frost, Cole, and Council on Parks (2018).",
        "Frost, Cole and Council on Parks (2018).",
        "Frost, Cole, and 唐尧 (2018).",
        "(Frost, Cole &amp; 唐尧, 2018).",
        "However, Cole and Council on Parks (2018).",
        "Moreover, Cole and 唐尧 (2018).",
        "Frost, Cole and Council on Parks [2018].",
        "Frost, Cole and 唐尧 (2018, p. 7).",
    ];
    let entries = [
        "Cole and Council on Parks. (2018). Joint.",
        "Cole、唐尧，2018，《合著》。",
        "Frost、Cole、Council on Parks. (2018). Team.",
        "Frost、Cole、唐尧，2018，《团队》。",
    ];
    for n in [2, 4] {
        let r = check(&body, &entries[..n]);
        assert_eq!(r.citations.len(), 6);
        assert_eq!(r.references[0].used_by, [5]);
        assert_eq!(r.references[1].used_by, [6]);
        assert_eq!(r.citations[0].authors, ["frost", "cole", "councilonparks"]);
        assert_eq!(r.citations[2].authors, ["frost", "cole", "唐尧"]);
        let hints = r.missing_citations();
        assert_eq!(hints.len(), 2);
        assert!(hints.iter().all(|h| h.span.0 == 0));
        if n == 4 {
            assert_eq!(r.references[2].used_by, [1, 2]);
            assert_eq!(r.references[3].used_by, [3, 4]);
        }
    }
    let r = check(
        &[
            "唐尧, Frost and Cole (2018).",
            "研究发现，Frost and Cole (2018).",
            "唐尧, Frost, and Cole (2018).",
            "唐尧，Frost，&amp; Cole (2018).",
            "研究发现，Frost, and Cole (2018).",
            "(唐尧, Frost, and Cole, 2018).",
            "唐尧, Frost, Ford and Cole (2018).",
            "唐尧，Frost, Ford, &amp; Cole [2018].",
            "唐尧, Frost,and Cole (2018).",
            "唐尧, Frost,and Cole [2018].",
        ],
        &[
            "唐尧、Frost、Cole，2018，《合著》。",
            "Frost, T. and Cole, M. (2018). Pair.",
            "唐尧、Frost、Ford、Cole，2018，《四人》。",
            "Frost, T., Ford, B. and Cole, M. (2018). Three.",
        ],
    );
    assert_eq!(r.references[0].used_by, [1, 3, 4, 6, 8]);
    assert_eq!(r.references[1].used_by, [2, 5]);
    assert_eq!(r.references[2].used_by, [7]);
    assert!(r.references[3].used_by.is_empty());
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    for hint in hints {
        assert_eq!(hint.span.0, 0);
        assert_eq!(hint.candidate_ids, [1, 3]);
    }
}

#[test]
fn an_english_join_at_the_end_preserves_the_entire_byline() {
    let body = [
        "唐尧和 Frost and Cole (2018).",
        "唐尧、Frost &amp; Cole (2018).",
        "Council on Parks and Cole (2018).",
        "Frost and Cole (2018).",
        "We follow the findings of Parks and Cole (2018).",
        "唐尧、Frost and Cole [2018].",
        "Council on Parks &amp; Cole (2018, p. 18).",
    ];
    let entries = [
        "Frost, J., &amp; Cole, A. (2018). Pair.",
        "Parks, A., &amp; Cole, B. (2018). Duo.",
        "唐尧、Frost、Cole，2018，《合著》。",
        "Council on Parks and Cole. (2018). Report.",
    ];
    for n in [2, 4] {
        let r = check(&body, &entries[..n]);
        assert_eq!(r.citations.len(), 5);
        assert_eq!(r.references[0].used_by, [4]);
        assert_eq!(r.references[1].used_by, [5]);
        assert_eq!(r.citations[0].authors, ["唐尧", "frost", "cole"]);
        assert_eq!(r.citations[1].authors, r.citations[0].authors);
        assert_eq!(r.citations[2].authors, ["councilonparks", "cole"]);
        if n == 4 {
            assert_eq!(r.references[2].used_by, [1, 2]);
            assert_eq!(r.references[3].used_by, [3]);
        }
        let hints = r.missing_citations();
        assert_eq!(hints.len(), 2);
        assert!(hints.iter().all(|h| h.span.0 == 0));
    }
}

#[test]
fn mixed_names_and_explicit_joins_do_not_link_the_last_author_alone() {
    let r = check(
        &[
            "唐尧和Roche（2018）。",
            "唐尧 与 Roche（2018）。",
            "（唐尧、Roche，2018）。",
            "林启与Roche（2018）。",
            "Roche 和 唐尧（2018）。",
            "Roche、唐尧（2018）。",
            "Quill 及 Roche（2018）。",
            "Quill以及Roche（2018）。",
            "（Quill及Roche，2018）。",
            "本文与 Roche（2018）一致。",
            "唐尧（2018）及Roche（2018）均指出。",
            "唐尧和Roche（2018，第2页）。",
            "Quill 以及 Roche［2018］。",
        ],
        &[
            "唐尧、Roche，2018，《合著》。",
            "Roche, T. (2018). Solo.",
            "唐尧，2018，《独著》。",
            "Quill, M., &amp; Roche, T. (2018). Joint.",
        ],
    );
    assert_eq!(r.citations.len(), 12);
    assert_eq!(r.references[0].used_by, [1, 2, 3]);
    assert_eq!(r.references[1].used_by, [10, 12]);
    assert_eq!(r.references[3].used_by, [7, 8, 9]);
    for c in &r.citations[3..6] {
        assert_eq!(c.authors.len(), 2);
        assert!(c.matched_reference_ids.is_empty());
    }
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    assert!(hints[0].candidate_ids.contains(&1));
    assert!(!hints[0].candidate_ids.contains(&2));
    assert_eq!(hints[1].candidate_ids, [4]);
}

#[test]
fn introductory_reference_word_keeps_the_authors_and_their_span() {
    let r = check(
        &[
            "参考林远、周宁（2021）的观点。",
            "（参考林远和周宁，2021）。",
            "参考林远与周宁（2020）。",
        ],
        &[PAIR, SOLO],
    );
    assert_eq!(r.references[0].used_by, [1, 2]);
    assert!(r.references[1].used_by.is_empty());
    assert_eq!(r.citations[2].authors, ["林远", "周宁"]);
    let (a, b) = r.citations[0].span.unwrap();
    assert_eq!(&r.body[0].text[a..b], "林远、周宁（2021）");
}

#[test]
fn spaced_han_lists_keep_the_complete_byline_in_both_directions() {
    let r = check(
        &[
            "林远 与 周宁（2021）。林远 和 周宁（2021）。",
            "林远与 周宁（2021）。林远 与周宁（2021）。",
            "林远　与　周宁（2021）。根据林远\u{a0}和\u{a0}周宁（2021）。",
            "林远、周宁 与 程海（2018）。林远 和 周宁、程海（2018）。",
            "（周宁，2021，林远 与 周宁，2021）。",
            "周宁（2021） 与 周宁（2021）。周宁（2021） 和周宁（2021）。",
            "与 周宁（2021）相比，本文 与 周宁（2021）一致。",
            "相关结论 与 周宁（2021）一致。上述结果 和 周宁（2021）一致。",
        ],
        &[PAIR, SOLO, TEAM],
    );
    assert_eq!(r.references[0].used_by, [1, 2, 3, 4, 5, 6, 10]);
    assert_eq!(r.references[1].used_by, [9, 11, 12, 13, 14, 15, 16, 17, 18]);
    assert_eq!(r.references[2].used_by, [7, 8]);
    assert_eq!(r.stats().matched, 18);
    for c in &r.citations {
        let (a, b) = c.span.unwrap();
        assert!(c.paragraph.text[a..b].starts_with(&c.authors[0]));
    }
    assert!(r.missing_citations().is_empty());
}

#[test]
fn spaced_han_lists_do_not_fall_back_to_the_last_authors() {
    let r = check(
        &[
            "林远 与 周宁（2021）。",
            "林远 与 周宁、程海（2021）。",
            "林远 和 周宁［2021］。",
        ],
        &[SOLO, "周宁、程海，2021，《乙》。"],
    );
    assert_eq!(r.citations.len(), 2);
    assert_eq!(r.citations[0].authors, ["林远", "周宁"]);
    assert_eq!(r.citations[1].authors, ["林远", "周宁", "程海"]);
    assert!(r.references.iter().all(|e| e.used_by.is_empty()));
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 1);
    assert!(hints[0].candidate_ids.is_empty());

    let r = check(
        &[
            "林远 和 周宁（2022）。",
            "参见林远 与 周宁［2021］。",
            "林远 和 周宁（2021，第17页）指出。",
        ],
        &[PAIR, SOLO, "周宁，2022，《新作》。"],
    );
    assert_eq!(r.citations.len(), 1);
    assert_eq!(r.citations[0].candidate_reference_ids, [1]);
    assert!(r.references.iter().all(|e| e.used_by.is_empty()));
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    for h in hints {
        assert_eq!(h.candidate_ids, [1]);
        let p = r
            .body
            .iter()
            .find(|p| p.block_index == h.block_index)
            .unwrap();
        assert!(p.text[h.span.0..h.span.1].starts_with("林远"));
    }
}

#[test]
fn spaced_han_lists_cross_run_boundaries() {
    let body = concat!(
        "<w:p><w:r><w:t>根据林远</w:t></w:r>",
        "<w:r><w:t xml:space=\"preserve\"> 与 </w:t></w:r>",
        "<w:r><w:t>周宁等（2021）的研究。</w:t></w:r></w:p>"
    );
    let refs = ["参考文献", "林远、周宁、程海，2021，《合著》。", SOLO]
        .map(super::paragraph)
        .concat();
    let (r, _) = super::check_fixture(
        &super::mini_docx(&format!("{body}{refs}")),
        &Default::default(),
    );
    assert_eq!(r.references[0].used_by, [1]);
    assert!(r.references[1].used_by.is_empty());
    let c = &r.citations[0];
    let (a, b) = c.span.unwrap();
    assert_eq!(&c.paragraph.text[a..b], "林远 与 周宁等（2021）");
    assert!(c.et_al);
}

#[test]
fn another_source_uses_the_entire_list_in_printed_order() {
    let r = check(
        &[
            "另</w:t></w:r><w:r><w:t>据林远、周宁和程海（2018）。",
            "另据林远，周宁和程海（2018）。",
            "（另据林远、程海和周宁，2018）。",
            "另据林远, 周宁和程海（2019）。",
            "另据统计，周宁和程海（2018）。",
            "另据林远，周宁和程海［2018］。",
            "另据林远、程海和周宁（2018，第5页）。",
        ],
        &[
            TEAM,
            "林远、程海、周宁，2018，《乙》。",
            "周宁、程海，2018，《丙》。",
        ],
    );
    assert_eq!(r.citations.len(), 5);
    assert_eq!(r.references[0].used_by, [1, 2]);
    assert_eq!(r.references[1].used_by, [3]);
    assert_eq!(r.references[2].used_by, [5]);
    for i in [0, 1, 3] {
        let c = &r.citations[i];
        assert_eq!(c.authors, ["林远", "周宁", "程海"]);
        assert_eq!(c.span.unwrap().0, "另据".len());
    }
    assert!(r.citations[3].matched_reference_ids.is_empty());
    assert!(r.citations[3].candidate_reference_ids.contains(&1));
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    for (hint, target) in hints.iter().zip([1, 2]) {
        assert_eq!(hint.span.0, "另据".len());
        assert!(hint.candidate_ids.contains(&target));
        assert!(!hint.candidate_ids.contains(&3));
    }
}

#[test]
fn another_source_keeps_printed_names_and_clause_boundaries() {
    let r = check(
        &[
            "另据周宁（2021）。",
            "另据据明（2021）。",
            "另据（2021）。",
            "另据许琴（2021）。",
            "另据林远，周宁（2021）。",
            "另据许琴［2020］。",
        ],
        &[
            SOLO,
            "据明，2021，《甲》。",
            "另据，2021，《乙》。",
            "另据许琴，2020，《丙》。",
            "许琴，2021，《丁》。",
            "林远，2018，《戊》。",
        ],
    );
    assert_eq!(r.citations.len(), 5);
    assert_eq!(r.references[0].used_by, [1, 5]);
    assert_eq!(r.references[1].used_by, [2]);
    assert_eq!(r.references[2].used_by, [3]);
    assert_eq!(r.citations[3].authors, ["另据许琴"]);
    assert_eq!(r.citations[3].candidate_reference_ids, [4]);
    assert!(r.references[3..].iter().all(|e| e.used_by.is_empty()));
    assert_eq!(r.missing_citations()[0].candidate_ids, [4]);
}

#[test]
fn a_confirmed_byline_reaches_across_commas_but_not_across_clauses() {
    let r = check(
        &[
            "林远，周宁（2021）认为。",
            "根据林远, 周宁（2021）认为。",
            "研究表明，林远，周宁（2021）也支持。",
            "研究表明，周宁（2021）提出。",
            "近年来，周宁（2021）认为。",
            "其中，周宁（2021）提出。",
            "另见（参见，林远，周宁，2021）。",
            "周宁（2021）、林远，周宁（2021）认为。",
        ],
        &[PAIR, SOLO],
    );
    assert_eq!(r.citations.len(), 9);
    assert_eq!(r.references[0].used_by, [1, 2, 3, 7, 9]);
    assert_eq!(r.references[1].used_by, [4, 5, 6, 8]);
    for (c, expected) in r.citations.iter().zip([
        "林远，周宁（2021）",
        "林远, 周宁（2021）",
        "林远，周宁（2021）",
        "周宁（2021）",
        "周宁（2021）",
        "周宁（2021）",
        "参见，林远，周宁，2021",
        "周宁（2021）",
        "林远，周宁（2021）",
    ]) {
        let (a, b) = c.span.unwrap();
        assert_eq!(&c.paragraph.text[a..b], expected);
    }
}

#[test]
fn a_sentence_introduction_is_not_evidence_of_a_missing_coauthor() {
    let r = check(
        &[
            "据统计，周宁（2021）提出。",
            "这表明，周宁（2021）也认为。",
            "据此推断，周宁（2021）也适用。",
            "时间见下表，周宁（2021）指出。",
            "数据来源见附录，周宁（2021）指出。",
            "资料来源见附录，周宁（2021）指出。",
            "详见下图，周宁（2021）指出。",
            "然而近年来，周宁（2021）认为。",
            "根据上述研究，周宁（2021）指出。",
            "此外在国内，周宁（2021）提出。",
            "正如前文所述，周宁（2021）曾提出。",
            "据此推断，周宁［2021］。",
            "林远（2015）和林远，周宁（2021）指出。",
        ],
        &[PAIR, SOLO, "林远，2015，《早期研究》。"],
    );
    assert_eq!(r.references[1].used_by, (1..=11).collect::<Vec<_>>());
    assert_eq!(r.references[0].used_by, [13]);
    assert_eq!(r.references[2].used_by, [12]);
    assert_eq!(r.missing_citations()[0].candidate_ids, [2]);
}

#[test]
fn mixed_separators_preserve_the_list_even_without_a_matching_team() {
    let r = check(
        &[
            "林远、周宁，程海（2018）。",
            "根据林远，周宁、程海（2018）。",
            "（林远、周宁，程海，2018）。",
            "研究发现，周宁、程海（2018）。",
            "（林远，周宁、程海，2018）。",
            "资料来源：林远，周宁和程海（2018）。",
        ],
        &[
            TEAM,
            "程海，2018，《独著》。",
            "周宁、程海，2018，《合著》。",
        ],
    );
    assert_eq!(r.references[0].used_by, [1, 2, 3, 5, 6]);
    assert!(r.references[1].used_by.is_empty());
    assert_eq!(r.references[2].used_by, [4]);
    let r = check(
        &["林远、周宁，程海（2018）提出。", "参见林远，程海（2018）。"],
        &["程海，2018，《独著》。"],
    );
    assert_eq!(r.citations.len(), 2);
    assert_eq!(r.citations[0].authors, ["林远", "周宁", "程海"]);
    assert_eq!(r.citations[1].authors, ["林远", "程海"]);
    assert_eq!(r.stats().matched, 0);
    assert!(r.references[0].used_by.is_empty());
}

#[test]
fn a_shared_list_does_not_shrink_for_the_second_year_or_an_omission() {
    let r = check(
        &[
            "林远，周宁（2020a，b）认为。",
            "参见林远，周宁等（2021）。",
            "据林远，周宁等人（2018）。",
        ],
        &[
            "林远、周宁，2020a，《甲》。",
            "周宁，2020b，《乙》。",
            PAIR,
            SOLO,
            TEAM,
        ],
    );
    assert_eq!(r.citations.len(), 4);
    assert!(r.citations.iter().all(|c| c.authors == ["林远", "周宁"]));
    assert_eq!(r.citations[0].span, r.citations[1].span);
    assert_eq!(r.references[0].used_by, [1]);
    assert_eq!(r.references[4].used_by, [4]);
    assert_eq!(r.citations[2].candidate_reference_ids, [3]);
    assert_eq!(r.stats().matched, 2);
}

#[test]
fn comma_list_hints_use_the_whole_range_and_the_first_author_only() {
    let r = check(
        &[
            "另见林远，周宁（2021，第 8 页）。",
            "研究表明，林远，周宁［2021］。",
            "研究表明，周宁（2021，第 8 页）。",
            "详见林远、周宁，程海〔2018〕。",
        ],
        &[PAIR, SOLO, TEAM, "林远、夏安，2021，《同年》。"],
    );
    assert!(r.citations.is_empty());
    assert!(r.references.iter().all(|e| e.used_by.is_empty()));
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 4);
    for (hint, (raw, ids)) in hints.iter().zip([
        ("林远，周宁（2021，第 8 页）", vec![1, 4]),
        ("林远，周宁［2021］", vec![1, 4]),
        ("周宁（2021，第 8 页）", vec![2]),
        ("林远、周宁，程海〔2018〕", vec![3]),
    ]) {
        let p = r
            .body
            .iter()
            .find(|p| p.block_index == hint.block_index)
            .unwrap();
        assert_eq!(&p.text[hint.span.0..hint.span.1], raw);
        assert_eq!(hint.candidate_ids, ids);
    }
}

#[test]
fn the_byline_survives_a_wrong_year_but_never_supplies_the_missing_link() {
    let r = check(
        &[
            "研究表明，林远，周宁（2022）认为。",
            "林远，周宁（2020b）提出。",
            "林远，周宁、程海（2019）指出。",
            "林远，周宁［2022］，林远，周宁（2022，第 3 页）。",
        ],
        &[
            PAIR,
            "周宁，2022，《乙》。",
            "林远、周宁，2020a，《丙》。",
            "周宁，2020b，《丁》。",
            TEAM,
            "周宁、程海，2019，《夏》。",
        ],
    );
    assert_eq!(r.citations.len(), 3);
    assert_eq!(r.stats().matched, 0);
    assert!(r.references.iter().all(|e| e.used_by.is_empty()));
    assert_eq!(r.citations[0].authors, ["林远", "周宁"]);
    assert_eq!(r.citations[1].candidate_reference_ids, [3]);
    assert_eq!(r.citations[2].authors, ["林远", "周宁", "程海"]);
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    for h in hints {
        assert!(h.candidate_ids.is_empty());
        assert!(r.body[3].text[h.span.0..h.span.1].starts_with("林远，周宁"));
    }
    assert!(!r.rows.iter().any(|row| row.status == "疑似漏识别"));
}

#[test]
fn page_hints_separate_neighboring_names_but_do_not_claim_a_match() {
    let r = check(
        &[
            "周宁（2020，第8页）和林远（2019）。",
            "周宁（2019，2020，第8页）和林远（2019）。",
            "周宁（2020）和林远（2019）。",
            "周宁（2020，第8页）及林远（2019）。",
            "周宁（2020，第8页）和和林远（2018）。",
            "（数据截至2020年）和林远（2019）。",
            "（三）和林远（2018）。",
            "（2020年版）和林远（2019）。",
            "周宁（2020，第8页）和林远［2019］。",
        ],
        &[
            "周宁，2020，《甲》。",
            "周宁，2019，《乙》。",
            "林远，2019，《丙》。",
            "和林远，2018，《丁》。",
        ],
    );
    assert_eq!(r.citations.len(), 9);
    assert_eq!(r.references[0].used_by, [3]);
    assert!(r.references[1].used_by.is_empty());
    assert_eq!(r.references[2].used_by, [1, 2, 4, 5]);
    assert_eq!(r.references[3].used_by, [6, 8]);
    for c in &r.citations {
        assert!(c.paragraph.text[c.span.unwrap().0..].starts_with(&c.authors[0]));
    }
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 6);
    assert_eq!(hints[1].candidate_ids, [1, 2]);
    assert_eq!(hints[4].candidate_ids, [1]);
    assert_eq!(hints[5].candidate_ids, [3]);
    assert_eq!(
        &r.body[8].text[hints[5].span.0..hints[5].span.1],
        "林远［2019］"
    );
    assert_eq!(
        r.rows
            .iter()
            .filter(|row| row.status == "疑似漏识别")
            .count(),
        6
    );
}

#[test]
fn a_page_number_without_an_author_or_valid_years_cannot_remove_a_surname() {
    let r = check(
        &[
            "（2020，第8页）和林远（2019）。",
            "会计年度（2019，2020，第8页）和林远（2019）。",
            "统计期（2020，第8页）和林远（2019）。",
            "周宁（2019、b，第8页）和林远（2019）。",
        ],
        &[
            "和林远，2019，《甲》。",
            "林远，2019，《乙》。",
            "周宁，2019，《丙》。",
        ],
    );
    assert_eq!(r.references[0].used_by, [1, 2, 3, 4]);
    assert!(r.references[1].used_by.is_empty());
    assert!(r.missing_citations().is_empty());
}

#[test]
fn only_an_adjacent_citation_can_leave_a_connecting_he_before_the_next_name() {
    let r = check(
        &[
            "（2020年版）和小雨（2020）提出。",
            "（数据截至2020年）和小雨［2020］。",
            "（数据截至2020年）和小雨（2019）提出。",
            "（林远，2021）和小雨（2020）提出。",
            "（林远，2021 ） 和小雨［2020］。",
            "程海(2021)和小雨（2020）提出。",
            "（2021版）和小雨［2019］。",
        ],
        &[
            "和小雨，2019，《全名》。",
            "小雨，2020，《短名》。",
            "林远，2021，《前项》。",
        ],
    );
    assert_eq!(r.citations[0].candidate_reference_ids, [1]);
    assert_eq!(r.references[0].used_by, [2]);
    assert_eq!(r.references[1].used_by, [4, 7]);
    assert_eq!(r.references[2].used_by, [3, 5]);
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 3);
    assert!(hints[0].candidate_ids.is_empty());
    assert_eq!(hints[1].candidate_ids, [2]);
    assert_eq!(hints[2].candidate_ids, [1]);
}

#[test]
fn a_cutoff_date_isnt_an_author_and_does_not_hide_the_next_citation() {
    let r = check(
        &["（数据截至2020年；林远，2021）。", "（数据截止2020）。"],
        &["林远，2021，《甲》。"],
    );
    assert_eq!(r.citations.len(), 1);
    assert_eq!(r.references[0].used_by, [1]);
    assert!(r.missing_citations().is_empty());
    let r = check(&["（数据截至，2020）。"], &["数据截至，2020，《乙》。"]);
    assert_eq!(r.references[0].used_by, [1]);
}

#[test]
fn a_section_number_does_not_remove_a_surname_but_a_previous_year_can_end_a_citation() {
    let r = check(
        &[
            "（一）和小雨（2020）提出。（讨论）和小雨（2019）也认为如此。",
            "（2）和小雨（2019）提出。（一）和小雨［2020］。",
            "林远（2021）和小雨（2020）指出。林远（2021）和和小雨（2019）指出。",
            "林远（2021）和小雨［2020］。林远（2021）和和小雨［2019］。",
        ],
        &[
            "和小雨，2019，《甲》。",
            "小雨，2020，《乙》。",
            "林远，2021，《丙》。",
        ],
    );
    assert_eq!(r.citations[0].candidate_reference_ids, [1]);
    assert_eq!(r.references[0].used_by, [2, 3, 7]);
    assert_eq!(r.references[1].used_by, [5]);
    assert_eq!(r.references[2].used_by, [4, 6, 8, 9]);
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 3);
    assert!(hints[0].candidate_ids.is_empty());
    assert_eq!(hints[1].candidate_ids, [2]);
    assert_eq!(hints[2].candidate_ids, [1]);
}

#[test]
fn comparisons_end_before_the_author_while_a_name_starting_with_he_can_stand_alone() {
    let r = check(
        &[
            "和周宁（2021）相比。和周宁（2021）的结论一致。和周宁（2021）不同。",
            "本文和周宁（2021）观点一致。本研究与周宁（2021）的结果不同。",
            "和林远、周宁（2021）相比。和周宁（2021）提出。",
        ],
        &[PAIR, SOLO],
    );
    assert_eq!(r.references[1].used_by, [1, 2, 3, 4, 5]);
    assert_eq!(r.references[0].used_by, [6]);
    assert_eq!(r.citations[6].authors, ["和周宁"]);
    for c in &r.citations {
        assert!(c.paragraph.text[c.span.unwrap().0..].starts_with(&c.authors[0]));
    }
}

#[test]
fn consecutive_joining_characters_respect_the_printed_list_even_in_another_year() {
    let r = check(
        &[
            "张永和与周宁（2021）。张永和 与周宁（2021）。张永和与 周宁（2021）。",
            "张永和和周宁（2021）。张永和及周宁（2021）。张永和以及周宁（2021）。",
            "（张永和与周宁，2021）。张永和与周宁（2022）。张永和与周宁［2021］。",
            "林远和和小雨（2021）。林远与和小雨（2021）。林远和小雨（2021）。",
        ],
        &[
            "张永和、周宁，2021，《甲》。",
            SOLO,
            "周宁，2022，《乙》。",
            "林远、和小雨，2021，《丙》。",
            "林远、小雨，2021，《丁》。",
        ],
    );
    assert_eq!(r.references[0].used_by, [1, 2, 3, 4, 5, 6, 7]);
    assert!(r.references[1].used_by.is_empty() && r.references[2].used_by.is_empty());
    assert_eq!(r.citations[7].candidate_reference_ids, [1]);
    assert_eq!(r.references[3].used_by, [9, 10]);
    assert_eq!(r.references[4].used_by, [11]);
    assert_eq!(r.missing_citations()[0].candidate_ids, [1]);
}

#[test]
fn han_name_characters_keep_each_printed_entry_and_its_own_year() {
    let r = check(
        &[
            "参照陈和平（2020）。王和林（2020）。周和（2020）。赵与安（2020）。",
            "（和小雨，2019；小雨，2020）。和小雨（2020）。",
            "和小雨［2020］。和小雨（2020，第7页）。",
            "和小雨，周宁（2018）提出。",
        ],
        &[
            "陈和平，2020，《甲》。",
            "王和林，2020，《乙》。",
            "周和，2020，《丙》。",
            "赵与安，2020，《丁》。",
            "和小雨，2019，《戊》。",
            "小雨，2020，《己》。",
            "和小雨、周宁，2018，《合著》。",
            "周宁，2018，《独著》。",
        ],
    );
    assert_eq!(r.references.len(), 8);
    for (i, author) in ["陈和平", "王和林", "周和", "赵与安", "和小雨", "小雨"]
        .iter()
        .enumerate()
    {
        assert_eq!(r.references[i].authors, [*author]);
        assert_eq!(r.references[i].used_by, [i + 1]);
    }
    assert_eq!(r.citations[6].authors, ["和小雨"]);
    assert_eq!(r.citations[6].candidate_reference_ids, [5]);
    assert_eq!(r.references[6].used_by, [8]);
    assert!(r.references[7].used_by.is_empty());
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    assert!(hints.iter().all(|h| h.candidate_ids.is_empty()));
}

#[test]
fn han_name_characters_and_connectors_can_be_adjacent_in_a_list() {
    let r = check(
        &[
            "陈和平和周宁（2021）。周宁与陈和平（2021）。",
            "明和与陈和平（2021）。周宁和陈和平和林远（2021）。",
            "林远与和小雨（2021）。陈和平等（2022）。",
            "陈和平 与 周宁（2021）。（陈和平，周宁，2021）。",
        ],
        &[
            "陈和平和周宁，2021，《甲》。",
            "周宁、陈和平，2021，《乙》。",
            "明和与陈和平，2021，《丙》。",
            "周宁和陈和平和林远，2021，《丁》。",
            "林远、和小雨，2021，《戊》。",
            "陈和平、李和生、吴晨，2022，《己》。",
        ],
    );
    assert_eq!(r.citations.len(), 8);
    assert_eq!(r.stats().matched, 8);
    assert_eq!(r.references[0].used_by, [1, 7, 8]);
    assert_eq!(r.references[2].authors, ["明和", "陈和平"]);
    assert_eq!(r.references[3].authors, ["周宁", "陈和平", "林远"]);
    assert_eq!(r.references[4].authors, ["林远", "和小雨"]);
    assert_eq!(r.references[5].authors, ["陈和平", "李和生", "吴晨"]);
    assert!(r.missing_citations().is_empty());
}

#[test]
fn han_list_ji_and_yiji_join_names_but_not_separate_citations() {
    let r = check(
        &[
            "林远及周宁（2021）。林远 及 周宁（2021）。",
            "林远以及周宁（2021）。林远 以及 周宁（2021）。",
            "（林远及周宁，2021；林远以及周宁，2021）。",
            "林远（2019）及周宁（2021）。林远（2019）以及周宁（2021）。",
            "本节涉及周宁（2021）。本文提及周宁（2021）。",
            "林远及周宁［2021］。林远 以及 周宁（2021，第5页）。",
        ],
        &[PAIR, SOLO, "林远，2019，《甲》。"],
    );
    assert_eq!(r.references[0].used_by, [1, 2, 3, 4, 5, 6]);
    assert_eq!(r.references[1].used_by, [8, 10, 11, 12]);
    assert_eq!(r.references[2].used_by, [7, 9]);
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    for hint in hints {
        assert_eq!(hint.candidate_ids, [1]);
    }
    for c in &r.citations {
        assert!(c.paragraph.text[c.span.unwrap().0..].starts_with(&c.authors[0]));
    }

    let r = check(
        &["林远 以及 周宁（2021）。林远及 周宁（2021）。林远 及周宁（2021）。"],
        &[SOLO],
    );
    assert_eq!(r.citations.len(), 3);
    assert!(r.citations.iter().all(|c| c.authors == ["林远", "周宁"]));
    assert!(r.references[0].used_by.is_empty());
}

#[test]
fn han_list_leads_end_before_names_and_respect_a_longer_first_author() {
    let r = check(
        &[
            "借鉴林远、周宁（2021）的方法。不同于林远 与 周宁（2021）的假设。",
            "不同于于晨与周宁（2021）。最后林远、周宁（2021）指出。",
            "（借鉴林远、周宁，2021；不同于于晨与周宁，2021）。",
            "最后林远（2019）提出。借鉴林远 及 周宁（2021）的方法。",
            "借鉴林远、周宁（2022）的方法。借鉴林远、周宁［2021］。",
        ],
        &[
            PAIR,
            SOLO,
            "于晨、周宁，2021，《甲》。",
            "林远，2019，《乙》。",
        ],
    );
    assert_eq!(r.references[0].used_by, [1, 2, 4, 5, 8]);
    assert_eq!(r.references[2].used_by, [3, 6]);
    assert_eq!(r.references[3].used_by, [7]);
    assert!(r.references[1].used_by.is_empty());
    assert_eq!(r.citations[8].candidate_reference_ids, [1]);
    for c in r.citations.iter().filter(|c| c.kind == "叙述式") {
        assert!(c.paragraph.text[c.span.unwrap().0..].starts_with(&c.authors[0]));
    }
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 1);
    assert_eq!(hints[0].candidate_ids, [1]);
}

#[test]
fn han_list_leads_do_not_cut_a_printed_name_for_a_same_year_match() {
    let r = check(
        &[
            "最后（2021）。借鉴（2021）。最后明（2021）。",
            "最后林远（2019）。借鉴林远（2019）。",
            "最后林远［2019］。借鉴林远（2019，第5页）。",
            "（最后林远，2019；借鉴林远，2019）。",
            "及晨（2021）。林远及周宁（2021）。",
        ],
        &[
            "最后，2021，《甲》。",
            "借鉴，2021，《乙》。",
            "最后明，2021，《丙》。",
            "最后林远，2020，《丁》。",
            "借鉴林远，2020，《戊》。",
            "林远，2019，《己》。",
            "及晨，2021，《庚》。",
            "林远及周宁，2020，《辛》。",
            PAIR,
        ],
    );
    assert_eq!(r.citations.len(), 9);
    for (i, entry) in r.references[..3].iter().enumerate() {
        assert_eq!(entry.used_by, [i + 1]);
    }
    for (c, id) in r.citations[3..7].iter().zip([4, 5, 4, 5]) {
        assert_eq!(c.candidate_reference_ids, [id]);
    }
    assert!(r.references[5].used_by.is_empty());
    assert_eq!(r.references[6].used_by, [8]);
    assert_eq!(r.citations[8].candidate_reference_ids, [8]);
    assert!(r.references[8].used_by.is_empty());
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    assert!(hints.iter().all(|h| h.candidate_ids.is_empty()));
}

#[test]
fn statistical_labels_need_author_evidence() {
    let r = check(
        &[
            "样本量（2020）为350人。统计时间（2020）为全年。统计年份（2020）是基期。",
            "报告期（2020）内收入增长。（营业收入，2020；周宁，2021）。",
            "样本量［2020］。报告期（2020，第5页）。样本量、统计时间、报告期（2020）。",
            "报告期等（2020）。样本量、周宁（2021）。",
        ],
        &[SOLO],
    );
    assert_eq!(r.citations.len(), 3);
    assert_eq!(r.references[0].used_by, [1]);
    assert!(r.citations[1].et_al);
    assert_eq!(r.citations[2].authors, ["样本量", "周宁"]);
    assert!(r.missing_citations().is_empty());

    let r = check(
        &["样本量（2021）。报告期（2020）。报告期［2021］。"],
        &["样本量，2021，《甲》。", "报告期，2021，《乙》。"],
    );
    assert_eq!(r.references[0].used_by, [1]);
    assert!(r.references[1].used_by.is_empty());
    assert_eq!(r.citations[1].candidate_reference_ids, [2]);
    assert_eq!(r.missing_citations()[0].candidate_ids, [2]);
}

#[test]
fn introductory_phrases_end_before_the_highlight_but_rare_surnames_survive() {
    let r = check(
        &[
            "本文借鉴林远、周宁（2021）的方法。",
            "本文采用林远和周宁（2021）的研究结果。",
            "进一步参见林远、周宁（2021）。",
            "依照林远和周宁（2021）的分类。",
            "本研究参考林远、周宁（2021）。",
            "另见见军、周宁（2021）的研究。",
        ],
        &[PAIR, "见军、周宁，2021，《署名》。"],
    );
    assert_eq!(r.references[0].used_by, [1, 2, 3, 4, 5]);
    assert_eq!(r.references[1].used_by, [6]);
    for c in &r.citations {
        assert!(c.paragraph.text[c.span.unwrap().0..].starts_with(&c.authors[0]));
    }
}

#[test]
fn embedded_see_keeps_the_whole_byline_and_checks_the_year_independently() {
    let r = check(
        &[
            "路口过街时间见周宁（2021）。",
            "路口过街时间见周宁（2020）。",
            "参数详见周宁（2021）。",
            "完整数据参见周宁（2021）。",
            "数据来源见林远、周宁（2021）。",
            "时间见林远，周宁（2021）。",
            "测量口径见林远等（2021）。",
            "作者见周宁和李见明（2022）。",
            "时间见李见明（2022）。",
            "资料来源见见军（2021）。",
            "路口过街时间见周宁［2021］。",
            "时间见林远，周宁〔2021：8〕。",
        ],
        &[
            SOLO,
            PAIR,
            "周宁、李见明，2022，《甲》。",
            "李见明，2022，《乙》。",
            "见军，2021，《丙》。",
        ],
    );
    assert_eq!(r.citations.len(), 10);
    assert_eq!(r.references[0].used_by, [1, 3, 4]);
    assert!(r.citations[1].candidate_reference_ids.contains(&1));
    assert!(r.citations[1].matched_reference_ids.is_empty());
    assert_eq!(r.references[1].used_by, [5, 6, 7]);
    assert_eq!(r.references[2].used_by, [8]);
    assert_eq!(r.references[3].used_by, [9]);
    assert_eq!(r.references[4].used_by, [10]);
    for c in &r.citations {
        let (a, b) = c.span.unwrap();
        assert!(
            c.paragraph.text[a..b].starts_with(&c.authors[0]),
            "{}",
            c.raw
        );
    }
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    for (hint, (raw, id)) in hints
        .iter()
        .zip([("周宁［2021］", 1), ("林远，周宁〔2021：8〕", 2)])
    {
        let p = r
            .body
            .iter()
            .find(|p| p.block_index == hint.block_index)
            .unwrap();
        assert_eq!(&p.text[hint.span.0..hint.span.1], raw);
        assert_eq!(hint.candidate_ids, [id]);
    }
}

#[test]
fn embedded_see_does_not_promote_a_coauthor_or_cut_a_known_name() {
    let r = check(
        &[
            "时间见林远，周宁（2021）。",
            "时间见林远、夏安（2021）。",
            "研究详情见程海（2021）。",
            "研究详情见杜琪（2021）。",
            "来源见周宁（2021）。",
            "林见周宁（2021）。",
            "当地常见周宁（2021）。",
            "由此可见周宁（2021）。",
            "当地意见周宁（2021）。",
            "齐见（2020）。",
        ],
        &[
            SOLO,
            "林远，2021，《甲》。",
            "夏安、程海，2021，《乙》。",
            "来源见周宁，2020，《丙》。",
            "齐见，2020，《丁》。",
        ],
    );
    assert_eq!(r.citations.len(), 10);
    assert_eq!(r.citations[0].authors, ["林远", "周宁"]);
    assert_eq!(r.citations[1].authors, ["林远", "夏安"]);
    assert_eq!(r.citations[4].authors, ["来源见周宁"]);
    assert_eq!(r.citations[4].candidate_reference_ids, [4]);
    assert!(r.references[..4].iter().all(|e| e.used_by.is_empty()));
    assert_eq!(r.references[4].used_by, [10]);
}

#[test]
fn explicit_see_keeps_surnames_that_are_also_introductory_words() {
    let r = check(
        &[
            "时间见见周宁（2021）。",
            "资料来源见见周宁（2021）。",
            "时间见据周宁（2021）。",
            "时间见见周宁，李明（2022）。",
            "详见见周宁（2021）。",
            "时间见见周宁［2021］。",
            "《资料来源见周宁、李明调查报告》（2021）。",
        ],
        &[
            SOLO,
            "见周宁，2021，《甲》。",
            "据周宁，2021，《乙》。",
            "见周宁、李明，2022，《丙》。",
            "周宁、李明，2022，《丁》。",
            "程海，2021，《资料来源见周宁、李明调查报告》[R]。",
        ],
    );
    assert_eq!(r.citations.len(), 5);
    assert_eq!(r.references[1].used_by, [1, 2, 5]);
    assert_eq!(r.references[2].used_by, [3]);
    assert_eq!(r.references[3].used_by, [4]);
    assert!(r.references[0].used_by.is_empty() && r.references[4].used_by.is_empty());
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    assert_eq!(hints[0].candidate_ids, [2]);
    assert_eq!(hints[1].candidate_ids, [6]);
    for (c, expected) in r.citations.iter().zip([
        "见周宁（2021）",
        "见周宁（2021）",
        "据周宁（2021）",
        "见周宁，李明（2022）",
        "见周宁（2021）",
    ]) {
        let (a, b) = c.span.unwrap();
        assert_eq!(&c.paragraph.text[a..b], expected);
    }
}

#[test]
fn explicit_see_does_not_use_a_same_year_suffix_or_the_last_author_alone() {
    let r = check(
        &[
            "时间见见周宁（2021）。",
            "时间见见周宁［2021］。",
            "时间见林远，周宁（2021）。",
        ],
        &[SOLO, "见周宁，2020，《甲》。"],
    );
    assert!(r.references.iter().all(|item| item.used_by.is_empty()));
    assert_eq!(r.citations.len(), 2);
    assert_eq!(r.citations[0].candidate_reference_ids, [2]);
    assert_eq!(r.citations[1].authors, ["林远", "周宁"]);
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 1);
    assert!(hints[0].candidate_ids.is_empty());
    let (a, b) = hints[0].span;
    assert_eq!(&r.body[1].text[a..b], "见周宁［2021］");
}

#[test]
fn complete_names_win_over_same_year_suffixes_in_citations_and_suspects() {
    let r = check(
        &[
            "来源见周宁（2021）。来源见周宁［2021］。",
            "来源见周宁［2020］。",
            "详见周宁（2021）。",
            "时间见周宁（2021）。",
            "来源见周宁，李明（2023）。",
        ],
        &[
            SOLO,
            "来源见周宁，2020，《甲》。",
            "详见周宁，2020，《乙》。",
            "时间见周宁，2021，《丙》。",
            "来源见周宁、李明，2023，《丁》。",
            "周宁、李明，2023，《戊》。",
        ],
    );
    assert_eq!(r.citations.len(), 4);
    assert_eq!(r.citations[0].candidate_reference_ids, [2]);
    assert_eq!(r.citations[1].candidate_reference_ids, [3]);
    assert!(r.references[..3].iter().all(|e| e.used_by.is_empty()));
    assert_eq!(r.references[3].used_by, [3]);
    assert_eq!(r.references[4].used_by, [4]);
    assert!(r.references[5].used_by.is_empty());
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    assert!(hints[0].candidate_ids.is_empty());
    assert_eq!(hints[1].candidate_ids, [2]);
    let (a, b) = hints[0].span;
    assert_eq!(&r.body[0].text[a..b], "来源见周宁［2021］");
}

#[test]
fn a_second_connector_may_be_the_surname_of_an_absent_author() {
    let r = check(
        &[
            "时间见见周宁（2021）。",
            "详见见周宁（2021）。",
            "参见据周宁（2021）。",
            "见周宁（2021）。",
            "参见周宁（2021）。",
        ],
        &[SOLO],
    );
    assert_eq!(r.citations.len(), 5);
    assert_eq!(r.citations[0].authors, ["见周宁"]);
    assert_eq!(r.citations[1].authors, ["见周宁"]);
    assert_eq!(r.citations[2].authors, ["据周宁"]);
    assert_eq!(r.references[0].used_by, [4, 5]);
    assert_eq!(r.citations[4].raw, "参见周宁(2021)");
}

#[test]
fn a_list_of_fields_ends_before_a_new_citation() {
    let r = check(
        &[
            "按地区、年份，周宁（2021）提出。",
            "按时间、地点、年份，周宁（2021）认为。",
            "检索时选作者、题名、年份，周宁［2021］。",
            "按地区、年份，周宁（2021，第3页）指出。",
        ],
        &[SOLO],
    );
    assert_eq!(r.references[0].used_by, [1, 2]);
    for c in &r.citations {
        let (a, b) = c.span.unwrap();
        assert_eq!(&c.paragraph.text[a..b], "周宁（2021）");
    }
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    for h in hints {
        assert_eq!(h.candidate_ids, [1]);
    }
    let rows: Vec<_> = r
        .rows
        .iter()
        .filter(|r| r.status == "疑似漏识别")
        .map(|r| r.raw_text.as_str())
        .collect();
    assert_eq!(rows, ["周宁［2021］", "周宁（2021，第3页）"]);
    let names = check(
        &["地点、年份，周宁（2021）。"],
        &[SOLO, "地点、年份、周宁，2021，《合著》。"],
    );
    assert_eq!(names.references[1].used_by, [1]);
    assert!(names.references[0].used_by.is_empty());
}

#[test]
fn topics_and_ordinals_do_not_become_preceding_authors() {
    let r = check(
        &[
            "考虑样本期、地区，周宁（2021）提出。",
            "关于收入、成本，周宁（2021）进一步研究。",
            "第一、第二，周宁（2021）提出。",
            "关于收入、成本，林远，周宁（2021）进一步研究。",
            "考虑样本期、地区，林远，周宁［2021］。",
            "第一、第二，周宁（2021，第 3 页）提出。",
        ],
        &[PAIR, SOLO],
    );
    assert_eq!(r.references[0].used_by, [4]);
    assert_eq!(r.references[1].used_by, [1, 2, 3]);
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 2);
    for (h, (id, raw)) in hints
        .iter()
        .zip([(1, "林远，周宁［2021］"), (2, "周宁（2021，第 3 页）")])
    {
        assert_eq!(h.candidate_ids, [id]);
        let p = r
            .body
            .iter()
            .find(|p| p.block_index == h.block_index)
            .unwrap();
        assert_eq!(&p.text[h.span.0..h.span.1], raw);
    }
    let names = check(
        &[
            "关于恒、夏安，周宁（2021）。",
            "关于、夏安，周宁（2021）。",
            "第一、夏安，周宁（2021）。",
        ],
        &[SOLO, "关于恒、夏安、周宁，2021，《合著》。"],
    );
    assert_eq!(names.references[1].used_by, [1]);
    assert!(names.references[0].used_by.is_empty());
    assert_eq!(names.citations[1].authors, ["关于", "夏安", "周宁"]);
    assert_eq!(names.citations[2].authors, ["第一", "夏安", "周宁"]);
}

#[test]
fn a_short_reference_never_truncates_an_explicit_long_list() {
    for refs in [vec![SOLO], vec![SOLO, "夏安、周宁，2021，《合著》。"]] {
        let r = check(
            &[
                "参见林远，夏安，周宁（2021）。",
                "林远、程海，夏安，周宁（2021）。",
                "另见林远，夏安，周宁（2021，第3页）。",
                "林远、程海，夏安，周宁［2021］。",
            ],
            &refs,
        );
        assert_eq!(r.citations.len(), 2);
        assert_eq!(r.citations[0].authors, ["林远", "夏安", "周宁"]);
        assert_eq!(r.citations[1].authors, ["林远", "程海", "夏安", "周宁"]);
        assert!(r.references.iter().all(|entry| entry.used_by.is_empty()));
        let hints = r.missing_citations();
        assert_eq!(hints.len(), 2);
        for (i, h) in hints.iter().enumerate() {
            assert!(h.candidate_ids.is_empty());
            assert!(r.body[i + 2].text[h.span.0..h.span.1].starts_with("林远"));
        }
        assert!(!r.rows.iter().any(|row| row.status == "疑似漏识别"));
    }
}

#[test]
fn distinguishing_known_fields_keeps_the_next_author_and_preserves_names() {
    let r = check(
        &[
            "区分地区、年份（2020）、收入组别。",
            "区分地区、年份［2020］，对比各组。",
            "区分地区、年份，周宁（2021）另有发现。",
            "区分地区、年份，周宁［2021］。",
            "区分地区、夏安（2020）提出。",
            "区分明、周宁（2021）提出。",
        ],
        &[SOLO],
    );
    assert_eq!(r.citations.len(), 3);
    assert_eq!(r.references[0].used_by, [1]);
    assert_eq!(r.citations[1].authors, ["区分地区", "夏安"]);
    assert_eq!(r.citations[2].authors, ["区分明", "周宁"]);
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 1);
    assert_eq!(hints[0].candidate_ids, [1]);

    let named = check(
        &[
            "区分地区、年份（2020）提出。",
            "区分地区、年份（2021）提出。",
        ],
        &["区分地区、年份，2020，《甲》。"],
    );
    assert_eq!(named.references[0].used_by, [1]);
    assert_eq!(named.citations[1].candidate_reference_ids, [1]);
}

#[test]
fn financial_fields_do_not_become_authors_or_absorb_the_next_citation() {
    let r = check(
        &[
            "销售、成本、利润（2020）均为正。",
            "按收入、成本、利润（2020）分组。",
            "（销售、成本、利润，2020）。",
            "销售、成本、利润［2020］均为正。",
            "销售、成本、利润，周宁（2021）指出。",
            "销售、成本、利润，周宁［2021］。",
        ],
        &[SOLO, "利润，2020，《甲》。"],
    );
    assert_eq!(r.citations.len(), 1);
    assert_eq!(r.citations[0].authors, ["周宁"]);
    assert_eq!(r.references[0].used_by, [1]);
    assert!(r.references[1].used_by.is_empty());
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 1);
    assert_eq!(hints[0].candidate_ids, [1]);
}

#[test]
fn financial_terms_keep_named_authors_and_different_years_separate() {
    let r = check(
        &[
            "销售、成本、利润（2020）提出。",
            "销售、成本、利润（2021）提出。",
            "销售、周宁（2021）提出。",
            "销售、成本、李润（2020）提出。",
            "利润（2020）提出。",
        ],
        &["销售、成本、利润，2020，《甲》。", "利润，2020，《乙》。"],
    );
    assert_eq!(r.citations.len(), 5);
    assert_eq!(r.references[0].used_by, [1]);
    assert_eq!(r.citations[1].candidate_reference_ids, [1]);
    assert_eq!(r.citations[2].authors, ["销售", "周宁"]);
    assert_eq!(r.citations[3].authors, ["销售", "成本", "李润"]);
    assert_eq!(r.references[1].used_by, [5]);
}

#[test]
fn numbered_chart_labels_never_link_to_an_author_called_chart() {
    let body = concat!(
        "<w:p><w:r><w:t>（参见，图表2，2020；见图表 ２，2021；图</w:t></w:r>",
        "<w:r><w:t>表12，2020，周宁，2021）。</w:t></w:r></w:p>"
    );
    let parts = format!(
        "{body}{}{}{}",
        super::paragraph("参考文献"),
        super::paragraph("图表，2020，《标号》。"),
        super::paragraph(SOLO),
    );
    let (r, _) = super::check_fixture(&super::mini_docx(&parts), &Default::default());
    assert_eq!(r.citations.len(), 1);
    assert!(r.references[0].used_by.is_empty());
    assert_eq!(r.references[1].used_by, [1]);
    let (a, b) = r.citations[0].span.unwrap();
    assert_eq!(&r.citations[0].paragraph.text[a..b], "周宁，2021");
    assert!(r.missing_citations().is_empty());
}

#[test]
fn compound_chart_numbers_are_not_homonyms_or_year_candidates() {
    let r = check(
        &[
            "（图表2.1，2020；图表２．１，2019；图表2-3，2020；图表2、3，2020）。",
            "（参见图表2.1，2019；图表2–3，2020；图表2—3，2020；参考图表 １2，2020）。",
            "（图表，2020；图表二，2020；图表学，2020）。",
        ],
        &[
            "图表，2020，《甲》。",
            "图表二，2020，《乙》。",
            "图表学，2020，《丙》。",
        ],
    );
    assert_eq!(r.citations.len(), 3);
    for (n, entry) in r.references.iter().enumerate() {
        assert_eq!(entry.used_by, [n + 1]);
    }
    assert!(r.missing_citations().is_empty());
    assert!(!r.rows.iter().any(|row| row.status == "疑似漏识别"));
}

#[test]
fn single_field_labels_preserve_real_names_and_candidates() {
    let r = check(
        &[
            "（时间，2020；年度，2020；图表，2020）。按时间（2020）编排。",
            "时间［2020］，年度（2020，第3页）。",
            "（周宁，2021，时间，2020，周宁，2021）。",
            "（时雨，2020；图表学，2020；年度、时雨，2020）。",
        ],
        &[SOLO],
    );
    assert_eq!(r.references[0].used_by, [1, 2]);
    assert_eq!(r.citations.len(), 5);
    assert_eq!(r.citations[2].authors, ["时雨"]);
    assert_eq!(r.citations[3].authors, ["图表学"]);
    assert_eq!(r.citations[4].authors, ["年度", "时雨"]);
    assert!(r.missing_citations().is_empty());
    assert!(!r.rows.iter().any(|row| row.status == "疑似漏识别"));

    let r = check(
        &[
            "（参见图表，2020；图表，2021；时间，2020；年度，2020）。",
            "按时间［2020］编排。时间［2020］。",
        ],
        &[
            "图表，2020，《甲》。",
            "时间，2020，《乙》。",
            "时间，2020，《丙》。",
            "年度，2020，《丁》。",
        ],
    );
    assert_eq!(r.citations.len(), 4);
    assert_eq!(r.references[0].used_by, [1]);
    assert_eq!(r.citations[1].candidate_reference_ids, [1]);
    assert_eq!(r.citations[2].candidate_reference_ids, [2, 3]);
    assert!(r.references[1].used_by.is_empty() && r.references[2].used_by.is_empty());
    assert_eq!(r.references[3].used_by, [4]);
    assert_eq!(r.missing_citations().len(), 1);
    assert_eq!(r.missing_citations()[0].candidate_ids, [2, 3]);
    assert_eq!(
        r.rows
            .iter()
            .filter(|row| row.status == "疑似漏识别")
            .count(),
        1
    );
}

#[test]
fn listing_field_names_is_not_a_citation_and_names_are_preserved() {
    let r = check(
        &[
            "按地区、年份（2020）分组。",
            "当地合作社以时间、地点、年份（2020）分组。",
            "参考文献由作者、年份、题名、页码（2020）组成。",
            "检索时选作者、题名、年份（2020）。",
            "（数据，样本，2020）。",
            "年份（2020）是一个字段。",
            "本文采用了年份（2020）的虚拟变量。",
            "参照作者、年份［2020］进行排序。",
        ],
        &["林远，2020，《甲》。"],
    );
    assert!(
        r.citations.is_empty(),
        "{:?}",
        r.citations.iter().map(|c| &c.raw).collect::<Vec<_>>()
    );
    assert!(r.missing_citations().is_empty());
    let r = check(
        &[
            "地点、年份（2020）的研究。",
            "地点、年份（2021）的研究。",
            "年份、年丰（2020）也发现。",
            "（周年份、夏安，2020）。",
        ],
        &["地点、年份，2020，《甲》。", "年份、年丰，2020，《乙》。"],
    );
    assert_eq!(r.citations.len(), 4);
    assert_eq!(r.references[0].used_by, [1]);
    assert_eq!(r.citations[1].candidate_reference_ids, [1]);
    assert_eq!(r.references[1].used_by, [3]);
    assert_eq!(r.citations[3].authors, ["周年份", "夏安"]);
}
