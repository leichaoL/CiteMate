use super::check::{diagnostic, has_han, same_position};
use super::{csl_catalog, Plan, Rules, StyleEntry};
use crate::{AuditKind, AuditRow, Citation, CitationStyle, ReferenceEntry};
use std::collections::HashMap;

use super::bibliography::{evaluate, Evidence};
use crate::BibliographicRecord as Record;

#[derive(Debug, Clone, Default)]
struct Assessment {
    dimensions: [Evidence; 5],
    example: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CslRanking {
    pub total: usize,
    pub samples_only: bool,
    scores: Vec<Option<Assessment>>,
    bibliography: Vec<Assessment>,
    chinese: bool,
    available_weight: usize,
}

const WEIGHTS: [usize; 5] = [40, 25, 15, 10, 10];
const NAMES: [&str; 5] = ["文末", "正文", "作者", "编号排序", "标点"];
impl CslRanking {
    pub fn score(&self, s: &StyleEntry) -> Option<usize> {
        Some(self.scores[s.profile?].as_ref()?.dimensions[1].passed)
    }
    pub fn example(&self, s: &StyleEntry) -> Option<&str> {
        self.scores[s.profile?]
            .as_ref()?
            .example
            .as_deref()
            .or_else(|| self.bibliography.get(s.bib?)?.example.as_deref())
    }
    fn dimensions(&self, s: &StyleEntry) -> Option<[Evidence; 5]> {
        let mut d = self.scores[s.profile?].as_ref()?.dimensions;
        if let Some(index) = s.bib.filter(|_| !self.bibliography.is_empty()) {
            for (target, extra) in d.iter_mut().zip(self.bibliography[index].dimensions) {
                target.passed += extra.passed;
                target.checked += extra.checked;
            }
        }
        Some(d)
    }
    fn order(&self, s: &StyleEntry) -> Option<(usize, usize, usize)> {
        let dimensions = self.dimensions(s)?;
        let (mut points, mut weight, mut count) = (0, 0, 0);
        for (dim, (e, w)) in dimensions.iter().zip(WEIGHTS).enumerate() {
            let denominator = if dim == 1 { self.total } else { e.checked };
            if let Some(p) = (10000 * w * e.passed).checked_div(denominator) {
                points += p;
                weight += w;
                count += e.checked;
            }
        }
        if weight == 0 {
            return None;
        }
        Some((points, weight, count))
    }
    pub fn percent(&self, s: &StyleEntry) -> Option<f64> {
        Some(self.order(s)?.0 as f64 / (100. * self.available_weight as f64))
    }
    pub fn details(&self, s: &StyleEntry) -> String {
        let Some(d) = self.dimensions(s) else {
            return String::new();
        };
        NAMES
            .iter()
            .zip(d)
            .map(|(label, e)| {
                if e.checked == 0 {
                    format!("{label} —")
                } else {
                    format!("{label} {}/{}", e.passed, e.checked)
                }
            })
            .collect::<Vec<_>>()
            .join(" · ")
    }
    pub fn sort(&self, entries: &mut Vec<&StyleEntry>) {
        entries.retain(|s| self.score(s).is_some());
        entries
            .sort_by_cached_key(|s| (std::cmp::Reverse(self.order(s)), priority(s, self.chinese)));
    }
}

fn priority(e: &StyleEntry, chinese: bool) -> (u8, bool) {
    let rank = match e.key.as_str() {
        "zh:金融研究" if chinese => 0,
        "zh:经济研究" if chinese => 1,
        "zh:管理世界" if chinese => 2,
        "zh:会计研究" | "zh:中国工业经济" | "zh:经济学（季刊）" | "zh:财经研究" | "zh:世界经济"
            if chinese =>
        {
            3
        }
        "intl:apa" | "intl:ieee" | "intl:science" | "intl:nature" if !chinese => 0,
        "intl:china-national-standard-gb-t-7714-2015-author-date"
        | "intl:china-national-standard-gb-t-7714-2015-numeric" => 4,
        "intl:journal-of-finance" | "intl:the-quarterly-journal-of-economics" if !chinese => 5,
        _ if e.is_chinese() == chinese => 6,
        _ => 7,
    };
    (rank, e.parent.is_some())
}

impl Plan {
    pub(crate) fn review(
        &self,
        citations: &mut [Citation],
        samples: &[Citation],
        records: &[Record],
        refs: &HashMap<usize, &ReferenceEntry>,
        rows: &mut Vec<AuditRow>,
        style: CitationStyle,
    ) -> Option<CslRanking> {
        match self {
            Self::Off => {}
            Self::Check(rules) => rules.check(citations, refs, rows),
            Self::Recommend => {
                let (evidence, family) = if samples.is_empty() {
                    (&*citations, style)
                } else {
                    (samples, CitationStyle::Numeric)
                };
                let (row, rank) = recommend(evidence, refs, records, family, !samples.is_empty());
                rows.push(row);
                return rank;
            }
        }
        None
    }
}

fn recommend(
    citations: &[Citation],
    refs: &HashMap<usize, &ReferenceEntry>,
    records: &[Record],
    style: CitationStyle,
    samples_only: bool,
) -> (AuditRow, Option<CslRanking>) {
    let groups: Vec<_> = citations
        .chunk_by(same_position)
        .filter(|g| g[0].span.is_some())
        .collect();
    let total = groups.len();
    let mut row = diagnostic(AuditKind::CslRecommendation, style, String::new());
    if total == 0 {
        row.message = "未识别到可比较的引文。可手动指定数字引文形式后重试。".into();
        return (row, None);
    }
    if style == CitationStyle::Auto {
        row.message = "两种引文制式的证据相当，请先确认引文格式。".into();
        return (row, None);
    }
    let chinese = if style == CitationStyle::Numeric {
        refs.values().filter(|r| has_han(&r.text)).count() * 2 >= refs.len()
    } else {
        groups
            .iter()
            .filter(|g| g[0].authors.first().is_some_and(|n| has_han(n)))
            .count()
            * 2
            >= total
    };
    let catalog = csl_catalog();
    let scores: Vec<Option<Assessment>> = catalog
        .data
        .profiles
        .iter()
        .map(|profile| {
            if profile.numeric != (style == CitationStyle::Numeric) {
                return None;
            }
            let rules = Rules::new(String::new(), profile.clone());
            let mut result = Assessment::default();
            for group in &groups {
                let c = &group[0];
                let syntax = rules.syntax(c.authors.first().is_some_and(|a| has_han(a)));
                let diff = rules.differences(group, refs);
                let (issues, author) = (diff.reasons, diff.author);
                let supported = profile.numeric
                    || syntax.author_delimiter.is_some()
                    || syntax.year_in_parens
                    || c.raw.ends_with([')', '）'])
                    || !issues.is_empty()
                    || author.checked > 0;
                if !supported {
                    continue;
                }
                result.dimensions[1].checked += 1;
                result.dimensions[1].passed += usize::from(issues.is_empty());
                result.dimensions[2].passed += author.passed;
                result.dimensions[2].checked += author.checked;
                if let Some(reason) = issues.first() {
                    result.example.get_or_insert_with(|| {
                        format!("{}「{}」{}", c.paragraph.location, c.raw, reason)
                    });
                }
            }
            (result.dimensions[1].checked > 0).then_some(result)
        })
        .collect();
    let use_bibliography = records
        .iter()
        .filter(|r| r.title.is_some() && r.container.is_some())
        .take(2)
        .count()
        >= 2;
    let bibliography = if use_bibliography {
        let mut active = vec![false; catalog.data.bibliographies.len()];
        for entry in catalog.entries() {
            if let (Some(profile), Some(bib)) = (entry.profile, entry.bib) {
                active[bib] |= scores[profile].is_some();
            }
        }
        catalog
            .data
            .bibliographies
            .iter()
            .enumerate()
            .map(|(index, bib)| {
                let mut combined = Assessment::default();
                if !active[index] {
                    return combined;
                }
                let mut prev = None;
                for rec in records {
                    let ev = evaluate(bib, rec, prev, combined.example.is_none());
                    prev = Some(rec);
                    for (i, extra) in ev.dimensions.into_iter().enumerate() {
                        combined.dimensions[i].passed += extra.passed;
                        combined.dimensions[i].checked += extra.checked;
                    }
                    if let Some(issue) = ev.issues.first() {
                        combined
                            .example
                            .get_or_insert_with(|| format!("文末第 {} 条，{issue}", rec.id));
                    }
                }
                combined
            })
            .collect()
    } else {
        Vec::new()
    };
    let available_weight = WEIGHTS
        .iter()
        .enumerate()
        .filter(|(i, _)| {
            scores
                .iter()
                .flatten()
                .chain(bibliography.iter())
                .any(|a| a.dimensions[*i].checked > 0)
        })
        .map(|(_, w)| *w)
        .sum();
    let rank = CslRanking {
        available_weight,
        total,
        samples_only,
        scores,
        bibliography,
        chinese,
    };
    let mut entries: Vec<_> = catalog.entries().iter().collect();
    rank.sort(&mut entries);
    let Some(first) = entries.first() else {
        row.message = "没有可比较的规则。".into();
        return (row, None);
    };
    let best = rank.order(first);
    let top = entries.iter().take_while(|s| rank.order(s) == best).count();
    row.message = if rank.percent(first) == Some(0.) {
        format!("比较 {total} 处引文，证据不足，未找到相符的样式。")
    } else {
        let titles = entries
            .iter()
            .take(top.min(3))
            .map(|s| s.display_name())
            .collect::<Vec<_>>()
            .join("、");
        let lead = if top > 1 {
            format!("共 {top} 种并列")
        } else {
            "最相近".into()
        };
        let coverage = if !use_bibliography {
            "文末证据少，仅按正文。"
        } else {
            ""
        };
        let body = rank.dimensions(first).unwrap()[1];
        format!(
            "{titles}，{lead}，推荐分 {:.1}%，正文 {}/{} 处。{coverage}",
            rank.percent(first).unwrap(),
            body.passed,
            total
        )
    };
    if samples_only {
        row.message.push_str("仅作推荐，选择样式后可核对编号。");
    }
    let mut seen = std::collections::HashSet::new();
    row.candidates = entries
        .iter()
        .filter(|s| seen.insert((s.profile, s.bib)))
        .take(6)
        .map(|s| {
            let mut line = format!(
                "{} {:.1}% {}",
                s.display_name(),
                rank.percent(s).unwrap(),
                rank.details(s)
            );
            if let Some(example) = rank.example(s) {
                line.push_str("，例 ");
                line.push_str(example);
            }
            line
        })
        .collect::<Vec<_>>()
        .join(" | ");
    (row, Some(rank))
}
