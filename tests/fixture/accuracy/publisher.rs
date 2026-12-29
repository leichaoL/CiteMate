//! 把出版方目标与待核查的纯文本分开。对齐只看原段中的年份位置，不看预测文献。
use super::{check_fixture, mini_docx, paragraph, CheckOptions};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

#[derive(Deserialize)]
struct Paper {
    doi: String,
    body: Vec<String>,
    references: Vec<String>,
    // 段号、段内年份的 UTF-8 起点、文末原始序号。
    targets: Vec<(usize, usize, usize)>,
}

#[derive(Default, Debug, PartialEq)]
struct Score {
    found: usize,
    correct: usize,
    wrong: usize,
    unmapped: usize,
    candidate: usize,
    other: usize,
    hint: usize,
    missed: usize,
    extra: usize,
    extra_strict: usize,
    reverse_diff: usize,
}

fn render(text: &str) -> String {
    paragraph(
        &text
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;"),
    )
}

fn evaluate(p: &Paper) -> Score {
    let xml = p
        .body
        .iter()
        .map(|s| render(s))
        .chain([paragraph("References")])
        .chain(p.references.iter().map(|s| render(s)))
        .collect::<String>();
    let (r, _) = check_fixture(&mini_docx(&xml), &CheckOptions::default());
    let original: HashMap<_, _> = (1..=p.references.len())
        .map(|n| (format!("段落 {}", p.body.len() + 1 + n), n))
        .collect();
    let mut expected = vec![0; p.references.len() + 1];
    let mut observed = vec![0; expected.len()];
    let mut target = HashMap::new();
    for entry in &r.references {
        let mut ids: Vec<_> = r
            .citations
            .iter()
            .filter(|c| c.matched_reference_ids.contains(&entry.entry_id))
            .map(|c| c.citation_id)
            .collect();
        let mut used = entry.used_by.clone();
        ids.sort_unstable();
        used.sort_unstable();
        assert_eq!(ids, used);
        // 合并了多个原段落的条目无法唯一还原，不给正确分。
        if let [key] = &entry.paragraph_ids[..] {
            if let Some(&n) = original.get(key) {
                target.insert(entry.entry_id, n);
                observed[n] += used.len();
            }
        }
    }
    let hints = r.missing_citations();
    let mut left: Vec<_> = r.citations.iter().collect();
    let mut score = Score::default();
    for &(block, pos, n) in &p.targets {
        expected[n] += 1;
        let year = &p.body[block - 1][pos..pos + 4];
        let covers = |(a, b): (usize, usize)| a <= pos && pos + 4 <= b;
        let has = |ids: &[usize]| ids.iter().any(|id| target.get(id) == Some(&n));
        let hit = left.iter().position(|c| {
            c.paragraph.block_index == block
                && covers(c.span.unwrap())
                && c.year.as_ref().is_some_and(|y| y.starts_with(year))
        });
        let Some(i) = hit else {
            let hinted = hints
                .iter()
                .any(|h| h.block_index == block && covers(h.span) && has(&h.candidate_ids));
            if hinted {
                score.hint += 1;
            } else {
                score.missed += 1;
            }
            println!("UNDETECTED {} {block} {pos} {n} hinted={hinted}", p.doi);
            continue;
        };
        let c = left.remove(i);
        assert_eq!(c.paragraph.text, p.body[block - 1]);
        score.found += 1;
        if !c.matched_reference_ids.is_empty() {
            if has(&c.matched_reference_ids) {
                score.correct += 1;
                continue;
            }
            let id = c.matched_reference_ids[0];
            if let Some(actual) = target.get(&id) {
                score.wrong += 1;
                println!("DISAGREE {} {block} {pos} {n} found={actual}", p.doi);
            } else {
                score.unmapped += 1;
                println!(
                    "BOUNDARY {} {block} {pos} {n} {:?}",
                    p.doi,
                    r.references[id - 1].paragraph_ids
                );
            }
        } else if has(&c.candidate_reference_ids) {
            score.candidate += 1;
        } else {
            score.other += 1;
        }
        println!(
            "REVIEW {} {block} {pos} {n} {:?} {:?} {:?}",
            p.doi, c.status, c.matched_reference_ids, c.candidate_reference_ids
        );
    }
    for c in left {
        score.extra += 1;
        score.extra_strict += usize::from(!c.matched_reference_ids.is_empty());
        println!(
            "EXTRA {} {} {:?} {:?}",
            p.doi, c.paragraph.block_index, c.span, c.matched_reference_ids
        );
    }
    score.reverse_diff = expected
        .iter()
        .zip(&observed)
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(score.found + score.hint + score.missed, p.targets.len());
    assert_eq!(
        score.found,
        score.correct + score.wrong + score.unmapped + score.candidate + score.other
    );
    score
}

#[test]
fn repeated_text_is_scored_one_occurrence_at_a_time() {
    let paper = Paper {
        doi: "test".into(),
        body: vec!["Lee (2019). Lee (2019).".into()],
        references: vec![
            "Lee, L. (2019). One.".into(),
            "Bell, S. (2019). Two.".into(),
        ],
        targets: vec![(1, 5, 1), (1, 17, 2)],
    };
    let s = evaluate(&paper);
    assert_eq!((s.correct, s.wrong, s.reverse_diff, s.extra), (1, 1, 2, 0));
}

#[test]
#[ignore = "用 scripts/prepare-elife.py 固定出版方目标后运行"]
fn elife() {
    let raw = std::fs::read(std::env::var_os("CITMATE_ELIFE").unwrap()).unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(&raw)),
        "82f07941ac0460412da471427c1991ef1fcf5f9c03f1c56837c528264a491857"
    );
    let papers: Vec<Paper> = serde_json::from_slice(&raw).unwrap();
    assert_eq!(papers.len(), 100);
    let mut sum = Score::default();
    for p in papers {
        let s = evaluate(&p);
        println!(
            "PAPER {} {} {} {s:?}",
            p.doi,
            p.targets.len(),
            p.references.len()
        );
        sum.found += s.found;
        sum.correct += s.correct;
        sum.wrong += s.wrong;
        sum.unmapped += s.unmapped;
        sum.other += s.other;
        sum.candidate += s.candidate;
        sum.hint += s.hint;
        sum.missed += s.missed;
        sum.extra += s.extra;
        sum.extra_strict += s.extra_strict;
        sum.reverse_diff += s.reverse_diff;
    }
    println!("TOTAL {sum:?}");
    assert_eq!(sum.found + sum.hint + sum.missed, 9224);
    // 这是回归对照。出现变化时先核对逐篇明细，单列出版方链接与文字冲突。
    assert_eq!(
        sum,
        Score {
            found: 9035,
            correct: 8824,
            wrong: 2,
            unmapped: 13,
            candidate: 108,
            other: 88,
            hint: 180,
            missed: 9,
            extra: 61,
            extra_strict: 2,
            reverse_diff: 279,
        }
    );
}
