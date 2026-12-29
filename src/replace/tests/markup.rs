//! 预检与执行共用相同的 XML 标记、限定名和格式边界。

use super::*;

#[test]
fn replacement_keeps_markers_in_untouched_text_and_skips_unsafe_edits() {
    for marker in ["<?pin x?>", "<!--note-->"] {
        let raw = format!("<w:p><w:r><w:t>甲{marker}乙</w:t><w:t>丙</w:t></w:r></w:p>");
        let bytes = archive(&raw, &[]);
        let blocked = edit(1, 0, "甲", "新");
        let single = check_preview(&bytes, std::slice::from_ref(&blocked));
        assert_eq!(single.bytes, bytes);
        let reason = single.outcomes[0].as_ref().unwrap_err();
        assert!(reason.contains("XML"));
        let safe = edit(1, "甲乙".len(), "丙", "丁");
        let batch = check_preview(&bytes, &[blocked, safe]);
        assert_eq!(batch.outcomes, [Err(reason.clone()), Ok(())]);
        let output = read(&batch.bytes, DOCUMENT);
        assert!(output.contains(&format!("甲{marker}乙</w:t><w:t>丁")));
        assert_eq!(output.matches(marker).count(), 1);
        for content in [
            format!("<w:t>甲</w:t>{marker}<w:t>乙</w:t>"),
            format!("<w:rPr><w:b/>{marker}</w:rPr><w:t>甲乙</w:t>"),
        ] {
            let data = archive(&format!("<w:p><w:r>{content}</w:r></w:p>"), &[]);
            let result = check_preview(&data, &[edit(1, 0, "甲", "新")]);
            assert_eq!(result.bytes, data);
            assert_eq!(&result.outcomes, &single.outcomes);
        }
    }
}

