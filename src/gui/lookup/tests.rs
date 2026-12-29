use super::*;
use egui::{Context, Event, FullOutput, OutputCommand, Rect};
use percent_encoding::percent_decode_str;

#[test]
fn encodes_the_query_without_leaking_url_parameters() {
    let text = " 市场 A&B + #? ";
    let encoded = "%E5%B8%82%E5%9C%BA%20A%26B%20%2B%20%23%3F";
    assert_eq!(
        Search::Crossref.url(text, false).unwrap(),
        format!("https://search.crossref.org/search/works?q={encoded}&from_ui=yes")
    );
    assert!(Search::Cnki
        .url(text, true)
        .unwrap()
        .ends_with(&format!("korder=TI&kw={encoded}")));
    assert!(Search::Scholar
        .url(text, true)
        .unwrap()
        .ends_with(&format!("q=%22{encoded}%22")));
    assert!(Search::Cnki
        .url("Chen 2021", false)
        .unwrap()
        .ends_with("korder=SU&kw=Chen%202021"));
    for (_, sites) in [CHINESE, INTERNATIONAL, ECONOMICS] {
        for &(_, site) in sites {
            if let Search::Parameter(base) = site {
                assert_eq!(site.url(text, false).unwrap(), format!("{base}{encoded}"));
            }
        }
    }
    let decode = |url: &str, key: &str| {
        let value = url.split_once(key).unwrap().1.split('&').next().unwrap();
        let decoded = STANDARD
            .decode(percent_decode_str(value).collect::<Vec<_>>())
            .unwrap();
        String::from_utf8(decoded).unwrap()
    };
    let url = Search::Ncpssd.url(text, true).unwrap();
    assert_eq!(decode(&url, "searchname="), "题名=\"市场 A&B + #?\"");
    assert_eq!(decode(&url, "ajaxKeys="), r"市场 A&B \+ #\?");
    assert!(!decode(&url, "search=").contains("IKST"));
    assert!(decode(&Search::Ncpssd.url(text, false).unwrap(), "search=").contains("IKST"));
    assert_eq!(
        doi_url("10.1234/Q1?x=1#abc").unwrap(),
        "https://doi.org/10.1234/Q1%3Fx%3D1%23abc"
    );
    for value in [
        "10.1234/",
        "10.123/a",
        "10.1234/../a",
        "example.net",
        "10.1234/a x",
    ] {
        assert!(doi_url(value).is_none());
    }
}

#[test]
fn lookup_uses_source_ids_when_exported_numbers_are_reformatted() {
    let path = crate::gui::test_frame::manuscript(concat!(
        "<w:p><w:r><w:t>参见（林远，2021）。</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>参考文献</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>陈禾，2019，《甲》。</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>林远，2021，《乙》。</w:t></w:r></w:p>"
    ));
    let mut result = citemate::check_document(&path, &Default::default()).unwrap();
    let row = result
        .rows
        .iter_mut()
        .find(|r| {
            r.engine_kind()
                == Some(citemate::AuditKind::Reference(
                    citemate::ReferenceStatus::Uncited,
                ))
        })
        .unwrap();
    row.reference_id = "2".into();
    let row = row.clone();
    let found = queries(&result, &row);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].label, "文献 1");
}

fn candidates() -> Vec<Query> {
    let mut result = super::super::tests::test_result_with_rows(vec![]);
    let record = |id, chinese| BibliographicRecord {
        id,
        chinese,
        title: Some("Shared title".into()),
        doi: Some(format!("10.1234/art-{id}")),
        raw: String::new(),
        suggestion: None,
        doi_required: None,
        authors: vec![],
        year: None,
        kind: citemate::ReferenceKind::Journal,
        container: None,
        volume: None,
        issue: None,
        pages: None,
        automatic_number: false,
        hanging: None,
        italic: None,
    };
    result.bibliography = vec![record(1, true), record(2, false)];
    let row = AuditRow {
        reference_id: "1;2;1".into(),
        lookup_sources: vec![LookupSource::Reference(1)],
        ..Default::default()
    };
    let qs = queries(&result, &row);
    assert_eq!(qs.len(), 2);
    assert_eq!(qs[0].term, qs[1].term);
    qs
}

