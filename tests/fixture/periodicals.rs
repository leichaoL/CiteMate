//! 从普通段落构造文献区，核对 CSL-JSON 输出和正文双向关联。
use super::{check_fixture, mini_docx, paragraph, CheckOptions, CheckResult};
use citemate::CitationStatus;

fn check(body: &str, entry: &str) -> CheckResult {
    let xml = [body, "参考文献", entry]
        .map(|line| paragraph(&line.replace('&', "&amp;")))
        .concat();
    let bytes = mini_docx(&xml);
    let (result, path) = check_fixture(&bytes, &CheckOptions::default());
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert_eq!(result.bibliography.len(), 1, "{entry}");
    result
}

#[test]
fn pandoc_periodicals_keep_title_journal_and_year() {
    // TSV 逐行保留 Pandoc 对同一对虚构中英文文献的输出，含样式自带编号和标点。
    let mut counts = [0, 0];
    let mut failed = Vec::new();
    for line in include_str!("periodicals.tsv").lines() {
        let (language, rest) = line.split_once('\t').unwrap();
        let (style, entry) = rest.split_once('\t').unwrap();
        let (index, title, journal) = match language {
            "zh" => (0, "金融网络与银行退出", "金融市场研究"),
            "en" => (1, "Trade links and new products", "Regional Science Review"),
            _ => panic!("未标注语种：{line}"),
        };
        counts[index] += 1;
        let result = check("本文引用的文献见下文。", entry);
        let item = result.bibliography[0].csl_json();
        if item["title"] != title
            || item["container-title"] != journal
            || item["issued"]["date-parts"][0][0] != 2020
        {
            failed.push(format!("{style}：{item}"));
        }
    }
    assert_eq!(counts, [24, 8]);
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

const DAVIS: &str =
    "Davis A, Clark B. The value of local ties. Management Science. 2021;67(5):102-121.";
const NGUYEN: &str = "Nguyen T, Tran H. Urban growth and debt[J]. Journal of Urban Economics, 2023, 135: 103501. doi:10.5555/test.103501.";

fn assert_link(body: &str, entry: &str, title: &str, journal: &str, year: u32) {
    let result = check(body, entry);
    let item = result.bibliography[0].csl_json();
    assert_eq!(item["title"], title, "{entry}");
    assert_eq!(item["container-title"], journal, "{entry}");
    assert_eq!(item["issued"]["date-parts"][0][0], year, "{entry}");
    assert_eq!(result.references.len(), 1, "{entry}");
    assert_eq!(result.citations.len(), 1, "{body}");
    let reference = &result.references[0];
    let citation = &result.citations[0];
    assert_eq!(citation.status, CitationStatus::Matched, "{body}");
    assert_eq!(citation.authors, reference.authors, "{entry}");
    assert_eq!(citation.matched_reference_ids, [reference.entry_id]);
    assert_eq!(reference.used_by, [citation.citation_id]);
}

#[test]
fn fullwidth_reference_years_link_without_changing_the_printed_fields() {
    for (body, raw, year, title, journal, pages) in [
        (
            "（林远，2020）",
            "林远，２０２０，《２０１８年调查》，《乙刊》第２期。",
            "2020",
            "２０１８年调查",
            "乙刊",
            None,
        ),
        (
            "（林远，２０20）",
            "林远. ２０１８年调查[J]. 乙刊, ２０２０, 12(3):２００１–２０１９.",
            "2020",
            "２０１８年调查",
            "乙刊",
            Some("２００１–２０１９"),
        ),
        (
            "（林远，2020a）",
            "林远（２02０Ａ），调查[J]. 乙刊, １２(３):２００１－２０１９.",
            "2020a",
            "调查",
            "乙刊",
            Some("２００１－２０１９"),
        ),
        (
            "(Smith, 2020b)",
            "Smith, J. (２０２０ｂ). A survey. Example Journal, １２(３), １７–１９.",
            "2020b",
            "A survey",
            "Example Journal",
            Some("１７–１９"),
        ),
    ] {
        let result = check(body, raw);
        let b = &result.bibliography[0];
        assert_eq!(b.raw, raw);
        assert_eq!(b.year.as_deref(), Some(year), "{raw}");
        assert_eq!(b.year, result.references[0].year);
        assert_eq!(b.csl_json()["issued"]["date-parts"][0][0], 2020);
        assert_eq!(b.title.as_deref(), Some(title), "{raw}");
        assert_eq!(b.container.as_deref(), Some(journal), "{raw}");
        assert_eq!(b.pages.as_deref(), pages, "{raw}");
        assert_eq!(result.citations[0].matched_reference_ids, [1]);
        assert_eq!(result.references[0].used_by, [1]);
    }
}

#[test]
fn fullwidth_reference_title_access_date_and_pages_do_not_grant_a_year() {
    for raw in [
        "林远. ２０２０年调查[J]. 乙刊, 12(3):１７–１９.",
        "林远. ２０２０年调查[J／OL]. 乙刊, 12(3):１７–１９.",
        "林远. ２０２０年调查［Ｊ］. 乙刊, 12(3):１７–１９.",
        "林远. 调查[J]. 乙刊, 12(3):１７–１９. [２０２０／０５／０１]",
        "林远. 调查[J]. 乙刊, 12(3):１７–１９. ［２02０－０５－０１］",
        "林远，《调查》，《乙刊》，２００１－２０２０。",
    ] {
        let result = check("（林远，2020）", raw);
        assert!(result.bibliography[0].year.is_none(), "{raw}");
        assert!(result.references[0].year.is_none(), "{raw}");
        assert!(result.references[0].used_by.is_empty(), "{raw}");
        assert!(
            result.citations[0].matched_reference_ids.is_empty(),
            "{raw}"
        );
    }
}

#[test]
fn fullwidth_reference_link_year_never_counts_as_a_publication_year() {
    for link in [
        "10.１２３４/２０２０",
        "１０．１２３４／２０２０",
        "https:／／example.org／２０２０",
        "ｈｔｔｐｓ：／／example.org／２０２０",
        "ＤＯＩ：example/２０２０",
    ] {
        for (date, expected) in [("", None), ("２0１９. ", Some("2019"))] {
            let raw = format!("林远. 调查[R]. 乙机构. {date}{link}");
            let result = check("（林远，2020；林远，2019）", &raw);
            let b = &result.bibliography[0];
            assert_eq!(b.raw, raw);
            assert_eq!(b.year.as_deref(), expected, "{raw}");
            assert_eq!(result.references[0].year, b.year);
            assert!(
                result.citations[0].matched_reference_ids.is_empty(),
                "{raw}"
            );
            let used: &[usize] = if expected.is_some() { &[2] } else { &[] };
            assert_eq!(result.references[0].used_by, used, "{raw}");
        }
    }
}

#[test]
fn initials_end_the_author_list_before_the_english_title() {
    assert_link(
        "(Davis and Clark, 2021)",
        DAVIS,
        "The value of local ties",
        "Management Science",
        2021,
    );
    assert_link(
        "(Nguyen & Tran, 2023)",
        NGUYEN,
        "Urban growth and debt",
        "Journal of Urban Economics",
        2023,
    );
}

#[test]
fn title_words_and_wrong_years_cannot_link_entries() {
    for (body, entry, status) in [
        ("(Davis and The, 2021)", DAVIS, CitationStatus::Approximate),
        (
            "(Nguyen & Urban, 2023)",
            NGUYEN,
            CitationStatus::Approximate,
        ),
        ("(Davis and Clark, 2020)", DAVIS, CitationStatus::Missing),
    ] {
        let result = check(body, entry);
        assert_eq!(result.citations.len(), 1, "{body}");
        assert_eq!(result.references.len(), 1, "{entry}");
        let citation = &result.citations[0];
        let reference = &result.references[0];
        assert_eq!(citation.status, status, "{body}");
        assert_eq!(citation.candidate_reference_ids, [reference.entry_id]);
        assert!(citation.matched_reference_ids.is_empty());
        assert!(reference.used_by.is_empty());
    }
}

#[test]
fn full_width_punctuation_and_year_before_title_keep_both_authors() {
    assert_link(
        "（许岚和赵平，2020）",
        "许岚，赵平．贸易半径与供货周期［J］．管理世界，2020，36（8）：7–19．",
        "贸易半径与供货周期",
        "管理世界",
        2020,
    );
    assert_link(
        "（方瑶和苏安，2023）",
        "方瑶，苏安，2023. 银行网点、距离与小额授信[J]. 金融论坛，28(8)：41-55.",
        "银行网点、距离与小额授信",
        "金融论坛",
        2023,
    );
}

#[test]
fn a_short_citation_label_does_not_become_the_title() {
    let entry = "Lee et al. (2021) Lee, A., Hill, R., & Park, K. (2021). Regional ties. Example Journal, 21(1), 19–26.";
    let result = check("(Lee et al., 2021)", entry);
    let rec = &result.bibliography[0];
    assert_eq!(rec.title.as_deref(), Some("Regional ties"));
    assert_eq!(rec.container.as_deref(), Some("Example Journal"));
    assert_eq!(rec.raw, entry);
}

#[test]
fn fullwidth_access_dates_cannot_replace_the_publication_year() {
    for access in [
        "[2020.05.01]",
        "［２０２０．５．１］",
        "[cited ２０２０ May １]",
        "[acesso em 3 mar. 2020]",
        "[consultado 10 julio 2020]",
        "［访问日期：２０２０年５月１日］",
        "[引用日期: 2020/05/01]",
    ] {
        let missing = format!("林远. 调查[R]. 乙机构. {access}.");
        let r = check("（林远，２０２０）", &missing);
        assert!(r.bibliography[0].year.is_none(), "{missing}");
        assert!(r.references[0].used_by.is_empty(), "{missing}");
        assert!(r.citations[0].matched_reference_ids.is_empty(), "{missing}");
        let printed = format!("林远，２０１９，调查[J／OL]. 乙刊. {access}.");
        let r = check("（林远，２０２０；林远，2019）", &printed);
        assert_eq!(r.bibliography[0].raw, printed);
        assert_eq!(r.references[0].year.as_deref(), Some("2019"), "{printed}");
        assert!(r.citations[0].matched_reference_ids.is_empty());
        assert_eq!(r.references[0].used_by, [2], "{printed}");
    }
}

#[test]
fn fullwidth_access_note_preserves_the_following_volume_issue_and_pages() {
    for date in [
        "［２０２０．０５．０１］",
        "[2020/05/01]",
        "[２０２０－５－１]",
        "[2020年5月1日]",
        "[cited 2020 May 1]",
    ] {
        let raw = format!(
            "Brown AB. Shared networks. Regional Studies. ２０１９; {date}; 12(3):171-183."
        );
        let r = check("(Brown, 2019)", &raw);
        let b = &r.bibliography[0];
        assert_eq!(b.raw, raw);
        assert_eq!(b.year.as_deref(), Some("2019"));
        assert_eq!(b.title.as_deref(), Some("Shared networks"));
        assert_eq!(b.container.as_deref(), Some("Regional Studies"), "{raw}");
        assert_eq!(b.volume.as_deref(), Some("12"));
        assert_eq!(b.issue.as_deref(), Some("3"));
        assert_eq!(b.pages.as_deref(), Some("171-183"));
        assert_eq!(r.references[0].used_by, [1]);
    }
}

#[test]
fn year_only_page_ranges_and_online_access_notes_keep_publication_boundaries() {
    for (tail, pages) in [
        ("2020.", None),
        ("2020; 171–183.", Some("171–183")),
        ("2020;12;171-83.", Some("171-83")),
        ("2020:12:171-183.", Some("171-183")),
        (
            "2020 Apr; [cited 2023 Oct 21]; 12(3):171-183.",
            Some("171-183"),
        ),
        (
            "2020 [acesso em 3 mar. 2024];12(3):171-183.",
            Some("171-183"),
        ),
    ] {
        let raw = format!("Brown AB. Shared networks. Regional Studies. {tail}");
        let r = check("(Brown, 2020)", &raw);
        let b = &r.bibliography[0];
        assert_eq!(b.title.as_deref(), Some("Shared networks"), "{tail}");
        assert_eq!(b.container.as_deref(), Some("Regional Studies"), "{tail}");
        assert_eq!(b.year.as_deref(), Some("2020"));
        assert_eq!(b.pages.as_deref(), pages);
        assert_eq!(r.stats().matched, 1);
    }
    let r = check(
        "(Brown, 2020)",
        "Brown AB. A note. Regional Studies. 22020;12:171–183.",
    );
    assert!(r.bibliography[0].year.is_none());
    assert_eq!(r.stats().matched, 0);
}

#[test]
fn journal_initials_short_forms_and_quoted_subtitles_remain_intact() {
    for (title, journal) in [
        ("New projects", "J. Econ. Stud."),
        ("Stable borders", "Rev. Bras. Finanç."),
        ("Evidence from U.S. markets", "J. Regional Finance"),
        (
            "“Costly ties”: evidence from ports",
            "Economic Perspectives",
        ),
        ("Entry and exit. A second look", "Finance Letters"),
        ("First results? A second test", "Journal of Cities"),
    ] {
        let raw = format!("Cole, A. (2019). {title}. {journal} 24(1), 17–31.");
        let r = check("(Cole, 2019)", &raw);
        let b = &r.bibliography[0];
        assert_eq!(b.title.as_deref(), Some(title), "{raw}");
        assert_eq!(
            b.container.as_deref().unwrap().trim_end_matches('.'),
            journal.trim_end_matches('.'),
            "{raw}"
        );
        assert_eq!(b.raw, raw);
    }
}

#[test]
fn multilingual_volume_and_issue_labels_stay_out_of_journal_names() {
    for (raw, title, journal) in [
        ("Díaz, R. (2018), “Industria local”, en Revista Económica, vol. 20, núm. 4, pp. 15-39.", "Industria local", "Revista Económica"),
        ("LIMA FILHO, R.; COSTA, P. S. Redes locais. Revista Regional, São Paulo, v. 20, n. 4, p. 15-39, 2018.", "Redes locais", "Revista Regional"),
        ("Díaz López, R. (2018), “Industria local”. Foro de Comercio, vol. 20, núm. 4, Instituto Nacional, Madrid, pp. 15-39, 2018.", "Industria local", "Foro de Comercio"),
        ("Lee, J. (2018). Cities. *Economic Review* *20*(4), 15-39.", "Cities", "Economic Review"),
        ("Hill A. New markets. Regional Science, vol. 20, no. 4, suppl. 1, pp. 15-39, 2018.", "New markets", "Regional Science"),
    ] {
        let r = check("Examples.", raw);
        let b = &r.bibliography[0];
        assert_eq!(b.title.as_deref(), Some(title), "{raw}");
        assert_eq!(b.container.as_deref(), Some(journal), "{raw}");
        assert_eq!(b.year.as_deref(), Some("2018"));
        assert_eq!(b.volume.as_deref(), Some("20"));
        assert_eq!(b.issue.as_deref(), Some("4"));
        assert_eq!(b.pages.as_deref(), Some("15-39"));
        assert_eq!(b.raw, raw);
    }
}

#[test]
fn standalone_issue_is_not_part_of_the_container_or_a_volume() {
    let r = check(
        "(Hill, 2018)",
        "Hill, A. (2018). Funding. Economy and Society (28), 25–46.",
    );
    let b = &r.bibliography[0];
    assert_eq!(b.container.as_deref(), Some("Economy and Society"));
    assert_eq!(b.issue.as_deref(), Some("28"));
    assert!(b.volume.is_none());
}

#[test]
fn dates_and_abbreviations_between_title_and_pages() {
    for (entry, journal) in [
        (
            "Lee JR, 2018, Regional change, International Review, 2, 19-23.",
            "International Review",
        ),
        (
            "Lee JR. Regional change. 2018. International Review 2(1): 19-23.",
            "International Review",
        ),
        (
            "Lee JR. Regional change. Rev. Bras. Hematol. Hemot., v.2, p.19-23, 2018.",
            "Rev. Bras. Hematol. Hemot",
        ),
        (
            "Lee JR. Regional change. Rev. Latino-Am. Enferm. 2018 Jul-Ago.; 2(1):19-23.",
            "Rev. Latino-Am. Enferm",
        ),
        (
            "Silva, J. (2018). Regional change. Espiral. Revista de Economía, 2(1):19-23.",
            "Espiral. Revista de Economía",
        ),
        (
            "Silva, J. (2018). Regional change. Revista de Economía, núm. 11, pp. 19-23.",
            "Revista de Economía",
        ),
        (
            "Silva, J. (2018). Regional change. Revista de Economía, 2(1):19-23, 2018.",
            "Revista de Economía",
        ),
    ] {
        let result = check("Examples.", entry);
        let b = &result.bibliography[0];
        assert_eq!(b.title.as_deref(), Some("Regional change"), "{entry}");
        assert_eq!(b.container.as_deref(), Some(journal), "{entry}");
        assert_eq!(b.year.as_deref(), Some("2018"), "{entry}");
        assert_eq!(b.pages.as_deref(), Some("19-23"), "{entry}");
        if entry.contains("núm.") {
            assert_eq!(b.issue.as_deref(), Some("11"));
            assert!(b.volume.is_none());
        }
    }
}

#[test]
fn publication_year_wins_over_dates_in_the_title_and_access_note() {
    let r = check(
        "Examples.",
        "Lee JR. Program (1998) and employment. International Review 2018;2(1):19-23.",
    );
    let b = &r.bibliography[0];
    assert_eq!(b.title.as_deref(), Some("Program (1998) and employment"));
    assert_eq!(b.year.as_deref(), Some("2018"));
    assert_link(
        "(Martin, 2011)",
        "Martin, J. (2011). Plans for 2030. Economic Review, 45(1), 30–33.",
        "Plans for 2030",
        "Economic Review",
        2011,
    );
    assert_link(
        "(Martin, 2021)",
        "Martin, J. Trends since 2016. Economic Review 25, 301–316 (2021).",
        "Trends since 2016",
        "Economic Review",
        2021,
    );
    assert_link(
        "（陈河，2022）",
        "陈河：《2010—2018年的投资趋势》，《示例学刊》2022年第3期。",
        "2010—2018年的投资趋势",
        "示例学刊",
        2022,
    );
    assert_link(
        "（杜云，2024）",
        "杜云. 平台交易与城市边界：来自2010—2020年的证据[J/OL]. 统计研究, 2024, 41(3): 55-69[2025-03-20].",
        "平台交易与城市边界：来自2010—2020年的证据",
        "统计研究",
        2024,
    );
    assert_link(
        "（温文，2019）",
        "温文. 跨城就业与家庭储蓄[J/OL]. 经济学动态, 2019(12): 61-75[2024-03-20].",
        "跨城就业与家庭储蓄",
        "经济学动态",
        2019,
    );
}

#[test]
fn marked_chinese_entries_keep_a_publication_year_next_to_the_byline() {
    for (entry, title) in [
        ("杜林，2021，《乡村服务报告》[R]。", "乡村服务报告"),
        ("杜林（2021）《乡村服务报告》[R]。", "乡村服务报告"),
        ("杜林, 2021, 调查 2.0[R/OL]. [2024-03-20].", "调查 2.0"),
        (
            "杜林（2021），《2018年数据》[M]. 云城: 示例出版社.",
            "2018年数据",
        ),
        ("杜林，2021，冬季观察[C]. 星城: 示例出版社.", "冬季观察"),
        (
            "杜林，2021，《地理与时间》[D]. 星城: 示例学院.",
            "地理与时间",
        ),
        ("[1] 杜林，2021，测试样本［R］。", "测试样本"),
    ] {
        let r = check("杜林（2021）与另一处（杜林，2021）。", entry);
        let b = &r.bibliography[0];
        assert_eq!(b.year.as_deref(), Some("2021"), "{entry}");
        assert_eq!(b.title.as_deref(), Some(title), "{entry}");
        let reference = &r.references[0];
        assert_eq!(reference.year, b.year);
        assert_eq!(reference.authors, ["杜林"]);
        assert_eq!(reference.used_by, [1, 2], "{entry}");
        assert_eq!((r.stats().matched, r.stats().cited), (2, 1));
    }
    assert_link(
        "（王苗、徐行，2024）",
        "王苗、徐行，2024，城乡差异[J]. 服务学刊, 12(3): 4-28.",
        "城乡差异",
        "服务学刊",
        2024,
    );
    let r = check(
        "（雷光，2020）。",
        "雷光，2020，分区统计[J]. 本地期刊，12: 2018-2020.",
    );
    assert_eq!(r.references[0].year.as_deref(), Some("2020"));
    assert_eq!(r.bibliography[0].pages.as_deref(), Some("2018-2020"));
    assert_eq!(r.references[0].used_by, [1]);
}

#[test]
fn marked_years_in_a_title_or_access_note_do_not_create_links() {
    for entry in [
        "杜林，《2019，乡村服务报告》[R]。",
        "杜林，《2019.5月调查报告》[R]。",
        "杜林. 《2019年乡村服务报告》[R/OL]. [2024-05-08].",
        "杜林，2019年服务分析[R]. 云城: 示例机构.",
        "杜林，2019—2024 年变化[M]. 星城: 示例出版社.",
        "杜林，2019），年度报告[R]。",
        "杜林（2019，年度报告[R]。",
        "杜林（2019《年度报告》[R]。",
        "杜林，2019）《年度报告》[R]。",
        "杜林，项目报告[R/OL]. https://example.org/2019/data.",
        "杜林，项目报告[R/OL]. DOI:10.1234/2019.",
    ] {
        let r = check("（杜林，2019；杜林，2024）。", entry);
        assert_eq!(r.references[0].year, None, "{entry}");
        assert_eq!(r.bibliography[0].year, None, "{entry}");
        assert!(r.references[0].used_by.is_empty());
        assert_eq!(
            (r.citations.len(), r.stats().matched, r.stats().cited),
            (2, 0, 0)
        );
    }
}

#[test]
fn marked_publication_area_takes_priority_and_keeps_the_complete_title() {
    for year in ["2022", "2022年", "2022 年"] {
        let entry = format!("赵云，2020，《2018年研究》[J]. 城市学刊，{year}，12(2):17–23.");
        let r = check("（赵云，2018；赵云，2020；赵云，2022）。", &entry);
        let b = &r.bibliography[0];
        assert_eq!(b.year.as_deref(), Some("2022"), "{entry}");
        assert_eq!(b.title.as_deref(), Some("2018年研究"));
        assert_eq!(b.container.as_deref(), Some("城市学刊"));
        assert_eq!(b.csl_json()["issued"]["date-parts"][0][0], 2022);
        assert_eq!(r.references[0].year, b.year);
        assert_eq!(r.references[0].used_by, [3]);
        assert_eq!(r.citations[2].matched_reference_ids, [1]);
        assert_eq!((r.stats().matched, r.stats().cited), (1, 1));
    }
}

#[test]
fn marked_years_distinguish_suffixes_and_preserve_ambiguity() {
    let xml = [
        "（叶华，2021；杜林，2022a、b；沈宁等，2023）。",
        "另见《城乡服务报告》（2021）。",
        "参考文献",
        "叶华，2021，《城乡服务报告》[R]。",
        "叶华，2021，规划服务报告[R]。",
        "杜林，2022a，2020年记录[R/OL]。",
        "杜林，2022b，《2021年记录》[R/OL]。",
        "沈宁、夏林、杜原等，2023，冬季对照[J]. 观察札记, 3(1): 1-5.",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&xml), &CheckOptions::default());
    assert_eq!((r.citations.len(), r.references.len()), (4, 5));
    let ambiguous = &r.citations[0];
    assert_eq!(ambiguous.status, CitationStatus::Ambiguous);
    assert_eq!(ambiguous.candidate_reference_ids, [1, 2]);
    assert!(ambiguous.matched_reference_ids.is_empty());
    assert!(r.references[..2].iter().all(|e| e.used_by.is_empty()));
    for (i, year) in ["2022a", "2022b", "2023"].iter().enumerate() {
        assert_eq!(r.references[i + 2].year.as_ref().unwrap(), year);
        assert_eq!(r.references[i + 2].used_by, [i + 2]);
        assert_eq!(r.citations[i + 1].matched_reference_ids, [i + 3]);
    }
    assert!(r.references[4].authors_more);
    let missing = r.missing_citations();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].candidate_ids, [1]);
    assert_eq!((r.stats().matched, r.stats().cited), (3, 3));
}

