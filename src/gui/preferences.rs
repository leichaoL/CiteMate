//! 只保留通用偏好。文稿历史需明确开启，自定义路径和标题不跨会话。
use super::*;
use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::fs;

pub(super) const MAX_BLUR: f32 = 18.;
pub(super) const BLUR_STEP: f32 = 0.5;
pub(super) const TRANSPARENCY_RANGE: std::ops::RangeInclusive<u8> = 8..=70;

#[derive(Serialize, Deserialize)]
struct Preferences {
    #[serde(default)]
    zotero_enabled: bool,
    #[serde(default)]
    appearance: settings::Appearance,
    #[serde(default)]
    target_mode: editing::TargetMode,
    #[serde(default)]
    append_doi_for: std::collections::BTreeSet<String>,
    style: CitationStyle,
    revision: RevisionView,
    delimiter: NumericDelimiter,
    notes: bool,
    target: Option<String>,
    #[serde(default = "initial_reading")]
    reading: u8,
    #[serde(default = "initial_background_image")]
    background_image: bool,
    #[serde(default)]
    background_palette: glass::BackgroundPalette,
    #[serde(default)]
    opaque: bool,
    #[serde(default = "initial_blur")]
    blur: bool,
    #[serde(default = "initial_blur_amount")]
    blur_amount: f32,
    #[serde(default = "initial_transparency")]
    transparency: u8,
    history: Option<Vec<PathBuf>>,
    #[serde(default)]
    recent_styles: Vec<String>,
}

pub(super) fn initial_reading() -> u8 {
    14
}

pub(super) fn initial_background_image() -> bool {
    true
}

pub(super) fn initial_blur() -> bool {
    true
}

pub(super) fn initial_blur_amount() -> f32 {
    4.
}

pub(super) fn initial_transparency() -> u8 {
    26
}

impl ReferenceCheckerApp {
    pub(super) fn load_portable_settings(&mut self, dir: std::io::Result<PathBuf>) {
        let load = || -> anyhow::Result<()> {
            let dir = dir.context("无法使用程序旁的 CitMateData 目录")?;
            fs::create_dir_all(&dir).context("请将程序放在可创建 CitMateData 目录的位置")?;
            // 偏好损坏时仅保护该文件，纠错和复核进度仍可独立读写。
            let path = dir.join("preferences.json");
            self.correction_store.load(&path);
            self.preference_path = Some(path.clone());
            self.preference_writes_paused = true;
            self.load_preferences(&path).context(
                "无法读取 CitMateData/preferences.json，已暂停保存偏好。复核进度单独保存",
            )?;
            self.preference_writes_paused = false;
            // 先加载已有设置。只读介质仍可核查，启动时即提示无法保存。
            tempfile::NamedTempFile::new_in(&dir)
                .context("请将程序和 CitMateData 一起移至可写文件夹")?;
            self.perf = PerfTracker::from_environment(&dir).context("无法写入性能记录")?;
            Ok(())
        };
        if let Err(e) = load() {
            self.preference_error = Some(format!("{e:#}"));
        }
    }

    fn load_preferences(&mut self, path: &Path) -> anyhow::Result<()> {
        if path.try_exists()? {
            self.apply_preferences(serde_json::from_slice(&fs::read(path)?)?)?;
        }
        Ok(())
    }

    fn apply_preferences(&mut self, pref: Preferences) -> anyhow::Result<()> {
        self.zotero_enabled = pref.zotero_enabled;
        self.display.theme_choice = pref.appearance;
        self.target_mode = pref.target_mode;
        self.append_doi_for = pref.append_doi_for;
        self.form.citation_style = pref.style;
        self.form.revision_view = pref.revision;
        self.form.include_notes = pref.notes;
        self.form.numeric_delimiter = pref.delimiter;
        self.reading = pref.reading;
        self.display.background_image = pref.background_image;
        self.display.background_palette = pref.background_palette;
        self.display.opaque = pref.opaque;
        self.display.blur = pref.blur;
        self.display.blur_amount = (pref.blur_amount / BLUR_STEP)
            .round()
            .clamp(1., MAX_BLUR / BLUR_STEP)
            * BLUR_STEP;
        self.display.transparency = pref
            .transparency
            .clamp(*TRANSPARENCY_RANGE.start(), *TRANSPARENCY_RANGE.end());
        self.history = pref.history;
        self.recent_styles = pref.recent_styles;
        if let Some(s) = pref.target {
            if s.starts_with("zh:") || s.starts_with("intl:") {
                let style = citemate::csl_catalog()
                    .entries()
                    .iter()
                    .find(|style| style.key == s && style.available());
                if let Some(style) = style {
                    self.form.csl = CslMode::Library(style);
                } else {
                    self.form.csl = CslMode::Off;
                    self.preference_error = Some(format!("当前样式库缺少 {s}，请重新选择期刊。"));
                }
            } else {
                self.form.csl = CslMode::parse(&s)?;
            }
        }
        Ok(())
    }

