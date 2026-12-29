use super::*;
use network::Endpoint::*;
use std::{
    cell::RefCell,
    fs,
    io::{Cursor, Write},
};
use zip::{write::SimpleFileOptions, ZipWriter};

const REV: &str = "0123456789abcdef0123456789abcdef01234567";
const PARENT: &str = include_str!("../../../assets/csl/nature.csl");
const CHILD: &str = r#"<style xmlns="http://purl.org/net/xbiblio/csl" version="1.0" default-locale="de-DE">
<info><title>Example Journal</title><id>http://www.zotero.org/styles/new</id><link rel="independent-parent" href="http://www.zotero.org/styles/nature"/>
<rights license="https://creativecommons.org/licenses/by-sa/3.0/"/></info></style>"#;

fn chinese() -> String {
    PARENT
        .replace(
            "http://www.zotero.org/styles/nature",
            "https://zotero-chinese.com/styles/管理世界",
        )
        .replace("Nature", "管理世界（新）")
}

#[test]
fn wrong_journal_and_spoofed_license_are_rejected() {
    for (key, xml) in [
        ("zh:管理世界", PARENT.to_owned()),
        ("intl:science", PARENT.to_owned()),
        ("zh:金融研究", chinese()),
        (
            "intl:nature",
            PARENT.replace("creativecommons.org", "notcreativecommons.org"),
        ),
    ] {
        assert!(network::single(key, &[], Channel::JsDelivr, &|_| Ok(xml
            .as_bytes()
            .to_vec()))
        .is_err());
    }
}

fn head() -> Vec<u8> {
    format!(r#"{{"sha":"{REV}"}}"#).into_bytes()
}

fn zip(files: &[(&str, &str)]) -> Vec<u8> {
    let mut out = ZipWriter::new(Cursor::new(vec![]));
    for (path, xml) in files {
        out.start_file(format!("styles-{REV}/{path}"), SimpleFileOptions::default())
            .unwrap();
        out.write_all(xml.as_bytes()).unwrap();
    }
    out.finish().unwrap().into_inner()
}

fn isolated() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store {
        dir: dir.path().join("cache"),
    };
    (dir, store)
}

#[test]
fn chinese_published_titles_need_an_existing_matching_key() -> Result<()> {
    let local = catalog::embedded();
    let old = local
        .entries
        .iter()
        .find(|e| e.key == "zh:兰州大学")
        .unwrap();
    let xml = chinese()
        .replace("管理世界（新）", &old.title)
        .replace("styles/管理世界", &format!("styles/{}", old.title));
    let fetch = |_: &network::Request| Ok(xml.as_bytes().to_vec());
    network::single(&old.key, &local.entries, Channel::JsDelivr, &fetch)?;
    assert!(network::single("zh:管理世界", &local.entries, Channel::JsDelivr, &fetch).is_err());
    Ok(())
}

