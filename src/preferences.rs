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

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub presets: Vec<Preset>,
    pub output: Option<PathBuf>,
    pub archive: Option<PathBuf>,
    pub english: bool,
}

fn config_root() -> Result<PathBuf> {
    std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        .ok_or_else(||"No local configuration directory".into())
}

fn remove_file_if_present(path:&std::path::Path)->Result<()> {
    match fs::remove_file(path) {
        Ok(())=>Ok(()),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(()),
        Err(e)=>Err(e.into()),
    }
}

// Only exact app-owned temporary filenames, never arbitrary user files.
// Leave recent files alone in case another instance is still saving.
fn clean_stale(directory:&std::path::Path) -> Result<()> {
    let entries=match fs::read_dir(directory) {
        Ok(e)=>e,
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(()),
        Err(e)=>return Err(e.into()),
    };
    for entry in entries {
        let entry=entry?;
        let name=entry.file_name();
        let Some(name)=name.to_str() else {continue};
        let parts:Vec<_>=name.split('.').collect();
        if parts.len()!=4 || parts[0]!="settings" || parts[3]!="tmp"
            || parts[1].parse::<u32>().is_err() || parts[2].parse::<u128>().is_err() {continue;}
        let meta=fs::symlink_metadata(entry.path())?;
        if meta.is_file() && meta.modified()?.elapsed().is_ok_and(|age|age.as_secs()>86400) {
            remove_file_if_present(&entry.path())?;
        }
    }
    Ok(())
}

impl Preferences {
    fn path() -> Result<PathBuf> {
        Ok(config_root()?.join("RendoXar").join("ImageXar").join("settings.json"))
    }
    fn legacy_path()->Result<PathBuf>{
        Ok(config_root()?.join("ImageXar").join("settings.json"))
    }
    fn parse(bytes:&[u8])->Result<Self>{
        let prefs:Self=serde_json::from_slice(bytes)?;
        for p in &prefs.presets {validate(p)?;}
        Ok(prefs)
    }
    pub fn load() -> Result<Self> {
        let path=Self::path()?;
        let legacy=Self::legacy_path()?;
        if let Some(dir)=path.parent(){clean_stale(dir)?;}
        if let Some(dir)=legacy.parent(){clean_stale(dir)?;}
        match fs::read(&path) {
            Ok(bytes)=>Self::parse(&bytes),
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{
                match fs::read(&legacy) {
                    Ok(bytes)=>{
                        let prefs=Self::parse(&bytes)?;
                        // Verify the new settings before deleting the old file.
                        prefs.save()?;
                        let saved=fs::read(&path)?;
                        if saved==serde_json::to_vec_pretty(&prefs)? && fs::read(&legacy)?==bytes {
                            remove_file_if_present(&legacy)?;
                            if let Some(dir)=legacy.parent(){let _=fs::remove_dir(dir);}
                        }
                        Ok(prefs)
                    }
                    Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(Self::default()),
                    Err(e)=>Err(e.into()),
                }
            }
            Err(e)=>Err(e.into()),
        }
    }
    pub fn save(&self) -> Result<()> {
        let path=Self::path()?;
        let dir=path.parent().ok_or("No configuration folder")?;
        fs::create_dir_all(dir)?;
        clean_stale(dir)?;
        let tmp=path.with_extension(format!("{}.{}.tmp",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()));
        let bytes=serde_json::to_vec_pretty(self)?;
        let mut file=fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        let result=(||->std::io::Result<()>{
            use std::io::Write;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp,&path)
        })();
        if let Err(e)=result {let _=fs::remove_file(&tmp);return Err(e.into());}
        Ok(())
    }
    /// Explicit user reset; only ImageXar's known settings files.
    pub fn remove_local()->Result<()>{
        for path in [Self::path()?,Self::legacy_path()?] {
            remove_file_if_present(&path)?;
            if let Some(dir)=path.parent(){clean_stale(dir)?;let _=fs::remove_dir(dir);}
        }
        let _=fs::remove_dir(config_root()?.join("RendoXar"));
        Ok(())
    }
}

pub fn validate(p: &Preset) -> Result<()> {
    if p.name.trim().is_empty() || p.name.chars().count()>80 {
        return Err("Preset name must contain 1–80 characters.".into());
    }
    processing::dimensions_ok(p.width,p.height)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preset_roundtrip_and_validation() {
        let p=Preset{name:"Wallpaper".into(),width:3440,height:1440};
        validate(&p).unwrap();
        let prefs=Preferences{presets:vec![p],..Default::default()};
        let result:Preferences=serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        assert_eq!(result.presets[0].width,3440);
        assert!(validate(&Preset{name:" ".into(),width:0,height:1}).is_err());
    }
}
