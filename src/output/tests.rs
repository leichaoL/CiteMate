//! 在编码途中中断，分别核对旧输出、新输出和输入文件。
use super::*;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};

fn fixture() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "citemate-output-{}-{id}-{}",
        std::process::id(),
        std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let source = dir.join("虚构输入.docx");
    fs::write(&source, b"original").unwrap();
    source
}

fn incomplete(file: &mut File) -> Result<()> {
    file.write_all(b"partial")?;
    bail!("模拟编码中断")
}

#[test]
fn interrupted_overwrite_keeps_both_the_previous_csv_and_input() {
    let input = fixture();
    let path = input.with_extension("csv");
    fs::write(&path, b"accepted").unwrap();
    let stamp = fs::metadata(&path).unwrap().modified().unwrap();
    let error = REPORT
        .prepare(&path, &input, true)
        .unwrap()
        .write(incomplete)
        .unwrap_err();
    assert!(format!("{error:#}").contains("模拟编码中断"));
    let tmp = staged(&input);
    assert!(error.to_string().contains(&tmp.display().to_string()));
    assert_eq!(fs::read(tmp).unwrap(), b"partial");
    assert_eq!(fs::read(&input).unwrap(), b"original");
    assert_eq!(fs::read(&path).unwrap(), b"accepted");
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), stamp);
}

#[test]
fn default_output_paths_keep_the_timestamp_and_extension() {
    let input = Path::new("示例.docx");
    for (kind, pattern) in [
        (REPORT, r"^示例\.reference-check-[0-9]{8}_[0-9]{6}\.csv$"),
        (
            HIGHLIGHT,
            r"^示例\.reference-highlight-[0-9]{8}_[0-9]{6}\.docx$",
        ),
    ] {
        assert!(regex::Regex::new(pattern)
            .unwrap()
            .is_match(kind.default_path(input).to_str().unwrap()));
    }
}

#[test]
fn failed_export_does_not_occupy_the_requested_name() {
    for kind in [REPORT, HIGHLIGHT] {
        let input = fixture();
        let path = kind.default_path(&input);
        kind.prepare(&path, &input, false)
            .unwrap()
            .write(incomplete)
            .unwrap_err();
        assert!(!path.exists(), "输出未完成却占用了正式路径");
        kind.prepare(&path, &input, false)
            .unwrap()
            .write(|file| Ok(file.write_all(b"final")?))
            .unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"final");
        assert_eq!(fs::read(&input).unwrap(), b"original");
    }
}

fn staged(input: &Path) -> PathBuf {
    let files = fs::read_dir(input.parent().unwrap())
        .unwrap()
        .map(|x| x.unwrap().path())
        .filter(|p| p.extension().is_some_and(|s| s == "tmp"))
        .collect::<Vec<_>>();
    assert_eq!(files.len(), 1);
    files[0].clone()
}

#[test]
fn target_created_after_preflight_is_not_covered_by_earlier_permission() {
    for overwrite in [true, false] {
        let input = fixture();
        let path = input.with_extension("csv");
        let target = REPORT.prepare(&path, &input, overwrite).unwrap();
        let err = target
            .write(|file| {
                fs::write(&path, b"someone else")?;
                file.write_all(b"mine")?;
                Ok(())
            })
            .unwrap_err();
        assert_eq!(fs::read(&path).unwrap(), b"someone else");
        let partial = staged(&input);
        assert!(err.to_string().contains(&partial.display().to_string()));
        assert_eq!(fs::read(partial).unwrap(), b"mine");
    }
}

#[test]
fn edited_moved_or_relinked_destinations_do_not_get_overwritten() {
    for change in ["edited", "replaced", "source", "moved"] {
        let input = fixture();
        let path = input.with_extension("csv");
        let backup = input.with_extension("earlier.csv");
        fs::write(&path, b"earlier").unwrap();
        let target = REPORT.prepare(&path, &input, true).unwrap();
        let err = target
            .write(|file| {
                assert_eq!(fs::read(&path)?, b"earlier");
                file.write_all(b"export")?;
                if change == "edited" {
                    fs::write(&path, b"independent edit")?;
                } else {
                    fs::rename(&path, &backup)?;
                    if change == "replaced" {
                        fs::write(&path, b"changed")?;
                        fs::File::options()
                            .write(true)
                            .open(&path)?
                            .set_modified(backup.metadata()?.modified()?)?;
                    } else if change == "source" {
                        fs::hard_link(&input, &path)?;
                    }
                }
                Ok(())
            })
            .unwrap_err();
        let why = format!("{err:#}");
        if change == "source" {
            assert!(why.contains("输入 DOCX"), "{why}");
        } else {
            assert!(why.contains("目标文件已变化"), "{why}");
        }
        match change {
            "edited" => assert_eq!(fs::read(&path).unwrap(), b"independent edit"),
            "replaced" => assert_eq!(fs::read(&path).unwrap(), b"changed"),
            "source" => assert_eq!(fs::read(&path).unwrap(), b"original"),
            _ => assert!(!path.exists()),
        }
        assert_eq!(fs::read(&input).unwrap(), b"original");
        assert_eq!(fs::read(staged(&input)).unwrap(), b"export");
    }
}

