//! 仅改变专为写入验证创建的虚构稿的文末年份。正文位置与字节长度保持相同。
use super::*;
use std::io::{Cursor, Write};

fn sample(year: u16) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(
        "word/document.xml",
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
    )
    .unwrap();
    write!(zip, r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
       <w:p><w:r><w:t>文中（林远, 2022）。</w:t></w:r></w:p>
       <w:p><w:r><w:t>参考文献</w:t></w:r></w:p>
       <w:p><w:r><w:t>林远. 市场研究[J]. 示例学报, {year}, 16(1):23-30.</w:t></w:r></w:p>
    </w:body></w:document>"#).unwrap();
    zip.finish().unwrap().into_inner()
}

fn changed_after_preview() -> (Arc<CheckedDocument>, Item, Preview, Vec<u8>) {
    let folder = tempfile::Builder::new()
        .prefix("citemate-revision-")
        .disable_cleanup(true)
        .tempdir()
        .unwrap();
    let path = folder.path().join("替换测试专用虚构稿.docx");
    let original = sample(2022);
    fs::File::create_new(&path)
        .unwrap()
        .write_all(&original)
        .unwrap();
    let stamp = fs::metadata(&path).unwrap().modified().unwrap();
    let doc = Arc::new(checked_with(&path, "经济研究"));
    assert_eq!(doc.result.stats().matched, 1);
    let item = citation_item(&doc, 0);
    let preview = request_one(&doc, item).preview.unwrap();

    let revised = sample(2023);
    assert_eq!(original.len(), revised.len());
    fs::write(&path, &revised).unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(stamp)
        .unwrap();
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), stamp);
    let now = check_document(&path, &doc.options).unwrap();
    assert_eq!(now.stats().matched, 0);
    let earlier = &doc.result.citations[0];
    assert_eq!(now.citations[0].raw, earlier.raw);
    assert_eq!(now.citations[0].span, earlier.span);
    (doc, item, preview, revised)
}

#[test]
fn equal_size_and_time_do_not_authorize_an_earlier_confirmation() {
    let (doc, _, preview, after) = changed_after_preview();
    let local = replace_docx(&after, doc.options.revision_view, &preview.edits).unwrap();
    assert_eq!(local.outcomes, [Ok(())], "只看正文会漏掉文末变化");
    assert!(
        files::checked_bytes(&doc).is_err(),
        "确认后仍能取得与原核查不同的文稿作为写入基础"
    );
    assert!(!preview.target.exists());
    assert_eq!(fs::read(&doc.input).unwrap(), after);
}

#[test]
fn equal_size_and_time_do_not_open_a_new_preview_of_the_old_result() {
    let (doc, item, preview, after) = changed_after_preview();
    let session = request_one(&doc, item);
    assert!(session.preview.is_none(), "旧结果再次进入确认框");
    assert!(session.notice.unwrap().contains("重新核查"));
    let batch = Preview::batch(preview.target.clone(), TargetMode::Copy, &doc);
    assert!(batch.err().unwrap().to_string().contains("重新核查"));
    assert!(!preview.target.exists());
    assert_eq!(fs::read(&doc.input).unwrap(), after);
}

#[test]
fn final_save_and_highlight_reject_a_changed_bibliography_even_with_fresh_bytes() {
    let (doc, _, preview, after) = changed_after_preview();
    let local = replace_docx(&after, doc.options.revision_view, &preview.edits).unwrap();
    for (target, backup) in [(&preview.target, false), (&doc.input, true)] {
        // 传入磁盘上的新内容，确认检查也会与核查当时的版本比较。
        let err = files::save(&doc, target, &after, &local.bytes, backup).unwrap_err();
        assert!(err.to_string().contains("重新核查"));
    }
    let dest = crate::job::Destination {
        path: doc.input.with_extension("marked.docx"),
        overwrite: false,
    };
    let err = doc
        .highlight(&dest, Default::default(), Default::default())
        .unwrap_err();
    assert!(err.to_string().contains("重新核查"));
    assert_eq!(
        fs::read_dir(doc.input.parent().unwrap()).unwrap().count(),
        1
    );
    assert_eq!(fs::read(&doc.input).unwrap(), after);
    let fresh = checked_with(&doc.input, "经济研究");
    assert_eq!(files::checked_bytes(&fresh).unwrap(), after);
    assert_ne!(fresh.version, doc.version);
    assert_eq!(fresh.version.len, doc.version.len);
    assert_eq!(fresh.version.modified, doc.version.modified);
}
