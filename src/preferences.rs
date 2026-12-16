//! Small local settings file; no network, no background service.
use crate::processing::{self, Result};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub width: u32,
    pub height: u32,
}

pub const BUILTIN_PRESETS: &[(&str, u32, u32)] = &[
    ("HD", 1280, 720),
    ("Full HD", 1920, 1080),
    ("QHD", 2560, 1440),
    ("Ultrawide", 3440, 1440),
    ("4K", 3840, 2160),
    ("Square", 1080, 1080),
];

/// Remember which entry the user selected, not merely its pixel dimensions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PresetChoice {
    Standard(String),
    Custom(String),
}

impl PresetChoice {
    pub fn label(&self) -> &str {
        match self {
            Self::Standard(name) | Self::Custom(name) => name,
        }
    }
    pub fn matches_dimensions(&self, presets: &[Preset], settings: &processing::Settings) -> bool {
        let dims = match self {
            Self::Standard(name) => BUILTIN_PRESETS
                .iter()
                .find(|(label, _, _)| *label == name.as_str())
                .map(|(_, w, h)| (*w, *h)),
            Self::Custom(name) => presets
                .iter()
                .find(|p| p.name == *name)
                .map(|p| (p.width, p.height)),
        };
        dims == Some((settings.width, settings.height))
    }
}

/// Full output configuration; None uses the global output folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OutputProfile {
    pub name: String,
    pub settings: processing::Settings,
    pub output: Option<PathBuf>,
    pub suffix: String,
    pub enabled: bool,
    pub subfolder: bool,
}
impl OutputProfile {
    /// Category folders always follow the global destination; existing custom
    /// destinations remain stored and become active again when disabled.
    pub fn base_output<'a>(&'a self, default: Option<&'a std::path::Path>) -> Option<&'a std::path::Path> {
        if self.subfolder { default } else { self.output.as_deref().or(default) }
    }
    pub fn destination(&self, default: Option<&std::path::Path>) -> Option<PathBuf> {
        self.base_output(default).map(|base| {
            if self.subfolder { base.join(&self.name) } else { base.to_path_buf() }
        })
    }
}
pub const MAX_PROFILES: usize = 32;
pub fn validate_profile(p: &OutputProfile) -> Result<()> {
    if p.name.trim().is_empty() || p.name.chars().count() > 80 {
        return Err("Profile name must contain 1–80 characters.".into());
    }
    if p.subfolder && !crate::preflight::filename_valid(&p.name) {
        return Err("Profile name is not a valid Windows folder name.".into());
    }
    if p.settings.resize != processing::Resize::Original {
        processing::dimensions_ok(p.settings.width, p.settings.height)?;
    }
    if !(1..=100).contains(&p.settings.quality) {
        return Err("Quality must be 1–100.".into());
    }
    processing::validate_suffix(&p.suffix)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub presets: Vec<Preset>,
    pub output: Option<PathBuf>,
    pub archive: Option<PathBuf>,
    pub move_original: bool,
    pub english: bool,
    pub auto_update: bool,
    pub settings: processing::Settings,
    pub recursive: bool,
    pub selected_preset: Option<PresetChoice>,
    pub profiles: Vec<OutputProfile>,
    pub profiles_migrated: bool,
    pub quick_disabled: bool,
    pub quick_suffix: String,
    // None marks settings written before the separate export modes existed.
    pub multi_mode: Option<bool>,
    pub single_profile: Option<usize>,
}

fn config_root() -> Result<PathBuf> {
    std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        .ok_or_else(|| "No local configuration directory".into())
}

fn remove_file_if_present(path: &std::path::Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

// Only exact app-owned temporary filenames, never arbitrary user files.
// Leave recent files alone in case another instance is still saving.
fn clean_stale(directory: &std::path::Path) -> Result<()> {
    let entries = match fs::read_dir(directory) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let parts: Vec<_> = name.split('.').collect();
        if parts.len() != 4
            || parts[0] != "settings"
            || parts[3] != "tmp"
            || parts[1].parse::<u32>().is_err()
            || parts[2].parse::<u128>().is_err()
        {
            continue;
        }
        let meta = fs::symlink_metadata(entry.path())?;
        if meta.is_file()
            && meta
                .modified()?
                .elapsed()
                .is_ok_and(|age| age.as_secs() > 86400)
        {
            remove_file_if_present(&entry.path())?;
        }
    }
    Ok(())
}

