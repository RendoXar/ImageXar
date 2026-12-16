//! Filesystem preflight for a prepared job. No image exports or source mutations.
//! Writability probes create and remove uniquely named empty files in selected destinations.
use crate::{
    job::{Job, OutputKey, Readiness, SourceStamp},
    processing::{self, OutputJob},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Debug, Clone, Copy)]
pub enum ArchiveRequest<'a> {
    Disabled,
    Enabled(Option<&'a Path>),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Job,
    Source(PathBuf),
    Output(OutputKey),
    Directory(PathBuf),
    Archive,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    EmptyJob,
    SourceUnreadable,
    SourceChanged,
    Preparation(Readiness),
    MissingDirectory,
    NotWritable,
    InvalidFilename,
    NameCollision,
    ArchiveMissing,
    ArchiveConflict,
    SpaceUnknown,
    SpaceEstimateLow,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub scope: Scope,
    pub code: Code,
    pub detail: String,
    pub blocking: bool,
}
pub struct CheckedJob {
    outputs: Vec<(OutputKey, SourceStamp, OutputJob)>,
    archive: Option<PathBuf>,
}
impl CheckedJob {
    pub fn outputs(&self) -> &[(OutputKey, SourceStamp, OutputJob)] {
        &self.outputs
    }
    pub fn archive(&self) -> Option<&Path> {
        self.archive.as_deref()
    }
}
/// A successful preflight is a snapshot, not an archive consent or a filesystem lock.
pub struct Report {
    pub findings: Vec<Finding>,
    pub planned: usize,
    checked: Option<CheckedJob>,
}
impl Report {
    pub fn checked(&self) -> Option<&CheckedJob> {
        self.checked.as_ref()
    }
    pub fn into_checked(self) -> Option<CheckedJob> {
        self.checked
    }
}
fn finding(
    findings: &mut Vec<Finding>,
    scope: Scope,
    code: Code,
    detail: impl Into<String>,
    blocking: bool,
) {
    findings.push(Finding {
        scope,
        code,
        detail: detail.into(),
        blocking,
    });
}
fn path_key(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(path.to_string_lossy().to_lowercase())
    }
    #[cfg(not(windows))]
    {
        path.to_path_buf()
    }
}
fn directory(path: &Path) -> io::Result<PathBuf> {
    let p = path.canonicalize()?;
    if !p.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Not a directory",
        ));
    }
    Ok(p)
}
static PROBE_COUNTER: AtomicU64 = AtomicU64::new(0);
fn probe_writable(dir: &Path) -> io::Result<()> {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    for _ in 0..32 {
        let id = PROBE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!(
            ".imagexar-preflight-{}-{nonce}-{id}.tmp",
            std::process::id()
        ));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => {
                drop(file);
                return fs::remove_file(&path).map_err(|e| {
                    io::Error::new(
                        e.kind(),
                        format!(
                            "Could not remove own preflight probe {}: {e}",
                            path.display()
                        ),
                    )
                });
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "No free preflight probe name",
    ))
}
/// Windows filename rules apply on every platform because the shipped app targets Windows.
pub(crate) fn filename_valid(name: &str) -> bool {
    if name.is_empty()
        || name.encode_utf16().count() > 255
        || name.ends_with('.')
        || name.ends_with(' ')
        || name
            .chars()
            .any(|c| c < ' ' || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
    {
        return false;
    }
    let first = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    if matches!(
        first.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return false;
    }
    !["COM", "LPT"].iter().any(|p| {
        first.strip_prefix(*p).is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    })
}
fn output_filename(path: &Path, suffix: &str, extension: &str) -> Option<String> {
    let stem = path.file_stem()?.to_str()?;
    let name = format!("{stem}{suffix}.{extension}");
    // Reserve room for the existing -9999 conflict suffix.
    let numbered = format!("{stem}{suffix}-9999.{extension}");
    (filename_valid(&name) && filename_valid(&numbered)).then_some(name)
}
#[cfg(windows)]
fn free_space(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            available: *mut u64,
            total: *mut u64,
            free: *mut u64,
        ) -> i32;
    }
    let wide: Vec<u16> = dir
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut available = 0_u64;
    // The UTF-16 buffer is NUL terminated; the output pointer is valid for this call.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(available)
}
#[cfg(not(windows))]
fn free_space(_dir: &Path) -> Option<u64> {
    None
}

