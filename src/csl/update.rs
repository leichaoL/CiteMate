//! 手动获取上游样式，确认后原子保存，下一次启动再启用。
mod native;
mod network;
mod store;
pub use super::compiler::Library;
use super::{
    catalog,
    compiler::{valid_slug, Collection},
    render::{self, Source},
    CslCatalog,
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, OnceLock},
};
use store::Store;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Channel {
    #[default]
    Auto,
    GitHub,
    JsDelivr,
}

#[derive(Debug, Clone)]
pub enum Target {
    All,
    Library(Library),
    Style(String),
}
const LIBRARIES: [Library; 2] = [Library::Chinese, Library::International];

pub fn valid_key(key: &str) -> bool {
    key.split_once(':')
        .is_some_and(|(tag, slug)| matches!(tag, "zh" | "intl") && valid_slug(slug))
}

fn hex(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Cache {
    id: String,
    rev: String,
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Selection {
    libraries: [Option<Cache>; 2],
    items: BTreeMap<String, Cache>,
}

struct Original {
    xml: Arc<str>,
    language: Option<String>,
    revision: String,
}

struct Installed {
    selection: Selection,
    catalog: CslCatalog,
    originals: HashMap<String, Original>,
}

fn intern<T: Clone + Eq>(items: &mut Vec<T>, value: &T) -> usize {
    if let Some(n) = items.iter().position(|i| i == value) {
        return n;
    }
    items.push(value.clone());
    items.len() - 1
}

impl Installed {
    fn embedded() -> Self {
        Self {
            selection: Selection::default(),
            catalog: CslCatalog::new(catalog::embedded()),
            originals: HashMap::new(),
        }
    }

    fn overlay(
        &mut self,
        lib: Library,
        key: Option<&str>,
        rev: &str,
        collection: Collection,
    ) -> Result<()> {
        let Collection {
            data,
            originals,
            languages,
        } = collection;
        let catalog = &mut self.catalog.data;
        let i = lib.index();
        ensure!(
            data.sources[i] == rev && (hex(rev, 40) || (key.is_some() && rev == lib.branch())),
            "样式库版本无效"
        );
        let prefix = format!("{}:", lib.tag());
        if let Some(k) = key {
            ensure!(
                data.entries
                    .first()
                    .is_some_and(|s| s.key == k && s.available()),
                "找不到目标期刊"
            );
            catalog.entries.retain(|s| s.key != k);
        } else {
            ensure!(!data.entries.is_empty(), "空样式库");
            catalog.entries.retain(|s| !s.key.starts_with(&prefix));
            catalog.sources[i] = rev.to_owned();
        }
        // 同一父样式的期刊共用原文。单项更新只覆盖指定键，包括其专用的父样式版本。
        let xml: HashMap<_, Arc<str>> = originals.into_iter().map(|(k, v)| (k, v.into())).collect();
        let profiles: Vec<_> = data
            .profiles
            .iter()
            .map(|p| intern(&mut catalog.profiles, p))
            .collect();
        let bibs: Vec<_> = data
            .bibliographies
            .iter()
            .map(|b| intern(&mut catalog.bibliographies, b))
            .collect();
        for mut entry in data.entries {
            if key.is_some_and(|k| entry.key != k) {
                continue;
            }
            ensure!(
                entry.key.starts_with(&prefix) && valid_key(&entry.key),
                "缓存的样式键无效"
            );
            if let Some(n) = entry.profile {
                entry.profile = Some(*profiles.get(n).context("核查规则索引无效")?);
            }
            if let Some(n) = entry.bib {
                entry.bib = Some(*bibs.get(n).context("文末规则索引无效")?);
            }
            let original = xml
                .get(entry.parent.as_ref().unwrap_or(&entry.key))
                .context("缺少样式原文")?;
            self.originals.insert(
                entry.key.clone(),
                Original {
                    xml: original.clone(),
                    language: languages.get(&entry.key).cloned(),
                    revision: rev.to_owned(),
                },
            );
            catalog.entries.push(entry);
        }
        Ok(())
    }

    fn changes(
        &self,
        lib: Library,
        key: Option<&str>,
        next: &Collection,
    ) -> Result<(usize, usize, usize)> {
        let mut old: HashMap<_, _> = self
            .catalog
            .entries()
            .iter()
            .filter(|s| {
                s.is_chinese() == (lib == Library::Chinese) && key.is_none_or(|k| s.key == k)
            })
            .map(|s| (s.key.as_str(), s))
            .collect();
        let mut added = 0;
        let mut changed = 0;
        let mut builtins = render::Originals::default();
        for entry in &next.data.entries {
            if key.is_some_and(|k| entry.key != k) {
                continue;
            }
            let Some(prev) = old.remove(entry.key.as_str()) else {
                added += 1;
                continue;
            };
            let parent = entry.parent.as_ref().unwrap_or(&entry.key);
            let xml = &next.originals[parent];
            let lang = next.languages.get(&entry.key);
            // 规则索引只在各自的目录中有意义。比较标题、署名、父键等信息和用于排版的原文。
            let mut meta = entry.clone();
            meta.profile = prev.profile;
            meta.bib = prev.bib;
            let different = if let Some(saved) = self.originals.get(&entry.key) {
                saved.xml.as_ref() != xml || saved.language.as_ref() != lang
            } else if prev.available() && prev.parent == entry.parent {
                builtins.get(parent)? != xml
                    || render::dependent_language(&entry.key).as_ref() != lang
            } else {
                false
            };
            if &meta != prev || different {
                changed += 1
            }
        }
        Ok((added, changed, old.len()))
    }
}

static ACTIVE: OnceLock<Result<Option<Installed>, String>> = OnceLock::new();

pub fn initialize() -> Option<&'static str> {
    ACTIVE
        .get_or_init(|| {
            Store::local()
                .and_then(|store| {
                    let selection = store.state()?.current;
                    if selection == Selection::default() {
                        Ok(None)
                    } else {
                        store.load(selection).map(Some)
                    }
                })
                .map_err(|e| format!("已使用内置样式库，未能启用本机更新。{e:#}"))
        })
        .as_ref()
        .err()
        .map(String::as_str)
}

fn active() -> Option<&'static Installed> {
    ACTIVE.get()?.as_ref().ok()?.as_ref()
}
pub(super) fn catalog() -> Option<&'static CslCatalog> {
    Some(&active()?.catalog)
}
pub(super) fn revision(key: &str) -> Option<&'static String> {
    Some(&active()?.originals.get(key)?.revision)
}
pub(super) fn source(key: &str) -> Option<Source> {
    let original = active()?.originals.get(key)?;
    Some(Source::Xml(
        original.xml.to_string(),
        original.language.clone(),
    ))
}

