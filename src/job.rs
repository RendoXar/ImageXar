//! Session-only job preparation for the Seamless interface.
//! No filesystem writes, preference mutation or GUI dependencies.
use crate::{
    preferences::OutputProfile,
    processing::{self, CropSelection, Geometry, GeometryError, Resize},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

pub type ProfileId = u64;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceStamp {
    pub dimensions: (u32, u32),
    pub digest: [u8; 32],
}
impl SourceStamp {
    pub fn inspect(path: &Path) -> processing::Result<Self> {
        let (dimensions, digest) = processing::inspect_source(path)?;
        Ok(Self { dimensions, digest })
    }
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct OutputKey {
    pub source: PathBuf,
    pub profile: ProfileId,
}
#[derive(Debug, Clone)]
pub struct PlannedOutput {
    config: OutputProfile,
    crop: CropSelection,
    confirmed: bool,
}
fn same_ratio(a: &processing::Settings, b: &processing::Settings) -> bool {
    a.width > 0
        && a.height > 0
        && b.width > 0
        && b.height > 0
        && u64::from(a.width) * u64::from(b.height) == u64::from(b.width) * u64::from(a.height)
}
impl PlannedOutput {
    fn new(config: OutputProfile) -> Self {
        Self {
            config,
            crop: Default::default(),
            confirmed: false,
        }
    }
    pub fn config(&self) -> &OutputProfile {
        &self.config
    }
    pub fn crop(&self) -> CropSelection {
        self.crop
    }
    pub fn confirmed(&self) -> bool {
        self.confirmed
    }
    fn replace_config(&mut self, config: OutputProfile) {
        let a = &self.config.settings;
        let b = &config.settings;
        if a.resize != b.resize || !same_ratio(a, b) {
            self.crop = Default::default();
            self.confirmed = false;
        }
        self.config = config;
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readiness {
    Ready(Geometry),
    CropRequired,
    SourceUnavailable,
    InvalidGeometry(GeometryError),
    InvalidProfile,
    MissingDestination,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preparation {
    Empty,
    Incomplete,
    Ready,
}
#[derive(Debug, Default, Clone)]
pub struct Job {
    sources: BTreeMap<PathBuf, Option<SourceStamp>>,
    profiles: BTreeMap<ProfileId, OutputProfile>,
    outputs: BTreeMap<OutputKey, PlannedOutput>,
    active: BTreeSet<ProfileId>,
    next_id: ProfileId,
}
impl Job {
    pub fn add_profile(&mut self, template: &OutputProfile) -> processing::Result<ProfileId> {
        crate::preferences::validate_profile(template)?;
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or("Profile identity exhausted")?;
        self.profiles.insert(id, template.clone());
        for path in self.sources.keys() {
            self.outputs.insert(
                OutputKey {
                    source: path.clone(),
                    profile: id,
                },
                PlannedOutput::new(template.clone()),
            );
        }
        Ok(id)
    }
    /// Activation changes membership only; prepared inactive outputs can be restored.
    pub fn set_active(&mut self, ids: &[ProfileId]) -> processing::Result<()> {
        if ids.iter().any(|id| !self.profiles.contains_key(id)) {
            return Err("Unknown job profile".into());
        }
        self.active = ids.iter().copied().collect();
        Ok(())
    }
    pub fn remove_profile(&mut self, id: ProfileId) {
        self.profiles.remove(&id);
        self.active.remove(&id);
        self.outputs.retain(|key, _| key.profile != id);
    }
    /// Add a source without resetting any other source or confirmed crop.
    /// The caller supplies its normalized path and inspected identity, or None on error.
    pub fn set_source(&mut self, path: PathBuf, stamp: Option<SourceStamp>) {
        let previous = self.sources.insert(path.clone(), stamp);
        if previous == Some(stamp) {
            return;
        }
        for (&id, template) in &self.profiles {
            let entry = self
                .outputs
                .entry(OutputKey {
                    source: path.clone(),
                    profile: id,
                })
                .or_insert_with(|| PlannedOutput::new(template.clone()));
            entry.confirmed = false;
            entry.crop = Default::default();
        }
    }
    pub fn remove_source(&mut self, path: &Path) {
        self.sources.remove(path);
        self.outputs.retain(|key, _| key.source != path);
    }
    /// Drop all source-specific plans without changing profile templates or activation.
    pub fn clear_sources(&mut self) {
        self.sources.clear();
        self.outputs.clear();
    }
    pub fn active_keys(&self) -> impl Iterator<Item = &OutputKey> {
        self.outputs
            .keys()
            .filter(|key| self.active.contains(&key.profile))
    }
    pub fn output(&self, key: &OutputKey) -> Option<&PlannedOutput> {
        self.outputs.get(key)
    }
    pub fn profile(&self, id: ProfileId) -> Option<&OutputProfile> {
        self.profiles.get(&id)
    }
    pub fn source_stamp(&self, path: &Path) -> Option<SourceStamp> {
        self.sources.get(path).copied().flatten()
    }

    /// Changes only the selected planned output, never the saved template.
    pub fn override_output(
        &mut self,
        key: &OutputKey,
        config: OutputProfile,
    ) -> processing::Result<()> {
        crate::preferences::validate_profile(&config)?;
        self.outputs
            .get_mut(key)
            .ok_or("Unknown planned output")?
            .replace_config(config);
        Ok(())
    }
    /// Explicit profile-wide change in the current job. Newly imported images inherit it.
    pub fn override_profile(
        &mut self,
        id: ProfileId,
        config: OutputProfile,
    ) -> processing::Result<()> {
        crate::preferences::validate_profile(&config)?;
        let template = self.profiles.get_mut(&id).ok_or("Unknown job profile")?;
        *template = config.clone();
        for (key, output) in &mut self.outputs {
            if key.profile == id {
                output.replace_config(config.clone());
            }
        }
        Ok(())
    }
    /// Change one method for the job profile and its outputs, retaining individual
    /// size, quality, folder and other overrides. Existing manual selections remain.
    pub fn set_profile_resize(&mut self, id: ProfileId, resize: Resize) -> processing::Result<()> {
        let mut template = self.profiles.get(&id).ok_or("Unknown job profile")?.clone();
        template.settings.resize = resize;
        crate::preferences::validate_profile(&template)?;
        let changes: Vec<_> = self
            .outputs
            .iter()
            .filter(|(k, _)| k.profile == id)
            .map(|(k, p)| {
                let mut config = p.config.clone();
                config.settings.resize = resize;
                (k.clone(), config)
            })
            .collect();
        for (_, config) in &changes {
            crate::preferences::validate_profile(config)?;
        }
        self.profiles.insert(id, template);
        for (key, config) in changes {
            self.outputs
                .get_mut(&key)
                .expect("known planned output")
                .replace_config(config);
        }
        Ok(())
    }
    pub fn set_crop(&mut self, key: &OutputKey, crop: CropSelection) -> processing::Result<()> {
        let output = self.outputs.get_mut(key).ok_or("Unknown planned output")?;
        if output.config.settings.resize != Resize::Manual {
            return Err("Not a manual crop".into());
        }
        if output.crop != crop {
            output.crop = crop;
            output.confirmed = false;
        }
        Ok(())
    }
    pub fn confirm_crop(&mut self, key: &OutputKey) -> processing::Result<()> {
        let source = self
            .sources
            .get(&key.source)
            .copied()
            .flatten()
            .ok_or("Source unavailable")?;
        let output = self.outputs.get_mut(key).ok_or("Unknown planned output")?;
        if output.config.settings.resize != Resize::Manual {
            return Err("Not a manual crop".into());
        }
        processing::plan_geometry(
            source.dimensions.0,
            source.dimensions.1,
            &output.config.settings,
            output.crop,
        )?;
        output.confirmed = true;
        Ok(())
    }
    /// Geometry/confirmation check only; the worker must separately revalidate actual
    /// source bytes, destinations, available storage, names and archive before writing.
    pub fn readiness(&self, key: &OutputKey, default_output: Option<&Path>) -> Option<Readiness> {
        let output = self.outputs.get(key)?;
        let Some(source) = self.sources.get(&key.source).copied().flatten() else {
            return Some(Readiness::SourceUnavailable);
        };
        if crate::preferences::validate_profile(&output.config).is_err() {
            return Some(Readiness::InvalidProfile);
        }
        let geometry = match processing::plan_geometry(
            source.dimensions.0,
            source.dimensions.1,
            &output.config.settings,
            output.crop,
        ) {
            Ok(g) => g,
            Err(e) => return Some(Readiness::InvalidGeometry(e)),
        };
        if output.config.settings.resize == Resize::Manual && !output.confirmed {
            return Some(Readiness::CropRequired);
        }
        if output.config.output.as_deref().or(default_output).is_none() {
            return Some(Readiness::MissingDestination);
        }
        Some(Readiness::Ready(geometry))
    }
    pub fn preparation(&self, default_output: Option<&Path>) -> Preparation {
        let mut keys = self.active_keys().peekable();
        if keys.peek().is_none() {
            return Preparation::Empty;
        }
        if keys.all(|key| {
            matches!(
                self.readiness(key, default_output),
                Some(Readiness::Ready(_))
            )
        }) {
            Preparation::Ready
        } else {
            Preparation::Incomplete
        }
    }
    /// Snapshot is prepared geometry and user choices, NOT permission to write.
    pub fn prepared_outputs(
        &self,
        default_output: Option<&Path>,
    ) -> processing::Result<Vec<(OutputKey, SourceStamp, processing::OutputJob)>> {
        if self.preparation(default_output) != Preparation::Ready {
            return Err("Job preparation incomplete".into());
        }
        self.active_keys()
            .map(|key| {
                let p = &self.outputs[key];
                let stamp = self.sources[&key.source].ok_or("Source unavailable")?;
                let dir = p
                    .config
                    .output
                    .as_deref()
                    .or(default_output)
                    .ok_or("Missing destination")?;
                Ok((
                    key.clone(),
                    stamp,
                    processing::OutputJob {
                        name: p.config.name.clone(),
                        output: dir.to_path_buf(),
                        settings: p.config.settings.clone(),
                        suffix: p.config.suffix.clone(),
                        crop: p.crop,
                    },
                ))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::processing::{Format, Settings};
    fn profile(name: &str, w: u32, h: u32, manual: bool, upscale: bool) -> OutputProfile {
        OutputProfile {
            name: name.into(),
            settings: Settings {
                width: w,
                height: h,
                resize: if manual { Resize::Manual } else { Resize::Crop },
                upscale,
                format: Format::Png,
                ..Default::default()
            },
            ..Default::default()
        }
    }
    fn stamp(n: u8) -> SourceStamp {
        SourceStamp {
            dimensions: (2400, 1800),
            digest: [n; 32],
        }
    }
    fn key(path: &str, profile: ProfileId) -> OutputKey {
        OutputKey {
            source: path.into(),
            profile,
        }
    }
    #[test]
    fn four_manual_outputs_need_individual_confirmation() {
        let mut job = Job::default();
        let card = job
            .add_profile(&profile("Card", 640, 360, true, false))
            .unwrap();
        let cover = job
            .add_profile(&profile("Cover", 800, 1200, true, false))
            .unwrap();
        for path in ["one.png", "two.png"] {
            job.set_source(path.into(), Some(stamp(1)));
        }
        job.set_active(&[card, cover]).unwrap();
        assert_eq!(job.active_keys().count(), 4);
        let dir = Some(Path::new("out"));
        for k in [
            key("one.png", card),
            key("one.png", cover),
            key("two.png", card),
        ] {
            job.confirm_crop(&k).unwrap();
        }
        assert_eq!(job.preparation(dir), Preparation::Incomplete);
        assert!(job.prepared_outputs(dir).is_err());
        job.confirm_crop(&key("two.png", cover)).unwrap();
        assert_eq!(job.prepared_outputs(dir).unwrap().len(), 4);
    }
    #[test]
    fn changes_stay_local_and_source_replacement_invalidates_only_that_source() {
        let mut job = Job::default();
        let template = profile("Card", 640, 360, true, false);
        let card = job.add_profile(&template).unwrap();
        let wall = job
            .add_profile(&profile("Wallpaper", 3440, 1440, false, true))
            .unwrap();
        job.set_source("one".into(), Some(stamp(1)));
        job.set_source("two".into(), Some(stamp(2)));
        job.set_active(&[card, wall]).unwrap();
        let a = key("one", card);
        let b = key("two", card);
        job.confirm_crop(&a).unwrap();
        job.confirm_crop(&b).unwrap();
        let mut changed = template.clone();
        changed.settings.quality = 42;
        job.override_output(&a, changed.clone()).unwrap();
        assert!(job.output(&a).unwrap().confirmed());
        assert_eq!(job.output(&b).unwrap().config(), &template);
        assert_eq!(template.settings.quality, 90);
        changed.settings.width = 1280;
        changed.settings.height = 720;
        job.override_output(&a, changed.clone()).unwrap();
        assert!(job.output(&a).unwrap().confirmed());
        changed.settings.height = 1200;
        job.override_output(&a, changed).unwrap();
        assert!(!job.output(&a).unwrap().confirmed());
        assert!(job.output(&b).unwrap().confirmed());
        job.set_source("two".into(), Some(stamp(3)));
        assert!(!job.output(&b).unwrap().confirmed());
        assert_eq!(
            job.output(&key("one", wall))
                .unwrap()
                .config()
                .settings
                .width,
            3440
        );
        assert!(!job.output(&a).unwrap().config().settings.upscale);
    }
    #[test]
    fn inactive_outputs_keep_state_and_ids_are_not_reused() {
        let mut job = Job::default();
        let p = profile("Cover", 800, 1200, true, false);
        let a = job.add_profile(&p).unwrap();
        let b = job.add_profile(&p).unwrap();
        job.set_source("one".into(), Some(stamp(1)));
        job.set_active(&[a, b]).unwrap();
        job.confirm_crop(&key("one", b)).unwrap();
        job.set_active(&[a]).unwrap();
        job.set_active(&[b]).unwrap();
        assert!(job.output(&key("one", b)).unwrap().confirmed());
        job.remove_profile(a);
        let c = job.add_profile(&p).unwrap();
        assert!(c > b);
        assert_eq!(job.active_keys().count(), 1);
        assert!(job.output(&key("one", b)).unwrap().confirmed());
        job.remove_source(Path::new("one"));
        assert_eq!(job.active_keys().count(), 0);
    }
    #[test]
    fn same_ratio_resize_rechecks_pixels_without_expanding_crop() {
        let mut job = Job::default();
        let mut p = profile("Card", 640, 360, true, false);
        let id = job.add_profile(&p).unwrap();
        job.set_source("one".into(), Some(stamp(1)));
        job.set_active(&[id]).unwrap();
        let k = key("one", id);
        job.set_crop(
            &k,
            CropSelection {
                x: 0.2,
                y: 0.5,
                scale: 0.4,
            },
        )
        .unwrap();
        job.confirm_crop(&k).unwrap();
        p.settings.width = 1280;
        p.settings.height = 720;
        job.override_output(&k, p).unwrap();
        assert!(job.output(&k).unwrap().confirmed());
        assert_eq!(job.output(&k).unwrap().crop().scale, 0.4);
        assert_eq!(
            job.readiness(&k, Some(Path::new("out"))),
            Some(Readiness::InvalidGeometry(GeometryError::UpscalingRequired))
        );
        assert!(job.prepared_outputs(Some(Path::new("out"))).is_err());
    }
    #[test]
    fn geometry_matches_transform_for_all_methods() {
        let img = image::DynamicImage::new_rgba8(40, 20);
        for resize in [
            Resize::Original,
            Resize::Fit,
            Resize::Crop,
            Resize::Manual,
            Resize::Pad,
        ] {
            for upscale in [false, true] {
                for (width, height) in [(10, 10), (80, 40), (80, 10), (1, 30)] {
                    let s = Settings {
                        width,
                        height,
                        resize,
                        upscale,
                        ..Default::default()
                    };
                    let crop = CropSelection {
                        x: 0.25,
                        y: 0.5,
                        scale: 0.5,
                    };
                    let g = processing::plan_geometry(40, 20, &s, crop);
                    let actual = processing::transform_with_crop(&img, &s, crop);
                    match (g, actual) {
                        (Ok(g), Ok(a)) => assert_eq!(g.output, (a.width(), a.height())),
                        (Err(_), Err(_)) => {}
                        _ => panic!("Geometry and transform disagree"),
                    }
                }
            }
        }
    }
    #[test]
    fn profile_override_inherits_for_new_sources_without_touching_other_profiles() {
        let mut job = Job::default();
        let p = profile("Card", 640, 360, false, false);
        let a = job.add_profile(&p).unwrap();
        let b = job.add_profile(&p).unwrap();
        job.set_source("one".into(), Some(stamp(1)));
        let mut changed = p.clone();
        changed.settings.quality = 50;
        job.override_profile(a, changed.clone()).unwrap();
        job.set_source("two".into(), Some(stamp(2)));
        assert_eq!(job.output(&key("two", a)).unwrap().config(), &changed);
        assert_eq!(job.output(&key("one", b)).unwrap().config(), &p);
        assert_eq!(job.output(&key("two", b)).unwrap().config(), &p);
    }
}
