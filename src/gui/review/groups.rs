//! 每个待核对行仅进入一个组。只有单一候选且该候选未引用才把两端放在一起。
use super::*;
use citemate::FormatRule;

#[derive(Debug)]
pub(super) struct Group {
    pub(super) format: bool,
    pub(super) members: Vec<usize>,
}

impl Group {
    // 筛选只决定显示哪一条，复核进度始终按整组计算。
    pub(super) fn reviewed(&self, issues: &[Issue]) -> usize {
        self.members.iter().filter(|&&i| issues[i].checked).count()
    }
}

pub(super) fn collect(result: &CheckResult) -> Vec<Group> {
    let rows: Vec<_> = result.rows.iter().filter(|r| r.needs_review()).collect();
    let uncited: std::collections::HashSet<_> = rows
        .iter()
        .filter(|r| r.kind() == Some(AuditKind::Reference(ReferenceStatus::Uncited)))
        .filter_map(|r| r.single_reference_id())
        .collect();
    let mut groups: Vec<Group> = Vec::new();
    let mut rules = HashMap::new();
    let mut joined = HashMap::new();
    for (i, row) in rows.iter().enumerate() {
        let kind = row.kind();
        let key = if kind == Some(AuditKind::Reference(ReferenceStatus::Uncited)) {
            row.single_reference_id()
        } else {
            row.citation_id.and_then(|id| {
                match result.citations[id - 1].candidate_reference_ids.as_slice() {
                    [only] if uncited.contains(only) => Some(*only),
                    _ => None,
                }
            })
        };
        let format = kind.is_some_and(AuditKind::is_format);
        let index = if format {
            // 需要重排编号本身是一项差异，具体编号只属于当前位置。
            let (fixed, renumber) = match row.format_rules().split_last() {
                Some((FormatRule::NumberSequence(_), fixed)) => (fixed, true),
                _ => (row.format_rules(), false),
            };
            *rules.entry((kind, fixed, renumber)).or_insert(groups.len())
        } else if let Some(key) = key {
            *joined.entry(key).or_insert(groups.len())
        } else {
            groups.len()
        };
        if index == groups.len() {
            groups.push(Group {
                format,
                members: vec![],
            })
        }
        groups[index].members.push(i);
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finance_format_groups_keep_every_occurrence() {
        let path = crate::gui::test_frame::journal_example().into_os_string();
        let options = CheckOptions {
            csl: CslMode::parse("金融研究").unwrap(),
            ..Default::default()
        };
        let r = citemate::check_document(Path::new(&path), &options).unwrap();
        let groups = collect(&r);
        assert_eq!(groups.len(), 8);
        let mut sizes: Vec<_> = groups
            .iter()
            .filter(|g| g.format)
            .map(|g| g.members.len())
            .collect();
        sizes.sort();
        assert_eq!(sizes, [1, 1, 13, 34]);
        let mut ids: Vec<_> = groups.into_iter().flat_map(|g| g.members).collect();
        ids.sort();
        assert_eq!(ids, (0..57).collect::<Vec<_>>());
    }
    #[test]
    fn chinese_paper_joins_shared_candidates_once_and_leaves_ambiguous_rows_alone() {
        let path = crate::gui::test_frame::journal_example().into_os_string();
        let mut r = citemate::check_document(Path::new(&path), &CheckOptions::default()).unwrap();
        let groups = collect(&r);
        let mut sizes: Vec<_> = groups.iter().map(|g| g.members.len()).collect();
        sizes.sort();
        assert_eq!(sizes, [1, 2, 2, 3]);
        let c = r
            .citations
            .iter_mut()
            .find(|c| c.candidate_reference_ids.len() == 1)
            .unwrap();
        let id = c.citation_id;
        c.candidate_reference_ids.push(999);
        let index = r
            .rows
            .iter()
            .filter(|r| r.needs_review())
            .position(|row| row.citation_id == Some(id))
            .unwrap();
        assert!(collect(&r).iter().any(|g| g.members == [index]));
        assert_eq!(r.stats().matched, 77);
    }
}
