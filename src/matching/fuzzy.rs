//! 字符串相似度：Levenshtein 距离与“是否足够相似”判定。

/// 计算两个字符串的 Levenshtein 编辑距离（按字符计数）。
pub(crate) fn levenshtein(left: &str, right: &str) -> usize {
    let mut costs: Vec<usize> = (0..=right.chars().count()).collect();
    for (left_index, left_character) in left.chars().enumerate() {
        let mut previous = costs[0];
        costs[0] = left_index + 1;
        for (right_index, right_character) in right.chars().enumerate() {
            let old = costs[right_index + 1];
            costs[right_index + 1] = if left_character == right_character {
                previous
            } else {
                1 + previous.min(costs[right_index]).min(old)
            };
            previous = old;
        }
    }
    costs[right.chars().count()]
}

/// 相似度 ≥ 0.72 视为“足够相似”（用于候选提示，不自动判定为匹配）。
pub(crate) fn similar_enough(left: &str, right: &str) -> bool {
    let length = left.chars().count().max(right.chars().count());
    length > 0 && 1.0 - levenshtein(left, right) as f32 / length as f32 >= 0.72
}
