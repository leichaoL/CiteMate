use super::*;

/// 保留编辑原值，提交核查时才归一化标题和隐藏选项。
#[derive(Clone)]
pub(super) struct CheckForm {
    pub citation_style: CitationStyle,
    pub csl: CslMode,
    pub revision_view: RevisionView,
    pub numeric_delimiter: NumericDelimiter,
    pub include_notes: bool,
    pub reference_heading: String,
    pub reference_end_heading: String,
}

impl Default for CheckForm {
    fn default() -> Self {
        CheckOptions::default().into()
    }
}

impl From<CheckOptions> for CheckForm {
    fn from(options: CheckOptions) -> Self {
        Self {
            citation_style: options.citation_style,
            csl: options.csl,
            revision_view: options.revision_view,
            numeric_delimiter: options.numeric_delimiter,
            include_notes: options.include_notes,
            reference_heading: options.reference_heading.unwrap_or_default(),
            reference_end_heading: options.reference_end_heading.unwrap_or_default(),
        }
    }
}

impl CheckForm {
    pub(super) fn options(
        &self,
        append_doi_for: &std::collections::BTreeSet<String>,
    ) -> CheckOptions {
        let citation_style = if self.csl == CslMode::Off {
            self.citation_style
        } else {
            CitationStyle::Auto
        };
        CheckOptions {
            citation_style,
            csl: self.csl.clone(),
            format_references: true,
            append_optional_doi: settings::doi_key(&self.csl)
                .is_some_and(|key| append_doi_for.contains(&key)),
            reference_heading: non_empty_or_none(&self.reference_heading),
            reference_end_heading: non_empty_or_none(&self.reference_end_heading),
            revision_view: self.revision_view,
            numeric_delimiter: if citation_style == CitationStyle::Numeric {
                self.numeric_delimiter
            } else {
                NumericDelimiter::Bracket
            },
            include_notes: self.include_notes,
        }
    }
}

fn non_empty_or_none(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn submitting_normalizes_only_the_job_and_recheck_restores_its_values() {
        let mut form = CheckForm {
            citation_style: CitationStyle::Numeric,
            csl: CslMode::Recommend,
            revision_view: RevisionView::Original,
            numeric_delimiter: NumericDelimiter::Paren,
            include_notes: false,
            reference_heading: " 书目 ".into(),
            reference_end_heading: "  ".into(),
        };
        let options = form.options(&Default::default());
        assert_eq!(options.citation_style, CitationStyle::Auto);
        assert_eq!(options.numeric_delimiter, NumericDelimiter::Bracket);
        assert_eq!(options.reference_heading.as_deref(), Some("书目"));
        assert_eq!(options.reference_end_heading, None);
        assert!(options.format_references);

        form.csl = CslMode::Off;
        let manual = form.options(&Default::default());
        assert_eq!(manual.citation_style, CitationStyle::Numeric);
        assert_eq!(manual.numeric_delimiter, NumericDelimiter::Paren);
        assert_eq!(form.reference_heading, " 书目 ");
        assert_eq!(form.reference_end_heading, "  ");

        let restored = CheckForm::from(options);
        assert_eq!(restored.csl, CslMode::Recommend);
        assert_eq!(restored.revision_view, RevisionView::Original);
        assert!(!restored.include_notes);
        assert_eq!(restored.reference_heading, "书目");
        assert!(restored.reference_end_heading.is_empty());
    }
}
