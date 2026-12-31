//! 行文可变，署名、原文位置和文末的双向关系应当一致。
use super::author_lists::check;
use citemate::CitationStatus;

const TEAM: &str = "林远、周宁、陈禾，2020，《城市研究》。";
const PAIR: &str = "周宁、陈禾，2020，《人口流动》。";
const SOLO: &str = "林远，2020，《地方就业》。";

#[test]
fn prose_can_change_without_moving_the_start_or_dropping_an_author() {
    for lead in [
        "本文参照",
        "本文根据",
        "本文基于",
        "我们参照了",
        "下文沿袭",
        "本研究借用",
        "这一做法源自",
        "这一做法源于",
        "遵循",
        "变量构造依据",
        "与之相关的研究还可见",
        "本文的处理不同于",
        "本文采用的方案根据",
    ] {
        for (byline, entry) in [
            ("林远", SOLO),
            ("林远和周宁", "林远、周宁，2020，《二人》。"),
            ("林远等", TEAM),
            ("林远、周宁和陈禾", TEAM),
            ("林远，周宁和陈禾", TEAM),
            ("林远, 周宁, 陈禾", TEAM),
        ] {
            let text = format!("{lead}{byline}（2020）的估计方法。");
            let r = check(&[&text], &[PAIR, entry]);
            assert_eq!(r.citations.len(), 1, "{text}");
            let c = &r.citations[0];
            assert_eq!(c.matched_reference_ids, [2], "{text}: {:?}", c.authors);
            assert!(r.references[0].used_by.is_empty());
            assert_eq!(r.references[1].used_by, [1]);
            let (a, b) = c.span.unwrap();
            assert_eq!(&text[a..b], format!("{byline}（2020）"), "{text}");
        }
    }
}

#[test]
fn same_year_shorter_team_cannot_win_by_omitting_the_first_name() {
    let body = [
        "本文参照林远，周宁和陈禾（2020）提出的方法。",
        "本文基于林远，周宁和陈禾（2020）的框架。",
        "本文根据林远，周宁和陈禾（2020）的分类。",
        "下文沿袭林远、周宁和陈禾（2020）的做法。",
        "下文沿袭林远，周宁和陈禾（2020）的做法。",
    ];
    let prior = "林远、周宁、陈禾，2019，《上年》。";
    for refs in [
        vec![PAIR],
        vec![PAIR, prior],
        vec![prior, PAIR],
        vec![PAIR, TEAM, TEAM],
    ] {
        let r = check(&body, &refs);
        assert_eq!(r.citations.len(), body.len());
        assert!(
            r.references.iter().all(|e| e.used_by.is_empty()),
            "{refs:?}"
        );
        for c in &r.citations {
            assert_eq!(c.authors, ["林远", "周宁", "陈禾"], "{}", c.raw);
            if refs.len() == 3 {
                assert_eq!(c.status, CitationStatus::Ambiguous);
                assert_eq!(c.candidate_reference_ids, [2, 3]);
            } else if let Some(i) = refs.iter().position(|r| *r == prior) {
                assert_eq!(c.candidate_reference_ids, [i + 1]);
            }
        }
    }
}

#[test]
fn a_compound_surname_stays_with_the_team_even_when_only_the_tail_is_listed() {
    for lead in [
        "本文参照",
        "本研究根据",
        "本文基于",
        "下文沿袭",
        "估计方法依据",
    ] {
        for first in ["欧阳晓", "司马明月"] {
            let full = format!("{first}、周宁、陈禾，2020，《三人合著》。");
            let body = format!("{lead}{first}，周宁和陈禾（2020）提出的方法。");
            for refs in [vec![PAIR], vec![PAIR, &full], vec![&full, PAIR]] {
                let r = check(&[&body], &refs);
                assert_eq!(r.citations.len(), 1, "{body}");
                let c = &r.citations[0];
                assert_eq!(c.authors, [first, "周宁", "陈禾"], "{body}");
                assert_eq!(c.span.unwrap().0, lead.len());
                let pair = refs.iter().position(|s| *s == PAIR).unwrap();
                assert!(r.references[pair].used_by.is_empty());
                if refs.len() == 2 {
                    assert_eq!(c.matched_reference_ids, [2 - pair]);
                } else {
                    assert!(c.matched_reference_ids.is_empty());
                }
            }
        }
    }
}

#[test]
fn a_printed_shorter_name_cannot_split_a_compound_surname() {
    let body = [
        "下文沿袭司马明月（2019）的定义。",
        "下文沿袭马明月（2019）的定义。",
        "下文沿袭司马明月，周宁和陈禾（2020）的定义。",
        "下文沿袭马明月，周宁和陈禾（2020）的定义。",
    ];
    let r = check(
        &body,
        &[
            "马明月，2019，《独著》。",
            "马明月、周宁、陈禾，2020，《合著》。",
            PAIR,
        ],
    );
    assert_eq!(r.citations.len(), body.len());
    assert_eq!(r.references[0].used_by, [2]);
    assert_eq!(r.references[1].used_by, [4]);
    assert!(r.references[2].used_by.is_empty());
    for (c, text) in r.citations.iter().zip(body) {
        assert_eq!(c.span.unwrap().0, "下文沿袭".len(), "{text}");
    }
}