fn add_estimate(estimates: &mut BTreeMap<PathBuf, (PathBuf, u64)>, dir: &Path, bytes: u64) {
    let entry = estimates
        .entry(path_key(dir))
        .or_insert_with(|| (dir.to_path_buf(), 0));
    entry.1 = entry.1.saturating_add(bytes);
}
fn check_name(
    findings: &mut Vec<Finding>,
    names: &mut BTreeSet<PathBuf>,
    dir: &Path,
    name: String,
    scope: Scope,
) {
    let dest = dir.join(name);
    let duplicate = !names.insert(path_key(&dest));
    let exists = match fs::symlink_metadata(&dest) {
        Ok(_) => true,
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => {
            finding(
                findings,
                scope,
                Code::NotWritable,
                format!("{}: {e}", dest.display()),
                true,
            );
            return;
        }
    };
    if duplicate || exists {
        finding(
            findings,
            scope,
            Code::NameCollision,
            format!(
                "{}: a numbered name will be reserved at export",
                dest.display()
            ),
            false,
        );
    }
}
/// Run on a worker, not every UI frame. Check each source once, and probe each
/// canonical destination once. Files may still change after this snapshot.
pub fn check(
    job: &Job,
    default_output: Option<&Path>,
    archive_request: ArchiveRequest<'_>,
) -> Report {
    let mut findings = Vec::new();
    let keys: Vec<_> = job.active_keys().cloned().collect();
    if keys.is_empty() {
        finding(
            &mut findings,
            Scope::Job,
            Code::EmptyJob,
            "No active outputs",
            true,
        );
    }
    let mut sources = BTreeSet::new();
    let mut source_dirs = BTreeSet::new();
    let mut source_sizes = BTreeMap::new();
    for key in &keys {
        if !sources.insert(key.source.clone()) {
            continue;
        }
        let scope = Scope::Source(key.source.clone());
        match SourceStamp::inspect(&key.source) {
            Ok(actual) if Some(actual) == job.source_stamp(&key.source) => {}
            Ok(_) => finding(
                &mut findings,
                scope.clone(),
                Code::SourceChanged,
                "Source changed or has not been inspected; refresh and review crops",
                true,
            ),
            Err(e) => finding(
                &mut findings,
                scope.clone(),
                Code::SourceUnreadable,
                e.to_string(),
                true,
            ),
        }
        match key
            .source
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "No source directory"))
            .and_then(directory)
        {
            Ok(dir) => {
                source_dirs.insert(path_key(&dir));
            }
            Err(e) => finding(
                &mut findings,
                scope.clone(),
                Code::SourceUnreadable,
                e.to_string(),
                true,
            ),
        }
        if let Ok(meta) = fs::metadata(&key.source) {
            source_sizes.insert(key.source.clone(), meta.len());
        }
    }
    let mut dirs: BTreeMap<PathBuf, PathBuf> = BTreeMap::new();
    let mut output_dirs = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut estimates = BTreeMap::new();
    let mut resolved = BTreeMap::new();
    for key in &keys {
        let scope = Scope::Output(key.clone());
        let Some(p) = job.output(key) else {
            continue;
        };
        let geometry = match job.readiness(key, default_output) {
            Some(Readiness::Ready(g)) => Some(g),
            Some(reason) => {
                finding(
                    &mut findings,
                    scope.clone(),
                    Code::Preparation(reason),
                    format!("{reason:?}"),
                    true,
                );
                None
            }
            None => None,
        };
        let Some(target) = p.config().base_output(default_output) else {
            continue;
        };
        let dir = match directory(target).and_then(|base| {
            if p.config().subfolder {
                processing::category_directory(&base, &p.config().name, false)
            } else {
                Ok(base)
            }
        }) {
            Ok(dir) => dir,
            Err(e) => {
                finding(
                    &mut findings,
                    scope.clone(),
                    Code::MissingDirectory,
                    format!("{}: {e}", target.display()),
                    true,
                );
                continue;
            }
        };
        let k = path_key(&dir);
        output_dirs.insert(k.clone());
        // A missing opted-in category is checked against its existing parent.
        // Preflight must not create it. Existing categories are probed directly.
        let probe = if p.config().subfolder && !dir.exists() {
            dir.parent().expect("validated category parent").to_path_buf()
        } else {
            dir.clone()
        };
        dirs.entry(path_key(&probe)).or_insert_with(|| probe.clone());
        resolved.insert(key.clone(), dir.clone());
        match output_filename(
            &key.source,
            &p.config().suffix,
            p.config().settings.format.extension(),
        ) {
            Some(name) => check_name(&mut findings, &mut names, &dir, name, scope.clone()),
            None => finding(
                &mut findings,
                scope.clone(),
                Code::InvalidFilename,
                "Invalid output filename or insufficient room for numbered suffix",
                true,
            ),
        }
        if let Some(g) = geometry {
            // Heuristic, not a compressed-size prediction: 4 bytes/pixel + 64 KiB.
            add_estimate(
                &mut estimates,
                &probe,
                u64::from(g.output.0) * u64::from(g.output.1) * 4 + 65536,
            );
        }
    }
    let archive = match archive_request {
        ArchiveRequest::Disabled => None,
        ArchiveRequest::Enabled(None) => {
            finding(
                &mut findings,
                Scope::Archive,
                Code::ArchiveMissing,
                "Choose an original archive directory",
                true,
            );
            None
        }
        ArchiveRequest::Enabled(Some(path)) => {
            match directory(path) {
                Ok(dir) => {
                    let k = path_key(&dir);
                    if source_dirs.contains(&k) || output_dirs.contains(&k) {
                        finding(
                            &mut findings,
                            Scope::Archive,
                            Code::ArchiveConflict,
                            "Archive must differ from every source and output directory",
                            true,
                        );
                    } else {
                        dirs.entry(k).or_insert_with(|| dir.clone());
                        for source in &sources {
                            let scope = Scope::Source(source.clone());
                            match source.file_name().and_then(|n| n.to_str()) {
                                Some(name) if filename_valid(name) => {
                                    let numbered = match (
                                        source.file_stem().and_then(|n| n.to_str()),
                                        source.extension().and_then(|n| n.to_str()),
                                    ) {
                                        (Some(stem), Some(ext)) => format!("{stem}-9999.{ext}"),
                                        (Some(stem), None) => format!("{stem}-9999"),
                                        _ => String::new(),
                                    };
                                    if filename_valid(&numbered) {
                                        check_name(
                                            &mut findings,
                                            &mut names,
                                            &dir,
                                            name.to_owned(),
                                            scope,
                                        );
                                    } else {
                                        finding(&mut findings,scope,Code::InvalidFilename,"Archive name has insufficient room for numbered suffix",true);
                                    }
                                }
                                _ => finding(
                                    &mut findings,
                                    scope,
                                    Code::InvalidFilename,
                                    "Invalid archive filename",
                                    true,
                                ),
                            }
                            if let Some(bytes) = source_sizes.get(source) {
                                add_estimate(&mut estimates, &dir, *bytes);
                            }
                        }
                    }
                    Some(dir)
                }
                Err(e) => {
                    finding(
                        &mut findings,
                        Scope::Archive,
                        Code::ArchiveMissing,
                        format!("{}: {e}", path.display()),
                        true,
                    );
                    None
                }
            }
        }
    };
    // Never touch directories when an earlier blocking conflict already prevents execution.
    if !findings.iter().any(|f| f.blocking) {
        for dir in dirs.values() {
            if let Err(e) = probe_writable(dir) {
                finding(
                    &mut findings,
                    Scope::Directory(dir.clone()),
                    Code::NotWritable,
                    e.to_string(),
                    true,
                );
            }
        }
        // Per-directory advisory estimates; shared volumes and actual encoder sizes
        // can differ. The writer must handle disk-full errors without source loss.
        for (dir, bytes) in estimates.values() {
            match free_space(dir) {
                Some(n) if n < *bytes => finding(
                    &mut findings,
                    Scope::Directory(dir.clone()),
                    Code::SpaceEstimateLow,
                    format!("Estimated {bytes} bytes, available {n} bytes"),
                    false,
                ),
                None => finding(
                    &mut findings,
                    Scope::Directory(dir.clone()),
                    Code::SpaceUnknown,
                    "Available disk space could not be determined",
                    false,
                ),
                _ => {}
            }
        }
    }
    let checked = if findings.iter().any(|f| f.blocking) {
        None
    } else {
        match job.prepared_outputs(default_output) {
            Ok(mut outputs) => {
                for (key, _, output) in &mut outputs {
                    if let Some(dir) = resolved.get(key) {
                        output.output = dir.clone();
                    }
                }
                Some(CheckedJob { outputs, archive })
            }
            Err(e) => {
                finding(
                    &mut findings,
                    Scope::Job,
                    Code::EmptyJob,
                    e.to_string(),
                    true,
                );
                None
            }
        }
    };
    Report {
        findings,
        planned: keys.len(),
        checked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        preferences::OutputProfile,
        processing::{Format, Resize, Settings},
    };
    struct Fixture {
        root: PathBuf,
        source: PathBuf,
        out: PathBuf,
        archive: PathBuf,
    }
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "imagexar-preflight-test-{}-{}",
                std::process::id(),
                PROBE_COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            let out = root.join("out");
            let archive = root.join("archive");
            fs::create_dir(&out).unwrap();
            fs::create_dir(&archive).unwrap();
            let source = root.join("source.png");
            image::DynamicImage::new_rgba8(40, 20)
                .save(&source)
                .unwrap();
            Self {
                root,
                source,
                out,
                archive,
            }
        }
        fn job(&self, manual: bool) -> Job {
            let mut j = Job::default();
            let id = j
                .add_profile(&OutputProfile {
                    name: "Card".into(),
                    settings: Settings {
                        width: 10,
                        height: 10,
                        resize: if manual { Resize::Manual } else { Resize::Crop },
                        format: Format::Png,
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .unwrap();
            j.set_source(
                self.source.clone(),
                Some(SourceStamp::inspect(&self.source).unwrap()),
            );
            j.set_active(&[id]).unwrap();
            j
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
    #[test]
    fn preflight_ready_leaves_no_exports_or_probes() {
        let f = Fixture::new();
        let j = f.job(false);
        let r = check(&j, Some(&f.out), ArchiveRequest::Enabled(Some(&f.archive)));
        assert_eq!(r.planned, 1);
        let c = r.checked().unwrap();
        assert_eq!(c.outputs().len(), 1);
        assert_eq!(
            c.archive(),
            Some(f.archive.canonicalize().unwrap().as_path())
        );
        assert!(fs::read_dir(&f.out).unwrap().next().is_none());
        assert!(fs::read_dir(&f.archive).unwrap().next().is_none());
        assert!(f.source.exists());
    }
    #[test]
    fn changed_and_missing_sources_block_preflight() {
        let f = Fixture::new();
        let j = f.job(false);
        image::DynamicImage::new_rgb8(20, 40)
            .save(&f.source)
            .unwrap();
        let r = check(&j, Some(&f.out), ArchiveRequest::Disabled);
        assert!(r.checked().is_none() && r.findings.iter().any(|x| x.code == Code::SourceChanged));
        fs::remove_file(&f.source).unwrap();
        let r = check(&j, Some(&f.out), ArchiveRequest::Disabled);
        assert!(
            r.checked().is_none() && r.findings.iter().any(|x| x.code == Code::SourceUnreadable)
        );
    }
    #[test]
    fn missing_crop_and_destination_and_archive_conflicts_block() {
        let f = Fixture::new();
        let mut j = f.job(true);
        let key = j.active_keys().next().unwrap().clone();
        let r = check(&j, Some(&f.out), ArchiveRequest::Disabled);
        assert!(r
            .findings
            .iter()
            .any(|x| x.code == Code::Preparation(Readiness::CropRequired)));
        j.confirm_crop(&key).unwrap();
        let missing = f.root.join("missing");
        let r = check(&j, Some(&missing), ArchiveRequest::Enabled(None));
        assert!(
            r.checked().is_none()
                && r.findings.iter().any(|x| x.code == Code::MissingDirectory)
                && r.findings.iter().any(|x| x.code == Code::ArchiveMissing)
        );
        for dir in [&f.root, &f.out] {
            let r = check(&j, Some(&f.out), ArchiveRequest::Enabled(Some(dir)));
            assert!(
                r.checked().is_none() && r.findings.iter().any(|x| x.code == Code::ArchiveConflict)
            );
        }
    }
    #[test]
    fn existing_and_planned_collisions_warn_without_overwriting() {
        let f = Fixture::new();
        let mut j = f.job(false);
        let id = j
            .add_profile(&OutputProfile {
                name: "Other".into(),
                settings: Settings {
                    format: Format::Png,
                    ..Default::default()
                },
                ..Default::default()
            })
            .unwrap();
        j.set_active(&[0, id]).unwrap();
        let existing = f.out.join("source.png");
        fs::write(&existing, b"keep").unwrap();
        let r = check(&j, Some(&f.out), ArchiveRequest::Disabled);
        assert!(r.checked().is_some());
        assert_eq!(
            r.findings
                .iter()
                .filter(|x| x.code == Code::NameCollision)
                .count(),
            2
        );
        assert_eq!(fs::read(existing).unwrap(), b"keep");
        assert_eq!(fs::read_dir(&f.out).unwrap().count(), 1);
    }
    #[test]
    fn filename_rules_and_numbering_reserve() {
        assert!(!filename_valid("CON.png"));
        assert!(!filename_valid("LPT¹.jpg"));
        assert!(!filename_valid("a?.png"));
        assert!(filename_valid("Filmcover-01.webp"));
        let long = format!("{}.png", "a".repeat(250));
        assert!(output_filename(Path::new(&long), "", "png").is_none());
    }
}