    fn preferences(&self) -> Preferences {
        let target = match &self.form.csl {
            CslMode::Off | CslMode::File(_) => None,
            CslMode::Recommend => Some("recommend".into()),
            CslMode::Builtin(s) => Some(s.key.into()),
            CslMode::Library(s) => Some(s.key.clone()),
        };
        Preferences {
            zotero_enabled: self.zotero_enabled,
            appearance: self.display.theme_choice,
            target_mode: self.target_mode,
            append_doi_for: self
                .append_doi_for
                .iter()
                .filter(|s| !s.starts_with("file:"))
                .cloned()
                .collect(),
            style: self.form.citation_style,
            revision: self.form.revision_view,
            delimiter: self.form.numeric_delimiter,
            target,
            notes: self.form.include_notes,
            reading: self.reading,
            background_image: self.display.background_image,
            background_palette: self.display.background_palette,
            opaque: self.display.opaque,
            blur: self.display.blur,
            blur_amount: self.display.blur_amount,
            transparency: self.display.transparency,
            history: self.history.clone(),
            recent_styles: self.recent_styles.clone(),
        }
    }

    pub(super) fn save_preferences(&mut self) {
        if self.preference_writes_paused {
            return;
        }
        let Some(path) = &self.preference_path else {
            return;
        };
        let write = || -> anyhow::Result<()> {
            let file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
            serde_json::to_writer_pretty(file.as_file(), &self.preferences())?;
            file.persist(path)?;
            Ok(())
        };
        self.preference_error = write()
            .err()
            .map(|e| format!("无法保存 CitMateData/preferences.json，请检查写入权限。{e}"));
    }

    pub(super) fn remember_document(&mut self, path: &Path) {
        if let CslMode::Library(s) = &self.form.csl {
            self.recent_styles.retain(|k| k != &s.key);
            self.recent_styles.insert(0, s.key.clone());
            self.recent_styles.truncate(6);
        }
        if let Some(history) = self.history.as_mut() {
            history.retain(|x| x != path);
            history.insert(0, path.to_owned());
            history.truncate(5);
        }
        self.save_preferences();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_first_launch_reopen_and_protect_broken_preferences() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path().join("便携 目录/CitMateData");
        let path = dir.join("preferences.json");
        let mut app = ReferenceCheckerApp::default();
        app.load_portable_settings(Ok(dir.clone()));
        assert!(dir.is_dir() && app.preference_error.is_none());
        app.reading = 18;
        app.history = Some(vec![]);
        app.remember_document(Path::new("样稿.docx"));
        let mut corrections = citemate::corrections::Corrections::default();
        corrections.reminders.push("样例".into());
        app.correction_store
            .save(app.preference_path.as_deref(), &corrections)?;
        let mut reopened = ReferenceCheckerApp::default();
        reopened.load_portable_settings(Ok(dir.clone()));
        assert_eq!(reopened.reading, 18);
        assert_eq!(reopened.history, app.history);
        assert_eq!(reopened.correction_store.current().reminders, ["样例"]);

        fs::write(&path, "broken")?;
        let mut broken = ReferenceCheckerApp::default();
        broken.load_portable_settings(Ok(dir));
        assert!(broken
            .preference_error
            .as_deref()
            .unwrap()
            .contains("preferences.json"));
        broken.save_preferences();
        assert_eq!(fs::read_to_string(path)?, "broken");
        Ok(())
    }