fn render(ctx: &Context, qs: &[Query], width: f32, size: f32, events: Vec<Event>) -> FullOutput {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width, 700.),
        )),
        events,
        ..Default::default()
    };
    crate::gui::test_frame::ui(ctx.clone(), input, |root| {
        egui::CentralPanel::default().show(root, |ui| {
            ui.style_mut()
                .text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(size));
            let bounds = ui.max_rect();
            let rect = ui.scope(|ui| show(ui, qs)).response.rect;
            assert!(
                bounds.expand(1.).contains_rect(ui.min_rect()),
                "宽度 {width} {:?} {:?}",
                bounds,
                ui.min_rect()
            );
            if width > 700. {
                assert!((rect.height() - HEIGHT).abs() < 1., "{rect:?}");
            }
        });
    })
}

fn label(out: &FullOutput, name: &str) -> Option<Rect> {
    out.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.job.text == name => Some(t.visual_bounding_rect()),
        _ => None,
    })
}

fn urls(out: &FullOutput) -> Vec<&str> {
    out.platform_output
        .commands
        .iter()
        .filter_map(|cmd| match cmd {
            OutputCommand::OpenUrl(link) => Some(link.url.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn sites_stay_together_in_sidebars_and_full_width_rows() {
    let qs = candidates();
    let ctx = Context::default();
    ctx.set_fonts(theme::configure_fonts(&ctx));
    for mode in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.set_theme(mode);
        apply_style(&ctx, mode);
        for width in [300., 360., 510., 550., 920., 1080., 1366., 1920.] {
            for size in [14., 16., 18.] {
                let out = render(&ctx, &qs, width, size, vec![]);
                let [a, b, c] = ["知网", "谷歌学术", "更多网站"].map(|s| label(&out, s).unwrap());
                assert!(a.right() < b.left() && b.right() < c.left() && c.right() < width);
                assert!((a.center().y - c.center().y).abs() < 1.);
                assert!(urls(&out).is_empty());
            }
        }
    }
}

fn click_label(frame: impl Fn(Vec<Event>) -> FullOutput, name: &str) -> FullOutput {
    let mut out = frame(vec![]);
    let pos = label(&out, name)
        .unwrap_or_else(|| panic!("找不到 {name}"))
        .center();
    for pressed in [true, false] {
        out = frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            },
        ]);
    }
    out
}

#[test]
fn long_dois_are_links_only_when_the_entire_identifier_agrees() {
    let ids = [
        "10.3102/0001234X035001022",
        "10.3152/012345678X11223344556677",
        "10.1177/1234567X2001700208",
        "10.1590/S1234-56782010000100007",
        "10.1002/abc.2009.321007030012",
        "10.1097/ABC.0000000000001234",
    ];
    let entries: String = ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let (head, tail) = id.split_at(12);
            let rest = if i == 3 { " 19738968" } else { "" };
            format!(
                "<w:p><w:r><w:t>[{}] 林远. 原文测试[J]. 书屋, 2021, 1: 1-3. {head}</w:t></w:r>\
                 <w:r><w:t>{tail}{rest}</w:t></w:r></w:p>",
                i + 1
            )
        })
        .collect();
    let path = crate::gui::test_frame::manuscript(&format!(
        "<w:p><w:r><w:t>参见[1]。</w:t></w:r></w:p><w:p><w:r><w:t>参考文献</w:t></w:r></w:p>{entries}"
    ));
    let before = crate::job::version(&path).unwrap();
    let mut result = citemate::check_document(&path, &Default::default()).unwrap();
    assert_eq!(result.stats().matched, 1);
    assert_eq!(result.bibliography.len(), ids.len());
    for (record, id) in result.bibliography.iter().zip(ids) {
        assert!(record.doi.is_none(), "元数据保留原判定 {id}");
        let q = Query::reference(record);
        assert_eq!(q.doi.as_deref(), Some(id), "{id}");
        assert_eq!(q.term, record.title.as_deref().unwrap());
        let mut doubtful = record.clone();
        for text in [
            id[..id.len() - 1].to_owned(),
            format!("{id}19738968"),
            format!("{id}PMC1234567"),
            format!("{id}</p>"),
            format!("{id}/html"),
            format!("{id})"),
            format!("{id};10.1234/another"),
            format!("https://doi.org/{id}%2"),
            id.replacen(&id[..7], "10.9999", 1),
        ] {
            doubtful.raw = text;
            assert!(
                Query::reference(&doubtful).doi.is_none(),
                "{}",
                doubtful.raw
            );
        }
    }
    // 无题名、作者和年份时仍能从审阅行打开原文，检索框保持空白。
    let record = &mut result.bibliography[0];
    record.title = None;
    record.authors.clear();
    record.year = None;
    record.doi_required = Some(true);
    assert!(record.missing_required_doi());
    let qs = queries(
        &result,
        &AuditRow {
            lookup_sources: vec![LookupSource::Reference(1)],
            ..Default::default()
        },
    );
    assert!(qs[0].term.is_empty());
    assert_eq!(qs[0].doi.as_deref(), Some(ids[0]));
    let ctx = Context::default();
    ctx.set_fonts(theme::configure_fonts(&ctx));
    apply_style(&ctx, egui::Theme::Light);
    let frame = |events| render(&ctx, &qs, 920., 16., events);
    assert!(urls(&click_label(frame, "更多网站")).is_empty());
    assert_eq!(
        urls(&click_label(frame, "打开原文")),
        [format!("https://doi.org/{}", ids[0])]
    );
    // 文末只有链接时，保留对应引文原有的作者和年份检索入口。
    let citation = &mut result.citations[0];
    citation.authors = vec!["林远".into()];
    citation.year = Some("2021".into());
    let row = AuditRow {
        citation_id: Some(1),
        ..Default::default()
    };
    let paired = queries(&result, &row);
    assert_eq!(paired.len(), 2);
    assert_eq!(paired[0].doi.as_deref(), Some(ids[0]));
    assert_eq!(paired[1].term, "林远 2021");
    assert_eq!(crate::job::version(&path).unwrap(), before);
}

