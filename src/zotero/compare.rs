use super::{Evidence, Fields, Row, Status, Work};
use crate::parse::{base_year, doi, reference_initials};
use crate::{BibliographicRecord, ReferenceEntry, ReferenceKind};
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

pub(super) fn key(s: &str) -> String {
    s.nfkd()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
fn journal(s: &str) -> String {
    let lower = s.to_lowercase();
    key(&lower.trim_start_matches("the ").replace(" & ", " and "))
}

fn pages(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '—' | '–' | '~' | '～' | '至' | '－' => '-',
            '，' | '、' | '+' => ',',
            _ => c,
        })
        .collect()
}

fn differences(
    original: &Fields,
    w: &Work,
    b: &BibliographicRecord,
    r: &ReferenceEntry,
) -> Vec<&'static str> {
    let other = &w.fields;
    let mut out = Vec::new();
    if !b.authors.is_empty() && !w.authors.is_empty() {
        let truncated = r.authors_more && w.authors.starts_with(&b.authors);
        let initials = reference_initials(r).is_some_and(|given| {
            given
                .iter()
                .zip(&w.initials)
                .any(|(a, b)| !a.starts_with(b) && !b.starts_with(a))
        });
        if (!truncated && b.authors != w.authors) || initials {
            out.push("作者")
        }
    }
    for ((label, x), (_, y)) in original.rows().into_iter().zip(other.rows()).skip(1) {
        if x.is_empty() || y.is_empty() {
            continue;
        }
        let same = match label {
            "年份" => base_year(x) == y,
            "刊名 / 出版社" => journal(x) == journal(y),
            "页码 / 文章号" => {
                pages(x) == pages(y)
                    || (pages(y).starts_with(&format!("{},", pages(x)))
                        && pages(&b.raw).contains(&pages(y)))
            }
            "DOI" => x.eq_ignore_ascii_case(y),
            "卷" | "期" => x.trim_start_matches('0') == y.trim_start_matches('0'),
            _ => key(x) == key(y),
        };
        if !same {
            out.push(label)
        }
    }
    out
}

// 题名边界偶尔落在内嵌书名号或刊名内。只有完整题名紧接独立刊名时才补足证据。
fn title_matches(title: &str, raw: &str, w: &Work) -> bool {
    if w.title.is_empty() {
        return false;
    }
    if title == w.title {
        return true;
    }
    if title.is_empty() || !(w.title.starts_with(title) || title.starts_with(&w.title)) {
        return false;
    }
    let name = key(&w.fields.journal);
    !name.is_empty()
        && (w.title.starts_with(title) || title == format!("{}{name}", w.title))
        && raw.contains(&format!("{}{name}", w.title))
}

fn similar(a: &str, b: &str) -> bool {
    let (x, y) = (a.chars().count(), b.chars().count());
    if x.min(y) < 8 || x.abs_diff(y) * 5 > x.max(y) || x.max(y) > 600 {
        return false;
    }
    similar::TextDiff::from_chars(a, b).ratio() >= 0.90
}

fn publication_conflict(b: &BibliographicRecord, w: &Work) -> bool {
    match b.kind {
        ReferenceKind::Journal => w.kind != "journalArticle",
        ReferenceKind::Book => w.kind != "book",
        ReferenceKind::Thesis => w.kind != "thesis",
        ReferenceKind::Report => w.kind != "report",
        _ => false,
    }
}

// 多段页码有时被拆成新的卷页。只在原文明确写出「卷(期):页段,续页」时重取。
fn manuscript_fields(b: &BibliographicRecord) -> Fields {
    static CONTINUED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?P<v>\d+)\s*[(（](?P<i>\d+)[)）]\s*[:：]\s*(?P<p>\d+\s*[-–—]\s*\d+(?:\s*[,，+、]\s*\d+(?:\s*[-–—]\s*\d+)?)+)"
    ).unwrap()
    });
    let mut f = Fields::original(b);
    if let Some(m) = CONTINUED.captures(&b.raw) {
        f.volume = m["v"].into();
        f.issue = m["i"].into();
        f.pages = m["p"].into();
        if let Some((journal, _)) = f
            .journal
            .split_once(&f.year)
            .filter(|_| !f.year.is_empty() && f.journal.contains(&m["v"]))
        {
            f.journal = journal.trim_end_matches([' ', ',', '，']).to_string();
        }
    }
    f
}

