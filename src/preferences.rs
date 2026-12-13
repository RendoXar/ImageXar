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

impl Preferences {
    fn path() -> Result<PathBuf> {
        let root = std::env::var_os("APPDATA")
            .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
            .ok_or("No local configuration directory")?;
        Ok(root.join("ImageXar").join("settings.json"))
    }
    pub fn load() -> Result<Self> {
        let path=Self::path()?;
        let bytes=match fs::read(path) {
            Ok(bytes)=>bytes,
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(Self::default()),
            Err(e)=>return Err(e.into()),
        };
        let prefs: Self=serde_json::from_slice(&bytes)?;
        for p in &prefs.presets { validate(p)?; }
        Ok(prefs)
    }
    pub fn save(&self) -> Result<()> {
        let path=Self::path()?;
        fs::create_dir_all(path.parent().ok_or("No configuration folder")?)?;
        let tmp=path.with_extension(format!("{}.{}.tmp",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()));
        let bytes=serde_json::to_vec_pretty(self)?;
        {
            use std::io::Write;
            let mut file=fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
        }
        if let Err(e)=fs::rename(&tmp,&path) {let _=fs::remove_file(&tmp);return Err(e.into());}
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
