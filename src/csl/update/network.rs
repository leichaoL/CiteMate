//! 所有 URI 均由固定仓库、版本及经校验的文件名拼出，不访问 XML 内的链接。
use super::{valid_key, Channel, Library};
use crate::csl::compiler::{Builder, Collection, MAX_XML};
use crate::csl::StyleEntry;
use anyhow::{bail, ensure, Context, Result};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use std::io::Cursor;

impl Library {
    pub fn label(self) -> &'static str {
        match self {
            Self::Chinese => "中文社区",
            Self::International => "国际 CSL",
        }
    }

    fn owner(self) -> &'static str {
        match self {
            Self::Chinese => "zotero-chinese",
            Self::International => "citation-style-language",
        }
    }

    pub(super) fn branch(self) -> &'static str {
        match self {
            Self::Chinese => "main",
            Self::International => "master",
        }
    }

    pub(super) fn from_key(key: &str) -> Result<Self> {
        ensure!(valid_key(key), "请输入以 zh: 或 intl: 开头的完整样式键");
        Ok(if key.starts_with("zh:") {
            Self::Chinese
        } else {
            Self::International
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Endpoint {
    Head,
    Archive,
    Raw,
    Contents,
    Cdn,
    Fastly,
    Gcore,
    #[cfg(test)]
    Local,
}

pub(super) struct Request {
    pub endpoint: Endpoint,
    pub path: String,
    pub limit: usize,
}

impl Request {
    pub fn host(&self) -> &'static str {
        match self.endpoint {
            Endpoint::Head | Endpoint::Contents => "api.github.com",
            Endpoint::Archive => "codeload.github.com",
            Endpoint::Raw => "raw.githubusercontent.com",
            Endpoint::Cdn => "cdn.jsdelivr.net",
            Endpoint::Fastly => "fastly.jsdelivr.net",
            Endpoint::Gcore => "gcore.jsdelivr.net",
            #[cfg(test)]
            Endpoint::Local => "127.0.0.1",
        }
    }
}
pub(super) type Fetch<'a> = &'a dyn Fn(&Request) -> Result<Vec<u8>>;

fn version_request(lib: Library) -> Request {
    Request {
        endpoint: Endpoint::Head,
        path: format!("/repos/{}/styles/commits/HEAD", lib.owner()),
        limit: 4 << 20,
    }
}

pub(super) fn head(lib: Library, fetch: Fetch<'_>) -> Result<String> {
    revision(&fetch(&version_request(lib))?)
}

fn revision(bytes: &[u8]) -> Result<String> {
    #[derive(serde::Deserialize)]
    struct Commit {
        sha: String,
    }
    let Commit { sha } = serde_json::from_slice(bytes).context("无法读取 GitHub 版本")?;
    ensure!(super::hex(&sha, 40), "无效的 GitHub 版本号");
    Ok(sha)
}

pub(super) fn archive(
    lib: Library,
    rev: &str,
    entries: &[StyleEntry],
    fetch: Fetch<'_>,
) -> Result<(Collection, usize)> {
    let bytes = fetch(&Request {
        endpoint: Endpoint::Archive,
        path: format!("/{}/styles/zip/{rev}", lib.owner()),
        limit: 64 << 20,
    })?;
    let mut builder = Builder::new(Some(entries));
    builder.archive(lib, rev, Cursor::new(&bytes))?;
    Ok((builder.finish()?, bytes.len()))
}

pub(super) struct Download {
    pub collection: Collection,
    pub bytes: usize,
    pub via: String,
}

struct Files<'a> {
    lib: Library,
    rev: String,
    endpoints: &'static [Endpoint],
    fetch: Fetch<'a>,
    bytes: usize,
    hosts: Vec<&'static str>,
}

impl Files<'_> {
    fn get(&mut self, rel: &str) -> Result<String> {
        let repo = self.lib.owner();
        let rev = &self.rev;
        const ESCAPE: &percent_encoding::AsciiSet = &NON_ALPHANUMERIC
            .remove(b'/')
            .remove(b'-')
            .remove(b'.')
            .remove(b'_');
        let path = utf8_percent_encode(rel, ESCAPE).to_string();
        let mut errors = Vec::new();
        for &endpoint in self.endpoints {
            let path = match endpoint {
                Endpoint::Raw => format!("/{repo}/styles/{rev}/{path}"),
                Endpoint::Contents => format!("/repos/{repo}/styles/contents/{path}?ref={rev}"),
                Endpoint::Cdn | Endpoint::Fastly | Endpoint::Gcore => {
                    format!("/gh/{repo}/styles@{rev}/{path}")
                }
                _ => unreachable!(),
            };
            let req = Request {
                endpoint,
                path,
                limit: MAX_XML,
            };
            match (self.fetch)(&req) {
                Ok(bytes) => {
                    self.bytes += bytes.len();
                    if !self.hosts.contains(&req.host()) {
                        self.hosts.push(req.host())
                    }
                    return String::from_utf8(bytes).context("样式文件不是 UTF-8");
                }
                Err(e) if e.is::<super::native::NotFound>() => return Err(e),
                Err(e) => errors.push(format!("{e:#}")),
            }
        }
        bail!("无法获取 {rel}。{}", errors.join("。"))
    }
}