#[test]
fn replacement_of_the_staging_file_aborts_the_export() {
    let input = fixture();
    let dest = input.with_extension("csv");
    let previous = input.with_extension("old.tmp");
    let plan = REPORT.prepare(&dest, &input, false).unwrap();
    let err = plan
        .write(|file| {
            file.write_all(b"my output")?;
            let path = staged(&input);
            fs::rename(&path, &previous)?;
            fs::write(&path, b"other output")?;
            Ok(())
        })
        .unwrap_err();
    assert!(format!("{err:#}").contains("临时文件已被替换"));
    assert!(!dest.exists());
    assert_eq!(fs::read(previous).unwrap(), b"my output");
}

#[test]
fn confirmed_overwrite_switches_only_the_requested_path_on_success() {
    for kind in [REPORT, HIGHLIGHT] {
        let input = fixture();
        let path = kind.default_path(&input);
        fs::write(&path, b"saved").unwrap();
        let linked = input.with_extension("peer");
        fs::hard_link(&path, &linked).unwrap();
        assert!(kind.prepare(&path, &input, false).is_err());
        kind.prepare(&path, &input, true)
            .unwrap()
            .write(|file| {
                file.write_all(b"written")?;
                assert_eq!(fs::read(&path)?, b"saved");
                Ok(())
            })
            .unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"written");
        assert_eq!(fs::read(linked).unwrap(), b"saved");
        assert_eq!(fs::read(&input).unwrap(), b"original");
        assert_eq!(fs::read_dir(input.parent().unwrap()).unwrap().count(), 3);
    }
}

#[cfg(windows)]
#[test]
fn attached_streams_and_case_aliases_are_not_output_files() {
    let input = fixture();
    let stream = input.with_extension("docx:report.csv");
    assert!(REPORT.prepare(&stream, &input, true).is_err());
    assert!(HIGHLIGHT
        .prepare(&input.with_extension("DOCX"), &input, true)
        .is_err());
}

#[cfg(windows)]
#[test]
fn active_writers_cannot_lose_their_report_or_change_our_staged_bytes() {
    let input = fixture();
    let path = input.with_extension("csv");
    fs::write(&path, b"existing report").unwrap();
    let target = REPORT.prepare(&path, &input, true).unwrap();
    let editor = File::options().write(true).open(&path).unwrap();
    let mut writable = false;
    let result = target.write(|file| {
        file.write_all(b"my report")?;
        writable = File::options().write(true).open(staged(&input)).is_ok();
        Ok(())
    });
    drop(editor);
    assert!(result.is_err(), "仍在编辑中的报告被覆盖");
    assert!(!writable, "暂存内容可被其他写入者修改");
    assert_eq!(fs::read(path).unwrap(), b"existing report");
    assert_eq!(fs::read(staged(&input)).unwrap(), b"my report");
}

#[test]
fn same_length_and_time_cannot_hide_a_new_report() {
    let input = fixture();
    let path = input.with_extension("csv");
    fs::write(&path, b"old report").unwrap();
    let stamped = fs::metadata(&path).unwrap().modified().unwrap();
    let target = REPORT.prepare(&path, &input, true).unwrap();
    fs::write(&path, b"new report").unwrap();
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(stamped)
        .unwrap();
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), stamped);
    let result = target.write(|out| Ok(out.write_all(b"my report")?));
    assert!(result.is_err(), "同一时间的新版报告被旧授权覆盖");
    assert_eq!(fs::read(&path).unwrap(), b"new report");
    assert_eq!(fs::read(staged(&input)).unwrap(), b"my report");
    assert_eq!(fs::read(input).unwrap(), b"original");
}
