use std::collections::HashMap;

use crate::model::ReferenceEntry;
use crate::parse::{base_year, normalize_surname, printed_full_name};

/// 参考文献匹配索引。
///
/// 所有索引中的值都是参考文献原始顺序下的下标。候选集合在合并后会再次排序，
/// 因而索引化不会改变候选顺序、证据顺序或最终报告内容。
pub(super) struct ReferenceMatchIndex {
    pub(super) by_first_year: HashMap<(String, String), Vec<usize>>,
    pub(super) by_first_base_year: HashMap<(String, String), Vec<usize>>,
    pub(super) by_year: HashMap<String, Vec<usize>>,
    pub(super) by_base_year: HashMap<String, Vec<usize>>,
    pub(super) by_author: HashMap<String, Vec<usize>>,
}

impl ReferenceMatchIndex {
    pub(super) fn build_number(references: &[ReferenceEntry]) -> HashMap<i32, Vec<usize>> {
        let mut by_number = HashMap::new();
        for (reference_index, reference) in references.iter().enumerate() {
            if let Some(number) = reference.number {
                by_number
                    .entry(number)
                    .or_insert_with(Vec::new)
                    .push(reference_index);
            }
        }
        by_number
    }

    pub(super) fn build(references: &[ReferenceEntry]) -> Self {
        let mut index = Self {
            by_first_year: HashMap::new(),
            by_first_base_year: HashMap::new(),
            by_year: HashMap::new(),
            by_base_year: HashMap::new(),
            by_author: HashMap::new(),
        };

        for (reference_index, reference) in references.iter().enumerate() {
            for author in &reference.authors {
                index
                    .by_author
                    .entry(author.clone())
                    .or_default()
                    .push(reference_index);
            }
            let Some(year) = reference.year.as_deref() else {
                continue;
            };
            let base = base_year(year);
            index
                .by_year
                .entry(year.to_owned())
                .or_default()
                .push(reference_index);
            index
                .by_base_year
                .entry(base.clone())
                .or_default()
                .push(reference_index);
            let full = printed_full_name(reference).map(normalize_surname);
            for first_author in reference.authors.first().into_iter().chain(full.as_ref()) {
                index
                    .by_first_year
                    .entry((first_author.clone(), year.to_owned()))
                    .or_default()
                    .push(reference_index);
                index
                    .by_first_base_year
                    .entry((first_author.clone(), base.clone()))
                    .or_default()
                    .push(reference_index);
            }
        }
        index
    }

    /// 合并多个索引桶，恢复参考文献原始顺序并去重。
    pub(super) fn merge_in_order<'a, I>(lists: I) -> Vec<usize>
    where
        I: IntoIterator<Item = &'a [usize]>,
    {
        let mut merged = lists.into_iter().flatten().copied().collect::<Vec<_>>();
        merged.sort_unstable();
        merged.dedup();
        merged
    }

    pub(super) fn base_year_window(&self, year: &str, radius: i32) -> Vec<usize> {
        let Some(base) = base_year(year).parse::<i32>().ok() else {
            return Vec::new();
        };
        let lists = (-radius..=radius)
            .map(|offset| (base + offset).to_string())
            .filter_map(|year| self.by_base_year.get(&year))
            .map(Vec::as_slice);
        Self::merge_in_order(lists)
    }
}
