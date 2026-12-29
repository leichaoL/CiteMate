use std::borrow::Cow;

use unicode_normalization::UnicodeNormalization;

/// NFKC 归一化并把连续空白折叠为单个空格。
pub(crate) fn normalize_text(value: &str) -> String {
    // ASCII 已符合 NFKC，仍按同一规则处理首尾和连续空白。
    let normalized = if value.is_ascii() {
        Cow::Borrowed(value)
    } else {
        Cow::Owned(value.nfkc().collect::<String>())
    };
    normalized.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 与 normalize_text(value).is_empty() 等价，遇到非空白字符就停止。
pub(crate) fn is_blank(value: &str) -> bool {
    value.nfkc().all(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization_preserves_ascii_and_collapses_whitespace() {
        let ascii: String = (0..=127).map(char::from).collect();
        assert_eq!(
            normalize_text(&ascii),
            ascii
                .nfkc()
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        );
        assert_eq!(normalize_text("\t Marsh \r\n (2020)  "), "Marsh (2020)");
        assert_eq!(
            normalize_text("　Ｍａｒｓｈ（２０２０）\u{a0}①　"),
            "Marsh(2020) 1"
        );
        assert_eq!(normalize_text("e\u{301} \u{1100}\u{1161}"), "é 가");
    }

    #[test]
    fn blank_check_follows_normalized_whitespace() {
        for text in [
            "",
            " \t\n",
            "\u{3000}\u{00a0}\u{2002}",
            "\u{2028}\r\n",
            "\u{200b}",
            "\u{feff}",
            " ① ",
            "e\u{301}",
            "\u{308}",
            "　林远\t（2020）",
            "[1]",
        ] {
            assert_eq!(is_blank(text), normalize_text(text).is_empty(), "{text:?}");
        }
    }
}