#[test]
fn routes_are_explicit_and_keys_cannot_address_other_resources() -> Result<()> {
    let (_dir, store) = isolated();
    assert_eq!(store.channel()?, Channel::Auto);
    for ch in [Channel::GitHub, Channel::JsDelivr, Channel::Auto] {
        store.save_channel(ch)?;
        assert_eq!(store.channel()?, ch);
    }
    for key in [
        "管理世界",
        "zh:",
        "intl:../bad",
        "zh:x?y",
        "intl:a/b",
        "zh:x%00",
        "zh:\\a",
        "https://bad.net/a",
    ] {
        assert!(network::single(key, &[], Channel::Auto, &|_| unreachable!()).is_err());
    }
    assert!(network::single("zh:管理世界", &[], Channel::Auto, &|r| {
        assert_eq!(r.endpoint, Head);
        Ok(br#"{"sha":"../other"}"#.to_vec())
    })
    .is_err());
    let calls = RefCell::new(Vec::new());
    let get = |r: &network::Request| {
        calls.borrow_mut().push(r.endpoint);
        match r.endpoint {
            Head => Ok(head()),
            Raw | Contents => anyhow::bail!("断开连接"),
            Cdn => {
                assert_eq!(r.path,format!("/gh/zotero-chinese/styles@{REV}/src/%E7%AE%A1%E7%90%86%E4%B8%96%E7%95%8C/%E7%AE%A1%E7%90%86%E4%B8%96%E7%95%8C.csl"));
                Ok(chinese().into_bytes())
            }
            _ => unreachable!(),
        }
    };
    network::single("zh:管理世界", &[], Channel::Auto, &get)?;
    assert_eq!(calls.take(), [Head, Raw, Contents, Cdn]);
    assert!(network::single("zh:管理世界", &[], Channel::GitHub, &get).is_err());
    assert_eq!(calls.take(), [Head, Raw, Contents]);
    for ch in [Channel::Auto, Channel::JsDelivr] {
        let result = store.check(&Target::Style("intl:nature".into()), ch, &|r| {
            calls.borrow_mut().push(r.endpoint);
            match r.endpoint {
                Head | Cdn => anyhow::bail!("连接中断"),
                Fastly => {
                    assert_eq!(
                        r.path,
                        "/gh/citation-style-language/styles@master/nature.csl"
                    );
                    Ok(PARENT.as_bytes().to_vec())
                }
                _ => unreachable!(),
            }
        })?;
        assert!(result.cached_branch);
        assert_eq!(
            calls.take(),
            if ch == Channel::Auto {
                vec![Head, Cdn, Fastly]
            } else {
                vec![Cdn, Fastly]
            }
        );
    }
    Ok(())
}

#[test]
fn single_follows_parent_only_for_target_and_rechecks_saved_content() -> Result<()> {
    let (_dir, store) = isolated();
    let library = zip(&[
        ("nature.csl", PARENT),
        (
            "dependent/example.csl",
            &CHILD.replace("styles/new", "styles/example"),
        ),
        (
            "dependent/sibling.csl",
            &CHILD.replace("styles/new", "styles/sibling"),
        ),
    ]);
    let initial = store.check(
        &Target::Library(Library::International),
        Channel::Auto,
        &|r| match r.endpoint {
            Head => Ok(head()),
            Archive => Ok(library.clone()),
            _ => unreachable!(),
        },
    )?;
    assert!(!store.dir.exists());
    store.install(&initial)?;
    let target = Target::Style("intl:example".into());
    let newer = PARENT.replace("Nature", "New Nature");
    let fetch = |r: &network::Request| match r.endpoint {
        Head => Ok(head()),
        Raw if r.path.ends_with("/dependent/example.csl") => {
            Ok(CHILD.replace("styles/new", "styles/example").into_bytes())
        }
        Raw => anyhow::bail!("超时"),
        Contents => {
            assert_eq!(
                r.path,
                format!("/repos/citation-style-language/styles/contents/nature.csl?ref={REV}")
            );
            Ok(newer.as_bytes().to_vec())
        }
        _ => unreachable!(),
    };
    let one = store.check(&target, Channel::Auto, &fetch)?;
    assert!(one.changed());
    assert!(one.summary.contains("intl:nature"));
    store.install(&one)?;
    let current = store.load(store.state()?.current)?;
    assert_eq!(&*current.originals["intl:example"].xml, newer);
    assert_eq!(
        current.originals["intl:example"].language.as_deref(),
        Some("de-DE")
    );
    for k in ["intl:sibling", "intl:nature"] {
        assert_eq!(&*current.originals[k].xml, PARENT)
    }
    assert!(!store.check(&target, Channel::Auto, &fetch)?.changed());
    assert!(store.install(&one).is_err());
    let snapshot = fs::read(store.dir.join("state.json"))?;
    let broken = store.check(&target, Channel::Auto, &|r| match r.endpoint {
        Head => Ok(head()),
        Raw if r.path.ends_with("example.csl") => {
            Ok(CHILD.replace("styles/new", "styles/example").into_bytes())
        }
        _ => Err(native::NotFound.into()),
    });
    assert!(broken.is_err());
    assert_eq!(fs::read(store.dir.join("state.json"))?, snapshot);
    let id = &current.selection.items["intl:example"].id;
    fs::write(store.dir.join(format!("{id}.zst")), b"broken")?;
    assert!(store.load(store.state()?.current).is_err());
    store.rollback()?;
    assert_eq!(
        &*store.load(store.state()?.current)?.originals["intl:example"].xml,
        PARENT
    );
    store.restore()?;
    assert!(store.state()?.current == Selection::default());
    Ok(())
}

#[test]
fn all_sources_preview_and_revert_without_changing_other_library() -> Result<()> {
    let (_dir, store) = isolated();
    let chinese = zip(&[("src/管理世界/管理世界.csl", &chinese())]);
    let international = zip(&[("nature.csl", PARENT), ("dependent/new.csl", CHILD)]);
    let get = |r: &network::Request| match r.endpoint {
        Head => Ok(head()),
        Archive if r.path == format!("/zotero-chinese/styles/zip/{REV}") => Ok(chinese.clone()),
        Archive if r.path == format!("/citation-style-language/styles/zip/{REV}") => {
            Ok(international.clone())
        }
        _ => unreachable!(),
    };
    let zh = store.check(&Target::Library(Library::Chinese), Channel::Auto, &get)?;
    assert!(!store.dir.exists());
    assert!(zh.summary.contains("受变更影响 1") && zh.summary.contains("移除 364"));
    store.install(&zh)?;
    let saved = store.state()?.current;
    assert_eq!(store.load(saved.clone())?.catalog.entries().len(), 10882);
    let all = store.check(&Target::All, Channel::JsDelivr, &get)?;
    assert_eq!(all.bytes, international.len());
    assert!(all.summary.contains("新增 1"));
    store.install(&all)?;
    let installed = store.load(store.state()?.current)?;
    assert_eq!(installed.catalog.entries().len(), 3);
    assert!(installed.catalog.resolve("intl:new")?.available());
    assert_eq!(
        installed.catalog.resolve("zh:管理世界")?.title,
        "管理世界（新）"
    );
    assert!(!store.check(&Target::All, Channel::Auto, &get)?.changed());
    store.rollback()?;
    assert!(store.state()?.current == saved);
    Ok(())
}

#[test]
fn malformed_or_incomplete_updates_leave_state_alone() -> Result<()> {
    let (_dir, store) = isolated();
    let target = Target::Style("intl:new".into());
    let check = |xml: &str| {
        store.check(&target, Channel::GitHub, &|r| match r.endpoint {
            Head => Ok(head()),
            Raw if r.path.ends_with("/dependent/new.csl") => Ok(xml.as_bytes().to_vec()),
            Raw if r.path.ends_with("/nature.csl") => Ok(PARENT.as_bytes().to_vec()),
            Raw => Err(native::NotFound.into()),
            _ => unreachable!(),
        })
    };
    assert!(check("<html/>").is_err());
    assert!(check(&CHILD.replace("styles/nature", "styles/..")).is_err());
    assert!(check(&CHILD.replace("creativecommons", "example")).is_err());
    assert!(check(&CHILD.replace("www.zotero.org", "untrusted.example")).is_err());
    let new = check(CHILD)?;
    assert!(new.changed());
    let unchanged = store.state()?.current;
    let switched = store.check(&Target::All, Channel::Auto, &|r| match r.endpoint {
        Head => Ok(head()),
        Archive if r.path.contains("zotero-chinese") => {
            Ok(zip(&[("src/管理世界/管理世界.csl", &chinese())]))
        }
        Archive => anyhow::bail!("连接中断"),
        _ => unreachable!(),
    });
    assert!(switched.is_err() && store.state()?.current == unchanged);
    store.install(&new)?;
    assert_eq!(
        store
            .load(store.state()?.current)?
            .catalog
            .resolve("intl:new")?
            .parent
            .as_deref(),
        Some("intl:nature")
    );
    let before = fs::read(store.dir.join("state.json"))?;
    for bytes in [
        b"broken".to_vec(),
        zip(&[("dependent/new.csl", CHILD)]),
        zip(&[("bad.csl", "<html>")]),
        zip(&[("bad.csl", &"x".repeat(super::super::compiler::MAX_XML + 1))]),
    ] {
        assert!(store
            .check(
                &Target::Library(Library::International),
                Channel::Auto,
                &|r| if r.endpoint == Head {
                    Ok(head())
                } else {
                    Ok(bytes.clone())
                }
            )
            .is_err());
    }
    assert_eq!(fs::read(store.dir.join("state.json"))?, before);
    Ok(())
}

#[test]
#[ignore = "手动联网验证两个上游及独立缓存，见 docs/csl-publishing.md"]
fn live_upstreams() -> Result<()> {
    let root = std::env::current_dir()?
        .join("verification")
        .join(format!("live-{}", std::process::id()));
    fs::create_dir_all(&root)?;
    let store = Store {
        dir: root.join("CitMateData/csl/upstream"),
    };
    println!("隔离目录 {}", root.display());
    for key in ["zh:管理世界", "intl:2d-materials", "intl:anesthesiology"] {
        let target = Target::Style(key.into());
        let p = store.check(&target, Channel::Auto, &native::get)?;
        println!("{}　{} B", p.summary, p.bytes);
        if p.changed() {
            store.install(&p)?;
            assert!(!store.check(&target, Channel::Auto, &native::get)?.changed());
        }
    }
    // 上游与内置中文库版本相同时，另验整库解压与所有历史键名。
    let local = Installed::embedded();
    let rev = &local.catalog.data.sources[0];
    let (zh, bytes) =
        network::archive(Library::Chinese, rev, local.catalog.entries(), &native::get)?;
    assert_eq!(local.changes(Library::Chinese, None, &zh)?, (0, 0, 0));
    println!("中文整库比对一致 {} 项 {bytes} B", zh.data.entries.len());
    let p = store.check(&Target::All, Channel::Auto, &native::get)?;
    println!("{}　{} B", p.summary, p.bytes);
    if p.changed() {
        store.install(&p)?;
        let installed = store.load(store.state()?.current)?;
        println!("已安装 {} 项", installed.catalog.entries().len());
        store.rollback()?;
        store.rollback()?;
    }
    Ok(())
}

#[test]
#[ignore = "手动联网验证 jsDelivr 独立分支路径"]
fn live_cdn() -> Result<()> {
    for key in ["zh:管理世界", "intl:2d-materials"] {
        let result = network::single(key, &[], Channel::JsDelivr, &native::get)?;
        println!("{key} {} {} B", result.via, result.bytes);
    }
    Ok(())
}
