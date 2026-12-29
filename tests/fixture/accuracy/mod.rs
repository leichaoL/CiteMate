//! 按虚构文稿、原文范围和文末段落比较独立标注。只用正文段落，不混入真实稿。
use super::{check_fixture, mini_docx, paragraph, CheckOptions, CheckResult};
use citemate::{AuditKind, CitationStatus, LookupSource};
use std::{collections::BTreeMap, fmt::Debug};

mod corpus;
mod publisher;

#[derive(Clone, Copy)]
enum Relation {
    Exact(usize),
    Review(&'static [usize]),
    Absent,
    Reader(usize),
    Both(usize),
}

struct Paper {
    name: &'static str,
    body: &'static [&'static str],
    entries: &'static [(&'static str, &'static str)],
    after: &'static [&'static str],
    citations: &'static [(usize, &'static str, &'static str, Relation)],
}

type Span = (usize, usize, usize);
type Mention = (Span, String);

#[derive(Default)]
struct Observations {
    citations: Vec<Mention>,
    entries: Vec<(Vec<String>, String)>,
    starts: Vec<String>,
    boundary_hints: Vec<String>,
    links: Vec<(Mention, String)>,
    absent: Vec<Mention>,
    candidates: Vec<(Mention, String)>,
    report: Vec<(String, String, Vec<String>)>,
    reader: Vec<(Span, Vec<String>)>,
}

fn key(number: Option<i32>, authors: &[String], year: Option<&str>) -> String {
    match number {
        Some(n) => format!("#{n}"),
        None => format!("{}:{}", authors.join("+"), year.unwrap_or_default()),
    }
}

impl Paper {
    fn expected(&self) -> Observations {
        let mut obs = Observations::default();
        let mut next = self.body.len() + 2;
        for &(text, key) in self.entries {
            let start = next;
            next += text.lines().count();
            let ids = (start..next).map(|n| format!("段落 {n}")).collect();
            obs.entries.push((ids, key.to_owned()));
        }
        let target = |i: usize| obs.entries[i - 1].0[0].clone();
        for &(block, text, key, relation) in self.citations {
            let mut offsets = self.body[block - 1].match_indices(text);
            let (start, _) = offsets.next().expect("标注必须属于原段");
            assert!(offsets.next().is_none(), "标注需能唯一定位同段原文");
            let span = (block, start, start + text.len());
            let item = (span, key.to_owned());
            assert!(
                !obs.citations.contains(&item),
                "合并引文按不同编号或年份展开"
            );
            obs.citations.push(item.clone());
            match relation {
                Relation::Exact(id) => obs.links.push((item, target(id))),
                Relation::Absent => obs.absent.push(item),
                Relation::Review(ids) => {
                    for &id in ids {
                        obs.candidates.push((item.clone(), target(id)));
                    }
                }
                Relation::Reader(id) | Relation::Both(id) => {
                    obs.reader.push((span, vec![target(id)]));
                    if matches!(relation, Relation::Both(_)) {
                        obs.report.push((
                            format!("段落 {block}"),
                            text.to_owned(),
                            vec![target(id)],
                        ));
                    }
                }
            }
        }
        obs
    }

    fn check(&self) -> CheckResult {
        let body = self
            .body
            .iter()
            .copied()
            .chain(["参考文献"])
            .chain(self.entries.iter().flat_map(|(text, _)| text.lines()))
            .chain(self.after.iter().copied())
            .map(paragraph)
            .collect::<String>();
        check_fixture(&mini_docx(&body), &CheckOptions::default()).0
    }
}