#[test]
fn candidate_switch_updates_doi_group_order_and_edited_search_independently() {
    let ctx = Context::default();
    ctx.set_fonts(theme::configure_fonts(&ctx));
    apply_style(&ctx, egui::Theme::Light);
    let qs = candidates();
    let frame = |events| render(&ctx, &qs, 920., 16., events);
    let click = |name| click_label(frame, name);
    for (id, first, second) in [(1, "中文文献", "国际文献"), (2, "国际文献", "中文文献")]
    {
        if id == 2 {
            click("文献 1");
            click("文献 2　Shared title　DOI 10.1234/art-2");
        }
        for (name, site) in SHORTCUTS {
            assert_eq!(
                urls(&click(name)),
                [site.url("Shared title", true).unwrap()]
            );
        }
        assert!(urls(&click("更多网站")).is_empty());
        let menu = frame(vec![]);
        assert!(urls(&menu).is_empty());
        assert!(label(&menu, "打开原文").unwrap().top() < label(&menu, first).unwrap().top());
        assert!(label(&menu, first).unwrap().top() < label(&menu, second).unwrap().top());
        for (_, sites) in [CHINESE, INTERNATIONAL, ECONOMICS] {
            for &(site, _) in sites {
                assert!(label(&menu, site).is_some(), "{site}");
            }
        }
        assert_eq!(
            urls(&click("打开原文")),
            [format!("https://doi.org/10.1234/art-{id}")]
        );
    }
    click("Shared title");
    let select_all = Event::Key {
        key: egui::Key::A,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    let edit = frame(vec![select_all.clone(), Event::Text("A & B".into())]);
    assert!(urls(&edit).is_empty());
    for (name, site) in SHORTCUTS {
        assert_eq!(urls(&click(name)), [site.url("A & B", false).unwrap()]);
    }
    click("更多网站");
    assert_eq!(urls(&click("打开原文")), ["https://doi.org/10.1234/art-2"]);
    for (_, sites) in [CHINESE, INTERNATIONAL, ECONOMICS] {
        for &(name, site) in sites {
            click("更多网站");
            let output = click(name);
            if matches!(site, Search::Ideas) {
                let opened = urls(&output);
                assert_eq!(opened.len(), 1);
                let url = url::Url::parse(opened[0]).unwrap();
                assert_eq!(url.scheme(), "file");
                assert_eq!(url.fragment(), Some("A%20%26%20B"));
                let file = url.to_file_path().unwrap();
                assert_eq!(
                    file,
                    std::env::current_exe()
                        .unwrap()
                        .with_file_name("CitMateData")
                        .join("ideas-search-v1.html")
                );
                assert!(!std::fs::read_to_string(file).unwrap().contains("A & B"));
            } else {
                assert_eq!(urls(&output), [site.url("A & B", false).unwrap()], "{name}");
            }
        }
    }
    click("A & B");
    let cleared = frame(vec![select_all, Event::Text("   ".into())]);
    assert!(urls(&cleared).is_empty());
    for (name, _) in SHORTCUTS {
        assert!(urls(&click(name)).is_empty());
    }
    let query = Query::keyword("引文".into(), "林远 2021".into());
    click("更多网站");
    let menu = render(&ctx, &[query], 920., 16., vec![]);
    assert!(label(&menu, "打开原文").is_none());
}
