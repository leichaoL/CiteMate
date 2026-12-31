use super::*;
use crate::matching::match_author_year_citations;
use crate::parse::{
    balanced_parentheses, expand_numeric_content, first_year, looks_like_author_expression,
    parse_author_expression,
};
use crate::parse::{
    build_reference_entries, find_reference_end, parse_author_year_reference, parse_citations,
};

fn test_paragraph(text: &str, root_order: usize, outline_level: Option<u8>) -> Paragraph {
    Paragraph {
        text: text.to_owned(),
        story: "正文".to_owned(),
        location: format!("正文段落 {}", root_order + 1),
        block_index: root_order + 1,
        root_order: Some(root_order),
        is_top_level: true,
        style_id: None,
        outline_level,
        auto_number: None,
        paragraph_id: String::new(),
        note_type: None,
        superscript_spans: Vec::new(),
        table_cell: None,
        field_codes: Vec::new(),
        section: String::new(),
    }
}

fn test_author_year_citation(citation_id: usize, authors: &[&str], year: &str) -> Citation {
    Citation {
        citation_id,
        raw: format!("{} ({year})", authors.join(" and ")),
        paragraph: test_paragraph("测试正文", 0, None).into(),
        kind: "测试".to_owned(),
        source_format: CitationFormat::AuthorYear,
        initials: Vec::new(),
        alternative_first: None,
        authors: authors.iter().map(|author| (*author).to_owned()).collect(),
        year: Some(year.to_owned()),
        et_al: false,
        number: None,
        status: CitationStatus::Unmatched,
        matched_reference_ids: Vec::new(),
        candidate_reference_ids: Vec::new(),
        message: String::new(),
        span: None,
        evidence: None,
        format_issue: false,
    }
}

#[test]
fn expands_numeric_ranges() {
    assert_eq!(expand_numeric_content("1, 3-5").unwrap(), vec![1, 3, 4, 5]);
    assert!(expand_numeric_content("4-1").is_err());
}

#[test]
fn parses_mixed_style_english_reference_authors() {
    // 回归：混排虚构稿条目 `Chen, Q., I. Merriford, and W. Stone. 2010` 是
    // “姓, 首字母”与“首字母在姓前”的混合形式。修复前只解析出第一个作者，
    // 导致 et_al 引文（条目作者数不足 3）与双作者引文全部无法匹配。
    let entry = "Chen, Q., I. Merriford, and W. Stone. 2010. Coastal transects and seasonal variation. COA 92(2): 112-134.";
    assert_eq!(
        parse_author_year_reference(entry),
        Some((
            vec![
                "chen".to_owned(),
                "merriford".to_owned(),
                "stone".to_owned()
            ],
            "2010".to_owned()
        ))
    );
    let entry = "Ma, Y., and X. Hu. 2024. Seed density and new growth. GSB 34: 135-144.";
    assert_eq!(
        parse_author_year_reference(entry),
        Some((vec!["ma".to_owned(), "hu".to_owned()], "2024".to_owned()))
    );
    // “姓 首字母,” 形式：`He Z.` 的姓是 `He`，不能把 `Z.` 并入姓氏（否则键变 `hez`）。
    let entry = "He Z., P. Wu, F. Jin, and T. Bai. 2023. Choosing sample sites. Journal.";
    assert_eq!(
        parse_author_year_reference(entry),
        Some((
            vec![
                "he".to_owned(),
                "wu".to_owned(),
                "jin".to_owned(),
                "bai".to_owned()
            ],
            "2023".to_owned()
        ))
    );
    // 同姓不同人：`Nolan, J., Z. Nolan, and X. Ward` 中两个 Nolan 都必须保留，
    // 否则条目作者数不足 3，正文 `Nolan et al.` 引文无法匹配。
    let entry = "Nolan, J., Z. Nolan, and X. Ward. 2023. Mapping freshwater springs. Journal.";
    assert_eq!(
        parse_author_year_reference(entry),
        Some((
            vec!["nolan".to_owned(), "nolan".to_owned(), "ward".to_owned()],
            "2023".to_owned()
        ))
    );
}

/// 参考文献条目作者用半角逗号分隔时，逗号之后仍可能是作者而非作者区结束符。
/// 回归：`林文远,周晴,2014:标题` 只解析出首位作者时，正文双作者引文
/// （`（如林文远，周晴，2014）`）无法严格匹配，条目被误报「未被引用」。
#[test]
fn parses_comma_separated_chinese_reference_authors() {
    assert_eq!(
        parse_author_year_reference(
            "林文远,周晴,2014:《星岛海岸标志物的识别、测量与分类》,《示例测量研究》第8期。"
        ),
        Some((
            vec!["林文远".to_owned(), "周晴".to_owned()],
            "2014".to_owned()
        ))
    );
    assert_eq!(
        parse_author_year_reference(
            "余青禾,罗南辰,2012:《水域特征、光照时长与植被》,《自然观察》第8期。"
        ),
        Some((
            vec!["余青禾".to_owned(), "罗南辰".to_owned()],
            "2012".to_owned()
        ))
    );
    // 作者区结束逗号（年份在后段）不能被当成作者分隔符。
    assert_eq!(
        parse_author_year_reference("陆青临,2008,平原地表湿度的比较分析,《水文随笔》,第12期。"),
        Some((vec!["陆青临".to_owned()], "2008".to_owned()))
    );
    // 英文「姓, 首字母」写法不受影响。
    assert_eq!(
        parse_author_year_reference(
            "Chen, Q., I. Merriford, and W. Stone. 2010. Coastal transects."
        ),
        Some((
            vec![
                "chen".to_owned(),
                "merriford".to_owned(),
                "stone".to_owned()
            ],
            "2010".to_owned()
        ))
    );
}