pub(super) fn single(
    key: &str,
    entries: &[StyleEntry],
    channel: Channel,
    fetch: Fetch<'_>,
) -> Result<Download> {
    use Endpoint::*;
    let lib = Library::from_key(key)?;
    let slug = key.split_once(':').unwrap().1;
    const CDN: &[Endpoint] = &[Cdn, Fastly, Gcore];
    let mut note = String::new();
    let (rev, endpoints) = match channel {
        Channel::JsDelivr => (lib.branch().to_owned(), CDN),
        Channel::GitHub => (head(lib, fetch)?, &[Raw, Contents][..]),
        Channel::Auto => match fetch(&version_request(lib)) {
            Ok(bytes) => (revision(&bytes)?, &[Raw, Contents, Cdn, Fastly, Gcore][..]),
            Err(e) => {
                note = format!("GitHub 版本查询失败，已切换到 jsDelivr。{e:#}\n");
                (lib.branch().to_owned(), CDN)
            }
        },
    };
    let mut files = Files {
        lib,
        rev,
        endpoints,
        fetch,
        bytes: 0,
        hosts: vec![],
    };
    let primary = match lib {
        Library::Chinese => format!("src/{slug}/{slug}.csl"),
        Library::International => format!("{slug}.csl"),
    };
    let dependent = format!("dependent/{slug}.csl");
    let mut rel = if lib == Library::International
        && entries.iter().any(|e| e.key == key && e.path == dependent)
    {
        &dependent
    } else {
        &primary
    };
    let xml = match files.get(rel) {
        Err(e) if e.is::<super::native::NotFound>() && lib == Library::International => {
            rel = if rel == &primary {
                &dependent
            } else {
                &primary
            };
            files.get(rel)?
        }
        result => result?,
    };
    let mut builder = Builder::new(Some(entries));
    if let Some(parent) = builder.add(lib, &files.rev, rel, xml)? {
        let id = parent.strip_prefix("intl:").context("无效的父样式")?;
        let path = format!("{id}.csl");
        let xml = files
            .get(&path)
            .with_context(|| format!("缺少父样式 {parent}"))?;
        ensure!(
            builder.add(lib, &files.rev, &path, xml)?.is_none(),
            "期刊的父样式必须是独立样式"
        );
    }
    let collection = builder.finish()?;
    let entry = &collection.data.entries[0];
    ensure!(
        entry.key == key && entry.available(),
        "该期刊暂不能核查。{}",
        entry.reason
    );
    Ok(Download {
        collection,
        bytes: files.bytes,
        via: note + &files.hosts.join("、"),
    })
}