#[test]
fn foreign_run_properties_never_disappear_during_replacement() {
    let word = "<w:rPr><w:b/></w:rPr>";
    let ext = "<x:rPr><!--keep--></x:rPr>";
    for props in [
        format!("{word}{ext}"),
        format!("{ext}{word}"),
        "<x:rPr/>".into(),
    ] {
        let locked = format!(r#"<w:r xmlns:x="urn:ext">{props}<w:t>甲</w:t></w:r>"#);
        let bytes = archive(&format!("<w:p>{locked}<w:r><w:t>乙</w:t></w:r></w:p>"), &[]);
        let blocked = edit(1, 0, "甲", "一");
        let single = check_preview(&bytes, std::slice::from_ref(&blocked));
        let reason = single.outcomes[0].as_ref().unwrap_err();
        assert!(reason.contains("复杂"));
        assert_eq!(single.bytes, bytes);
        let batch = check_preview(&bytes, &[blocked, edit(1, "甲".len(), "乙", "二")]);
        assert_eq!(batch.outcomes, [Err(reason.clone()), Ok(())]);
        let xml = read(&batch.bytes, DOCUMENT);
        assert!(xml.contains(&locked));
        assert!(xml.contains("<w:t>二</w:t>"));
    }
}

#[test]
fn qualified_word_attributes_protect_fields_bookmarks_and_hidden_text() {
    let cases = [
        (
            r#"<w:r><w:fldChar x:fldCharType="separate" w:fldCharType="begin"/></w:r>"#,
            r#"<w:r><w:fldChar x:fldCharType="begin" w:fldCharType="end"/></w:r>"#,
            Some("域"),
        ),
        (
            r#"<w:bookmarkStart x:name="ordinary" w:name="ZOTERO_ITEM_6" x:id="1" w:id="6"/>"#,
            r#"<w:bookmarkEnd x:id="7" w:id="6"/>"#,
            Some("域"),
        ),
        (
            r#"<w:bookmarkStart x:name="ZOTERO_ITEM_6" w:name="_Ref6" w:id="6"/>"#,
            r#"<w:bookmarkEnd w:id="6"/>"#,
            None,
        ),
        (
            r#"<w:r><w:fldChar fldCharType="begin"/></w:r>"#,
            r#"<w:r><w:fldChar fldCharType="end"/></w:r>"#,
            Some("域"),
        ),
        (
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><x:fldChar x:fldCharType="end"/>"#,
            r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
            Some("域"),
        ),
    ];
    for (before, after, blocked) in cases {
        let bytes = archive(
            &format!(
                r#"<w:p xmlns:x="urn:ext">{before}<w:r><w:t>甲</w:t></w:r>{after}<w:r><w:t>乙</w:t></w:r></w:p>"#
            ),
            &[],
        );
        let result = check_preview(
            &bytes,
            &[edit(1, 0, "甲", "一"), edit(1, "甲".len(), "乙", "二")],
        );
        if let Some(reason) = blocked {
            assert!(result.outcomes[0].as_ref().unwrap_err().contains(reason));
        } else {
            assert_eq!(result.outcomes[0], Ok(()));
        }
        assert_eq!(result.outcomes[1], Ok(()));
        let xml = read(&result.bytes, DOCUMENT);
        assert!(xml.contains(before) && xml.contains(after));
        assert!(xml.contains('二'));
        assert_eq!(xml.contains('甲'), blocked.is_some());
    }
    let body = r#"<w:p xmlns:x="urn:ext"><w:r><w:rPr><w:vanish x:val="0" w:val="1"/></w:rPr><w:t>甲</w:t></w:r><w:r><w:rPr><w:vanish x:val="1" w:val="0"/></w:rPr><w:t>乙</w:t></w:r></w:p>"#;
    let result = check_preview(
        &archive(body, &[]),
        &[edit(1, 0, "甲", "一"), edit(1, "甲".len(), "乙", "二")],
    );
    assert!(result.outcomes[0].as_ref().unwrap_err().contains("隐藏"));
    assert_eq!(result.outcomes[1], Ok(()));
    assert!(read(&result.bytes, DOCUMENT).contains(&body.replace('乙', "二")));
}

#[test]
fn qualified_word_emphasis_survives_default_and_rebound_prefixes() {
    const WORD: &str = "urn:word";
    const X: &str = "urn:ext";
    let cases = [
        (
            r#"<p xmlns="urn:word" xmlns:w="urn:ext"><r><t>甲</t></r></p>"#,
            false,
        ),
        (
            r#"<q:p xmlns:q="urn:word"><q:r><q:rPr xmlns:w="urn:ext" w:key="1"/><q:t>甲</q:t></q:r></q:p>"#,
            false,
        ),
        (
            r#"<w:p><w:r><q:rPr xmlns:q="urn:word" xmlns:w="urn:ext" w:key="1"></q:rPr><w:t>甲</w:t></w:r></w:p>"#,
            false,
        ),
        (
            r#"<w:p><w:r><q:rPr xmlns:q="urn:word" xmlns:w="urn:ext" w:key="1"><w:b/><w:i/><q:b/><q:i/></q:rPr><w:t>甲</w:t></w:r></w:p>"#,
            true,
        ),
    ];
    for (body, foreign_style) in cases {
        let bytes = archive(body, &[]);
        let plain = check_preview(&bytes, &[edit(1, 0, "甲", "乙")]);
        assert_eq!(plain.outcomes, [Ok(())]);
        let written = read(&plain.bytes, DOCUMENT);
        let plain_doc = Document::parse(&written).unwrap();
        let run = plain_doc
            .descendants()
            .find(|n| n.has_tag_name((WORD, "r")))
            .unwrap();
        assert_eq!(
            run.children()
                .find(|n| n.has_tag_name((WORD, "t")))
                .unwrap()
                .text(),
            Some("乙")
        );
        if body.contains("w:key") {
            let props = run
                .children()
                .find(|n| n.has_tag_name((WORD, "rPr")))
                .unwrap();
            assert!(body.contains(&written[props.range()]));
        }
        let mut change = edit(1, 0, "甲", "乙丙丁");
        change.story = BIBLIOGRAPHY.into();
        change.span = None;
        change.suggested.bold.push(0..3);
        change.suggested.italics.push(3..6);
        let result = check_preview(&bytes, &[change]);
        assert_eq!(result.outcomes, [Ok(())]);
        let xml = read(&result.bytes, DOCUMENT);
        let doc = Document::parse(&xml).unwrap();
        let runs: Vec<_> = doc
            .descendants()
            .filter(|n| n.has_tag_name((WORD, "r")))
            .collect();
        assert_eq!(runs.len(), 3);
        for (run, letter) in runs.into_iter().zip(["乙", "丙", "丁"]) {
            let text = run
                .children()
                .find(|n| n.has_tag_name((WORD, "t")))
                .unwrap();
            assert_eq!(text.text(), Some(letter));
            let properties = run
                .children()
                .find(|n| n.has_tag_name((WORD, "rPr")))
                .unwrap();
            if body.contains("w:key") {
                assert_eq!(properties.lookup_namespace_uri(Some("w")), Some(X));
                assert_eq!(properties.attribute((X, "key")), Some("1"));
            }
            for tag in ["b", "bCs", "i", "iCs"] {
                let mut settings = properties
                    .children()
                    .filter(|n| n.has_tag_name((WORD, tag)));
                let setting = settings.next().unwrap();
                assert!(settings.next().is_none());
                let on = if tag.starts_with('b') {
                    letter == "乙"
                } else {
                    letter == "丙"
                };
                assert_eq!(setting.attribute((WORD, "val")), (!on).then_some("0"));
                assert_eq!(setting.attribute("val"), None);
            }
            for tag in ["b", "i"] {
                assert_eq!(
                    properties
                        .children()
                        .filter(|n| n.has_tag_name((X, tag)))
                        .count(),
                    usize::from(foreign_style)
                );
            }
        }
    }
}

#[test]
fn only_word_hidden_switches_protect_their_run() {
    for tag in ["vanish", "specVanish", "webHidden"] {
        for (switch, hidden) in [
            (format!(r#"<x:{tag} x:val="0"/>"#), false),
            (format!("<w:{tag}/>"), true),
            (format!(r#"<w:{tag} x:val="0"/>"#), true),
            (format!(r#"<w:{tag} w:val="0"/>"#), false),
        ] {
            let body = format!(
                r#"<w:p xmlns:x="urn:ext"><w:r><w:rPr>{switch}</w:rPr><w:t>甲</w:t></w:r></w:p>"#
            );
            let bytes = archive(&body, &[]);
            let result = check_preview(&bytes, &[edit(1, 0, "甲", "乙")]);
            if hidden {
                assert!(
                    result.outcomes[0].as_ref().unwrap_err().contains("隐藏"),
                    "{switch}"
                );
                assert_eq!(bytes, result.bytes);
            } else {
                assert_eq!(result.outcomes, [Ok(())], "{switch}");
                assert!(read(&result.bytes, DOCUMENT).contains(&body.replace('甲', "乙")));
            }
        }
    }
}
