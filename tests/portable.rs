//! 在异工作目录运行临时 EXE，检查只读启动、路径隔离和样式库入口。
#![cfg(windows)]

use std::{fs, process::Command};

#[test]
fn portable_cli_reads_only_the_catalog_beside_the_executable() -> std::io::Result<()> {
    let root = tempfile::tempdir()?;
    let home = root.path().join("用户");
    let old = home.join("WordReferenceChecker/csl/upstream");
    fs::create_dir_all(&old)?;
    fs::write(old.join("state.json"), "old")?;
    let bin = root.path().join("随身 目录");
    fs::create_dir(&bin)?;
    let exe = bin.join("引文助手.exe");
    fs::copy(env!("CARGO_BIN_EXE_citemate"), &exe)?;
    let data = bin.join("CitMateData");
    let other = bin.join("data/csl/upstream");
    fs::create_dir_all(&other)?;
    fs::write(other.join("state.json"), "unrelated")?;
    let search = || -> std::io::Result<String> {
        let result = Command::new(&exe)
            .current_dir(root.path())
            .env("LOCALAPPDATA", &home)
            .args(["--search-csl", "金融研究"])
            .output()?;
        assert!(result.status.success());
        assert!(String::from_utf8(result.stdout)
            .unwrap()
            .contains("zh:金融研究"));
        Ok(String::from_utf8(result.stderr).unwrap())
    };
    assert!(search()?.is_empty());
    assert!(!data.exists());
    let styles = data.join("csl/upstream");
    fs::create_dir_all(&styles)?;
    fs::write(styles.join("state.json"), "broken")?;
    assert!(search()?.contains("已使用内置样式库"));
    assert_eq!(fs::read_to_string(styles.join("state.json"))?, "broken");
    assert!(!root.path().join("CitMateData").exists());
    assert_eq!(fs::read_to_string(old.join("state.json"))?, "old");
    assert_eq!(fs::read_to_string(other.join("state.json"))?, "unrelated");
    Ok(())
}