fn observed(result: &CheckResult) -> Observations {
    let mut obs = Observations::default();
    let target = |id: &usize| result.references[*id - 1].paragraph_ids[0].clone();
    for r in &result.references {
        let expected: Vec<_> = result
            .citations
            .iter()
            .filter(|c| c.matched_reference_ids.contains(&r.entry_id))
            .map(|c| c.citation_id)
            .collect();
        let mut used = r.used_by.clone();
        used.sort_unstable();
        assert_eq!(used, expected, "文献 {} 的反向引用", r.entry_id);
        obs.entries.push((
            r.paragraph_ids.clone(),
            key(r.number, &r.authors, r.year.as_deref()),
        ));
    }
    for c in &result.citations {
        assert_eq!(c.paragraph.story, "正文");
        let (start, end) = c.span.unwrap();
        let item = (
            (c.paragraph.block_index, start, end),
            key(c.number, &c.authors, c.year.as_deref()),
        );
        obs.citations.push(item.clone());
        if c.status == CitationStatus::Matched {
            assert_eq!(c.matched_reference_ids.len(), 1);
            obs.links
                .push((item.clone(), target(&c.matched_reference_ids[0])));
        } else {
            assert!(c.matched_reference_ids.is_empty());
        }
        if c.status == CitationStatus::Missing && c.candidate_reference_ids.is_empty() {
            obs.absent.push(item.clone());
        }
        for id in &c.candidate_reference_ids {
            assert!(!c.matched_reference_ids.contains(id));
            obs.candidates.push((item.clone(), target(id)));
        }
    }
    for row in result
        .rows
        .iter()
        .filter(|r| r.engine_kind() == Some(AuditKind::PossibleMiss))
    {
        if !result
            .body
            .iter()
            .any(|p| p.paragraph_id == row.paragraph_id)
        {
            obs.boundary_hints.push(row.paragraph_id.clone());
            continue;
        }
        let ids = row
            .lookup_sources
            .iter()
            .map(|s| match s {
                LookupSource::Reference(id) => target(id),
                LookupSource::Field { .. } => unreachable!("虚构稿没有域"),
            })
            .collect();
        obs.report
            .push((row.paragraph_id.clone(), row.raw_text.clone(), ids));
    }
    for h in result.missing_citations() {
        obs.reader.push((
            (h.block_index, h.span.0, h.span.1),
            h.candidate_ids.iter().map(target).collect(),
        ));
    }
    obs
}

#[derive(Default)]
struct Counts {
    hits: usize,
    found: usize,
    expected: usize,
}

impl Counts {
    fn compare<T: PartialEq + Debug>(
        &mut self,
        name: &str,
        expected: &[T],
        mut actual: Vec<T>,
    ) -> Vec<String> {
        self.expected += expected.len();
        self.found += actual.len();
        let mut diff = Vec::new();
        for item in expected {
            if let Some(i) = actual.iter().position(|x| x == item) {
                self.hits += 1;
                actual.remove(i);
            } else {
                diff.push(format!("{name} - {item:?}"));
            }
        }
        diff.extend(actual.into_iter().map(|item| format!("{name} + {item:?}")));
        diff
    }
}

fn evaluate(papers: &[Paper]) -> Vec<(&'static str, usize, usize, usize)> {
    let mut scores = BTreeMap::<_, Counts>::new();
    let mut differences = Vec::new();
    for paper in papers {
        let mut expected = paper.expected();
        let mut got = observed(&paper.check());
        for cases in [&mut expected, &mut got] {
            cases.starts = cases
                .entries
                .iter()
                .map(|(ids, _)| ids[0].clone())
                .collect();
        }
        // 报告中指向被并入前条的独立条目，按未找到的起始段落单独计分。
        expected.boundary_hints = expected
            .starts
            .iter()
            .filter(|p| !got.starts.contains(p))
            .cloned()
            .collect();
        macro_rules! compare {
            ($($field:ident),+) => {$(
                let name = stringify!($field);
                let diff = scores.entry(name).or_default().compare(name, &expected.$field, got.$field);
                differences.extend(diff.into_iter().map(|d| format!("{} {d}",paper.name)));
            )+};
        }
        compare!(
            citations,
            entries,
            starts,
            boundary_hints,
            links,
            absent,
            candidates,
            report,
            reader
        );
    }
    println!("项目 命中 实测 标注");
    for (metric, score) in &scores {
        println!("{metric} {} {} {}", score.hits, score.found, score.expected);
    }
    println!("{}", differences.join("\n"));
    scores
        .into_iter()
        .map(|(metric, s)| (metric, s.hits, s.found, s.expected))
        .collect()
}

#[test]
fn development() {
    assert_eq!(
        evaluate(corpus::DEVELOPMENT),
        [
            ("absent", 3, 3, 3),
            ("boundary_hints", 0, 0, 0),
            ("candidates", 8, 8, 8),
            ("citations", 29, 29, 38),
            ("entries", 30, 30, 30),
            ("links", 20, 20, 20),
            ("reader", 9, 9, 9),
            ("report", 1, 1, 1),
            ("starts", 30, 30, 30),
        ]
    );
}

#[test]
#[ignore = "留出稿只在固定旧版和独立验收时运行"]
fn holdout() {
    assert_eq!(
        evaluate(corpus::HOLDOUT),
        [
            ("absent", 2, 2, 2),
            ("boundary_hints", 0, 0, 0),
            ("candidates", 2, 2, 2),
            ("citations", 16, 16, 21),
            ("entries", 17, 17, 17),
            ("links", 12, 12, 12),
            ("reader", 5, 5, 5),
            ("report", 1, 1, 1),
            ("starts", 17, 17, 17),
        ]
    );
}