#[test]
fn recognizes_multiword_author_expressions() {
    assert_eq!(
        parse_author_expression("Following van der Meer et al."),
        (vec!["vandermeer".to_owned()], true)
    );
    assert!(looks_like_author_expression("World Bank"));
}

#[test]
fn finds_balanced_parentheses() {
    let spans = balanced_parentheses("A (Smith, 2020; Jones, 2021) result");
    assert_eq!(spans[0].content, "Smith, 2020; Jones, 2021");
}

#[test]
fn finds_spans_after_mixed_width_parenthesis() {
    // 虚构中文用例曾出现“全角开括号 + 半角闭括号”的混配对 `（2006)`。
    // 修复前该对括号被当作非法配对跳过，孤儿左括号留在栈上，
    // 导致其后同一段落的所有括号引文（如 `（2003）`）都无法产出 span。
    let spans = balanced_parentheses(
        "郭亦松和杜启航（2006)发现水温上升；梁星禾（2003）观察到降温；白清阳（2004）另有记录。",
    );
    let contents: Vec<&str> = spans.iter().map(|span| span.content).collect();
    assert_eq!(contents, vec!["2006", "2003", "2004"]);
}

#[test]
fn parses_and_matches_chinese_references() {
    let reference_paragraphs = vec![
        test_paragraph(
            "林遥、顾小辰：《海鸟选择岩礁还是沙滩？》，《观测学刊》2024年第3期。",
            1,
            None,
        ),
        test_paragraph(
            "丁川、沈悦、梁泉、许一青：《窗宽对室内声场的影响》，《自然观察》2023年第12期。",
            2,
            None,
        ),
    ];
    let mut references =
        build_reference_entries(&reference_paragraphs, CitationStyle::AuthorYear).unwrap();
    assert_eq!(references.len(), 2);
    assert_eq!(
        references[0].authors,
        vec!["林遥".to_owned(), "顾小辰".to_owned()]
    );
    assert_eq!(references[1].authors[0], "丁川");

    let body = vec![test_paragraph(
        "已有研究表明（林遥和顾小辰，2024；丁川等，2023）。",
        0,
        None,
    )];
    let mut citations = parse_citations(
        &body,
        &references,
        CitationStyle::AuthorYear,
        NumericDelimiter::Bracket,
        None,
    );
    match_author_year_citations(&mut citations, &mut references);
    assert_eq!(citations.len(), 2);
    assert!(citations
        .iter()
        .all(|citation| citation.status == CitationStatus::Matched));
}

#[test]
fn parses_english_connector_and_initial_before_comma() {
    assert_eq!(
        parse_author_year_reference("Sun, P. and Cai, Y., 2024, Title.")
            .unwrap()
            .0,
        vec!["sun".to_owned(), "cai".to_owned()]
    );
    assert_eq!(
        parse_author_year_reference("Chang E. C., Luo Y., Ren J., 2014, Title.")
            .unwrap()
            .0,
        vec!["chang".to_owned(), "luo".to_owned(), "ren".to_owned()]
    );
}

#[test]
fn recognizes_chinese_years_without_matching_digits_inside_a_number() {
    assert_eq!(
        first_year("《观测学刊》2024年第3期。").unwrap().as_str(),
        "2024"
    );
    assert!(first_year("Vol. 70, 102075.").is_none());
    assert!(parse_author_year_reference("Vol. 70, 102075.").is_none());
}

#[test]
fn ignores_date_notes_and_strips_chinese_narrative_connectors() {
    assert_eq!(
        parse_author_expression("而江小禾等"),
        (vec!["江小禾".to_owned()], true)
    );
    let date_note = test_paragraph("观察期离2021年5月16日前最近的一个季度末。", 0, None);
    let citations = parse_citations(
        &[date_note],
        &[],
        CitationStyle::AuthorYear,
        NumericDelimiter::Bracket,
        None,
    );
    assert!(citations.is_empty());
}

#[test]
fn suggests_candidates_for_year_or_author_position_differences() {
    let reference_paragraphs = vec![
        test_paragraph(
            "宁启然、叶之舟：《植被密度与降雨对土壤流失的模拟研究》，《示例自然观察》2022年第4期。",
            1,
            None,
        ),
        test_paragraph("Fairlane M, Ashford M., 2016, Title.", 2, None),
    ];
    let mut references =
        build_reference_entries(&reference_paragraphs, CitationStyle::AuthorYear).unwrap();
    let mut citations = vec![
        test_author_year_citation(1, &["宁启然", "叶之舟"], "2021"),
        test_author_year_citation(2, &["ashford"], "2016"),
    ];
    match_author_year_citations(&mut citations, &mut references);
    assert_eq!(citations[0].status, CitationStatus::Missing);
    assert_eq!(citations[0].candidate_reference_ids, vec![1]);
    assert_eq!(citations[1].candidate_reference_ids, vec![2]);
}

#[test]
fn ends_references_before_trailing_translation_after_blank_lines() {
    let heading = test_paragraph("参考文献", 0, Some(0));
    let top_level = [
        heading.clone(),
        test_paragraph("林遥、顾小辰：《题目》，《观测学刊》2024年第3期。", 1, None),
        test_paragraph("", 2, None),
        test_paragraph("", 3, None),
        test_paragraph("A Study of Shoreline Markers", 4, None),
    ];
    let (end, warning) =
        find_reference_end(&top_level.iter().collect::<Vec<_>>(), &heading, None).unwrap();
    assert_eq!(end, 2);
    assert!(warning.is_some());
}