pub(super) fn reference(b: &BibliographicRecord, r: &ReferenceEntry, works: &[Work]) -> Row {
    let fields = manuscript_fields(b);
    let title = key(&fields.title);
    let raw = key(&b.raw);
    let year = base_year(&fields.year);
    let unclear_doi = fields.doi.is_empty() && doi::start(&b.raw).is_some();
    let mut hits = Vec::new();
    for w in works {
        let z = &w.fields;
        let both = !fields.doi.is_empty() && !z.doi.is_empty();
        let same_doi = both && fields.doi.eq_ignore_ascii_case(&z.doi);
        let author = b
            .authors
            .first()
            .is_some_and(|a| !a.is_empty() && Some(a) == w.authors.first());
        let same_year = !year.is_empty() && z.year == year;
        let exact = title_matches(&title, &raw, w);
        if !(same_doi || exact || author && same_year && similar(&title, &w.title)) {
            continue;
        }
        let conflict = publication_conflict(b, w);
        let (status, reason) = if same_doi {
            if conflict
                || (!exact && !title.is_empty() && !w.title.is_empty())
                || (!author && !b.authors.is_empty() && !w.authors.is_empty())
            {
                (
                    Status::Candidate,
                    "DOI 相同，题名、署名或文献类型有冲突，请核对版本",
                )
            } else {
                (Status::Doi, "DOI 相同")
            }
        } else if w.kind == "preprint" {
            (Status::Candidate, "库内为预印本，请核对正式出版版本与 DOI")
        } else if both || conflict {
            (
                Status::Candidate,
                "DOI 或文献类型不同，请区分预印本、报告和出版版本",
            )
        } else if !exact {
            (Status::Candidate, "题名近似，首位作者和年份相同")
        } else if !author || !same_year {
            (Status::Candidate, "同题，但作者或年份未能核实，请核对版本")
        } else if unclear_doi {
            (Status::Candidate, "原文 DOI 不明确，请先核对编号")
        } else {
            (Status::Title, "完整题名、首位作者和年份相同")
        };
        hits.push((status, reason, w));
    }
    // 有精确 DOI 时只看相同编号的记录。否则优先同题同作者年份的出版版本。
    let same_doi = hits
        .iter()
        .any(|(_, _, w)| !fields.doi.is_empty() && fields.doi.eq_ignore_ascii_case(&w.fields.doi));
    if same_doi {
        hits.retain(|(_, _, w)| fields.doi.eq_ignore_ascii_case(&w.fields.doi));
    } else if hits.iter().any(|h| h.0 == Status::Title) {
        hits.retain(|h| h.0 == Status::Title);
    }
    let mut note = String::new();
    let status = match hits.as_slice() {
        [] => Status::NotFound,
        [(s, _, _)] => *s,
        _ => {
            note.push_str("库内有多条可能记录，请核对版本。");
            Status::Candidate
        }
    };
    let evidence: Vec<_> = hits
        .into_iter()
        .map(|(_, reason, w)| {
            let mut differences = differences(&fields, w, b, r);
            let title_fixed = key(&fields.title) != w.title && title_matches(&title, &raw, w);
            if title_fixed {
                differences.retain(|&s| s != "题名");
            }
            let reason = if title_fixed {
                format!("{reason}。原文题名和刊名连在一起，请核对提取边界")
            } else {
                reason.into()
            };
            Evidence {
                item_key: w.item_key.clone(),
                reference_id: Some(b.id),
                reason,
                fields: w.fields.clone(),
                differences,
            }
        })
        .collect();
    let mut doi_available = false;
    if status.identified() {
        let other = &evidence[0].fields;
        doi_available = fields.doi.is_empty() && !unclear_doi && doi::field(&other.doi).is_some();
        if doi_available && other.doi.to_ascii_lowercase().starts_with("10.2139/ssrn.") {
            note.push_str("库内 DOI 属于 SSRN，请确认所引版本。");
        }
        static VOL: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)\bvol(?:ume)?\.?\s*\d+").unwrap());
        if VOL.find_iter(&b.raw).nth(1).is_some() {
            note.push_str("原文含多组卷号，请核对末尾卷页是否属于其他条目。");
        } else if fields.pages.is_empty()
            && !other.pages.is_empty()
            && (!fields.volume.is_empty()
                || (!other.volume.is_empty() && other.pages.chars().all(|c| c.is_ascii_digit())))
        {
            note.push_str("未提取到页码或文章号，请对照原文和库内卷页。");
        }
    }
    Row {
        id: b.id,
        location: r.location.clone(),
        original: b.raw.clone(),
        fields,
        status,
        evidence,
        note,
        doi_available,
    }
}