impl Preferences {
    pub fn multiple_keys(&self) -> Vec<Option<usize>> {
        let mut keys = Vec::new();
        if !self.quick_disabled {
            keys.push(None);
        }
        keys.extend(
            self.profiles
                .iter()
                .enumerate()
                .filter(|(_, p)| p.enabled)
                .map(|(i, _)| Some(i)),
        );
        keys
    }
    pub fn initialize_export_mode(&mut self) {
        if self.multi_mode.is_none() {
            let keys = self.multiple_keys();
            self.multi_mode = Some(keys.len() != 1);
            self.single_profile = keys.first().copied().flatten();
        }
        if self
            .single_profile
            .is_some_and(|i| i >= self.profiles.len())
        {
            self.single_profile = None;
        }
    }
    pub fn export_keys(&self) -> Vec<Option<usize>> {
        if self.multi_mode.unwrap_or(true) {
            self.multiple_keys()
        } else {
            vec![self.single_profile.filter(|&i| i < self.profiles.len())]
        }
    }
    pub fn remove_profile(&mut self, index: usize) {
        if index >= self.profiles.len() {
            return;
        }
        self.profiles.remove(index);
        self.single_profile = match self.single_profile {
            Some(i) if i == index => None,
            Some(i) if i > index => Some(i - 1),
            other => other,
        };
    }
    fn path() -> Result<PathBuf> {
        Ok(config_root()?
            .join("RendoXar")
            .join("ImageXar")
            .join("settings.json"))
    }
    fn legacy_path() -> Result<PathBuf> {
        Ok(config_root()?.join("ImageXar").join("settings.json"))
    }
    fn parse(bytes: &[u8]) -> Result<Self> {
        let mut prefs: Self = serde_json::from_slice(bytes)?;
        for p in &prefs.presets {
            validate(p)?;
        }
        // Preserve valid presets and paths even if a stored dimension or quality is invalid.
        if processing::dimensions_ok(prefs.settings.width, prefs.settings.height).is_err() {
            let defaults = processing::Settings::default();
            prefs.settings.width = defaults.width;
            prefs.settings.height = defaults.height;
        }
        prefs.settings.quality = prefs.settings.quality.clamp(1, 100);
        if prefs
            .selected_preset
            .as_ref()
            .is_some_and(|choice| !choice.matches_dimensions(&prefs.presets, &prefs.settings))
        {
            prefs.selected_preset = None;
        }
        if !prefs.profiles_migrated {
            // Preserve legacy presets, using the last known conversion settings for fields
            // that the older dimension-only format never stored. No extra output is enabled.
            for old in &prefs.presets {
                if prefs
                    .profiles
                    .iter()
                    .any(|p| p.name.eq_ignore_ascii_case(&old.name))
                {
                    continue;
                }
                let mut settings = prefs.settings.clone();
                settings.width = old.width;
                settings.height = old.height;
                if settings.resize == processing::Resize::Original {
                    settings.resize = processing::Resize::Fit;
                }
                prefs.profiles.push(OutputProfile {
                    name: old.name.clone(),
                    settings,
                    ..Default::default()
                });
            }
            prefs.profiles_migrated = true;
        }
        for p in &prefs.profiles {
            validate_profile(p)?;
        }
        processing::validate_suffix(&prefs.quick_suffix)?;
        prefs.initialize_export_mode();
        Ok(prefs)
    }
    pub fn load() -> Result<Self> {
        Self::load_from(Self::path()?, Self::legacy_path()?)
    }
    fn load_from(path: PathBuf, legacy: PathBuf) -> Result<Self> {
        if let Some(dir) = path.parent() {
            clean_stale(dir)?;
        }
        if let Some(dir) = legacy.parent() {
            clean_stale(dir)?;
        }
        match fs::read(&path) {
            Ok(bytes) => Self::parse(&bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                match fs::read(&legacy) {
                    Ok(bytes) => {
                        let prefs = Self::parse(&bytes)?;
                        // Verify the new settings before deleting the old file.
                        prefs.save_to(&path)?;
                        let saved = fs::read(&path)?;
                        if saved == serde_json::to_vec_pretty(&prefs)?
                            && fs::read(&legacy)? == bytes
                        {
                            remove_file_if_present(&legacy)?;
                            if let Some(dir) = legacy.parent() {
                                let _ = fs::remove_dir(dir);
                            }
                        }
                        Ok(prefs)
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
                    Err(e) => Err(e.into()),
                }
            }
            Err(e) => Err(e.into()),
        }
    }
    pub fn save(&self) -> Result<()> {
        self.save_to(&Self::path()?)
    }
    fn save_to(&self, path: &std::path::Path) -> Result<()> {
        let dir = path.parent().ok_or("No configuration folder")?;
        fs::create_dir_all(dir)?;
        clean_stale(dir)?;
        let tmp = path.with_extension(format!(
            "{}.{}.tmp",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        let bytes = serde_json::to_vec_pretty(self)?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        let result = (|| -> std::io::Result<()> {
            use std::io::Write;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, path)
        })();
        if let Err(e) = result {
            let _ = fs::remove_file(&tmp);
            return Err(e.into());
        }
        Ok(())
    }
    /// Explicit user reset; only ImageXar's known settings files.
    pub fn remove_local() -> Result<()> {
        for path in [Self::path()?, Self::legacy_path()?] {
            remove_file_if_present(&path)?;
            if let Some(dir) = path.parent() {
                clean_stale(dir)?;
                let _ = fs::remove_dir(dir);
            }
        }
        let _ = fs::remove_dir(config_root()?.join("RendoXar"));
        Ok(())
    }
}

pub fn validate(p: &Preset) -> Result<()> {
    if p.name.trim().is_empty() || p.name.chars().count() > 80 {
        return Err("Preset name must contain 1–80 characters.".into());
    }
    processing::dimensions_ok(p.width, p.height)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn category_folder_is_opt_in_and_tracks_global_destination() {
        let mut prefs = Preferences::parse(br#"{"profiles_migrated":true,"profiles":[{"name":"News","output":"custom"}]}"#).unwrap();
        let profile = &mut prefs.profiles[0];
        assert!(!profile.subfolder);
        assert_eq!(profile.destination(Some(std::path::Path::new("base"))), Some(PathBuf::from("custom")));
        profile.subfolder = true;
        assert_eq!(profile.destination(Some(std::path::Path::new("new-base"))), Some(PathBuf::from("new-base").join("News")));
        assert!(profile.destination(None).is_none());
        for invalid in ["..", ".", "CON", "a/b", "a\\b", "C:drive", "folder.", "folder "] {
            profile.name = invalid.into();
            assert!(validate_profile(profile).is_err(), "{invalid}");
        }
        profile.name = "News".into();
        let restored = Preferences::parse(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert!(restored.profiles[0].subfolder);
    }
    #[test]
    fn single_and_multiple_modes_preserve_independent_selections() {
        let mut p=Preferences::parse(br#"{"profiles_migrated":true,"quick_disabled":true,"profiles":[{"name":"Cover","enabled":true},{"name":"Card","enabled":true},{"name":"Other"}]}"#).unwrap();
        assert_eq!(p.multi_mode, Some(true));
        assert_eq!(p.export_keys(), vec![Some(0), Some(1)]);
        p.multi_mode = Some(false);
        p.single_profile = Some(2);
        assert_eq!(p.export_keys(), vec![Some(2)]);
        let mut restored = Preferences::parse(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!(restored.export_keys(), vec![Some(2)]);
        restored.multi_mode = Some(true);
        assert_eq!(restored.export_keys(), vec![Some(0), Some(1)]);
        restored.remove_profile(0);
        restored.multi_mode = Some(false);
        assert_eq!(restored.export_keys(), vec![Some(1)]);
        restored.remove_profile(1);
        assert_eq!(restored.export_keys(), vec![None]);
        restored.multi_mode = Some(true);
        assert_eq!(restored.export_keys(), vec![Some(0)]);
    }
    #[test]
    fn legacy_export_mode_preserves_exact_active_outputs() {
        let a=Preferences::parse(br#"{"profiles_migrated":true,"quick_disabled":true,"profiles":[{"name":"Cover","enabled":true}]}"#).unwrap();
        assert_eq!(a.multi_mode, Some(false));
        assert_eq!(a.export_keys(), vec![Some(0)]);
        let b = Preferences::parse(br#"{"profiles_migrated":true,"quick_disabled":true}"#).unwrap();
        assert_eq!(b.multi_mode, Some(true));
        assert!(b.export_keys().is_empty());
        let c = Preferences::parse(b"{}").unwrap();
        assert_eq!(c.multi_mode, Some(false));
        assert_eq!(c.export_keys(), vec![None]);
        let d = Preferences::parse(br#"{"multi_mode":false,"single_profile":99}"#).unwrap();
        assert_eq!(d.export_keys(), vec![None]);
    }
    #[test]
    fn dimension_presets_migrate_without_enabling_extra_outputs() {
        let old=Preferences::parse(br#"{"presets":[{"name":"Cover","width":800,"height":1200}],"settings":{"quality":75},"move_original":true}"#).unwrap();
        assert_eq!(old.profiles.len(), 1);
        assert_eq!(old.profiles[0].settings.width, 800);
        assert_eq!(old.profiles[0].settings.quality, 75);
        assert!(!old.profiles[0].enabled);
        assert!(!old.quick_disabled && old.move_original);
        let mut edited = old;
        edited.profiles[0].name = "New cover".into();
        edited.profiles[0].enabled = true;
        edited.profiles[0].suffix = "-cover".into();
        let next = Preferences::parse(&serde_json::to_vec(&edited).unwrap()).unwrap();
        assert_eq!(next.profiles, edited.profiles);
        assert_eq!(next.presets.len(), 1);
    }
    #[test]
    fn migration_preserves_presets_and_does_not_remove_other_files() {
        let root = std::env::temp_dir().join(format!(
            "imagexar-migration-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let legacy = root.join("ImageXar").join("settings.json");
        let target = root.join("RendoXar").join("ImageXar").join("settings.json");
        let other = legacy.with_file_name("other.txt");
        let prefs = Preferences {
            presets: vec![Preset {
                name: "Cover".into(),
                width: 800,
                height: 1200,
            }],
            ..Default::default()
        };
        prefs.save_to(&legacy).unwrap();
        fs::write(&other, b"keep").unwrap();
        let migrated = Preferences::load_from(target.clone(), legacy.clone()).unwrap();
        assert_eq!(migrated.presets[0].name, "Cover");
        assert!(!legacy.exists());
        assert_eq!(fs::read(&other).unwrap(), b"keep");
        assert!(target.is_file());
        assert_eq!(fs::read_dir(target.parent().unwrap()).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn conversion_settings_survive_repeated_saves_and_legacy_load() {
        use crate::processing::{Format, Resize, Settings};
        let root = std::env::temp_dir().join(format!(
            "imagexar-persistence-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = root.join("RendoXar").join("ImageXar").join("settings.json");
        let legacy = root.join("ImageXar").join("settings.json");
        let old = Preferences::parse(
            br#"{"presets":[{"name":"Cover","width":800,"height":1200}],"english":true}"#,
        )
        .unwrap();
        assert_eq!(old.settings, Settings::default());
        assert!(!old.move_original);
        let mut prefs = old;
        prefs.settings = Settings {
            width: 960,
            height: 499,
            resize: Resize::Manual,
            format: Format::Jpeg,
            quality: 73,
            lossless: true,
            upscale: true,
            background: [13, 22, 33],
        };
        prefs.recursive = true;
        prefs.output = Some(root.join("exports"));
        prefs.archive = Some(root.join("originals"));
        prefs.move_original = true;
        prefs.save_to(&path).unwrap();
        prefs.settings.quality = 81;
        prefs.save_to(&path).unwrap();
        let restored = Preferences::load_from(path.clone(), legacy).unwrap();
        assert_eq!(restored.settings, prefs.settings);
        assert!(restored.recursive && restored.english);
        assert_eq!(restored.output, prefs.output);
        assert_eq!(restored.archive, prefs.archive);
        assert!(restored.move_original);
        let mut disabled = restored.clone();
        disabled.move_original = false;
        disabled.save_to(&path).unwrap();
        assert!(
            !Preferences::parse(&fs::read(&path).unwrap())
                .unwrap()
                .move_original
        );
        assert_eq!(restored.presets[0].name, "Cover");
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn equal_dimensions_do_not_merge_preset_choices() {
        let mut prefs = Preferences::default();
        prefs.settings.width = 1280;
        prefs.settings.height = 720;
        prefs.presets.push(Preset {
            name: "News".into(),
            width: 1280,
            height: 720,
        });
        let hd = PresetChoice::Standard("HD".into());
        let news = PresetChoice::Custom("News".into());
        assert_ne!(hd, news);
        for choice in [hd, news] {
            prefs.selected_preset = Some(choice.clone());
            let restored = Preferences::parse(&serde_json::to_vec(&prefs).unwrap()).unwrap();
            assert_eq!(restored.selected_preset, Some(choice));
        }
        prefs.settings.width = 960;
        assert!(Preferences::parse(&serde_json::to_vec(&prefs).unwrap())
            .unwrap()
            .selected_preset
            .is_none());
        let legacy=Preferences::parse(br#"{"presets":[{"name":"News","width":1280,"height":720}],"settings":{"width":1280,"height":720}}"#).unwrap();
        assert!(legacy.selected_preset.is_none());
    }
    #[test]
    fn preset_roundtrip_and_validation() {
        let p = Preset {
            name: "Wallpaper".into(),
            width: 3440,
            height: 1440,
        };
        validate(&p).unwrap();
        let prefs = Preferences {
            presets: vec![p],
            ..Default::default()
        };
        let result: Preferences =
            serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert_eq!(result.presets[0].width, 3440);
        assert!(validate(&Preset {
            name: " ".into(),
            width: 0,
            height: 1
        })
        .is_err());
    }
}
