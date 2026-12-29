use super::*;
use crate::docx::xml::{attr, direct_child, is_named};
use crate::{audit, docx, matching, parse, CheckOptions, CslMode};
use roxmltree::Document;
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

const DOCUMENT: &str = "word/document.xml";
const FINAL: RevisionView = RevisionView::Final;

fn archive(body: &str, notes: &[(&str, &str)]) -> Vec<u8> {
    let xml = format!(r#"<w:document xmlns:w="urn:word"><w:body>{body}</w:body></w:document>"#);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in [
        (DOCUMENT, xml.as_str()),
        ("word/media/test.bin", "保留原件"),
    ]
    .into_iter()
    .chain(notes.iter().copied())
    {
        zip.start_file(
            name,
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )
        .unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn read(bytes: &[u8], name: &str) -> String {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
    docx::read_archive_text(&mut zip, name).unwrap().unwrap()
}

fn paragraph(text: &str) -> String {
    format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>")
}

fn edit(index: usize, start: usize, original: &str, replacement: &str) -> Replacement {
    Replacement {
        story: "正文".into(),
        paragraph_id: format!("段落 {index}"),
        block_index: Some(index),
        span: Some((start, start + original.len())),
        original: original.into(),
        review: vec![],
        suggested: FormattedReference {
            text: replacement.into(),
            ..Default::default()
        },
    }
}

fn checked(bytes: &[u8], journal: &str) -> CheckResult {
    let options = CheckOptions {
        csl: CslMode::parse(journal).unwrap(),
        ..Default::default()
    };
    let style = options.csl.load().unwrap();
    let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let doc = docx::extract_docx(&mut zip, &options).unwrap();
    let mut parsed =
        parse::parse_document(doc, &options, style.target(), &mut Default::default()).unwrap();
    matching::match_citations(
        &mut parsed.citations,
        &mut parsed.references,
        options.citation_style,
    );
    let mut result = audit::assemble(parsed, options.citation_style, &style);
    style.target().unwrap().format_references(&mut result);
    result
}

fn check_preview(bytes: &[u8], edits: &[Replacement]) -> ReplacementResult {
    check_view(bytes, FINAL, edits)
}

fn check_view(bytes: &[u8], view: RevisionView, edits: &[Replacement]) -> ReplacementResult {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let plan = prepare(&mut archive, view, edits, false).unwrap();
    assert!(plan.modified.is_empty());
    let written = replace_docx(bytes, view, edits).unwrap();
    assert_eq!(plan.outcomes, written.outcomes);
    written
}

#[test]
fn document_protection_applies_only_to_enforced_word_restrictions() {
    let edits = [edit(1, 0, "甲", "A"), edit(1, 3, "乙", "B")];
    let check = |setting: &str| {
        let xml = format!(
            r#"<x:settings xmlns:x="{}" xmlns:a="urn:other">{setting}</x:settings>"#,
            crate::docx::xml::WORD
        );
        let bytes = archive(&paragraph("甲乙"), &[("word/settings.xml", &xml)]);
        let result = check_preview(&bytes, &edits);
        assert_eq!(read(&result.bytes, "word/settings.xml"), xml);
        (bytes, result)
    };
    for setting in [
        r#"<x:documentProtection x:edit="readOnly" x:enforcement="1"/>"#,
        r#"<x:documentProtection x:edit="comments" x:enforcement="true"/>"#,
        r#"<x:documentProtection x:edit="forms" x:enforcement="on"/>"#,
        r#"<x:documentProtection x:edit="trackedChanges" x:enforcement="1"/>"#,
        r#"<x:documentProtection x:formatting="1" x:enforcement="1"/>"#,
    ] {
        let (bytes, result) = check(setting);
        assert_eq!(result.outcomes.len(), 2);
        for item in result.outcomes {
            assert!(item.unwrap_err().contains("限制编辑"), "{setting}");
        }
        assert_eq!(result.bytes, bytes, "{setting}");
    }
    for setting in [
        r#"<x:documentProtection x:edit="none" x:enforcement="1"/>"#,
        r#"<x:documentProtection x:edit="readOnly"/>"#,
        r#"<x:documentProtection x:edit="readOnly" x:enforcement="0"/>"#,
        r#"<x:documentProtection x:edit="forms" x:enforcement="off"/>"#,
        r#"<x:documentProtection x:formatting="1" x:enforcement="false"/>"#,
        r#"<a:documentProtection x:edit="readOnly" x:enforcement="1"/>"#,
        r#"<x:documentProtection x:edit="readOnly" a:enforcement="1"/>"#,
        r#"<x:trackRevisions/><x:writeProtection x:recommended="1"/>"#,
    ] {
        let (_, result) = check(setting);
        assert_eq!(result.outcomes, [Ok(()), Ok(())], "{setting}");
        assert!(read(&result.bytes, DOCUMENT).contains("AB"));
    }
}

#[test]
fn document_protection_follows_the_settings_relationship_in_the_package() {
    const RELS: &str = "word/_rels/document.xml.rels";
    const SETTINGS: &str = r#"<w:settings xmlns:w="http://purl.oclc.org/ooxml/wordprocessingml/main"><w:documentProtection w:edit="readOnly" w:enforcement="1"/></w:settings>"#;
    let rels = |target: &str| {
        format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://purl.oclc.org/ooxml/officeDocument/relationships/settings" {target}/></Relationships>"#
        )
    };
    let edits = [edit(1, 0, "甲", "A")];
    let foreign = r#"<a:Relationship xmlns:a="urn:other" Id="ext" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="missing.xml"/>"#;
    let links = rels(r#"Target="settings.xml""#);
    for links in [
        format!("<Relationships>{foreign}</Relationships>"),
        links.replace("</Relationships>", &format!("{foreign}</Relationships>")),
    ] {
        let bytes = archive(
            &paragraph("甲"),
            &[(RELS, &links), ("word/settings.xml", SETTINGS)],
        );
        let result = check_preview(&bytes, &edits);
        assert!(result.outcomes[0]
            .as_ref()
            .unwrap_err()
            .contains("限制编辑"));
        assert_eq!(result.bytes, bytes);
    }
    for root in ["", "urn:other"] {
        let xml = format!(
            r#"<settings xmlns="{root}" xmlns:w="{}"><w:documentProtection w:edit="readOnly" w:enforcement="1"/></settings>"#,
            crate::docx::xml::WORD
        );
        let bytes = archive(
            &paragraph("甲"),
            &[(RELS, &links), ("word/settings.xml", &xml)],
        );
        let err = replace_docx(&bytes, FINAL, &edits).unwrap_err();
        assert!(err.to_string().contains("设置"), "{err}");
    }
    for target in [
        "parts/config.xml",
        "/word/parts/config.xml",
        "../word/parts/config.xml",
    ] {
        let rel = rels(&format!(r#"Target="{target}""#));
        let bytes = archive(
            &paragraph("甲"),
            &[
                (RELS, &rel),
                ("word/parts/config.xml", SETTINGS),
                ("word/settings.xml", "<settings/>"),
            ],
        );
        let result = check_preview(&bytes, &edits);
        assert!(result.outcomes[0]
            .as_ref()
            .unwrap_err()
            .contains("限制编辑"));
        assert_eq!(result.bytes, bytes);
    }
    for target in [
        r#"Target="missing.xml""#,
        r#"Target="config.xml" TargetMode="External""#,
        r#"Target="broken.xml""#,
        r#"Target="settings.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="other.xml""#,
    ] {
        let bytes = archive(
            &paragraph("甲"),
            &[(RELS, &rels(target)), ("word/broken.xml", "<settings>")],
        );
        let err = replace_docx(&bytes, FINAL, &edits).unwrap_err();
        assert!(err.to_string().contains("设置"), "{err}");
    }
}

#[test]
fn repeated_text_and_multiple_edits_do_not_shift_original_byte_offsets() {
    let raw = "甲（乙）甲（乙）末尾";
    let bytes = archive(&paragraph(raw), &[]);
    let edits = [
        edit(1, raw.find("末尾").unwrap(), "末尾", " 结尾 "),
        edit(1, raw.rfind('乙').unwrap(), "乙", "甲 & <丙>"),
    ];
    let result = check_preview(&bytes, &edits);
    assert_eq!(result.outcomes, [Ok(()), Ok(())]);
    let xml = read(&result.bytes, DOCUMENT);
    assert!(xml.contains("甲（乙）甲（甲 &amp; &lt;丙&gt;） 结尾 "));
    assert!(xml.contains(r#"xml:space="preserve""#));
    assert_eq!(read(&result.bytes, "word/media/test.bin"), "保留原件");
    assert!(read(&bytes, DOCUMENT).contains(raw));
}

#[test]
fn skip_stale_empty_unchanged_unlocated_and_overlapping_ranges() {
    let bytes = archive(&paragraph("甲乙丙丁"), &[]);
    let edits = [
        edit(1, 0, "甲乙", "A"),
        edit(1, 3, "乙丙", "B"),
        edit(1, 7, "甲", "C"),
        edit(1, 9, "旧", "D"),
        edit(1, 0, "甲", "甲"),
        edit(1, 0, "", "E"),
        edit(2, 0, "甲", "F"),
    ];
    let result = check_preview(&bytes, &edits);
    assert!(result.outcomes.iter().all(Result::is_err));
    for reason in &result.outcomes[..2] {
        assert!(reason.as_ref().unwrap_err().contains("重叠"));
    }
    assert_eq!(bytes, result.bytes);
}

#[test]
fn revision_ranges_stay_protected_in_all_three_views() {
    let locked = r#"<w:p><w:r><w:t>前</w:t></w:r><w:del><w:r><w:delText>旧</w:delText></w:r></w:del><w:ins><w:r><w:t>新</w:t></w:r></w:ins><w:r><w:t>后</w:t></w:r></w:p>"#;
    let bytes = archive(&format!("{locked}{}", paragraph("普通段落")), &[]);
    for (view, original) in [
        (RevisionView::Final, "前新后"),
        (RevisionView::Original, "前旧后"),
        (RevisionView::All, "前旧新后"),
    ] {
        let edits = [edit(1, 0, original, "改"), edit(2, 0, "普通", "相邻")];
        let result = check_view(&bytes, view, &edits);
        assert!(
            result.outcomes[0].as_ref().unwrap_err().contains("修订"),
            "{view:?} {:?}",
            result.outcomes
        );
        assert!(result.outcomes[1].is_ok());
        let xml = read(&result.bytes, DOCUMENT);
        assert!(xml.contains(locked));
        assert!(xml.contains("相邻段落"));
    }
}

#[test]
fn protect_fields_across_paragraphs_controls_and_hidden_revisions() {
    let xml = r#"
        <w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r>
        <w:r><w:instrText>ADDIN ZOTERO_ITEM CSL_CITATION</w:instrText></w:r>
        <w:r><w:fldChar w:fldCharType="separate"/></w:r></w:p>
        <w:p><w:r><w:t>甲</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>
        <w:r><w:t>乙</w:t></w:r></w:p>
        <w:p><w:fldSimple><w:r><w:t>丙</w:t></w:r></w:fldSimple></w:p>
        <w:p><w:ins><w:r><w:t>丁</w:t></w:r></w:ins></w:p>
        <w:p><w:r><w:t>甲</w:t></w:r><w:del><w:r><w:delText>删</w:delText></w:r></w:del>
        <w:r><w:t>乙</w:t></w:r></w:p>
        <w:p><w:sdt><w:sdtContent><w:r><w:t>戊</w:t></w:r></w:sdtContent></w:sdt></w:p>
    "#;
    let edits = [
        edit(2, 0, "甲", "A"),
        edit(3, 0, "丙", "B"),
        edit(4, 0, "丁", "C"),
        edit(5, 0, "甲乙", "D"),
        edit(6, 0, "戊", "E"),
        edit(2, 3, "乙", "可改"),
    ];
    let result = check_preview(&archive(xml, &[]), &edits);
    for (outcome, reason) in result
        .outcomes
        .iter()
        .zip(["域", "域", "修订", "修订", "控件"])
    {
        assert!(outcome.as_ref().unwrap_err().contains(reason));
    }
    assert!(result.outcomes[5].is_ok());
    assert!(read(&result.bytes, DOCUMENT).contains(&xml.replacen("乙", "可改", 1)));
}

#[test]
fn skip_manager_bookmarks_symbols_hidden_text_and_formulas() {
    let body = r#"
        <w:p><w:bookmarkStart w:id="3" w:name="ZOTERO_ITEM_3"/>
          <w:r><w:t>甲</w:t></w:r><w:bookmarkEnd w:id="3"/></w:p>
        <w:p><w:r><w:t>甲</w:t></w:r><w:r><w:sym w:char="F026"/></w:r><w:r><w:t>乙</w:t></w:r></w:p>
        <w:p><w:r><w:rPr><w:vanish/></w:rPr><w:t>甲</w:t></w:r></w:p>
        <w:p><m:oMath xmlns:m="urn:math"><m:r><m:t>甲</m:t></m:r></m:oMath></w:p>
        <w:p><w:bookmarkStart w:id="4" w:name="_Ref123"/>
          <w:r><w:rPr><w:vanish w:val="0"/></w:rPr><w:t>甲</w:t></w:r><w:bookmarkEnd w:id="4"/></w:p>"#;
    let edits = [
        edit(1, 0, "甲", "A"),
        edit(2, 0, "甲乙", "B"),
        edit(3, 0, "甲", "C"),
        edit(4, 0, "甲", "D"),
        edit(5, 0, "甲", "E"),
    ];
    let result = check_preview(&archive(body, &[]), &edits);
    for (outcome, reason) in result.outcomes.iter().zip(["域", "符号", "隐藏", "公式"]) {
        assert!(outcome.as_ref().unwrap_err().contains(reason));
    }
    assert!(result.outcomes[4].is_ok());
    let expected = body.replace(
        "甲</w:t></w:r><w:bookmarkEnd w:id=\"4\"",
        "E</w:t></w:r><w:bookmarkEnd w:id=\"4\"",
    );
    assert!(read(&result.bytes, DOCUMENT).contains(&expected));
}

#[test]
fn fullwidth_reference_style_locates_the_author_before_the_title() {
    let mut expected = None;
    for year in ["2020", "２０２０", "２0２0"] {
        let raw = format!("李明（{year}），2020年市场研究[J]. 示例学报, 16(1):23-30.");
        let source = ["如（李明，2020）。", "参考文献", &raw]
            .map(paragraph)
            .concat();
        let result = checked(&archive(&source, &[]), "经济研究");
        let record = &result.bibliography[0];
        assert_eq!(&raw[record.year_span().unwrap()], year);
        let proposal = record.suggestion.as_ref().unwrap().as_ref().unwrap();
        assert!(proposal.text.starts_with("李明，2020"));
        let rules: Vec<_> = result
            .rows
            .iter()
            .flat_map(|row| row.format_rules())
            .cloned()
            .collect();
        assert!(rules.contains(&crate::FormatRule::YearWithoutParentheses));
        assert_eq!(&rules, expected.get_or_insert_with(|| rules.clone()));
    }
}

#[test]
fn fullwidth_reference_keeps_its_printed_year_at_preview() {
    for year in ["2020", "２０２０", "２0２0"] {
        let raw = format!("李明. 2020年市场研究[J]. 示例学报, {year}, 16(1):23-30.");
        let source = ["如（李明，2020）。", "参考文献", &raw]
            .map(paragraph)
            .concat();
        let bytes = archive(&source, &[]);
        let result = checked(&bytes, "经济研究");
        let record = &result.bibliography[0];
        assert_eq!(record.year.as_deref(), Some("2020"));
        assert_eq!(&raw[record.year_span().unwrap()], year);
        let proposal = record.suggestion.as_ref().unwrap().as_ref().unwrap();
        assert!(proposal.text.contains("2020年市场研究"));
        let preview = Replacement::reference(&result, record);
        if year == "2020" {
            let edit = preview.unwrap();
            assert_eq!(check_preview(&bytes, &[edit]).outcomes, [Ok(())]);
        } else {
            assert!(preview.unwrap_err().contains("年份"), "{year}");
        }
    }
}

#[test]
fn whole_reference_replacement_will_not_remove_a_trailing_note() {
    let source = [
        "如（李明，2022）。",
        "参考文献",
        "李明. 市场研究[J]. 示例学报, 2022, 16(1):23-30. 备注：附录另有勘误。",
    ]
    .map(paragraph)
    .concat();
    let result = checked(&archive(&source, &[]), "经济研究");
    let record = &result.bibliography[0];
    let proposal = record.suggestion.as_ref().unwrap().as_ref().unwrap();
    assert!(!proposal.text.contains("勘误"));
    assert!(Replacement::reference(&result, record)
        .unwrap_err()
        .contains("条目边界"));
}

#[test]
fn notes_inside_a_reference_or_after_a_non_journal_are_protected() {
    let source = [
        "见（黄英，2018；李明，2022）。",
        "参考文献",
        "黄英. 市场份额[M]. 北京: 示例出版社, 2018. 【保留这段手工备注】",
        "李明. 市场研究[J]. 示例学报, 2022, 16(1):23-30. 备注：待查。DOI:10.1234/test.",
    ]
    .map(paragraph)
    .concat();
    let result = checked(&archive(&source, &[]), "经济研究");
    assert_eq!(result.bibliography.len(), 2);
    for record in &result.bibliography {
        assert!(record.suggestion.as_ref().unwrap().is_ok());
        let reason = Replacement::reference(&result, record).unwrap_err();
        assert!(reason.contains("备注"), "{reason}");
    }
}

#[test]
fn editorial_annotations_inside_a_field_are_not_part_of_the_bibliographic_data() {
    let cases = [
        "Market Tests【作者校注：暂不替换】. Journal of Examples",
        "Market Tests (待核对). Journal of Examples",
        "Market Tests. [Author note: check original] Journal of Examples",
        "Market Tests. Journal of Examples [sic]",
        "Market Tests [Retracted]. Journal of Examples",
        "RETRACTED: Market Tests. Journal of Examples",
    ];
    for text in cases {
        let body = paragraph(&format!("Marlow, J. (2021). {text}, 8(2), 12-15."));
        let source = paragraph("See (Marlow, 2021).") + &paragraph("References") + &body;
        let r = checked(&archive(&source, &[]), "经济研究");
        let record = &r.bibliography[0];
        assert!(record.suggestion.as_ref().unwrap().is_ok(), "{text}");
        let message = Replacement::reference(&r, record).unwrap_err();
        assert!(
            message.contains("备注") || message.contains("撤稿"),
            "{text} {message}"
        );
    }
}

#[test]
fn a_possible_note_symbol_never_counts_as_plain_formatting() {
    for title in [
        "Market Tests*",
        "Market Tests Jordan Marlow* and Morgan Lee2",
        "Market Tests Jordan Marlow∗, Morgan Lee",
        "†Market Tests",
        "Market Tests [Translation]",
    ] {
        let body = paragraph(&format!(
            "Marlow, J. (2021). {title}. Journal of Examples, 8(2), 12-15."
        ));
        let source = paragraph("See (Marlow, 2021).") + &paragraph("References") + &body;
        let r = checked(&archive(&source, &[]), "经济研究");
        let edit = Replacement::reference(&r, &r.bibliography[0]).unwrap();
        assert!(edit.suggested.text.contains(title));
        assert!(edit.review.iter().any(|s| s.contains("标记")), "{title}");
    }
}

#[test]
fn a_meeting_date_cannot_stand_in_for_volume_and_pages() {
    let body = [
        "See (Marlow, 2021).",
        "References",
        "Marlow, J. (2021). Market Tests. Annual Meeting, Riverside, July 28, 2021.",
    ]
    .map(paragraph)
    .concat();
    let result = checked(&archive(&body, &[]), "经济研究");
    let record = &result.bibliography[0];
    assert_eq!(record.volume.as_deref(), Some("28"));
    assert_eq!(record.pages.as_deref(), Some("2021"));
    assert!(record.suggestion.as_ref().unwrap().is_ok());
    let error = Replacement::reference(&result, record).unwrap_err();
    assert!(error.contains("日期"), "{error}");
}

#[test]
fn replacing_a_reference_cannot_flatten_a_tab_or_line_break() {
    for control in ["<w:tab/>", "<w:br/>"] {
        let body = paragraph("See (Marlow, 2021).")
            + &paragraph("References")
            + &paragraph(&format!(
                "Marlow, J. (2021). Market</w:t>{control}<w:t> Tests. Journal of Examples, 8(2), 12-15."
            ));
        let result = checked(&archive(&body, &[]), "经济研究");
        let record = &result.bibliography[0];
        assert!(record.suggestion.as_ref().unwrap().is_ok());
        let error = Replacement::reference(&result, record).unwrap_err();
        assert!(
            error.contains("制表符") || error.contains("换行"),
            "{error}"
        );
    }
}

#[test]
fn a_wrapped_or_plus_doi_is_complete_and_omitting_it_requires_consent() {
    let source = [
        "见（刘远，2016；刘涛，2015）。",
        "参考文献",
        "刘远. 单篇示例[J]. 虚构学报, 2016, 12(3):15-20. (doi:10.1234/demo.2016).",
        "刘涛. 样本边界[J]. 示例学报, 2015, 16(1):23-30. DOI:10.1234/X+Y.",
    ]
    .map(paragraph)
    .concat();
    let result = checked(&archive(&source, &[]), "经济研究");
    assert_eq!(result.bibliography.len(), 2);
    for (record, id) in result
        .bibliography
        .iter()
        .zip(["10.1234/demo.2016", "10.1234/X+Y"])
    {
        assert_eq!(record.doi.as_deref(), Some(id));
        let change = Replacement::reference(&result, record).unwrap();
        assert!(
            change.review.contains(&format!("省略 DOI {id}")),
            "{change:?}"
        );
    }
}

#[test]
fn chinese_doi_rules_preserve_fullwidth_punctuation_and_skip_empty_branches() {
    let source = [
        "见刘涛（2015）与林远（2016）。",
        "参考文献",
        "刘涛. 样本边界[J]. 示例学报, 2015, 16(1):23-30. DOI:10.1234/Test+demo.7．",
        "林远. 另一组数据[J]. 示例学报, 2016, 17(2):35-39.",
    ]
    .map(paragraph)
    .concat();
    let bytes = archive(&source, &[]);
    for key in [
        "zh:GB-T-7714—2025（著者-出版年，双语）",
        "zh:GB-T-7714—2025（顺序编码，双语，中文全角西文半角）",
        "zh:地球物理学报",
    ] {
        let mut result = checked(&bytes, key);
        let id = "10.1234/Test+demo.7";
        for append in [true, false] {
            result.set_optional_doi(append);
            let b = &result.bibliography[0];
            assert_eq!(b.doi.as_deref(), Some(id));
            assert_eq!(b.doi_required, Some(true), "{key}");
            let text = &b.suggestion.as_ref().unwrap().as_ref().unwrap().text;
            assert_eq!(text.matches(id).count(), 1);
            assert_eq!(crate::parse::doi::printed(text).as_deref(), Some(id));
            if key.contains("全角") {
                assert!(text.ends_with("10.1234/Test+demo.7．"));
            }
            let missing = &result.bibliography[1];
            assert!(missing.missing_required_doi(), "{key}");
            assert!(missing.suggestion.as_ref().unwrap().is_err());
            assert!(Replacement::reference(&result, missing).is_err());
        }
    }
    let mut optional = checked(
        &bytes,
        "zh:GB-T-7714—2025（著者-出版年，双语，无URL，无DOI）",
    );
    optional.set_optional_doi(true);
    let b = &optional.bibliography[0];
    assert_eq!(b.doi_required, Some(false));
    assert!(b
        .suggestion
        .as_ref()
        .unwrap()
        .as_ref()
        .unwrap()
        .text
        .ends_with(" (DOI: 10.1234/Test+demo.7)"));
    assert!(!optional.bibliography[1].missing_required_doi());
}

#[test]
fn bilingual_style_repeating_doi_requires_review_and_keeps_its_rule() {
    let text = [
        "见刘涛（2015）。",
        "参考文献",
        "刘涛. 样本边界[J]. 示例学报, 2015, 16(1):23-30. DOI:10.1234/abc.",
    ]
    .map(paragraph)
    .concat();
    let mut result = checked(&archive(&text, &[]), "zh:地球科学");
    for append in [false, true] {
        result.set_optional_doi(append);
        let b = &result.bibliography[0];
        assert_eq!(b.doi_required, Some(true));
        assert!(!b.missing_required_doi());
        assert!(b
            .suggestion
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap_err()
            .contains("多次列出 DOI"));
        assert!(Replacement::reference(&result, b).is_err());
    }
}

#[test]
fn doi_modes_apply_to_the_same_reference_and_its_written_copy() {
    let id = "10.1234/Test+demo.7";
    let text = [
        "见（刘涛，2015）。",
        "参考文献",
        "刘涛. 样本边界[J]. 示例学报, 2015, 16(1):23-30. DOI:10.1234/Test+demo.7.",
    ]
    .map(paragraph)
    .concat();
    let bytes = archive(&text, &[]);
    let mut result = checked(&bytes, "经济研究");
    let original = result.bibliography[0].raw.clone();
    let mut first = String::new();
    for append in [true, true, false, false, true] {
        result.set_optional_doi(append);
        let record = &result.bibliography[0];
        let edit = Replacement::reference(&result, record).unwrap();
        assert_eq!(record.doi.as_deref(), Some(id));
        assert_eq!(record.raw, original);
        assert_eq!(edit.suggested.text.matches(id).count(), usize::from(append));
        assert_eq!(edit.review.iter().any(|s| s.contains(id)), !append);
        for name in ["省略页码 23-30", "省略卷号 16", "省略类型标识 [J]"] {
            assert!(edit.review.iter().any(|s| s == name), "{:?}", edit.review);
        }
        if append {
            if first.is_empty() {
                first = edit.suggested.text.clone();
            }
            assert_eq!(first, edit.suggested.text);
        }
        let copy = check_preview(&bytes, std::slice::from_ref(&edit));
        assert!(copy.outcomes[0].is_ok());
        let parsed = checked(&copy.bytes, "经济研究");
        assert_eq!(parsed.stats().matched, 1);
        assert_eq!(parsed.bibliography[0].raw, edit.suggested.text);
        assert_eq!(
            parsed.bibliography[0].doi.as_deref(),
            (append).then_some(id)
        );
    }
}

#[test]
fn doi_label_and_resolver_are_one_field_but_notes_are_separate() {
    let make = |tail: &str| {
        let raw = format!("林远. 市场研究[J]. 示例学报, 2016, 16(1):23-30. {tail}");
        let text = ["见林远（2016）。", "参考文献", &raw]
            .map(paragraph)
            .concat();
        archive(&text, &[])
    };
    for (prefix, link) in [
        ("Doi: ", "https://doi.org/10.1234/Case-B"),
        ("DOI:", "http://dx.doi.org/10.1234/Case-B"),
        ("doi：", "https://doi.org/10.1234/C%2BD"),
        ("DOI: ", "https://doi.org/10.1234/A%23B?view=1#abstract"),
    ] {
        let bytes = make(&format!("{prefix}{link}."));
        let mut result = checked(&bytes, "经济研究");
        let first = &result.bibliography[0];
        let initial = Replacement::reference(&result, first);
        if link.contains(['%', '?', '#']) {
            assert!(initial.unwrap_err().contains("保留完整网址"));
        } else {
            assert!(initial
                .unwrap()
                .review
                .iter()
                .any(|s| s.starts_with("省略 DOI ")));
        }
        result.set_optional_doi(true);
        let b = &result.bibliography[0];
        let edit = Replacement::reference(&result, b).unwrap();
        assert!(edit.suggested.text.ends_with(&format!(" ({link})")));
        assert!(edit.review.iter().all(|s| !s.contains("省略 DOI")));
        let copy = check_preview(&bytes, &[edit]);
        assert!(copy.outcomes[0].is_ok());
        let other = checked(&copy.bytes, "经济研究");
        assert_eq!(other.bibliography[0].doi, b.doi);
        assert!(other.bibliography[0].raw.contains(link));
    }
    for tail in [
        "外部备注 DOI: https://doi.org/10.1234/Case-B",
        "DOI: https://doi.org/10.1234/Case-B. 保留此备注",
        "https://doi.org/ https://doi.org/10.1234/Case-B",
        "myehosthttp://dx.doi.org/10.1234/Case-B",
    ] {
        let mut result = checked(&make(tail), "经济研究");
        for append in [false, true] {
            result.set_optional_doi(append);
            assert!(
                Replacement::reference(&result, &result.bibliography[0]).is_err(),
                "{tail}"
            );
        }
    }
}

#[test]
fn retained_doi_roundtrips_with_long_numeric_suffix_and_inner_punctuation() {
    let ids = [
        "10.1234/3105-0972.20250311",
        "10.1234/j.test.1977.170150408",
        "10.1234/Case+(B)",
        "10.1234/last.",
    ];
    let mut source = paragraph("参考文献");
    for (n, id) in ids.iter().enumerate() {
        source.push_str(&paragraph(&format!(
            "林远. 市场研究[J]. 示例学报, {}, 16(1):23-30. https://doi.org/{id}.",
            2016 + n
        )));
    }
    let bytes = archive(&source, &[]);
    let mut result = checked(&bytes, "经济研究");
    result.set_optional_doi(true);
    let edits: Vec<_> = result
        .bibliography
        .iter()
        .map(|b| Replacement::reference(&result, b).unwrap())
        .collect();
    assert_eq!(edits.len(), ids.len());
    for (edit, id) in edits.iter().zip(ids) {
        assert!(edit
            .suggested
            .text
            .ends_with(&format!(" (https://doi.org/{id})")));
    }
    let copy = check_preview(&bytes, &edits);
    assert!(copy.outcomes.iter().all(Result::is_ok));
    let parsed = checked(&copy.bytes, "经济研究");
    assert_eq!(
        parsed
            .bibliography
            .iter()
            .map(|b| b.doi.as_deref().unwrap())
            .collect::<Vec<_>>(),
        ids
    );
}

#[test]
fn apa_requires_doi_even_when_adding_optional_dois_is_disabled() {
    let source = [
        "See (Marlow, 2021; Reed, 2020).",
        "References",
        "Marlow, J. (2021). Market tests. Journal of Examples, 8(2), 12–15. https://doi.org/10.1234/A+B",
        "Reed, S. (2020). A control. Journal of Examples, 5(1), 7–11.",
    ].map(paragraph).concat();
    let mut result = checked(&archive(&source, &[]), "apa");
    let style = result.bibliography[0]
        .suggestion
        .as_ref()
        .unwrap()
        .as_ref()
        .unwrap()
        .clone();
    assert_eq!(style.text.matches("10.1234/A+B").count(), 1);
    assert!(!style.italics.is_empty());
    for append in [false, true, false] {
        result.set_optional_doi(append);
        let b = &result.bibliography[0];
        assert_eq!(b.doi_required, Some(true));
        let formatted = b.suggestion.as_ref().unwrap().as_ref().unwrap();
        assert_eq!(formatted.text, style.text);
        assert_eq!(formatted.italics, style.italics);
        assert_eq!(formatted.bold, style.bold);
        let missing = &result.bibliography[1];
        assert_eq!(missing.doi_required, Some(true));
        assert!(missing
            .suggestion
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap_err()
            .contains("期刊样式要求 DOI"));
        assert!(Replacement::reference(&result, missing)
            .unwrap_err()
            .contains("DOI"));
    }
    let mut changed = result.bibliography[0].clone();
    changed.suggestion.as_mut().unwrap().as_mut().unwrap().text =
        style.text.replace("https://doi.org/10.1234/A+B", "");
    assert!(Replacement::reference(&result, &changed)
        .unwrap_err()
        .contains("DOI"));
}

#[test]
fn an_uncertain_doi_cannot_be_accepted_as_a_style_omission() {
    for end in [
        "DOI:10.1234/demo.2016).",
        "DOI:10.1234/X+Y（作者说明）.",
        "DOI:10.1234/X+Y+附注.",
        "DOI:10.1234/(part.",
        "10.1234/r.2011.1.12345678",
        "DOI:10.1234/longPMC1234567",
        "doi:10.1234/j.2016.5/html.",
        "DOI:10.1234/X. DOI:10.1234/Y.",
        "https://doi.org/10.1234/X%2BY.",
    ] {
        let source = [
            "见（刘远，2016）。",
            "参考文献",
            &format!("刘远. 单篇示例[J]. 虚构学报, 2016, 12(3):15-20. {end}"),
        ]
        .map(paragraph)
        .concat();
        let result = checked(&archive(&source, &[]), "经济研究");
        let record = &result.bibliography[0];
        if record.doi.is_none() {
            assert!(
                record
                    .suggestion
                    .as_ref()
                    .unwrap()
                    .as_ref()
                    .unwrap_err()
                    .contains("DOI"),
                "{end}"
            );
        }
        let reason = Replacement::reference(&result, &result.bibliography[0]).unwrap_err();
        assert!(
            reason.contains("DOI") || reason.contains("作者说明"),
            "{end} {reason}"
        );
    }
}

#[test]
fn a_book_must_retain_its_publisher_and_city() {
    let source = [
        "见（黄英，2018）。",
        "参考文献",
        "黄英. 市场份额[M]. 北京: 示例出版社, 2018.",
    ]
    .map(paragraph)
    .concat();
    let result = checked(&archive(&source, &[]), "经济研究");
    let mut record = result.bibliography[0].clone();
    let text = Replacement::reference(&result, &record)
        .unwrap()
        .suggested
        .text;
    for (value, replacement) in [("示例出版社", "某某出版社"), ("北京", "南京")] {
        record.suggestion.as_mut().unwrap().as_mut().unwrap().text =
            text.replace(value, replacement);
        let reason = Replacement::reference(&result, &record).unwrap_err();
        assert!(reason.contains(value), "{reason}");
    }
}

#[test]
fn book_title_cannot_silently_absorb_editors_volumes_or_markup() {
    let source = [
        "See (Smith, 2001; Adams, 2002).",
        "References",
        "Smith, J. (2001). Collected Essays. J. Lee (Ed.) (Vols. 1-3). London: Example Press.",
        "Adams, C. (2002). *Studies in Finance*. Cambridge: Example Press.",
    ]
    .map(paragraph)
    .concat();
    let result = checked(&archive(&source, &[]), "经济研究");
    assert_eq!(result.bibliography.len(), 2);
    for (rec, detail) in result.bibliography.iter().zip(["编者", "星号"]) {
        let reason = Replacement::reference(&result, rec).unwrap_err();
        assert!(reason.contains(detail), "{rec:?}　{reason}");
    }
}

#[test]
fn journal_boundaries_must_be_clear_even_if_all_words_survive() {
    let source = [
        "See (River, 1995; Mills, 1991; Lane, 2019).",
        "References",
        "River, B. (1995) ‘Markets and Prices’, The Journal of Law, Economics and Markets 11(1): 1-31.",
        "Mills, M. 1991. “Trade and Investment”. Economic Studies 10.1, pp. 33–51.",
        "Lane, J. (2019). Changes in U.S. Jobs. The Accounting Review, 18(1), 62-70.",
    ]
    .map(paragraph)
    .concat();
    let result = checked(&archive(&source, &[]), "经济研究");
    assert_eq!(result.bibliography.len(), 3);
    for (rec, detail) in result.bibliography.iter().zip(["引号", "卷号", "缩写"]) {
        let reason = Replacement::reference(&result, rec).unwrap_err();
        assert!(reason.contains(detail), "{rec:?}　{reason}");
    }
}

#[test]
fn an_intact_doi_does_not_make_a_shifted_volume_safe_to_write() {
    let source = [
        "See (Marlow, 2019).",
        "References",
        "Marlow, J. 2019. “Example study.” Example Review 20,72: 386–401. DOI: https://doi.org/10.1234/bridge.",
    ]
    .map(paragraph)
    .concat();
    let mut result = checked(&archive(&source, &[]), "经济研究");
    for append in [false, true] {
        result.set_optional_doi(append);
        let rec = &result.bibliography[0];
        let reason = Replacement::reference(&result, rec).unwrap_err();
        assert!(reason.contains("卷号"), "{rec:?}　{reason}");
    }
}

#[test]
fn a_quote_on_a_term_is_part_of_the_title_in_both_the_preview_and_the_copy() {
    for title in [
        "“新市场”开放研究",
        "如何理解“新市场”",
        "“风险”与“收益”",
        "《甲》与《乙》的比较",
        "“甲”和《乙》的比较",
    ] {
        let entry = format!("林远. {title}[J]. 示例学报, 2021, 12(1):11-18.");
        let body = ["参见（林远，2021）。", "参考文献", &entry]
            .map(paragraph)
            .concat();
        let source = archive(&body, &[]);
        let checked = checked(&source, "经济研究");
        let record = &checked.bibliography[0];
        assert_eq!(record.title.as_deref(), Some(title));
        let edit = Replacement::reference(&checked, record).unwrap();
        let fragment = format!("《{title}》");
        assert!(edit.suggested.text.contains(&fragment), "{record:?}");
        let output = check_preview(&source, &[edit]);
        assert!(read(&output.bytes, DOCUMENT).contains(&fragment));
    }
}

#[test]
fn uncertain_fields_do_not_become_approvable_just_because_all_words_survive() {
    let source = [
        "See (West, 2016; Fox, 2017; Day, 2018; Lee, 2019; Reed, 2020).",
        "References",
        "West, L. (2016). Market survey. Remote Res. Environ. 22, 19-30.",
        "Fox, J. (2017, November). Market signals. Journal of Prices, 16, 12-21.",
        "Day, P. (2018). Entry costs. Journal of Trade, 65 Suppl 1, 4.",
        "Lee, B., Jr., and Ford, R. J. New markets. Economic Review 13:681, 2019.",
        "Reed, J. (2020). Market signals. J. Fin. Res. 18(1), 62-70.",
    ]
    .map(paragraph)
    .concat();
    let result = checked(&archive(&source, &[]), "经济研究");
    assert_eq!(result.bibliography.len(), 5);
    for (rec, reason) in result
        .bibliography
        .iter()
        .zip(["分界", "括号", "增刊", "署名"])
    {
        let explanation = Replacement::reference(&result, rec).unwrap_err();
        assert!(explanation.contains(reason), "{rec:?}　{explanation}");
    }
    let last = &result.bibliography[4];
    assert_eq!(last.container.as_deref(), Some("J. Fin. Res"));
    assert!(Replacement::reference(&result, last).is_ok(), "{last:?}");
}

#[test]
fn ambiguous_publication_years_and_truncated_names_cannot_be_approved() {
    let source = [
        "See (Fox and West, 2008; Reed and West, 2018).",
        "References",
        "Fox CJ, West R. Research notes on markets. BMJ. 2009;15.2008. DOI: 10.1234/abc.",
        "Reed CJ, West R. Notes on investments. Journal of Markets. 2018;15(2):35-39.",
    ]
    .map(paragraph)
    .concat();
    let result = checked(&archive(&source, &[]), "经济研究");
    assert_eq!(result.bibliography.len(), 2);
    for (rec, detail) in result.bibliography.iter().zip(["年份", "缩写"]) {
        let reason = Replacement::reference(&result, rec).unwrap_err();
        assert!(reason.contains(detail), "{rec:?}　{reason}");
    }
}

#[test]
fn a_medium_change_requires_consent_even_if_the_doi_is_retained() {
    let source = [
        "见[1]。",
        "参考文献",
        "[1] 李明. 市场研究[J]. 示例学报, 2022, 16(1):23-30. DOI:10.1234/test.",
    ]
    .map(paragraph)
    .concat();
    let result = checked(&archive(&source, &[]), "gb-numeric");
    let change = Replacement::reference(&result, &result.bibliography[0]).unwrap();
    assert!(
        change.review.iter().any(|s| s.contains("[J] → [J/OL]")),
        "{change:?}"
    );
    assert!(change.suggested.text.contains("10.1234/test"));
}

#[test]
fn presentation_changes_list_omissions_without_reusing_numbers_from_other_fields() {
    let source = [
        "见（李明，2022）。",
        "参考文献",
        "李明. 第16次调查[J]. 示例学报, 2022, 16(1):16-30. DOI:10.1234/16.",
    ]
    .map(paragraph)
    .concat();
    let checked = checked(&archive(&source, &[]), "经济研究");
    let mut record = checked.bibliography[0].clone();
    let edit = Replacement::reference(&checked, &record).unwrap();
    for reason in [
        "省略卷号 16",
        "省略页码 16-30",
        "省略 DOI 10.1234/16",
        "字段顺序",
    ] {
        assert!(
            edit.review.iter().any(|s| s.contains(reason)),
            "{:?}",
            edit.review
        );
    }
    assert!(!edit.review.iter().any(|s| s.contains("省略期号")));
    let normal = "李明. 第16次调查[J]. 示例学报，2022，16(1)：16–30. DOI:10.1234/16.";
    let mut proposal = |text: &str| {
        record.suggestion.as_mut().unwrap().as_mut().unwrap().text = text.into();
        Replacement::reference(&checked, &record)
    };
    assert!(proposal(normal).unwrap().review.is_empty());
    for (field, replacement) in [
        ("李明", "李新"),
        ("第16次", "第6次"),
        ("学报", "月刊"),
        ("2022", "2023"),
        ("16(1)", "17(1)"),
        ("16–30", "16–31"),
        ("10.1234/16", "10.1234/17"),
    ] {
        assert!(
            proposal(&normal.replace(field, replacement)).is_err(),
            "{field}"
        );
    }
}

#[test]
fn citation_review_compares_names_years_pages_and_expanded_numbers() {
    use super::integrity::citation;
    assert!(citation("林远和周宁, 2024", "林远、周宁，2024", false).is_ok());
    assert!(citation("林远和周宁, ２０２４", "林远、周宁，２０２４", false).is_ok());
    assert!(citation("林远和周宁, ２０２４", "林远、周宁，2024", false).is_err());
    assert!(citation("Smith and Lee, 2024", "Smith & Lee, 2024", false).is_ok());
    assert!(citation("陈和平, 2024", "陈平，2024", false).is_err());
    assert!(citation("林远和周宁, 2024", "林远周宁，2024", false).is_err());
    for changed in ["林远、周明，2024", "林远、周宁，2023", "林远、周宁，2024:8"]
    {
        assert!(citation("林远和周宁, 2024", changed, false).is_err());
    }
    assert!(citation("[1,2,3]", "[1–3]", true).is_ok());
    assert!(citation("[1,2]", "[1][2]", true).is_ok());
    assert!(citation("[1、2]", "[1,2]", true).is_err());
    assert!(citation("[12]", "[1][2]", true).is_err());
    assert!(citation("[1,3]", "[1–3]", true).is_err());
}

#[test]
fn initials_require_consent_and_a_different_author_is_blocked() {
    let source = [
        "See (Smith, 2021).",
        "References",
        "Smith, John (2021). A study. Journal of Examples, 12(3), 12-20.",
    ]
    .map(paragraph)
    .concat();
    let result = checked(&archive(&source, &[]), "经济研究");
    let mut record = result.bibliography[0].clone();
    let mut proposal = |name: &str| {
        record.suggestion.as_mut().unwrap().as_mut().unwrap().text =
            format!("{name} (2021). A study. Journal of Examples, 12(3), 12–20.");
        Replacement::reference(&result, &record)
    };
    assert!(proposal("Smith, John").unwrap().review.is_empty());
    let changes = proposal("Smith, J.").unwrap().review;
    assert!(
        changes.iter().any(|s| s.contains("John → J")),
        "{changes:?}"
    );
    assert!(proposal("Smith, D.").is_err());
    assert!(proposal("Jones, J.").is_err());
}

#[test]
fn table_and_notes_share_paragraph_id_but_retain_unique_blocks() {
    let body = r#"<w:tbl><w:tr><w:tc>
        <w:p><w:r><w:t>甲</w:t></w:r></w:p>
        <w:p><w:r><w:t>甲</w:t></w:r><w:r><w:footnoteReference w:id="2"/></w:r><w:r><w:endnoteReference w:id="2"/></w:r></w:p>
        </w:tc></w:tr></w:tbl>"#;
    let name = "word/footnotes.xml";
    let note = r#"<w:footnotes xmlns:w="urn:word"><w:footnote w:id="2"><w:p><w:r><w:t>甲</w:t></w:r></w:p></w:footnote></w:footnotes>"#;
    let end_name = "word/endnotes.xml";
    let end_note = note.replace("footnote", "endnote");
    let bytes = archive(body, &[(name, note), (end_name, &end_note)]);
    let edits = [
        Replacement {
            story: "表格".into(),
            block_index: Some(2),
            ..edit(1, 0, "甲", "乙")
        },
        Replacement {
            story: "脚注".into(),
            block_index: Some(3),
            ..edit(1, 0, "甲", "丙")
        },
        Replacement {
            story: "表格".into(),
            block_index: None,
            ..edit(1, 0, "甲", "错误")
        },
        Replacement {
            story: "尾注".into(),
            block_index: Some(4),
            ..edit(1, 0, "甲", "丁")
        },
    ];
    let result = check_preview(&bytes, &edits);
    assert!(
        result.outcomes[0].is_ok() && result.outcomes[1].is_ok() && result.outcomes[2].is_err()
    );
    assert_eq!(read(&result.bytes, DOCUMENT).matches("甲").count(), 1);
    assert!(read(&result.bytes, DOCUMENT).contains("乙"));
    assert_eq!(read(&result.bytes, name), note.replace("甲", "丙"));
    assert!(result.outcomes[3].is_ok(), "{:?}", result.outcomes[3]);
    assert_eq!(read(&result.bytes, end_name), end_note.replace("甲", "丁"));
}

#[test]
fn split_runs_keep_font_size_numbering_and_apply_csl_styles() {
    let ppr = r#"<w:pPr><w:numPr><w:numId w:val="8"/></w:numPr><w:ind w:hanging="360"/></w:pPr>"#;
    let runs = r#"<w:r><w:rPr><w:rFonts w:ascii="A"/><w:sz w:val="24"/></w:rPr><w:t>作者, </w:t></w:r>
        <w:r><w:rPr><w:rFonts w:ascii="B"/><w:sz w:val="20"/></w:rPr><w:lastRenderedPageBreak/><w:t>刊名 18.</w:t></w:r>"#;
    let bytes = archive(&format!("<w:p>{ppr}{runs}</w:p>"), &[]);
    let mut change = edit(1, 0, "作者, 刊名 18.", "作者，刊名 18。");
    change.story = BIBLIOGRAPHY.into();
    change.span = None;
    change.suggested.italics.push(9..15);
    change.suggested.bold.push(16..18);
    let result = check_preview(&bytes, &[change]);
    assert_eq!(result.outcomes, [Ok(())]);
    let xml = read(&result.bytes, DOCUMENT);
    assert!(xml.contains(ppr));
    assert_eq!(xml.matches("lastRenderedPageBreak").count(), 1);
    let doc = Document::parse(&xml).unwrap();
    let p = doc.descendants().find(|node| is_named(*node, "p")).unwrap();
    let (text, segments) = visible_segments(p, FINAL);
    assert_eq!(text, "作者，刊名 18。");
    let mut emphasized = Vec::new();
    for segment in segments {
        let rpr = direct_child(segment.node.parent().unwrap(), "rPr").unwrap();
        let font = attr(direct_child(rpr, "rFonts").unwrap(), "ascii");
        let size = attr(direct_child(rpr, "sz").unwrap(), "val");
        if segment.start == 0 {
            assert_eq!((font, size), (Some("A"), Some("24")));
        }
        let value = segment.node.text().unwrap();
        if matches!(value, "刊名" | "18") {
            emphasized.push(value);
            assert_eq!((font, size), (Some("B"), Some("20")));
            let tag = if value == "刊名" { "i" } else { "b" };
            assert_eq!(attr(direct_child(rpr, tag).unwrap(), "val"), None);
        }
    }
    assert_eq!(emphasized, ["刊名", "18"]);
}

#[test]
fn partial_run_edits_keep_unchanged_characters_in_their_original_fonts() {
    let body = r#"<w:p><w:r><w:rPr><w:sz w:val="22"/></w:rPr><w:t>前（林远</w:t><w:t>和</w:t></w:r><w:r><w:rPr><w:sz w:val="28"/></w:rPr><w:t>周宁, 2024）后</w:t></w:r></w:p>"#;
    let edits = [edit(
        1,
        "前（".len(),
        "林远和周宁, 2024",
        "林远、周宁，2024",
    )];
    let result = check_preview(&archive(body, &[]), &edits);
    assert_eq!(result.outcomes, [Ok(())]);
    let xml = read(&result.bytes, DOCUMENT);
    assert_eq!(xml.matches("<w:r>").count(), 2);
    assert!(xml.contains(r#"<w:sz w:val="22"/></w:rPr><w:t>前（林远</w:t><w:t>、</w:t>"#));
    assert!(xml.contains(r#"<w:sz w:val="28"/></w:rPr><w:t>周宁，2024）后</w:t>"#));
}

#[test]
fn verified_citation_and_uncited_reference_are_eligible_for_single_edits() {
    let body = [
        "如（林远、周宁, 2023）。",
        "参考文献",
        "林远, 周宁. 市场流动性与资产定价[J]. 示例学报, 2023, 18(4):35-52.",
        "李明. 市场研究[J]. 示例学报, 2022, 16(1):23-30.",
    ]
    .map(paragraph)
    .concat();
    let bytes = archive(&body, &[]);
    let mut checked = checked(&bytes, "经济研究");
    let row = checked
        .rows
        .iter()
        .find(|r| r.status == "CSL 格式")
        .unwrap();
    let citation = Replacement::citation(&checked, row).unwrap();
    assert!(checked.references[1].used_by.is_empty());
    let reference = Replacement::reference(&checked, &checked.bibliography[1]).unwrap();
    let result = check_preview(&bytes, &[citation, reference]);
    assert_eq!(result.outcomes, [Ok(()), Ok(())]);
    let xml = read(&result.bytes, DOCUMENT);
    assert!(xml.contains("如（林远和周宁，2023）。"));
    assert!(xml.contains("李明，2022：《市场研究》，《示例学报》第1期。"));
    checked.citations[0].status = CitationStatus::Ambiguous;
    assert!(Replacement::citation(&checked, row).is_err());
    let mut record = checked.bibliography[1].clone();
    record
        .suggestion
        .as_mut()
        .unwrap()
        .as_mut()
        .unwrap()
        .text
        .insert_str(0, "[3] ");
    assert!(Replacement::reference(&checked, &record)
        .unwrap_err()
        .contains("编号"));
    record.pages = None;
    assert!(Replacement::reference(&checked, &record)
        .unwrap_err()
        .contains("页码"));
    let mut numbered = checked.bibliography[1].clone();
    numbered.automatic_number = true;
    checked.references[1].number = Some(2);
    for n in [2, 1] {
        let rendered = numbered.suggestion.as_mut().unwrap().as_mut().unwrap();
        rendered.automatic_label = Some(format!("[{n}]"));
        assert_eq!(Replacement::reference(&checked, &numbered).is_ok(), n == 2);
    }
    let rendered = numbered.suggestion.as_mut().unwrap().as_mut().unwrap();
    rendered.text = rendered.text.replace("2022", "2022b");
    assert!(Replacement::reference(&checked, &numbered)
        .unwrap_err()
        .contains("年份"));
}

#[test]
fn grouped_numeric_suggestion_requires_all_members_to_match() {
    let source = [
        "见[1,2]。",
        "参考文献",
        "[1] 林远. 市场研究[J]. 示例学报, 2024, 18(2): 1-4.",
    ]
    .map(paragraph)
    .concat();
    let result = checked(&archive(&source, &[]), "ieee");
    let row = result.rows.iter().find(|r| r.status == "CSL 格式").unwrap();
    assert!(row.citation_suggestion.is_some());
    assert!(Replacement::citation(&result, row)
        .unwrap_err()
        .contains("匹配"));
}

#[test]
fn rechecking_between_single_edits_matches_batch_with_word_numbering() {
    let body = format!(
        "{}{}{}",
        paragraph("研究（林远和周宁, 2024；李明，2022）。此外（林远与周宁, 2024）也有讨论。"),
        paragraph("参考文献"),
        [
            "林远、周宁，2024：《甲》，《示例学报》第2期。",
            "李明，2022：《乙》，《示例学报》第3期。",
        ].map(|text| format!(r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#)).concat(),
    );
    let numbering = r#"<w:numbering xmlns:w="urn:word">
        <w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0">
        <w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="[%1]"/>
        </w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
    </w:numbering>"#;
    let bytes = archive(&body, &[("word/numbering.xml", numbering)]);
    let proposals = |bytes: &[u8]| {
        let result = checked(bytes, "管理世界");
        assert_eq!(result.stats().matched, 3);
        assert_eq!(
            result
                .references
                .iter()
                .map(|e| e.number)
                .collect::<Vec<_>>(),
            [Some(1), Some(2)]
        );
        result
            .rows
            .iter()
            .filter(|row| row.status == "CSL 格式")
            .map(|row| Replacement::citation(&result, row).unwrap())
            .collect::<Vec<_>>()
    };
    let edits = proposals(&bytes);
    assert_eq!(edits.len(), 2);
    let both = check_preview(&bytes, &edits);
    let first = check_preview(&bytes, &edits[..1]);
    let next = proposals(&first.bytes);
    assert_eq!(next.len(), 1);
    let last = check_preview(&first.bytes, &next);
    assert_eq!(read(&last.bytes, DOCUMENT), read(&both.bytes, DOCUMENT));
    assert!(read(&last.bytes, DOCUMENT)
        .contains("研究（林远、周宁，2024；李明，2022）。此外（林远、周宁，2024）也有讨论。"));
    assert!(proposals(&last.bytes).is_empty());
}

mod markup;