#[derive(Default)]
pub struct Status {
    pub versions: [String; 2],
    pub updated: bool,
    pub singles: usize,
    pub rollback: bool,
    pub pending: bool,
    pub warning: Option<String>,
}

pub fn status() -> Status {
    let state = match Store::local().and_then(|s| s.state()) {
        Ok(state) => state,
        Err(e) => {
            return Status {
                warning: Some(format!("无法读取样式库记录。{e:#}")),
                ..Status::default()
            }
        }
    };
    let saved = state.current;
    let warning = initialize()
        .filter(|_| {
            saved != Selection::default()
                && Store::local().and_then(|s| s.load(saved.clone())).is_err()
        })
        .map(|e| format!("{e}。请回退或恢复内置库。"));
    let current = active().map(|a| a.selection.clone()).unwrap_or_default();
    let versions = LIBRARIES.map(|lib| {
        let i = lib.index();
        saved.libraries[i]
            .as_ref()
            .map(|c| short(&c.rev))
            .unwrap_or_else(|| "内置".into())
    });
    Status {
        versions,
        updated: saved != Selection::default(),
        singles: saved.items.len(),
        rollback: state.previous.is_some(),
        pending: warning.is_none() && current != saved,
        warning,
    }
}

fn short(rev: &str) -> String {
    rev.chars().take(8).collect()
}
pub fn channel() -> Result<Channel> {
    Store::local()?.channel()
}
pub fn save_channel(value: Channel) -> Result<()> {
    Store::local()?.save_channel(value)
}
pub fn rollback() -> Result<()> {
    Store::local()?.rollback()
}
pub fn restore_builtin() -> Result<()> {
    Store::local()?.restore()
}

