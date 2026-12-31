//! 从真实导出按钮取回新副本，核对正文标记、批注和当前核查结果。
use super::*;
use std::io::{Read, Write};

fn draft(text: &str) -> PathBuf {
    let path = exercise_manuscript(text);
    let file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    let mut zip = zip::ZipWriter::new_append(file).unwrap();
    zip.start_file(
        "[Content_Types].xml",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#).unwrap();
    zip.finish().unwrap();
    path
}

fn exported(path: &Path, ext: &str) -> PathBuf {
    let outputs: Vec<_> = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p != path && p.extension() == Some(std::ffi::OsStr::new(ext)))
        .collect();
    assert_eq!(outputs.len(), 1);
    outputs.into_iter().next().unwrap()
}

fn part(path: &Path, name: &str) -> String {
    let mut zip = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let mut xml = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut xml).unwrap();
    xml
}

fn inspect(w: &mut Window, comments: bool, only: bool) {
    let doc = w.checked_document();
    let input = &doc.input;
    let (start, end) = doc.result.citations[1].span.unwrap();
    let problem = &doc.result.citations[1].paragraph.text[start..end];
    w.key(Modifiers::CTRL, Key::S);
    w.label("添加问题批注");
    w.label("仅高亮问题引文");
    if comments {
        w.click("添加问题批注");
    }
    if only {
        w.click("仅高亮问题引文");
    }
    w.click("CSV 明细");
    w.click("导出");
    w.label("导出完成");
    w.click("完成");
    let copy = exported(input, "docx");
    let xml = part(&copy, "word/document.xml");
    let body = roxmltree::Document::parse(&xml).unwrap();
    let mut marked = vec![];
    let mut in_comment = false;
    let mut anchor = String::new();
    for n in body.descendants().filter(|n| n.is_element()) {
        match n.tag_name().name() {
            "commentRangeStart" => in_comment = true,
            "commentRangeEnd" => in_comment = false,
            "t" if in_comment => anchor.push_str(n.text().unwrap()),
            "r" if n.descendants().any(|d| d.has_tag_name("shd")) => marked.push(
                n.descendants()
                    .find(|d| d.has_tag_name("t"))
                    .unwrap()
                    .text()
                    .unwrap(),
            ),
            _ => {}
        }
    }
    assert_eq!(marked.len(), if only { 1 } else { 2 });
    assert_eq!(*marked.last().unwrap(), problem);
    assert_eq!(anchor, if comments { problem } else { "" });
    if comments {
        let xml = part(&copy, "word/comments.xml");
        assert!(xml.contains("引文助手"));
        assert_eq!(xml.matches("<w:comment ").count(), 1);
        assert!(part(&copy, "word/_rels/document.xml.rels").contains("comments.xml"));
        assert!(part(&copy, "[Content_Types].xml").contains("/word/comments.xml"));
    } else {
        let zip = zip::ZipArchive::new(fs::File::open(&copy).unwrap()).unwrap();
        assert!(!zip.file_names().any(|p| p.unwrap() == "word/comments.xml"));
    }
    let expected = input.with_extension("expected.csv");
    let report = exported(input, "csv");
    citemate::write_report(&doc.result.rows, &expected, input, false).unwrap();
    assert_eq!(fs::read(report).unwrap(), fs::read(expected).unwrap());
    assert_eq!(crate::job::version(input).unwrap(), doc.version);
}

#[test]
fn word_export_options_are_independent_and_ignore_the_list_filter() {
    for (comments, only, theme) in [
        (false, false, Theme::Light),
        (true, false, Theme::Dark),
        (false, true, Theme::Dark),
        (true, true, Theme::Light),
    ] {
        let path =
            draft("研究（林远，2019）。\n对照（陈禾，2021）。\n参考文献\n林远，2019，《春山》。");
        let mut w = Window::setup(egui::vec2(920., 700.), theme, 18);
        w.frame(vec![]);
        w.drop_manuscript(&path);
        w.click("开始核查");
        w.key(Modifiers::NONE, Key::Space);
        w.click("只看待复核");
        inspect(&mut w, comments, only);
        let recovered =
            citemate::check_document(&exported(&path, "docx"), &w.checked_document().options)
                .unwrap();
        assert_eq!(recovered.stats(), w.checked_document().result.stats());
    }
}

#[test]
fn word_export_uses_the_confirmed_correction_without_rereading_the_draft() {
    let path =
        draft("详见林远〔2019：17–19〕。\n对照（陈禾，2021）。\n参考文献\n林远，2019，《春山》。");
    let mut w = Window::setup(egui::vec2(1080., 840.), Theme::Dark, 16);
    w.frame(vec![]);
    w.drop_manuscript(&path);
    w.click("开始核查");
    assert_eq!(w.checked_document().result.stats().matched, 0);
    w.click("疑似漏识别 1 处");
    w.click("确认为引文");
    assert_eq!(w.checked_document().result.stats().matched, 1);
    w.key(Modifiers::NONE, Key::Escape);
    inspect(&mut w, true, false);
}
