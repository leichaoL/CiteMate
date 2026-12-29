//! 仅在用户执行替换或撤销时提交完整文稿。核查和导出继续走原有只读路径。
use crate::job::CheckedDocument;
use anyhow::{ensure, Context, Result};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[cfg(windows)]
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
#[cfg(windows)]
use winapi::um::winnt::{FILE_ATTRIBUTE_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ};

const CHANGED: &str = "文稿自核查后已变化，请按 F5 重新核查。";
const BUSY: &str = "无法锁定文稿，请保存并关闭 Word 中的文稿，确认文件权限后重试。";

fn ordinary_path(path: &Path) -> Result<()> {
    ensure!(
        path.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("docx")),
        "请选择 .docx 文稿。"
    );
    #[cfg(windows)]
    ensure!(
        !path.components().any(
            |c| matches!(c, std::path::Component::Normal(n) if n.as_encoded_bytes().contains(&b':'))
        ),
        "请选择普通文稿文件，不能使用附加数据流。"
    );
    for dir in std::path::absolute(path)?.ancestors().skip(1) {
        let metadata = fs::symlink_metadata(dir)?;
        ensure!(
            !redirected(&metadata),
            "文稿目录包含链接，请直接选择实际目录。"
        );
    }
    Ok(())
}

fn redirected(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(unix)]
    {
        metadata.is_symlink()
    }
}

// 比对句柄和当前路径的身份，防止检查时文件被换名或改成链接。
fn verify_identity(path: &Path, file: &File) -> Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    ensure!(
        metadata.is_file() && !redirected(&metadata),
        "请直接选择实际文稿，不能修改链接。"
    );
    #[cfg(windows)]
    {
        // 仅读取属性，不与本次持有的独占读写句柄冲突。
        let current = File::options().access_mode(0).open(path)?;
        let here = winapi_util::file::information(&current)?;
        let held = winapi_util::file::information(file)?;
        ensure!(
            held.number_of_links() == 1,
            "文稿存在硬链接，请先另存为独立文件。"
        );
        ensure!(
            (here.volume_serial_number(), here.file_index())
                == (held.volume_serial_number(), held.file_index()),
            CHANGED
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let held = file.metadata()?;
        ensure!(held.nlink() == 1, "文稿存在硬链接，请先另存为独立文件。");
        ensure!(
            (metadata.dev(), metadata.ino()) == (held.dev(), held.ino()),
            CHANGED
        );
    }
    Ok(())
}

fn verify(doc: &CheckedDocument, file: &File) -> Result<()> {
    verify_identity(&doc.input, file)?;
    let metadata = file.metadata()?;
    ensure!(
        metadata.len() == doc.version.len && metadata.modified()? == doc.version.modified,
        CHANGED
    );
    Ok(())
}

fn snapshot(doc: &CheckedDocument, updating: bool) -> Result<(File, Vec<u8>)> {
    ordinary_path(&doc.input)?;
    let mut options = File::options();
    options.read(true).write(updating);
    #[cfg(windows)]
    {
        // 只读时禁止改名与写入。原位提交保留改名权，直至同目录的原子切换结束。
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(if updating {
                FILE_SHARE_DELETE
            } else {
                FILE_SHARE_READ
            });
    }
    let mut file = options.open(&doc.input).context(BUSY)?;
    if updating {
        file.try_lock().context(BUSY)?;
    } else {
        file.try_lock_shared().context(BUSY)?;
    }
    verify(doc, &file)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).context("无法读取文稿。")?;
    ensure!(doc.version.matches_bytes(&bytes), CHANGED);
    verify(doc, &file)?;
    Ok((file, bytes))
}

pub(super) fn checked_bytes(doc: &CheckedDocument) -> Result<Vec<u8>> {
    Ok(snapshot(doc, false)?.1)
}

fn stage(
    target: &Path,
    write: impl FnOnce(&mut File) -> std::io::Result<()>,
) -> Result<tempfile::NamedTempFile> {
    let mut options = File::options();
    options.write(true).create_new(true);
    #[cfg(windows)]
    options.share_mode(FILE_SHARE_DELETE);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut staged = tempfile::Builder::new()
        .prefix(".citemate-")
        .suffix(".tmp")
        .disable_cleanup(true)
        .make_in(target.parent().unwrap(), |path| options.open(path))
        .with_context(|| format!("无法在目标目录暂存文稿 {}", target.display()))?;
    write(staged.as_file_mut())
        .and_then(|()| staged.as_file().sync_all())
        .with_context(|| format!("文稿写入未完成，临时文件位于 {}", staged.path().display()))?;
    Ok(staged)
}