pub struct Preview {
    pub summary: String,
    pub bytes: usize,
    pub cached_branch: bool,
    before: Selection,
    after: Selection,
    files: Vec<(String, Vec<u8>)>,
}

impl Preview {
    pub fn changed(&self) -> bool {
        self.before != self.after
    }
    pub fn install(&self) -> Result<()> {
        Store::local()?.install(self)
    }

    fn stage(&mut self, lib: Library, key: Option<&str>, collection: &Collection) -> Result<()> {
        let i = lib.index();
        let bytes = store::encode(collection)?;
        let id = format!("{:x}", Sha256::digest(&bytes));
        let cache = Cache {
            id: id.clone(),
            rev: collection.data.sources[i].clone(),
        };
        if let Some(key) = key {
            self.after.items.insert(key.to_owned(), cache);
        } else {
            let prefix = format!("{}:", lib.tag());
            self.after.items.retain(|key, _| !key.starts_with(&prefix));
            self.after.libraries[i] = Some(cache);
        }
        self.files.push((id, bytes));
        Ok(())
    }
}

pub fn check(target: &Target, channel: Channel) -> Result<Preview> {
    Store::local()?.check(target, channel, &native::get)
}

impl Store {
    fn check(
        &self,
        target: &Target,
        channel: Channel,
        fetch: network::Fetch<'_>,
    ) -> Result<Preview> {
        let saved = self.state()?.current;
        let local = self.load(saved.clone())?;
        let mut preview = Preview {
            summary: String::new(),
            bytes: 0,
            cached_branch: false,
            before: saved.clone(),
            after: saved,
            files: vec![],
        };
        let mut lines = vec![];
        if let Target::Style(key) = target {
            let lib = Library::from_key(key)?;
            let download = network::single(key, local.catalog.entries(), channel, fetch)?;
            let data = &download.collection;
            let entry = &data.data.entries[0];
            let rev = &data.data.sources[lib.index()];
            let old = local
                .originals
                .get(key)
                .map(|s| &s.revision)
                .unwrap_or(&local.catalog.data.sources[lib.index()]);
            let (added, changed, _) = local.changes(lib, Some(key), data)?;
            preview.cached_branch = rev == lib.branch();
            preview.bytes = download.bytes;
            let kind = if added > 0 {
                "新增"
            } else if changed > 0 {
                "有变化"
            } else {
                "与本机一致"
            };
            lines.push(format!(
                "{}（{key}）　{kind}\n{} → {}　{}",
                entry.title,
                short(old),
                short(rev),
                download.via
            ));
            if let Some(parent) = &entry.parent {
                lines.push(format!("含父样式 {parent}，只更新本期刊。"));
            }
            if added + changed > 0 {
                preview.stage(lib, Some(key), data)?;
            }
        } else {
            for lib in LIBRARIES {
                if matches!(target, Target::Library(one) if *one != lib) {
                    continue;
                }
                let name = lib.label();
                let rev =
                    network::head(lib, fetch).with_context(|| format!("无法查询{name}版本"))?;
                let old = &local.catalog.data.sources[lib.index()];
                if &rev == old {
                    lines.push(format!("{name}　{}　整库版本一致", short(old)));
                    continue;
                }
                let (data, size) = network::archive(lib, &rev, local.catalog.entries(), fetch)
                    .with_context(|| format!("无法更新{name}"))?;
                let (added, changed, removed) = local.changes(lib, None, &data)?;
                lines.push(format!(
                    "{name}　{} → {}\n新增 {added}　受变更影响 {changed}　移除 {removed}",
                    short(old),
                    short(&rev)
                ));
                let singles = preview.after.items.len();
                preview.bytes += size;
                preview.stage(lib, None, &data)?;
                let count = singles - preview.after.items.len();
                if count > 0 {
                    lines.push(format!("此库的 {count} 个单独更新将以本次整库版本为准。"));
                }
            }
        }
        preview.summary = lines.join("\n");
        Ok(preview)
    }
}

#[cfg(test)]
mod tests;