    #[test]
    #[cfg(windows)]
    fn portable_read_only_preferences_keep_the_last_version() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let mut app = ReferenceCheckerApp::default();
        app.load_portable_settings(Ok(root.path().to_owned()));
        app.save_preferences();
        let path = app.preference_path.clone().unwrap();
        let old = fs::read(&path)?;
        let mut read_only = fs::metadata(&path)?.permissions();
        read_only.set_readonly(true);
        fs::set_permissions(&path, read_only)?;
        app.reading = 18;
        app.save_preferences();
        assert!(app.preference_error.unwrap().contains("写入权限"));
        assert_eq!(fs::read(path)?, old);
        Ok(())
    }

    #[test]
    fn zotero_requires_opt_in_and_round_trips_with_other_preferences() {
        let mut app = ReferenceCheckerApp::default();
        assert!(!app.zotero_enabled);
        app.zotero_enabled = true;
        app.reading = 18;
        let mut saved = serde_json::to_value(app.preferences()).unwrap();
        let mut reopened = ReferenceCheckerApp::default();
        reopened
            .apply_preferences(serde_json::from_value(saved.clone()).unwrap())
            .unwrap();
        assert!(reopened.zotero_enabled);
        assert_eq!(reopened.reading, 18);
        saved.as_object_mut().unwrap().remove("zotero_enabled");
        reopened
            .apply_preferences(serde_json::from_value(saved).unwrap())
            .unwrap();
        assert!(!reopened.zotero_enabled);
        assert_eq!(reopened.reading, 18);
    }

    #[test]
    fn background_palette_survives_a_disabled_background_and_older_preferences() {
        let mut app = ReferenceCheckerApp::default();
        app.display.background_image = false;
        let mut old = serde_json::to_value(app.preferences()).unwrap();
        old.as_object_mut().unwrap().remove("background_palette");
        app.display.background_palette = glass::BackgroundPalette::Apricot;
        app.apply_preferences(serde_json::from_value(old).unwrap())
            .unwrap();
        assert!(!app.display.background_image);
        assert_eq!(
            app.display.background_palette,
            glass::BackgroundPalette::Jade
        );
        for (palette, _) in glass::BackgroundPalette::OPTIONS {
            app.display.background_palette = palette;
            let data = serde_json::to_vec(&app.preferences()).unwrap();
            let mut next = ReferenceCheckerApp::default();
            next.apply_preferences(serde_json::from_slice(&data).unwrap())
                .unwrap();
            assert_eq!(next.display.background_palette, palette);
            assert!(!next.display.background_image);
        }
    }

    #[test]
    fn background_image_defaults_on_and_remembers_an_explicit_choice() {
        let mut app = ReferenceCheckerApp::default();
        assert!(app.display.background_image);
        let mut old = serde_json::to_value(app.preferences()).unwrap();
        old.as_object_mut().unwrap().remove("background_image");
        app.display.background_image = false;
        app.apply_preferences(serde_json::from_value(old).unwrap())
            .unwrap();
        assert!(app.display.background_image);
        for enabled in [false, true] {
            app.display.background_image = enabled;
            let data = serde_json::to_vec(&app.preferences()).unwrap();
            let mut next = ReferenceCheckerApp::default();
            next.display.background_image = !enabled;
            next.apply_preferences(serde_json::from_slice(&data).unwrap())
                .unwrap();
            assert_eq!(next.display.background_image, enabled);
        }
    }

    #[test]
    fn retained_and_removed_style_keys_are_never_replaced_by_a_fuzzy_match() {
        let mut app = ReferenceCheckerApp::default();
        let mut prefs = app.preferences();
        prefs.target = Some("zh:管理世界".into());
        app.apply_preferences(prefs).unwrap();
        assert!(matches!(app.form.csl,CslMode::Library(s) if s.key=="zh:管理世界"));
        let mut prefs = app.preferences();
        prefs.target = Some("zh:已移除样式".into());
        prefs.reading = 18;
        app.apply_preferences(prefs).unwrap();
        assert_eq!(app.form.csl, CslMode::Off);
        assert_eq!(app.reading, 18);
        assert!(app.preference_error.unwrap().contains("已移除样式"));
    }

    #[test]
    fn editing_and_theme_migrate_and_round_trip() {
        let mut app = ReferenceCheckerApp::default();
        let mut old = serde_json::to_value(app.preferences()).unwrap();
        old.as_object_mut().unwrap().remove("target_mode");
        old.as_object_mut().unwrap().remove("append_doi_for");
        old.as_object_mut().unwrap().remove("appearance");
        app.apply_preferences(serde_json::from_value(old).unwrap())
            .unwrap();
        assert!(app.history.is_none());
        assert_eq!(app.target_mode, editing::TargetMode::Copy);
        assert!(app.append_doi_for.is_empty());
        assert_eq!(app.display.theme_choice, settings::Appearance::System);
        app.target_mode = editing::TargetMode::Original;
        app.form.csl = CslMode::parse("经济研究").unwrap();
        app.append_doi_for
            .insert(settings::doi_key(&app.form.csl).unwrap());
        app.append_doi_for.insert("file:临时样式.csl".into());
        app.display.theme_choice = settings::Appearance::Dark;
        let prefs = serde_json::to_vec(&app.preferences()).unwrap();
        let mut second = ReferenceCheckerApp::default();
        second
            .apply_preferences(serde_json::from_slice(&prefs).unwrap())
            .unwrap();
        assert_eq!(second.target_mode, editing::TargetMode::Original);
        assert_eq!(second.append_doi_for.len(), 1);
        assert!(second.check_options().append_optional_doi);
        second.form.csl = CslMode::parse("管理世界").unwrap();
        assert!(!second.check_options().append_optional_doi);
        assert_eq!(second.display.theme_choice, settings::Appearance::Dark);
    }

    #[test]
    fn transparency_round_trips_old_and_new_values() {
        let mut app = ReferenceCheckerApp::default();
        for (saved, expected) in [
            (0, 8),
            (8, 8),
            (26, 26),
            (45, 45),
            (60, 60),
            (70, 70),
            (90, 70),
        ] {
            let mut prefs = app.preferences();
            prefs.transparency = saved;
            let bytes = serde_json::to_vec(&prefs).unwrap();
            app.apply_preferences(serde_json::from_slice(&bytes).unwrap())
                .unwrap();
            assert_eq!(app.display.transparency, expected);
            assert_eq!(app.preferences().transparency, expected);
        }
    }

    #[test]
    fn blur_amount_round_trips_with_the_switch_off() {
        let mut app = ReferenceCheckerApp::default();
        for (amount, expected) in [(0., 0.5), (3.2, 3.), (7.5, 7.5), (20., 18.)] {
            let mut pref = app.preferences();
            pref.blur = false;
            pref.blur_amount = amount;
            app.apply_preferences(
                serde_json::from_slice(&serde_json::to_vec(&pref).unwrap()).unwrap(),
            )
            .unwrap();
            assert!(!app.display.blur);
            assert_eq!(app.preferences().blur_amount, expected);
        }
    }

    #[test]
    fn old_contrast_setting_leaves_transparency_and_blur_intact() {
        let mut app = ReferenceCheckerApp::default();
        let mut old = serde_json::to_value(app.preferences()).unwrap();
        old["csv"] = true.into();
        old["generate_word"] = true.into();
        old["review"] = serde_json::json!({"issues_only":true});
        old["auto_contrast"] = true.into();
        old["transparency"] = 70.into();
        old["blur"] = false.into();
        app.apply_preferences(serde_json::from_value(old).unwrap())
            .unwrap();
        let saved = serde_json::to_value(app.preferences()).unwrap();
        assert_eq!(saved["transparency"], 70);
        assert_eq!(saved["blur"], false);
        for key in ["auto_contrast", "csv", "generate_word", "review"] {
            assert!(saved.get(key).is_none());
        }
    }

    #[test]
    fn preferences_exclude_private_paths_until_history_is_enabled() {
        let mut app = ReferenceCheckerApp {
            form: CheckForm {
                csl: CslMode::parse("金融研究").unwrap(),
                reference_heading: "私有起始标题".into(),
                reference_end_heading: "私有结束标题".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let source = Path::new("私有文稿.docx");
        app.remember_document(source);
        let bytes = serde_json::to_string(&app.preferences()).unwrap();
        assert!(!bytes.contains("私有") && !bytes.contains("overwrite"));
        let p: Preferences = serde_json::from_str(&bytes).unwrap();
        assert_eq!(p.reading, initial_reading());
        let mut prev = serde_json::to_value(&p).unwrap();
        prev.as_object_mut().unwrap().remove("reading");
        prev.as_object_mut().unwrap().remove("opaque");
        prev.as_object_mut().unwrap().remove("blur");
        prev.as_object_mut().unwrap().remove("blur_amount");
        prev.as_object_mut().unwrap().remove("transparency");
        let migrated = serde_json::from_value::<Preferences>(prev).unwrap();
        assert_eq!(migrated.reading, 14);
        assert!(!migrated.opaque);
        assert!(migrated.blur);
        assert_eq!(migrated.blur_amount, initial_blur_amount());
        app.display.blur = false;
        assert!(!app.preferences().blur);
        assert_eq!(migrated.transparency, 26);
        app.display.transparency = 38;
        app.display.opaque = true;
        assert!(app.preferences().opaque);
        assert_eq!(app.preferences().transparency, 38);
        assert_eq!(
            CslMode::parse(p.target.as_ref().unwrap()).unwrap(),
            app.form.csl
        );
        app.history = Some(vec![]);
        for _ in 0..2 {
            app.remember_document(source);
        }
        assert_eq!(app.history.as_ref().unwrap(), &[source.to_owned()]);
        app.history = None;
        assert!(app.preferences().history.is_none());
    }
}