#[test]
fn marked_four_digit_pages_are_not_publication_years() {
    for (entry, year, ids) in [
        (
            "赵云，2020，《研究》[J]. 城市学刊，12(2)，2018.",
            Some("2020"),
            &[2][..],
        ),
        (
            "赵云. 2020. 研究[J]. 城市学刊, 12(2), 2018.",
            Some("2020"),
            &[2],
        ),
        ("赵云. 研究[J]. 城市学刊, 12(2), 2018.", None, &[]),
        (
            "赵云，2020，《研究》[J]. 城市学刊，2022年，12(2)，2018.",
            Some("2022"),
            &[3],
        ),
        (
            "赵云（2020），《研究》[J]. 城市学刊，2022，12(2)，2018.",
            Some("2022"),
            &[3],
        ),
    ] {
        let r = check("（赵云，2018；赵云，2020；赵云，2022）。", entry);
        let b = &r.bibliography[0];
        assert_eq!(b.pages.as_deref(), Some("2018"), "{entry}");
        assert_eq!(b.year.as_deref(), year, "{entry}");
        assert_eq!(r.references[0].year, b.year);
        assert_eq!(r.references[0].authors, ["赵云"]);
        assert_eq!(r.references[0].used_by, ids, "{entry}");
    }
}

#[test]
fn marked_year_without_a_volume_stays_with_its_own_reference() {
    for prefix in ["赵云，2020，《研究》", "赵云. 2020. 研究", "赵云. 研究"] {
        let entry = format!("{prefix}[J]. 城市学刊，2022:17–23.");
        let r = check("（赵云，2020；赵云，2022）。", &entry);
        assert_eq!(r.references[0].used_by, [2], "{entry}");
        assert_eq!(r.bibliography[0].year.as_deref(), Some("2022"));
    }
    let xml = [
        "（杜林，2021；王宁，2020；王宁，2022；赵云，2022）。",
        "参考文献",
        "杜林，2021，前条报告[R]。",
        "王宁（2020），《时空观察》[J]. 城市学刊，2022:17–23.",
        "赵云. 市场调查[J]. 城市学刊，2022:21–35.",
    ]
    .map(paragraph)
    .concat();
    let (r, _) = check_fixture(&mini_docx(&xml), &CheckOptions::default());
    assert_eq!(r.references.len(), 3);
    assert_eq!(r.references[0].paragraph_ids, ["段落 3"]);
    assert_eq!(r.references[0].used_by, [1]);
    for (i, b) in r.bibliography.iter().enumerate().skip(1) {
        let entry = &r.references[i];
        assert_eq!(entry.paragraph_ids, [format!("段落 {}", i + 3)]);
        assert_eq!(entry.used_by, [i + 2]);
        assert_eq!(entry.year.as_deref(), Some("2022"));
        assert_eq!(b.year, entry.year);
        assert_eq!(b.container.as_deref(), Some("城市学刊"));
        assert!(b.volume.is_none());
    }
}
