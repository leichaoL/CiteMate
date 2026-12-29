//! 开发时从两个已固定版本的 GitHub 存档生成运行时目录。
#[path = "../src/csl/compiler.rs"]
mod compiler;
#[path = "../src/csl/definition.rs"]
mod definition;
use anyhow::{ensure, Context, Result};
use compiler::{Builder, Library};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use zip::{write::SimpleFileOptions, ZipWriter};
fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let sources = [
        args.next().context("中文样式存档")?,
        args.next().context("国际样式存档")?,
    ]
    .map(PathBuf::from);
    let output = args.next().context("缺少目录输出路径")?;

    let mut builder = Builder::new(None);
    for (lib, file) in [Library::Chinese, Library::International]
        .into_iter()
        .zip(sources)
    {
        let rev = file
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.rsplit('-').next())
            .context("缺少存档版本号")?;
        ensure!(
            rev.len() == 40 && rev.bytes().all(|b| b.is_ascii_hexdigit()),
            "源版本无效"
        );
        builder.archive(lib, rev, File::open(&file)?)?;
    }
    let catalog = builder.finish()?.data;
    let mut counts = BTreeMap::new();
    for e in &catalog.entries {
        *counts
            .entry((e.key.split(':').next().unwrap(), e.reason.as_str()))
            .or_insert(0usize) += 1;
    }
    println!(
        "{} 份，{} 组规则，{counts:?}",
        catalog.entries.len(),
        catalog.profiles.len()
    );
    let mut out = ZipWriter::new(File::create(output)?);
    out.start_file(
        "catalog.json",
        SimpleFileOptions::default()
            // 固定 ZIP 的创建系统标记，确保在 Windows 上也能复建原包。
            .system(zip::System::Unix)
            .compression_method(zip::CompressionMethod::Deflated)
            .last_modified_time(zip::DateTime::default()),
    )?;
    out.write_all(&serde_json::to_vec(&catalog)?)?;
    out.finish()?;
    Ok(())
}