#[test]
fn shared_name_endings_and_wrong_author_order_do_not_confirm_a_reference() {
    let r = check(
        &[
            "下文沿袭林远（2020）的定义。",
            "下文沿袭张林远（2020）的定义。",
            "本文参照张林远（2020）的定义。",
            "本文根据张林远，周宁和陈禾（2020）提出的方法。",
            "本研究借用林远，陈禾和周宁（2020）的模型。",
        ],
        &[
            SOLO,
            PAIR,
            "林远、周宁、陈禾，2019，《上年》。",
            "陈禾、周宁，2020，《另文》。",
        ],
    );
    assert_eq!(r.citations.len(), 5);
    assert_eq!(r.references[0].used_by, [1]);
    assert!(r.references[1..].iter().all(|e| e.used_by.is_empty()));
    assert_eq!(r.citations[4].authors, ["林远", "陈禾", "周宁"]);
    let r = check(
        &["下文沿袭张林远（2020）的定义。"],
        &[SOLO, "张林远，2019，《初步研究》。"],
    );
    assert_eq!(r.citations[0].authors, ["张林远"]);
    assert_eq!(r.citations[0].candidate_reference_ids, [2]);
    let r = check(
        &["下文沿袭张林远（2020）的定义。"],
        &[SOLO, "张悦、张林远，2019，《初步研究》。"],
    );
    assert!(r.references[0].used_by.is_empty());
    let r = check(
        &[
            "下文沿袭张林远［2020］的定义。",
            "欧阳林远（2020）提出了这个定义。",
            "下文沿袭欧阳林远（2020）的定义。",
            "下文沿袭于林远（2020）的定义。",
            "遵循于林远（2020）的定义。",
        ],
        &[SOLO],
    );
    assert!(r.references[0].used_by.is_empty());
    assert!(r
        .missing_citations()
        .iter()
        .all(|h| h.candidate_ids.is_empty()));
    let text = "下文沿袭张林远［2020］的定义。";
    let r = check(&[text], &[SOLO, "张林远，2019，《另一篇》。"]);
    let hints = r.missing_citations();
    assert_eq!(hints.len(), 1);
    let h = &hints[0];
    assert_eq!(&text[h.span.0..h.span.1], "张林远［2020］");
    assert!(h.candidate_ids.is_empty());
}

#[test]
fn an_institution_is_not_prose_leading_up_to_a_shorter_institution() {
    let r = check(
        &[
            "北京市统计局（2020）公布了数据。",
            "下文沿袭国家统计局（2020）的做法。",
        ],
        &["统计局，2020，《统计年报》。"],
    );
    assert_eq!(r.citations.len(), 2);
    assert!(r.references[0].used_by.is_empty());
}

#[test]
fn method_and_material_before_a_comma_are_not_a_first_author() {
    let body = [
        "本文采用文献法，周宁和陈禾（2020）的研究仅作对照。",
        "本文使用文本，周宁和陈禾（2020）的分析使用了图像。",
        "本文使用方言，周宁和陈禾（2020）的分析使用了普通话。",
        "我们采用金标准，周宁和陈禾（2020）的估计仅作参考。",
        "本文根据前期研究，周宁和陈禾（2020）的研究也在其中。",
    ];
    let r = check(&body, &[TEAM, PAIR]);
    assert_eq!(r.citations.len(), body.len());
    for c in &r.citations {
        assert_eq!(c.matched_reference_ids, [2], "{}", c.raw);
        let (a, b) = c.span.unwrap();
        assert_eq!(&c.paragraph.text[a..b], "周宁和陈禾（2020）");
    }
}

#[test]
fn review_uses_the_same_span_across_runs_and_does_not_trust_a_shorter_team() {
    let body = [
        "本文参照林</w:t></w:r><w:r><w:t>远，周宁和陈禾［2020］的方法。",
        "本文根据林远，周宁和陈禾（2020，第 7 页）提出的方法。",
    ];
    for refs in [vec![PAIR, TEAM], vec![PAIR]] {
        let r = check(&body, &refs);
        assert!(r.citations.is_empty());
        let hints = r.missing_citations();
        assert_eq!(hints.len(), 2);
        for (p, h) in r.body.iter().zip(&hints) {
            assert!(p.text[h.span.0..h.span.1].starts_with("林远，周宁和陈禾"));
            assert_eq!(
                h.candidate_ids,
                if refs.len() == 2 { vec![2] } else { vec![] }
            );
        }
    }
}
