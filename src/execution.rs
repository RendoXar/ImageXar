//! Execute one checked, immutable job snapshot. Call on a worker thread.
//! No GUI, permanent history or preference mutation.
use crate::{
    job::{OutputKey, SourceStamp},
    preflight::CheckedJob,
    processing::{self, ExportProgress, OutputJob, OutputReceipt},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

/// Confirmation is required separately for each checked job with archiving enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveConsent {
    NotRequested,
    Confirmed,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputState {
    Pending,
    Running,
    Succeeded(OutputReceipt),
    Failed(String),
    NotRun,
    Invalidated(OutputReceipt, String),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveState {
    NotRequested,
    Retained,
    Archived(PathBuf),
    Failed(String),
}
#[derive(Debug, Clone)]
pub struct OutputResult {
    pub key: OutputKey,
    pub config: OutputJob,
    pub state: OutputState,
}
#[derive(Debug, Clone)]
pub struct SourceResult {
    pub source: PathBuf,
    pub stamp: SourceStamp,
    pub outputs: Vec<OutputResult>,
    pub archive: ArchiveState,
    pub retry_error: Option<String>,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    pub total: usize,
    pub successful: usize,
    pub failed: usize,
    pub not_run: usize,
    pub sources_total: usize,
    pub sources_finished: usize,
}
impl Progress {
    pub fn processed(&self) -> usize {
        self.successful + self.failed
    }
}
#[derive(Debug, Clone)]
pub enum Event {
    Output {
        key: OutputKey,
        state: OutputState,
        progress: Progress,
    },
    SourceFinished {
        source: PathBuf,
        archive: ArchiveState,
        progress: Progress,
    },
}
#[derive(Debug, Clone)]
pub struct ExecutionReport {
    pub sources: Vec<SourceResult>,
    pub progress: Progress,
    pub cancelled: bool,
    pub archive_destination: Option<PathBuf>,
}
fn same_directory(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}
fn validate_archive(checked: &CheckedJob) -> processing::Result<()> {
    let Some(archive) = checked.archive() else {
        return Ok(());
    };
    let actual = archive.canonicalize()?;
    if actual != archive || !actual.is_dir() {
        return Err("Archive directory changed after preflight".into());
    }
    for (key, _, output) in checked.outputs() {
        let parent = key.source.parent().ok_or("Missing source directory")?;
        let source_conflict = parent.canonicalize().map_or_else(
            |_| same_directory(&actual, parent),
            |p| same_directory(&actual, &p),
        );
        let target_conflict = output.output.canonicalize().map_or_else(
            |_| same_directory(&actual, &output.output),
            |p| same_directory(&actual, &p),
        );
        if source_conflict || target_conflict {
            return Err("Archive conflicts with a source or output directory".into());
        }
    }
    Ok(())
}
fn transition(
    result: &mut OutputResult,
    state: OutputState,
    progress: &mut Progress,
    notify: &mut impl FnMut(Event),
) {
    match &state {
        OutputState::Succeeded(_) => progress.successful += 1,
        OutputState::Failed(_) => progress.failed += 1,
        OutputState::NotRun => progress.not_run += 1,
        _ => {}
    }
    result.state = state;
    notify(Event::Output {
        key: result.key.clone(),
        state: result.state.clone(),
        progress: *progress,
    });
}
/// Execute only a successful preflight snapshot; it cannot be altered by later UI edits.
/// Runtime errors are recorded per output, with original relocation reported separately.
pub fn execute(
    checked: CheckedJob,
    consent: ArchiveConsent,
    cancel: impl Fn() -> bool,
    mut notify: impl FnMut(Event),
) -> processing::Result<ExecutionReport> {
    if checked.archive().is_some() != (consent == ArchiveConsent::Confirmed) {
        return Err("Explicit archive consent must match the checked job".into());
    }
    validate_archive(&checked)?;
    let archive = checked.archive().map(Path::to_path_buf);
    let mut groups: BTreeMap<PathBuf, SourceResult> = BTreeMap::new();
    for (key, stamp, config) in checked.outputs() {
        let group = groups
            .entry(key.source.clone())
            .or_insert_with(|| SourceResult {
                source: key.source.clone(),
                stamp: *stamp,
                outputs: Vec::new(),
                archive: if archive.is_some() {
                    ArchiveState::Retained
                } else {
                    ArchiveState::NotRequested
                },
                retry_error: None,
            });
        if group.stamp != *stamp {
            return Err("Conflicting source identities in checked job".into());
        }
        group.outputs.push(OutputResult {
            key: key.clone(),
            config: config.clone(),
            state: OutputState::Pending,
        });
    }
    let mut progress = Progress {
        total: checked.outputs().len(),
        sources_total: groups.len(),
        ..Default::default()
    };
    let mut stopped = false;
    let mut sources = Vec::with_capacity(groups.len());
    for (_, mut source) in groups {
        if stopped || cancel() {
            stopped = true;
        }
        if !stopped {
            let jobs: Vec<_> = source.outputs.iter().map(|o| o.config.clone()).collect();
            let result = processing::export_many_checked(
                &source.source,
                &jobs,
                archive.as_deref(),
                source.stamp.digest,
                &cancel,
                |event| {
                    let (i, state) = match event {
                        ExportProgress::Started(i) => (i, OutputState::Running),
                        ExportProgress::Succeeded(i, receipt) => {
                            (i, OutputState::Succeeded(receipt))
                        }
                        ExportProgress::Failed(i, error) => (i, OutputState::Failed(error)),
                    };
                    transition(&mut source.outputs[i], state, &mut progress, &mut notify);
                },
            );
            match result {
                Ok(result) => {
                    stopped |= result.cancelled;
                    if let Some(path) = result.original {
                        source.archive = ArchiveState::Archived(path);
                    } else if let Some(error) = result.move_error {
                        source.archive = ArchiveState::Failed(error);
                    }
                }
                Err(error) => {
                    // A source-level runtime failure means its pending outputs cannot run.
                    let detail = error.to_string();
                    for output in &mut source.outputs {
                        if matches!(output.state, OutputState::Pending | OutputState::Running) {
                            transition(
                                output,
                                OutputState::Failed(detail.clone()),
                                &mut progress,
                                &mut notify,
                            );
                        }
                    }
                }
            }
        }
        for output in &mut source.outputs {
            if matches!(output.state, OutputState::Pending | OutputState::Running) {
                transition(output, OutputState::NotRun, &mut progress, &mut notify);
            }
        }
        progress.sources_finished += 1;
        notify(Event::SourceFinished {
            source: source.source.clone(),
            archive: source.archive.clone(),
            progress,
        });
        sources.push(source);
    }
    Ok(ExecutionReport {
        sources,
        progress,
        cancelled: stopped,
        archive_destination: archive,
    })
}

/// Recompute counts from the current session report rather than counting a retry
/// as an additional planned output.
fn recount(sources: &[SourceResult]) -> Progress {
    let mut p = Progress {
        sources_total: sources.len(),
        ..Default::default()
    };
    for source in sources {
        p.total += source.outputs.len();
        if source
            .outputs
            .iter()
            .all(|o| !matches!(o.state, OutputState::Pending | OutputState::Running))
        {
            p.sources_finished += 1;
        }
        for output in &source.outputs {
            match &output.state {
                OutputState::Succeeded(_) => p.successful += 1,
                OutputState::Failed(_) | OutputState::Invalidated(_, _) => p.failed += 1,
                OutputState::NotRun => p.not_run += 1,
                _ => {}
            }
        }
    }
    p
}
fn validate_retry_archive(report: &ExecutionReport) -> processing::Result<()> {
    let Some(archive) = report.archive_destination.as_deref() else {
        return Ok(());
    };
    let actual = archive.canonicalize()?;
    if actual != archive || !actual.is_dir() {
        return Err("Archive directory changed since original preflight".into());
    }
    for source in &report.sources {
        let parent = source.source.parent().ok_or("Missing source directory")?;
        // A missing unrelated directory is not automatically a conflicting directory.
        if parent.canonicalize().map_or_else(
            |_| same_directory(archive, parent),
            |p| same_directory(archive, &p),
        ) {
            return Err("Archive conflicts with source directory".into());
        }
        for output in &source.outputs {
            let target = &output.config.output;
            if target.canonicalize().map_or_else(
                |_| same_directory(archive, target),
                |p| same_directory(archive, &p),
            ) {
                return Err("Archive conflicts with output directory".into());
            }
        }
    }
    Ok(())
}
fn retryable(source: &SourceResult, archive_requested: bool) -> bool {
    !matches!(source.archive, ArchiveState::Archived(_))
        && (source
            .outputs
            .iter()
            .any(|o| !matches!(o.state, OutputState::Succeeded(_)))
            || (archive_requested
                && matches!(
                    source.archive,
                    ArchiveState::Retained | ArchiveState::Failed(_)
                )))
}
impl ExecutionReport {
    pub fn can_retry(&self) -> bool {
        self.sources
            .iter()
            .any(|source| retryable(source, self.archive_destination.is_some()))
    }
}
/// Retry the current in-memory job, with its original immutable settings and
/// destinations. The caller retains the old report if consent or global checks fail.
/// Missing/changed previously successful exports are never silently recreated.
pub fn retry(
    previous: &ExecutionReport,
    consent: ArchiveConsent,
    cancel: impl Fn() -> bool,
    mut notify: impl FnMut(Event),
) -> processing::Result<ExecutionReport> {
    let archive = previous.archive_destination.as_deref();
    if archive.is_some() != (consent == ArchiveConsent::Confirmed) {
        return Err("Explicit archive consent must match the retry job".into());
    }
    if !previous.can_retry() {
        return Err("No pending or failed work to retry".into());
    }
    validate_retry_archive(previous)?;
    let mut report = previous.clone();
    report.cancelled = false;
    // Keep only unchanged successful receipts as successes. A restored receipt can
    // be recognized again, but an invalidated receipt requires explicit user action.
    let mut stopped = false;
    for si in 0..report.sources.len() {
        if stopped || cancel() {
            stopped = true;
            break;
        }
        if !retryable(&report.sources[si], archive.is_some()) {
            continue;
        }
        let path = report.sources[si].source.clone();
        let stamp = report.sources[si].stamp;
        report.sources[si].retry_error = None;
        let mut prior = Vec::new();
        let mut blocked = false;
        for oi in 0..report.sources[si].outputs.len() {
            let receipt = match &report.sources[si].outputs[oi].state {
                OutputState::Succeeded(receipt) | OutputState::Invalidated(receipt, _) => {
                    Some(receipt.clone())
                }
                _ => None,
            };
            if let Some(receipt) = receipt {
                let state = match processing::verify_receipt(&receipt) {
                    Ok(()) => {
                        prior.push(receipt.clone());
                        OutputState::Succeeded(receipt)
                    }
                    Err(error) => {
                        blocked = true;
                        OutputState::Invalidated(receipt, error.to_string())
                    }
                };
                report.sources[si].outputs[oi].state = state.clone();
                let progress = recount(&report.sources);
                notify(Event::Output {
                    key: report.sources[si].outputs[oi].key.clone(),
                    state,
                    progress,
                });
            }
        }
        if blocked {
            report.sources[si].retry_error=Some("Previously successful output missing or changed; restore it or start a new job. Original retained.".into());
        } else {
            // The checked writer repeats this comparison against its captured bytes.
            match SourceStamp::inspect(&path) {
                Ok(actual) if actual == stamp => {}
                Ok(_) => {
                    blocked = true;
                    report.sources[si].retry_error =
                        Some("Original changed; review it in a new job.".into());
                }
                Err(error) => {
                    blocked = true;
                    report.sources[si].retry_error = Some(error.to_string());
                }
            }
        }
        if !blocked {
            let indices: Vec<usize> = report.sources[si]
                .outputs
                .iter()
                .enumerate()
                .filter(|(_, o)| !matches!(o.state, OutputState::Succeeded(_)))
                .map(|(i, _)| i)
                .collect();
            let jobs: Vec<_> = indices
                .iter()
                .map(|&i| report.sources[si].outputs[i].config.clone())
                .collect();
            // The original checked config is immutable. Recheck current directory
            // identity, geometry and suffix before creating any new output.
            let valid = jobs.iter().try_for_each(|job| -> processing::Result<()> {
                // The writer rechecks each destination independently at use time.
                processing::validate_suffix(&job.suffix)?;
                processing::plan_geometry(
                    stamp.dimensions.0,
                    stamp.dimensions.1,
                    &job.settings,
                    job.crop,
                )?;
                Ok(())
            });
            if let Err(error) = valid {
                report.sources[si].retry_error = Some(error.to_string());
            } else if !jobs.is_empty() || archive.is_some() {
                // Keep old failed/not-run results until the writer actually starts them.
                let result = processing::retry_many_checked(
                    &path,
                    &jobs,
                    archive,
                    stamp.digest,
                    &prior,
                    &cancel,
                    |event| {
                        let (i, state) = match event {
                            ExportProgress::Started(i) => (i, OutputState::Running),
                            ExportProgress::Succeeded(i, receipt) => {
                                (i, OutputState::Succeeded(receipt))
                            }
                            ExportProgress::Failed(i, error) => (i, OutputState::Failed(error)),
                        };
                        let oi = indices[i];
                        report.sources[si].outputs[oi].state = state.clone();
                        let progress = recount(&report.sources);
                        notify(Event::Output {
                            key: report.sources[si].outputs[oi].key.clone(),
                            state,
                            progress,
                        });
                    },
                );
                match result {
                    Ok(result) => {
                        stopped |= result.cancelled;
                        if let Some(path) = result.original {
                            report.sources[si].archive = ArchiveState::Archived(path);
                        } else if let Some(error) = result.move_error {
                            report.sources[si].archive = ArchiveState::Failed(error);
                        } else if archive.is_some() {
                            report.sources[si].archive = ArchiveState::Retained;
                        }
                    }
                    Err(error) => report.sources[si].retry_error = Some(error.to_string()),
                }
            }
        }
        let progress = recount(&report.sources);
        notify(Event::SourceFinished {
            source: path,
            archive: report.sources[si].archive.clone(),
            progress,
        });
    }
    report.cancelled = stopped;
    report.progress = recount(&report.sources);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        job::Job,
        preferences::OutputProfile,
        preflight::{check, ArchiveRequest},
        processing::{Format, Resize, Settings},
    };
    use std::{
        cell::Cell,
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Fixture {
        root: PathBuf,
        source: PathBuf,
        a: PathBuf,
        b: PathBuf,
        archive: PathBuf,
    }
    impl Fixture {
        fn new() -> Self {
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = std::env::temp_dir().join(format!(
                "imagexar-execution-{}-{nonce}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            let a = root.join("a");
            let b = root.join("b");
            let archive = root.join("archive");
            for dir in [&a, &b, &archive] {
                fs::create_dir(dir).unwrap();
            }
            let source = root.join("original.png");
            image::DynamicImage::new_rgba8(40, 20)
                .save(&source)
                .unwrap();
            Self {
                root,
                source,
                a,
                b,
                archive,
            }
        }
        fn checked(&self, archive: bool) -> CheckedJob {
            let mut j = Job::default();
            let mut ids = Vec::new();
            for (name, dir, w, h) in [("Card", &self.a, 10, 10), ("Cover", &self.b, 10, 15)] {
                ids.push(
                    j.add_profile(&OutputProfile {
                        name: name.into(),
                        output: Some(dir.clone()),
                        settings: Settings {
                            width: w,
                            height: h,
                            resize: Resize::Crop,
                            format: Format::Png,
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .unwrap(),
                );
            }
            j.set_source(
                self.source.clone(),
                Some(SourceStamp::inspect(&self.source).unwrap()),
            );
            j.set_active(&ids).unwrap();
            check(
                &j,
                None,
                if archive {
                    ArchiveRequest::Enabled(Some(&self.archive))
                } else {
                    ArchiveRequest::Disabled
                },
            )
            .into_checked()
            .unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
    #[test]
    fn category_created_only_on_export_and_reused_without_overwriting() {
        let f = Fixture::new();
        let mut j = Job::default();
        let id = j.add_profile(&OutputProfile {
            name: "News".into(), subfolder: true,
            settings: Settings { format: Format::Png, ..Default::default() },
            ..Default::default()
        }).unwrap();
        j.set_source(f.source.clone(), Some(SourceStamp::inspect(&f.source).unwrap()));
        j.set_active(&[id]).unwrap();
        let folder = f.a.join("News");
        let checked = check(&j, Some(&f.a), ArchiveRequest::Disabled).into_checked().unwrap();
        assert!(!folder.exists());
        let cancelled = execute(checked, ArchiveConsent::NotRequested, || true, |_| {}).unwrap();
        assert!(cancelled.cancelled);
        assert!(!folder.exists());
        let first = execute(check(&j, Some(&f.a), ArchiveRequest::Disabled).into_checked().unwrap(), ArchiveConsent::NotRequested, || false, |_| {}).unwrap();
        assert_eq!(first.progress.successful, 1);
        assert!(folder.join("original.png").is_file());
        let second = execute(check(&j, Some(&f.a), ArchiveRequest::Disabled).into_checked().unwrap(), ArchiveConsent::NotRequested, || false, |_| {}).unwrap();
        assert_eq!(second.progress.successful, 1);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
        assert!(f.source.is_file());
        fs::write(f.b.join("News"), b"keep").unwrap();
        assert!(check(&j, Some(&f.b), ArchiveRequest::Disabled).into_checked().is_none());
        assert_eq!(fs::read(f.b.join("News")).unwrap(), b"keep");
    }
    #[test]
    fn archive_requires_consent_before_any_write() {
        let f = Fixture::new();
        let c = f.checked(true);
        assert!(execute(c, ArchiveConsent::NotRequested, || false, |_| {}).is_err());
        assert!(f.source.exists() && fs::read_dir(&f.a).unwrap().next().is_none());
    }
    #[test]
    fn changed_source_after_preflight_never_exports_or_archives() {
        let f = Fixture::new();
        let c = f.checked(true);
        image::DynamicImage::new_rgb8(40, 20)
            .save(&f.source)
            .unwrap();
        let changed = fs::read(&f.source).unwrap();
        let report = execute(c, ArchiveConsent::Confirmed, || false, |_| {}).unwrap();
        assert_eq!(report.progress.failed, 2);
        assert_eq!(report.sources[0].archive, ArchiveState::Retained);
        assert_eq!(fs::read(&f.source).unwrap(), changed);
        assert!(
            fs::read_dir(&f.a).unwrap().next().is_none()
                && fs::read_dir(&f.archive).unwrap().next().is_none()
        );
    }
    #[test]
    fn successful_outputs_have_receipts_progress_and_verified_archive() {
        let f = Fixture::new();
        let original = fs::read(&f.source).unwrap();
        let c = f.checked(true);
        let mut completed = Vec::new();
        let r = execute(
            c,
            ArchiveConsent::Confirmed,
            || false,
            |e| {
                if let Event::Output {
                    state: OutputState::Succeeded(_),
                    progress,
                    ..
                } = e
                {
                    completed.push(progress.successful);
                }
            },
        )
        .unwrap();
        assert_eq!(completed, vec![1, 2]);
        assert_eq!(r.progress.processed(), 2);
        assert_eq!(r.progress.failed, 0);
        assert_eq!(r.progress.sources_finished, 1);
        for (result, dimensions) in r.sources[0].outputs.iter().zip([(10, 10), (10, 15)]) {
            let OutputState::Succeeded(receipt) = &result.state else {
                panic!("Export failed")
            };
            assert_eq!(
                processing::file_digest(&receipt.path).unwrap(),
                receipt.digest
            );
            let image = image::open(&receipt.path).unwrap();
            assert_eq!((image.width(), image.height()), dimensions);
        }
        let ArchiveState::Archived(path) = &r.sources[0].archive else {
            panic!("Archive failed")
        };
        assert_eq!(fs::read(path).unwrap(), original);
        assert!(!f.source.exists());
    }
    #[test]
    fn cancellation_after_first_output_retains_source() {
        let f = Fixture::new();
        let c = f.checked(true);
        let stop = Cell::new(false);
        let r = execute(
            c,
            ArchiveConsent::Confirmed,
            || stop.get(),
            |e| {
                if matches!(
                    e,
                    Event::Output {
                        state: OutputState::Succeeded(_),
                        ..
                    }
                ) {
                    stop.set(true);
                }
            },
        )
        .unwrap();
        assert!(r.cancelled);
        assert_eq!(r.progress.successful, 1);
        assert_eq!(r.progress.not_run, 1);
        assert_eq!(r.sources[0].archive, ArchiveState::Retained);
        assert!(f.source.exists());
        assert!(fs::read_dir(&f.b).unwrap().next().is_none());
    }
    #[test]
    fn runtime_destination_failure_retains_first_export_and_source() {
        let f = Fixture::new();
        let c = f.checked(true);
        let r = execute(
            c,
            ArchiveConsent::Confirmed,
            || false,
            |e| {
                if matches!(
                    e,
                    Event::Output {
                        state: OutputState::Succeeded(_),
                        ..
                    }
                ) {
                    fs::remove_dir(&f.b).unwrap();
                }
            },
        )
        .unwrap();
        assert_eq!(r.progress.successful, 1);
        assert_eq!(r.progress.failed, 1);
        assert_eq!(r.sources[0].archive, ArchiveState::Retained);
        assert!(f.source.exists() && fs::read_dir(&f.a).unwrap().count() == 1);
    }
    #[test]
    fn changed_export_prevents_archive() {
        let f = Fixture::new();
        let c = f.checked(true);
        let r = execute(
            c,
            ArchiveConsent::Confirmed,
            || false,
            |e| {
                if let Event::Output {
                    state: OutputState::Succeeded(receipt),
                    progress,
                    ..
                } = e
                {
                    if progress.successful == 2 {
                        fs::write(receipt.path, b"changed").unwrap();
                    }
                }
            },
        )
        .unwrap();
        assert_eq!(r.progress.successful, 2);
        assert!(matches!(r.sources[0].archive, ArchiveState::Failed(_)));
        assert!(f.source.exists() && fs::read_dir(&f.archive).unwrap().next().is_none());
    }
    fn partial(f: &Fixture) -> ExecutionReport {
        let c = f.checked(true);
        execute(
            c,
            ArchiveConsent::Confirmed,
            || false,
            |event| {
                if matches!(
                    event,
                    Event::Output {
                        state: OutputState::Succeeded(_),
                        ..
                    }
                ) {
                    fs::remove_dir(&f.b).unwrap();
                }
            },
        )
        .unwrap()
    }
    #[test]
    fn retry_only_failed_output_then_archive_without_duplicates() {
        let f = Fixture::new();
        let previous = partial(&f);
        let OutputState::Succeeded(receipt) = &previous.sources[0].outputs[0].state else {
            panic!("missing receipt")
        };
        let saved = receipt.clone();
        fs::create_dir(&f.b).unwrap();
        let done = retry(&previous, ArchiveConsent::Confirmed, || false, |_| {}).unwrap();
        assert_eq!(done.progress.successful, 2);
        assert_eq!(done.progress.total, 2);
        assert!(matches!(done.sources[0].archive, ArchiveState::Archived(_)));
        assert_eq!(
            done.sources[0].outputs[0].state,
            OutputState::Succeeded(saved.clone())
        );
        assert_eq!(processing::file_digest(&saved.path).unwrap(), saved.digest);
        assert_eq!(fs::read_dir(&f.a).unwrap().count(), 1);
        assert_eq!(fs::read_dir(&f.b).unwrap().count(), 1);
        assert!(!f.source.exists());
        assert!(!done.can_retry());
    }
    #[test]
    fn invalidated_receipt_blocks_retry_without_recreating_it() {
        let f = Fixture::new();
        let previous = partial(&f);
        fs::create_dir(&f.b).unwrap();
        let OutputState::Succeeded(receipt) = &previous.sources[0].outputs[0].state else {
            panic!("missing receipt")
        };
        fs::write(&receipt.path, b"changed").unwrap();
        let blocked = retry(&previous, ArchiveConsent::Confirmed, || false, |_| {}).unwrap();
        assert!(matches!(
            blocked.sources[0].outputs[0].state,
            OutputState::Invalidated(_, _)
        ));
        assert!(blocked.sources[0].retry_error.is_some());
        assert!(f.source.exists());
        assert!(fs::read_dir(&f.b).unwrap().next().is_none());
        let again = retry(&blocked, ArchiveConsent::Confirmed, || false, |_| {}).unwrap();
        assert!(again.sources[0].retry_error.is_some());
        assert_eq!(fs::read(&receipt.path).unwrap(), b"changed");
    }
    #[test]
    fn changed_original_blocks_retry_with_existing_success_preserved() {
        let f = Fixture::new();
        let previous = partial(&f);
        fs::create_dir(&f.b).unwrap();
        image::DynamicImage::new_rgb8(40, 20)
            .save(&f.source)
            .unwrap();
        let changed = fs::read(&f.source).unwrap();
        let r = retry(&previous, ArchiveConsent::Confirmed, || false, |_| {}).unwrap();
        assert!(r.sources[0].retry_error.is_some());
        assert_eq!(r.progress.successful, 1);
        assert_eq!(fs::read(&f.source).unwrap(), changed);
        assert!(fs::read_dir(&f.b).unwrap().next().is_none());
    }
    #[test]
    fn archive_only_retry_does_not_encode_again() {
        let f = Fixture::new();
        let c = f.checked(true);
        let previous = execute(
            c,
            ArchiveConsent::Confirmed,
            || false,
            |event| {
                if let Event::Output {
                    state: OutputState::Succeeded(_),
                    progress,
                    ..
                } = event
                {
                    if progress.successful == 2 {
                        fs::remove_dir(&f.archive).unwrap();
                    }
                }
            },
        )
        .unwrap();
        assert_eq!(previous.progress.successful, 2);
        assert!(matches!(
            previous.sources[0].archive,
            ArchiveState::Failed(_)
        ));
        fs::create_dir(&f.archive).unwrap();
        let mut output_starts = 0;
        let r = retry(
            &previous,
            ArchiveConsent::Confirmed,
            || false,
            |event| {
                if matches!(
                    event,
                    Event::Output {
                        state: OutputState::Running,
                        ..
                    }
                ) {
                    output_starts += 1;
                }
            },
        )
        .unwrap();
        assert_eq!(output_starts, 0);
        assert!(matches!(r.sources[0].archive, ArchiveState::Archived(_)));
        assert_eq!(fs::read_dir(&f.a).unwrap().count(), 1);
        assert_eq!(fs::read_dir(&f.b).unwrap().count(), 1);
    }
    #[test]
    fn retry_requires_fresh_consent_and_can_cancel() {
        let f = Fixture::new();
        let previous = partial(&f);
        fs::create_dir(&f.b).unwrap();
        assert!(retry(&previous, ArchiveConsent::NotRequested, || false, |_| {}).is_err());
        let r = retry(&previous, ArchiveConsent::Confirmed, || true, |_| {}).unwrap();
        assert!(r.cancelled);
        assert_eq!(r.progress, previous.progress);
        assert!(f.source.exists() && fs::read_dir(&f.b).unwrap().next().is_none());
    }
    #[test]
    fn retry_after_cancel_processes_only_not_run_outputs() {
        let f = Fixture::new();
        let c = f.checked(false);
        let stop = Cell::new(false);
        let previous = execute(
            c,
            ArchiveConsent::NotRequested,
            || stop.get(),
            |event| {
                if matches!(
                    event,
                    Event::Output {
                        state: OutputState::Succeeded(_),
                        ..
                    }
                ) {
                    stop.set(true);
                }
            },
        )
        .unwrap();
        assert_eq!(previous.progress.not_run, 1);
        let r = retry(&previous, ArchiveConsent::NotRequested, || false, |_| {}).unwrap();
        assert_eq!(r.progress.successful, 2);
        assert_eq!(r.progress.not_run, 0);
        assert_eq!(fs::read_dir(&f.a).unwrap().count(), 1);
        assert_eq!(fs::read_dir(&f.b).unwrap().count(), 1);
        assert!(f.source.exists());
        assert!(!r.can_retry());
    }

    #[test]
    fn missing_destination_after_check_does_not_block_valid_sibling() {
        let f = Fixture::new();
        let c = f.checked(true);
        fs::remove_dir(&f.a).unwrap();
        let r = execute(c, ArchiveConsent::Confirmed, || false, |_| {}).unwrap();
        assert_eq!(r.progress.successful, 1);
        assert_eq!(r.progress.failed, 1);
        assert!(f.source.exists());
        assert_eq!(fs::read_dir(&f.b).unwrap().count(), 1);
        assert_eq!(r.sources[0].archive, ArchiveState::Retained);
        fs::create_dir(&f.a).unwrap();
        let r = retry(&r, ArchiveConsent::Confirmed, || false, |_| {}).unwrap();
        assert_eq!(r.progress.successful, 2);
        assert!(!f.source.exists());
        assert_eq!(fs::read_dir(&f.b).unwrap().count(), 1);
    }
}
