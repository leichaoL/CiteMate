//! 便携数据随程序目录移动。读取路径时不创建目录，命令行可在只读介质上核查。
use std::{fs, io, path::PathBuf};

pub fn data_dir() -> io::Result<PathBuf> {
    directory(std::env::current_exe()?.with_file_name("CitMateData"))
}

/// 保证 CitMateData 和样式库子目录都留在便携目录内。
pub(crate) fn directory(path: PathBuf) -> io::Result<PathBuf> {
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(path),
        Err(e) => return Err(e),
    };
    #[cfg(windows)]
    let linked = {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & winapi::um::winnt::FILE_ATTRIBUTE_REPARSE_POINT != 0
    };
    #[cfg(not(windows))]
    let linked = meta.is_symlink();
    if linked || !meta.is_dir() {
        return Err(io::Error::other(format!(
            "请将 {} 设为普通文件夹",
            path.file_name().unwrap().to_string_lossy()
        )));
    }
    Ok(path)
}