fn write_new(path: &Path, write: impl FnOnce(&mut File) -> std::io::Result<()>) -> Result<File> {
    ensure!(
        !path.try_exists()?,
        "文件已存在，请重新预览。{}",
        path.display()
    );
    let staged = stage(path, write)?;
    let tmp = staged.path().to_owned();
    let commit = || -> Result<File> {
        verify_identity(&tmp, staged.as_file())?;
        Ok(staged.persist_noclobber(path).map_err(|e| e.error)?)
    };
    commit().with_context(|| {
        format!(
            "未能新建 {}，临时文件位于 {}",
            path.display(),
            tmp.display()
        )
    })
}

pub(super) fn save(
    doc: &CheckedDocument,
    target: &Path,
    before: &[u8],
    after: &[u8],
    backup: bool,
) -> Result<Option<PathBuf>> {
    ensure!(!after.is_empty(), "没有可写入的文稿内容。");
    let updating = target == doc.input;
    let (source, current) = snapshot(doc, updating)?;
    ensure!(before == current, CHANGED);
    if !updating {
        ordinary_path(target)?;
        write_new(target, |file| file.write_all(after))?;
        return Ok(None);
    }

    let staged = stage(target, |file| file.write_all(after))?;
    let temp = staged.path().to_owned();
    let commit = || -> Result<Option<PathBuf>> {
        let saved = if backup {
            let stamp = time::OffsetDateTime::now_local()
                .context("无法获取备份文件的本地时间")?
                .format(time::macros::format_description!(
                    "[year][month][day]-[hour][minute][second]-[subsecond digits:9]"
                ))?;
            let name = target.with_extension(format!("修改前备份-{stamp}.docx"));
            let file = write_new(&name, |file| file.write_all(before))?;
            Some((name, file))
        } else {
            None
        };

        verify_identity(&temp, staged.as_file())?;
        verify(doc, &source)?;
        // 更新时源文件仍持有独占锁，沿用标准库在 Windows 上的改名提交。
        fs::rename(&temp, target)?;
        Ok(saved.map(|(name, _)| name))
    };
    commit().with_context(|| {
        format!(
            "未能更新 {}，临时文件位于 {}",
            target.display(),
            temp.display()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::version;
    use std::io::Cursor;

    fn manuscript(year: u16) -> Vec<u8> {
        let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
        out.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        write!(out, r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
          <w:p><w:r><w:t>例文（林远，{year}）。</w:t></w:r></w:p>
          <w:p><w:r><w:t>参考文献</w:t></w:r></w:p>
          <w:p><w:r><w:t>林远，{year}：《示例》，《示例学报》第2期。</w:t></w:r></w:p>
        </w:body></w:document>"#).unwrap();
        out.finish().unwrap().into_inner()
    }

    fn sample() -> (CheckedDocument, Vec<u8>) {
        let stamp = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("wrc-edit-{}-{stamp}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let input = dir.join("虚构样稿.docx");
        let bytes = manuscript(2021);
        File::create_new(&input).unwrap().write_all(&bytes).unwrap();
        let options = Default::default();
        let result = citemate::check_document(&input, &options).unwrap();
        let version = version(&input).unwrap();
        (
            CheckedDocument {
                input,
                result,
                options,
                version,
            },
            bytes,
        )
    }

    #[test]
    fn interrupted_copy_or_backup_never_uses_the_final_docx_name() {
        for name in ["修订副本.docx", "原稿.修改前备份-20261227.docx"] {
            let (doc, before) = sample();
            let target = doc.input.with_file_name(name);
            let error = write_new(&target, |file| {
                file.write_all(b"partial")?;
                Err(std::io::Error::other("模拟文稿写入中断"))
            })
            .unwrap_err();
            assert!(format!("{error:#}").contains("模拟文稿写入中断"));
            assert!(!target.exists(), "写入中断后仍留下不完整的 {name}");
            let remaining = fs::read_dir(target.parent().unwrap())
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| *p != doc.input)
                .collect::<Vec<_>>();
            assert_eq!(remaining.len(), 1);
            let tmp = &remaining[0];
            assert_eq!(tmp.extension().unwrap(), "tmp");
            assert!(error.to_string().contains(&tmp.display().to_string()));
            assert_eq!(fs::read(tmp).unwrap(), b"partial");
            assert_eq!(fs::read(&doc.input).unwrap(), before);
            assert_eq!(version(&doc.input).unwrap(), doc.version);
            write_new(&target, |file| file.write_all(&before)).unwrap();
            assert_eq!(fs::read(&target).unwrap(), before);
        }
    }

    #[test]
    fn copy_claimed_while_writing_keeps_the_other_file() {
        let (doc, before) = sample();
        let target = doc.input.with_file_name("已占用.docx");
        let error = write_new(&target, |file| {
            file.write_all(&before)?;
            fs::write(&target, b"reserved")
        })
        .unwrap_err();
        let tmp = fs::read_dir(target.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.extension().is_some_and(|s| s == "tmp"))
            .unwrap();
        assert!(error.to_string().contains(&tmp.display().to_string()));
        assert_eq!(fs::read(&target).unwrap(), b"reserved");
        assert_eq!(fs::read(tmp).unwrap(), before);
        assert_eq!(version(&doc.input).unwrap(), doc.version);
    }

    #[test]
    fn copy_is_create_only_and_requires_the_checked_source() {
        let (mut doc, before) = sample();
        let after = manuscript(2022);
        let target = doc.input.with_file_name("修订副本.docx");
        assert_eq!(checked_bytes(&doc).unwrap(), before);
        assert!(save(&doc, &target, &after, &before, false).is_err());
        assert!(!target.exists());
        assert_eq!(save(&doc, &target, &before, &after, false).unwrap(), None);
        assert!(save(&doc, &target, &before, &before, false).is_err());
        assert_eq!(fs::read(&target).unwrap(), after);
        assert_eq!(version(&doc.input).unwrap(), doc.version);
        assert_eq!(fs::read(&doc.input).unwrap(), before);
        doc.version.len += 1;
        assert!(checked_bytes(&doc).is_err());
        assert!(save(&doc, &doc.input, &before, &after, true).is_err());
        assert_eq!(fs::read(&doc.input).unwrap(), before);
    }

    #[test]
    fn successive_updates_keep_distinct_backups_and_undo_checks_content() {
        let (mut doc, old) = sample();
        let first = manuscript(2022);
        let second = manuscript(2023);
        let a = save(&doc, &doc.input, &old, &first, true).unwrap().unwrap();
        doc.version = version(&doc.input).unwrap();
        assert_eq!(checked_bytes(&doc).unwrap(), first);
        let b = save(&doc, &doc.input, &first, &second, true)
            .unwrap()
            .unwrap();
        assert_ne!(a, b);
        assert_eq!(fs::read(a).unwrap(), old);
        assert_eq!(fs::read(b).unwrap(), first);
        doc.version = version(&doc.input).unwrap();
        assert!(save(&doc, &doc.input, &first, &old, false).is_err());
        assert_eq!(checked_bytes(&doc).unwrap(), second);
        assert_eq!(
            save(&doc, &doc.input, &second, &first, false).unwrap(),
            None
        );
        assert_eq!(fs::read(&doc.input).unwrap(), first);
    }

    #[test]
    fn locked_and_linked_inputs_are_left_intact() {
        let (doc, old) = sample();
        let after = manuscript(2022);
        let lock = File::open(&doc.input).unwrap();
        lock.try_lock().unwrap();
        assert!(checked_bytes(&doc).is_err());
        assert!(save(&doc, &doc.input, &old, &after, true).is_err());
        drop(lock);
        let linked = doc.input.with_file_name("链接.docx");
        fs::hard_link(&doc.input, &linked).unwrap();
        assert!(checked_bytes(&doc).is_err());
        assert!(save(&doc, &doc.input, &old, &after, true).is_err());
        assert_eq!(fs::read(linked).unwrap(), old);
        assert_eq!(version(&doc.input).unwrap(), doc.version);
    }
}
