//! CSV 与高亮稿共享的命名、预检和写入保护。
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use anyhow::{bail, ensure, Context, Result};
use sha2::{Digest, Sha256};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
pub(crate) struct Output {
    label: &'static str,
    suffix: &'static str,
    extension: &'static str,
}

pub(crate) const REPORT: Output = Output {
    label: "报告",
    suffix: "reference-check",
    extension: "csv",
};
pub(crate) const HIGHLIGHT: Output = Output {
    label: "高亮文件",
    suffix: "reference-highlight",
    extension: "docx",
};

impl Output {
    pub fn default_path(&self, input: &Path) -> PathBuf {
        let timestamp = time::OffsetDateTime::now_local()
            .expect("无法获取本地时间")
            .format(time::macros::format_description!(
                "[year][month][day]_[hour][minute][second]"
            ))
            .expect("输出文件名时间格式有效");
        let stem = input.file_stem().and_then(|v| v.to_str()).unwrap_or("文稿");
        input.with_file_name(format!(
            "{stem}.{}-{timestamp}.{}",
            self.suffix, self.extension
        ))
    }

    pub fn preflight(&self, output: &Path, input: &Path, overwrite: bool) -> Result<()> {
        self.prepare(output, input, overwrite).map(drop)
    }

    pub fn prepare(&self, output: &Path, input: &Path, overwrite: bool) -> Result<PreparedOutput> {
        if output == input {
            bail!("{}路径不能与输入 DOCX 相同，以防覆盖原文稿。", self.label)
        }
        #[cfg(windows)]
        if output.components().any(|part| matches!(part, std::path::Component::Normal(n) if n.as_encoded_bytes().contains(&b':'))) {
            bail!("请选择普通{}文件，不能使用附加数据流。", self.label)
        }
        if output
            .extension()
            .is_none_or(|ext| !ext.eq_ignore_ascii_case(self.extension))
        {
            bail!("{}路径必须以 .{} 结尾。", self.label, self.extension)
        }
        let previous = self.target(output, input, overwrite)?;
        Ok(PreparedOutput {
            kind: *self,
            input: input.to_owned(),
            path: output.to_owned(),
            previous,
        })
    }

    fn target(&self, output: &Path, input: &Path, overwrite: bool) -> Result<Option<FileStamp>> {
        let meta = match fs::symlink_metadata(output) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => {
                return Err(e)
                    .with_context(|| format!("无法检查{}：{}", self.label, output.display()))
            }
        };
        if !overwrite {
            bail!(
                "{}已存在：{}，请更换输出路径或确认覆盖。",
                self.label,
                output.display()
            )
        }
        ensure!(
            meta.is_file() && !meta.permissions().readonly(),
            "请选择普通可写的{}文件：{}",
            self.label,
            output.display()
        );
        let mut file = File::open(output)
            .with_context(|| format!("无法检查{}：{}", self.label, output.display()))?;
        let source =
            File::open(input).with_context(|| format!("无法打开输入文件：{}", input.display()))?;
        let id = file_id(&file)?;
        ensure!(
            id != file_id(&source)?,
            "{}路径不能与输入 DOCX 相同，以防覆盖原文稿。",
            self.label
        );
        let info = file.metadata()?;
        let mut hash = Sha256::new();
        std::io::copy(&mut file, &mut hash)
            .with_context(|| format!("无法核对原有{}：{}", self.label, output.display()))?;
        Ok(Some(FileStamp {
            id,
            len: info.len(),
            modified: info.modified()?,
            digest: hash.finalize().into(),
        }))
    }
}

#[derive(PartialEq, Eq)]
struct FileStamp {
    id: (u64, u64),
    len: u64,
    modified: std::time::SystemTime,
    digest: [u8; 32],
}

pub(crate) struct PreparedOutput {
    kind: Output,
    input: PathBuf,
    path: PathBuf,
    previous: Option<FileStamp>,
}

impl PreparedOutput {
    pub fn write(self, encode: impl FnOnce(&mut File) -> Result<()>) -> Result<PathBuf> {
        let label = self.kind.label;
        let dir = self.path.parent().unwrap();
        fs::create_dir_all(dir)
            .with_context(|| format!("无法创建{label}目录：{}", dir.display()))?;
        let mut staged = tempfile::Builder::new()
            .prefix(".citemate-")
            .suffix(".tmp")
            .disable_cleanup(true)
            .make_in(dir, create_staged)
            .with_context(|| format!("无法在目标目录暂存{label}：{}", self.path.display()))?;
        let name = staged.path().to_owned();
        encode(staged.as_file_mut())
            .and_then(|()| Ok(staged.as_file().sync_all()?))
            .with_context(|| format!("{label}写入未完成，临时文件位于 {}", name.display()))?;
        self.commit(staged).with_context(|| {
            format!(
                "未能保存{label}到 {}，临时路径为 {}",
                self.path.display(),
                name.display()
            )
        })?;
        Ok(self.path)
    }

    fn commit(&self, staged: tempfile::NamedTempFile) -> Result<()> {
        // 只允许提交本次写完的文件，覆盖授权仅针对预检时的目标版本。
        let current = File::open(staged.path())?;
        ensure!(
            fs::symlink_metadata(staged.path())?.is_file()
                && file_id(&current)? == file_id(staged.as_file())?,
            "临时文件已被替换，请重新导出。"
        );
        if self.previous.is_some() {
            ensure!(
                self.kind.target(&self.path, &self.input, true)? == self.previous,
                "目标文件已变化，请核对后重新导出。"
            );
            staged.persist(&self.path)?;
        } else {
            staged.persist_noclobber(&self.path)?;
        }
        Ok(())
    }
}

fn create_staged(path: &Path) -> std::io::Result<File> {
    let mut options = File::options();
    options.read(true).write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use winapi::um::winnt::{FILE_SHARE_DELETE, FILE_SHARE_READ};
        // 允许核对身份与改名提交，写入只通过当前句柄。
        options.share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

#[cfg(windows)]
fn file_id(file: &File) -> std::io::Result<(u64, u64)> {
    let info = winapi_util::file::information(file)?;
    Ok((info.volume_serial_number(), info.file_index()))
}

#[cfg(unix)]
fn file_id(file: &File) -> std::io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let info = file.metadata()?;
    Ok((info.dev(), info.ino()))
}
