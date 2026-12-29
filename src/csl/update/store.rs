//! 只把本机编译的目录和原文写入缓存，最后切换当前及上次的索引。
use super::*;
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::PathBuf,
};

pub(super) struct Store {
    pub dir: PathBuf,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct State {
    pub current: Selection,
    pub previous: Option<Selection>,
}

fn read(file: File, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take((limit + 1) as u64).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "本机样式库文件过大");
    Ok(bytes)
}

pub(super) fn encode(collection: &Collection) -> Result<Vec<u8>> {
    let json = serde_json::to_vec(collection)?;
    ensure!(json.len() <= 192 << 20, "生成的目录过大");
    Ok(zstd::bulk::compress(&json, 3)?)
}

impl Store {
    pub fn local() -> Result<Self> {
        let csl = crate::portable::directory(crate::portable::data_dir()?.join("csl"))?;
        Ok(Self {
            dir: crate::portable::directory(csl.join("upstream"))?,
        })
    }

    pub fn state(&self) -> Result<State> {
        let path = self.dir.join("state.json");
        if !path.try_exists()? {
            return Ok(State::default());
        }
        Ok(serde_json::from_slice(&read(File::open(path)?, 4 << 20)?)?)
    }

    pub fn channel(&self) -> Result<Channel> {
        let path = self.dir.join("channel.json");
        if !path.try_exists()? {
            return Ok(Channel::Auto);
        }
        Ok(serde_json::from_slice(&read(File::open(path)?, 64)?)?)
    }

    pub fn save_channel(&self, value: Channel) -> Result<()> {
        let _lock = self.lock()?;
        self.save("channel.json", &serde_json::to_vec(&value)?)
    }

    fn cached(&self, cache: &Cache) -> Result<Collection> {
        ensure!(hex(&cache.id, 64), "样式缓存索引无效");
        let file = File::open(self.dir.join(format!("{}.zst", cache.id)))?;
        let bytes = read(file, 64 << 20)?;
        ensure!(
            format!("{:x}", Sha256::digest(&bytes)) == cache.id,
            "本机样式缓存已损坏"
        );
        let json = zstd::bulk::decompress(&bytes, 192 << 20)?;
        Ok(serde_json::from_slice(&json)?)
    }

    pub fn load(&self, selection: Selection) -> Result<Installed> {
        let mut result = Installed::embedded();
        for lib in LIBRARIES {
            if let Some(cache) = &selection.libraries[lib.index()] {
                result.overlay(lib, None, &cache.rev, self.cached(cache)?)?;
            }
        }
        for (key, cache) in &selection.items {
            result.overlay(
                Library::from_key(key)?,
                Some(key),
                &cache.rev,
                self.cached(cache)?,
            )?;
        }
        result.selection = selection;
        Ok(result)
    }

    fn lock(&self) -> Result<File> {
        fs::create_dir_all(&self.dir).context("请将程序和 CitMateData 放在可写文件夹中")?;
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.dir.join("update.lock"))
            .context("无法写入 CitMateData/csl/upstream，请检查写入权限")?;
        file.lock()?;
        Ok(file)
    }

    fn save(&self, name: &str, bytes: &[u8]) -> Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(&self.dir)?;
        file.write_all(bytes)?;
        file.as_file().sync_all()?;
        file.persist(self.dir.join(name))?;
        Ok(())
    }

    fn switch(&self, current: Selection, previous: Option<Selection>) -> Result<()> {
        if current != Selection::default() {
            self.load(current.clone())?;
        }
        self.save(
            "state.json",
            &serde_json::to_vec(&State { current, previous })?,
        )
    }

    pub fn install(&self, info: &Preview) -> Result<()> {
        ensure!(info.changed(), "样式与本机一致");
        let _lock = self.lock()?;
        ensure!(
            self.state()?.current == info.before,
            "本机样式库已有变化，请重新检查"
        );
        for (id, bytes) in &info.files {
            self.save(&format!("{id}.zst"), bytes)?;
        }
        self.switch(info.after.clone(), Some(info.before.clone()))
    }

    pub fn rollback(&self) -> Result<()> {
        let _lock = self.lock()?;
        let state = self.state()?;
        self.switch(
            state.previous.context("没有可回退的版本")?,
            Some(state.current),
        )
    }

    pub fn restore(&self) -> Result<()> {
        let _lock = self.lock()?;
        let previous = match self.state() {
            Ok(state) => Some(state.current),
            Err(error) => {
                let old = fs::read(self.dir.join("state.json")).context(error)?;
                self.save(&format!("damaged-{:x}.json", Sha256::digest(&old)), &old)?;
                None
            }
        };
        self.switch(Selection::default(), previous)
    }
}
