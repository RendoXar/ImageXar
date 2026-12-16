mod output_views;

use crate::{chrome, theme};
use eframe::egui::{self, ColorImage, RichText, TextureHandle};
use image::DynamicImage;
use imagexar::preferences::{self, OutputProfile, Preferences, PresetChoice, BUILTIN_PRESETS};
use imagexar::processing::{self, CropSelection, Format, Resize, Settings, MAX_EDGE};
use imagexar::{
    execution::{self, ArchiveConsent, ArchiveState, ExecutionReport, OutputState},
    job::{Job, OutputKey, ProfileId, Readiness, SourceStamp},
    preflight::{self, ArchiveRequest, CheckedJob, Code, Finding, Scope},
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

const MAX_FILES: usize = 1000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Language {
    German,
    English,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Workspace {
    Images,
    Preview,
    Export,
    Profiles,
    Folders,
    Check,
    Results,
}
#[derive(Clone)]
enum TemporaryEdit {
    Profile(ProfileId),
    Output(OutputKey),
}

impl Language {
    fn t<'a>(self, de: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::German => de,
            Self::English => en,
        }
    }
}

struct PreviewData {
    stamp: SourceStamp,
    original: ColorImage,
    output: processing::Result<(ColorImage, (u32, u32), u64)>,
    original_size: (u32, u32),
    input_bytes: u64,
}

struct Preview {
    original: TextureHandle,
    output: Option<TextureHandle>,
    original_size: (u32, u32),
    output_size: (u32, u32),
    input_bytes: u64,
    output_bytes: u64,
}

struct ThumbData {
    stamp: SourceStamp,
    image: ColorImage,
    dimensions: (u32, u32),
    bytes: u64,
}
struct Thumb {
    texture: TextureHandle,
    dimensions: (u32, u32),
    bytes: u64,
}
type ThumbReceiver = Receiver<(PathBuf, Option<ThumbData>)>;

enum Event {
    Preview(PathBuf, processing::Result<PreviewData>),
    Checked(preflight::Report),
    Execution(execution::Event),
    Finished(processing::Result<ExecutionReport>),
}

#[derive(Clone, Copy)]
enum DialogAction {
    Images,
    ImportFolder,
    Output,
    Archive,
    DraftOutput,
}

#[cfg(windows)]
struct PendingDialog {
    _request: crate::native_dialog::Request,
    receiver: Receiver<crate::native_dialog::Selection>,
    action: DialogAction,
}

pub struct ImageXar {
    language: Language,
    files: Vec<PathBuf>,
    selected: Option<usize>,
    output: Option<PathBuf>,
    settings: Settings,
    recursive: bool,
    preview: Option<Preview>,
    receiver: Option<Receiver<Event>>,
    queued_dialog: Option<DialogAction>,
    #[cfg(windows)]
    dialog: Option<PendingDialog>,
    cancel: Arc<AtomicBool>,
    progress: (usize, usize),
    status: String,
    status_error: bool,
    results: Vec<(String, bool)>,
    job: Job,
    profile_ids: HashMap<Option<usize>, ProfileId>,
    findings: Vec<Finding>,
    checked: Option<CheckedJob>,
    report: Option<ExecutionReport>,
    executing: bool,
    retry_pending: bool,
    worker_failed: bool,
    temporary: Option<TemporaryEdit>,
    thumbs: HashMap<PathBuf, Option<Thumb>>,
    thumb_receiver: Option<ThumbReceiver>,
    discard_thumbnail: bool,
    thumb_next: Option<PathBuf>,
    preview_requested: bool,
    preview_due: Option<Instant>,
    zoom: Option<bool>,
    prefs: Preferences,
    move_original: bool,
    draft: OutputProfile,
    edit_preset: Option<usize>,
    editing_quick: bool,
    preview_profile: Option<usize>,
    workspace: Workspace,
    management_return: Option<Workspace>,
    review_page: usize,
    strip_start: usize,
    manage_profile: Option<usize>,
    profile_error: String,
    preset_dialog: bool,
    confirm_move: bool,
    crop_dirty: bool,
    confirm_reset: bool,
    preferences_unsaved: bool,
    selected_preset: Option<PresetChoice>,
    system_settings: bool,
    updating: bool,
    updater: crate::updater::Updater,
}

impl Default for ImageXar {
    fn default() -> Self {
        let (prefs, status) = match Preferences::load() {
            Ok(p) => (p, String::new()),
            Err(e) => (
                Preferences::default(),
                format!("Settings could not be loaded: {e}"),
            ),
        };
        Self::from_preferences(prefs, status)
    }
}

impl ImageXar {
    fn from_preferences(mut prefs: Preferences, status: String) -> Self {
        let status_error = !status.is_empty();
        prefs.profiles_migrated = true;
        prefs.initialize_export_mode();
        let preview_profile = prefs.export_keys().first().copied().flatten();
        let mut app = Self {
            language: if prefs.english {
                Language::English
            } else {
                Language::German
            },
            files: Vec::new(),
            selected: None,
            output: prefs.output.clone(),
            settings: prefs.settings.clone(),
            recursive: prefs.recursive,
            preview: None,
            receiver: None,
            queued_dialog: None,
            #[cfg(windows)]
            dialog: None,
            cancel: Arc::new(AtomicBool::new(false)),
            progress: (0, 0),
            status,
            status_error,
            results: Vec::new(),
            job: Job::default(),
            profile_ids: HashMap::new(),
            findings: Vec::new(),
            checked: None,
            report: None,
            executing: false,
            retry_pending: false,
            worker_failed: false,
            temporary: None,
            thumbs: HashMap::new(),
            thumb_receiver: None,
            discard_thumbnail: false,
            thumb_next: None,
            preview_requested: false,
            preview_due: None,
            zoom: None,
            selected_preset: prefs.selected_preset.clone(),
            move_original: prefs.move_original,
            prefs,
            draft: OutputProfile::default(),
            edit_preset: None,
            editing_quick: false,
            preview_profile,
            workspace: Workspace::Images,
            management_return: None,
            review_page: 0,
            strip_start: 0,
            manage_profile: None,
            profile_error: String::new(),
            preset_dialog: false,
            confirm_move: false,
            crop_dirty: false,
            confirm_reset: false,
            preferences_unsaved: false,
            system_settings: false,
            updating: false,
            updater: Default::default(),
        };
        app.rebuild_job();
        app
    }
}

fn filename(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// Human-readable only; preserve canonical paths for every filesystem operation.
fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        if rest.as_bytes().get(1) == Some(&b':') {
            rest.to_owned()
        } else {
            text.into_owned()
        }
    } else {
        text.into_owned()
    }
}

fn size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / 1048576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn preview_image(img: &DynamicImage) -> ColorImage {
    let thumb = img.thumbnail(1200, 1200).to_rgba8();
    ColorImage::from_rgba_unmultiplied(
        [thumb.width() as usize, thumb.height() as usize],
        thumb.as_raw(),
    )
}

fn make_preview(
    path: &Path,
    settings: &Settings,
    crop: CropSelection,
) -> processing::Result<PreviewData> {
    let (source, input_bytes, digest) = processing::load_identified(path)?;
    let original_size = (source.width(), source.height());
    let encoded = processing::encode_transformed(&source, settings, crop);
    let original = preview_image(&source);
    drop(source);
    let output = (|| -> processing::Result<_> {
        let (encoded, _) = encoded?;
        let output = image::load_from_memory(&encoded)?;
        Ok((
            preview_image(&output),
            (output.width(), output.height()),
            encoded.len() as u64,
        ))
    })();
    Ok(PreviewData {
        stamp: SourceStamp {
            dimensions: original_size,
            digest,
        },
        original,
        output,
        original_size,
        input_bytes,
    })
}

fn folder_images(root: &Path, recursive: bool, limit: usize) -> Vec<PathBuf> {
    let mut result = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if result.len() >= limit {
                return result;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_file() && processing::supported(&entry.path()) {
                result.push(entry.path());
            } else if recursive && kind.is_dir() {
                dirs.push(entry.path());
            }
        }
    }
    result.sort();
    result
}

impl ImageXar {
    fn busy(&self) -> bool {
        self.receiver.is_some() || self.dialog_pending()
    }

    fn dialog_pending(&self) -> bool {
        #[cfg(windows)]
        if self.dialog.is_some() {
            return true;
        }
        self.queued_dialog.is_some()
    }
    fn locked(&self) -> bool {
        self.checked.is_some() || self.report.is_some() || self.worker_failed
    }
    fn editable(&self) -> bool {
        !self.busy()
            && !self.locked()
            && !self.confirm_move
            && !self.preset_dialog
            && !self.confirm_reset
            && !self.system_settings
    }
    fn saved_profile(&self, key: Option<usize>) -> OutputProfile {
        if let Some(i) = key {
            self.prefs.profiles[i].clone()
        } else {
            OutputProfile {
                name: "Quick output".into(),
                settings: self.settings.clone(),
                output: None,
                suffix: self.prefs.quick_suffix.clone(),
                enabled: !self.prefs.quick_disabled,
            }
        }
    }
    fn rebuild_job(&mut self) {
        self.job = Job::default();
        self.profile_ids.clear();
        let keys = std::iter::once(None)
            .chain((0..self.prefs.profiles.len()).map(Some))
            .collect::<Vec<_>>();
        for key in keys {
            let profile = self.saved_profile(key);
            match self.job.add_profile(&profile) {
                Ok(id) => {
                    self.profile_ids.insert(key, id);
                }
                Err(e) => self.set_status(e.to_string(), true),
            }
        }
        for path in &self.files {
            self.job.set_source(path.clone(), None);
        }
        self.sync_active();
    }
    fn sync_active(&mut self) {
        let ids = self
            .prefs
            .export_keys()
            .iter()
            .filter_map(|k| self.profile_ids.get(k).copied())
            .collect::<Vec<_>>();
        if let Err(e) = self.job.set_active(&ids) {
            self.set_status(e.to_string(), true);
        }
        self.findings.clear();
    }
    /// Change the resize method only for the selected image/profile output.
    fn change_output_resize(&mut self, key: &OutputKey, resize: Resize) -> processing::Result<()> {
        let mut config = self
            .job
            .output(key)
            .ok_or("Unknown planned output")?
            .config()
            .clone();
        if config.settings.resize == resize {
            return Ok(());
        }
        config.settings.resize = resize;
        self.job.override_output(key, config)?;
        self.findings.clear();
        self.queue_preview();
        Ok(())
    }
    fn make_profile_manual(&mut self, id: ProfileId) -> processing::Result<()> {
        self.job.set_profile_resize(id, Resize::Manual)?;
        self.findings.clear();
        self.queue_preview();
        Ok(())
    }
    fn next_unconfirmed_crop(&self) -> Option<OutputKey> {
        self.job
            .active_keys()
            .find(|key| {
                self.job
                    .output(key)
                    .is_some_and(|p| p.config().settings.resize == Resize::Manual && !p.confirmed())
            })
            .cloned()
    }
    fn current_key(&self) -> Option<OutputKey> {
        let source = self.selected.and_then(|i| self.files.get(i))?.clone();
        let profile = *self.profile_ids.get(&self.preview_profile)?;
        Some(OutputKey { source, profile })
    }
    fn profile_key(&self, id: ProfileId) -> Option<Option<usize>> {
        self.profile_ids
            .iter()
            .find_map(|(key, value)| (*value == id).then_some(*key))
    }
    fn working_profile(&self, key: Option<usize>) -> Option<&OutputProfile> {
        self.profile_ids
            .get(&key)
            .and_then(|id| self.job.profile(*id))
    }
    fn prepared_count(&self) -> (usize, usize) {
        let mut ready = 0;
        let mut total = 0;
        for key in self.job.active_keys() {
            total += 1;
            if matches!(
                self.job.readiness(key, self.output.as_deref()),
                Some(Readiness::Ready(_))
            ) {
                ready += 1;
            }
        }
        (ready, total)
    }
    fn new_job(&mut self) {
        if self.busy() {
            return;
        }
        self.checked = None;
        self.report = None;
        self.findings.clear();
        self.results.clear();
        self.worker_failed = false;
        self.temporary = None;
        self.preset_dialog = false;
        self.files.clear();
        self.thumbs.clear();
        self.discard_thumbnail = self.thumb_receiver.is_some();
        self.thumb_next = None;
        self.selected = None;
        self.preview = None;
        self.preview_requested = false;
        self.preview_due = None;
        self.zoom = None;
        self.progress = (0, 0);
        self.strip_start = 0;
        self.crop_dirty = false;
        self.confirm_move = false;
        self.retry_pending = false;
        self.workspace = Workspace::Images;
        self.management_return = None;
        self.review_page = 0;
        self.rebuild_job();
        self.sync_preview_selection();
        self.set_status(self.language.t("Neuer Auftrag", "New job"), false);
    }
    fn readiness_text(&self, r: Readiness) -> String {
        let l = self.language;
        match r {
            Readiness::Ready(_) => l.t("Vorbereitet", "Prepared").into(),
            Readiness::CropRequired => l.t("Zuschnitt bestätigen", "Confirm crop").into(),
            Readiness::SourceUnavailable => l
                .t(
                    "Quelle noch nicht geprüft oder nicht lesbar",
                    "Source not inspected or unreadable",
                )
                .into(),
            Readiness::InvalidGeometry(processing::GeometryError::UpscalingRequired) => l
                .t("Hochskalierung erforderlich", "Upscaling required")
                .into(),
            Readiness::InvalidGeometry(e) => self.preview_error(&e.to_string()),
            Readiness::InvalidProfile => l.t("Ungültiges Profil", "Invalid profile").into(),
            Readiness::MissingDestination => l.t("Zielordner fehlt", "Missing destination").into(),
        }
    }
    fn jump_to_output(&mut self, key: &OutputKey) {
        self.management_return = None;
        if let (Some(i), Some(profile)) = (
            self.files.iter().position(|p| p == &key.source),
            self.profile_key(key.profile),
        ) {
            self.selected = Some(i);
            self.strip_start = i;
            self.preview_profile = profile;
            self.preview = None;
            self.workspace = Workspace::Preview;
            self.queue_preview();
        }
    }
    fn open_temporary(&mut self, key: Option<usize>, individual: bool) {
        let Some(id) = self.profile_ids.get(&key).copied() else {
            return;
        };
        let edit = if individual {
            let Some(source) = self.selected.and_then(|i| self.files.get(i)).cloned() else {
                return;
            };
            TemporaryEdit::Output(OutputKey {
                source,
                profile: id,
            })
        } else {
            TemporaryEdit::Profile(id)
        };
        let draft = match &edit {
            TemporaryEdit::Profile(id) => self.job.profile(*id).cloned(),
            TemporaryEdit::Output(key) => self.job.output(key).map(|p| p.config().clone()),
        };
        if let Some(draft) = draft {
            self.draft = draft;
            self.temporary = Some(edit);
            self.editing_quick = false;
            self.edit_preset = None;
            self.profile_error.clear();
            self.zoom = None;
            self.preset_dialog = true;
        }
    }

    fn set_status(&mut self, text: impl Into<String>, error: bool) {
        self.status = text.into();
        self.status_error = error;
    }

    fn add_files(&mut self, paths: Vec<PathBuf>) {
        let mut known: std::collections::HashSet<_> = self.files.iter().cloned().collect();
        let mut count = 0;
        for path in paths {
            if self.files.len() >= MAX_FILES {
                break;
            }
            if !processing::supported(&path)
                || !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file())
            {
                continue;
            }
            let path = path.canonicalize().unwrap_or(path);
            if known.insert(path.clone()) {
                self.job.set_source(path.clone(), None);
                self.files.push(path);
                count += 1;
            }
        }
        if self.selected.is_none() && !self.files.is_empty() {
            self.selected = Some(0);
            self.preview = None;
            self.preview_requested = true;
            self.preview_due = None;
        }
        self.findings.clear();
        let l = self.language;
        self.set_status(
            format!("{} {}", image_count(l, count), l.t("hinzugefügt", "added")),
            false,
        );
    }

    fn remove_selected(&mut self) {
        if let Some(i) = self.selected {
            let removed = self.files.remove(i);
            self.thumbs.remove(&removed);
            self.discard_thumbnail = self.thumb_receiver.is_some();
            self.job.remove_source(&removed);
            self.findings.clear();
            self.crop_dirty = false;
            self.selected = if self.files.is_empty() {
                None
            } else {
                Some(i.min(self.files.len() - 1))
            };
            self.preview = None;
            self.preview_requested = self.selected.is_some();
            self.preview_due = None;
            self.zoom = None;
        }
    }

    fn save_preferences(&mut self) {
        self.prefs.output = self.output.clone();
        self.prefs.english = self.language == Language::English;
        self.prefs.settings = self.settings.clone();
        self.prefs.recursive = self.recursive;
        self.prefs.move_original = self.move_original;
        self.prefs.selected_preset = self.selected_preset.clone();
        match self.prefs.save() {
            Ok(()) => self.preferences_unsaved = false,
            Err(e) => {
                self.preferences_unsaved = true;
                self.set_status(
                    format!(
                        "{}: {e}",
                        self.language
                            .t("Einstellungen nicht gespeichert", "Settings not saved")
                    ),
                    true,
                );
            }
        }
    }

    fn conversion_preferences_changed(&self) -> bool {
        self.prefs.settings != self.settings
            || self.prefs.recursive != self.recursive
            || self.prefs.selected_preset != self.selected_preset
            || self.prefs.move_original != self.move_original
    }

    fn queue_dialog(&mut self, action: DialogAction) {
        if !self.busy() && !self.locked() {
            self.queued_dialog = Some(action);
        }
    }

    fn choose_archive(&mut self) {
        self.queue_dialog(DialogAction::Archive);
    }

    fn choose_output(&mut self) {
        self.queue_dialog(DialogAction::Output);
    }

    fn dialog_error(&mut self, action: DialogAction, error: &str) {
        let label = self
            .language
            .t("Dateiauswahl fehlgeschlagen", "File dialog failed");
        let message = format!("{label}: {error}");
        if matches!(action, DialogAction::DraftOutput) {
            self.profile_error = message;
        } else {
            self.set_status(message, true);
        }
    }

    fn finish_dialog(&mut self, action: DialogAction, result: Result<Vec<PathBuf>, String>) {
        let mut paths = match result {
            Ok(paths) => paths,
            Err(error) => {
                self.dialog_error(action, &error);
                return;
            }
        };
        if paths.is_empty() {
            return;
        }
        if matches!(action, DialogAction::Images) {
            self.add_files(paths);
            return;
        }
        if paths.len() != 1 {
            self.dialog_error(action, "Invalid folder selection");
            return;
        }
        let path = paths.pop().expect("One selected folder");
        match action {
            DialogAction::ImportFolder => self.add_files(folder_images(
                &path,
                self.recursive,
                MAX_FILES.saturating_sub(self.files.len()),
            )),
            DialogAction::Output => {
                self.output = Some(path);
                self.findings.clear();
                self.save_preferences();
            }
            DialogAction::Archive => {
                self.prefs.archive = Some(path);
                self.findings.clear();
                self.save_preferences();
            }
            DialogAction::DraftOutput => {
                if self.preset_dialog {
                    self.draft.output = Some(path);
                }
            }
            DialogAction::Images => unreachable!(),
        }
    }

    #[cfg(windows)]
    fn start_dialog(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Some(action) = self.queued_dialog.take() else {
            return;
        };
        let owner = frame.window_handle().ok().and_then(|handle| {
            if let RawWindowHandle::Win32(handle) = handle.as_raw() {
                Some(handle.hwnd)
            } else {
                None
            }
        });
        let Some(owner) = owner else {
            self.dialog_error(action, "Native window unavailable");
            ctx.request_repaint();
            return;
        };
        let (tx, receiver) = mpsc::channel();
        let repaint = ctx.clone();
        let result = crate::native_dialog::Request::start(
            owner,
            self.language == Language::English,
            matches!(action, DialogAction::Images),
            move |result| {
                let _ = tx.send(result);
                repaint.request_repaint();
            },
        );
        match result {
            Ok(request) => {
                self.dialog = Some(PendingDialog {
                    _request: request,
                    receiver,
                    action,
                });
            }
            Err(error) => self.dialog_error(action, &error),
        }
        ctx.request_repaint();
    }

    #[cfg(not(windows))]
    fn start_dialog(&mut self, ctx: &egui::Context, _frame: &eframe::Frame) {
        let Some(action) = self.queued_dialog.take() else {
            return;
        };
        let picker = rfd::FileDialog::new();
        let paths = if matches!(action, DialogAction::Images) {
            picker
                .add_filter(self.language.t("Bilder", "Images"), processing::EXTENSIONS)
                .pick_files()
                .unwrap_or_default()
        } else {
            picker.pick_folder().into_iter().collect()
        };
        self.finish_dialog(action, Ok(paths));
        ctx.request_repaint();
    }

    #[cfg(windows)]
    fn poll_dialog(&mut self) {
        let Some(pending) = &self.dialog else {
            return;
        };
        let result = match pending.receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Native dialog worker disconnected".into()),
        };
        let action = pending.action;
        drop(self.dialog.take());
        self.finish_dialog(action, result);
    }

    // Coalesce rapid settings edits instead of encoding each intermediate value.
    fn queue_preview(&mut self) {
        self.zoom = None;
        self.crop_dirty = true;
        self.preview_requested = self.selected.is_some();
        self.preview_due = self
            .preview_requested
            .then(|| Instant::now() + Duration::from_millis(220));
    }

    fn preview_error(&self, error: &str) -> String {
        match error {
            "Exact output requires upscaling. Enlarge the crop, reduce target dimensions or allow upscaling." |
            "Manual crop would require upscaling. Reduce target dimensions or allow upscaling." =>
                self.language.t("Der Ausschnitt ist kleiner als die Zielgröße. Zielabmessungen verkleinern oder Hochskalierung erlauben.",error).to_owned(),
            "Exact crop would require upscaling. Choose Fit, Pad or allow upscaling." =>
                self.language.t("Der Zuschnitt erfordert Hochskalierung. Einpassen, Auffüllen oder Hochskalierung wählen.",error).to_owned(),
            "Image dimensions exceed the supported limits (12,000 px / 80 MP)." =>
                self.language.t("Die Bildabmessungen überschreiten das Limit (12.000 px / 80 MP).",error).to_owned(),
            _ => error.to_owned(),
        }
    }

    fn start_preview(&mut self, ctx: &egui::Context) {
        if self.busy() || self.locked() || self.thumb_receiver.is_some() {
            return;
        }
        let Some(path) = self.selected.and_then(|i| self.files.get(i)).cloned() else {
            return;
        };
        let settings = self.preview_settings().clone();
        let crop = self
            .current_key()
            .and_then(|key| self.job.output(&key))
            .map(|p| p.crop())
            .unwrap_or_default();
        let (tx, rx) = mpsc::channel();
        self.receiver = Some(rx);
        self.preview_requested = false;
        self.preview_due = None;
        self.zoom = None;
        self.crop_dirty = true;
        self.progress = (0, 0);
        self.set_status(
            self.language
                .t("Vorschau wird erstellt …", "Generating preview …"),
            false,
        );
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = make_preview(&path, &settings, crop);
            let _ = tx.send(Event::Preview(path, result));
            ctx.request_repaint();
        });
    }

    fn preview_settings(&self) -> &Settings {
        self.current_key()
            .and_then(|key| self.job.output(&key))
            .map(|p| &p.config().settings)
            .or_else(|| {
                self.working_profile(self.preview_profile)
                    .map(|p| &p.settings)
            })
            .unwrap_or(&self.settings)
    }
    fn select_preview(&mut self, index: Option<usize>) {
        if self.preview_profile != index {
            self.preview_profile = index;
            self.queue_preview();
        }
    }
    fn profile_name(&self, key: Option<usize>) -> String {
        key.and_then(|i| self.working_profile(Some(i)))
            .map(|p| p.name.clone())
            .unwrap_or_else(|| {
                self.language
                    .t("Individuelle Ausgabe", "Quick output")
                    .into()
            })
    }
    fn sync_preview_selection(&mut self) {
        self.sync_active();
        let keys = self.prefs.export_keys();
        if !keys.contains(&self.preview_profile) {
            self.select_preview(keys.first().copied().flatten());
        }
        if keys.is_empty() {
            self.queue_preview();
        }
    }
    fn active_count(&self) -> usize {
        self.prefs.export_keys().len()
    }
    fn request_batch(&mut self, ctx: &egui::Context) {
        if !self.editable() || self.thumb_receiver.is_some() {
            return;
        }
        let (ready, total) = self.prepared_count();
        if total == 0 || ready != total {
            if let Some(key) = self.next_unconfirmed_crop() {
                self.jump_to_output(&key);
                self.set_status(
                    self.language.t(
                        "Manuellen Zuschnitt wählen und bestätigen – Export gesperrt.",
                        "Choose and confirm the manual crop – export blocked.",
                    ),
                    true,
                );
            } else {
                self.workspace = Workspace::Check;
                self.set_status(
                    self.language.t(
                        "Auftrag noch nicht vollständig vorbereitet – offene Punkte beheben.",
                        "Job not fully prepared – resolve remaining issues.",
                    ),
                    true,
                );
            }
            return;
        }
        // A ready job may only be checked from the final review step.
        if self.workspace != Workspace::Check {
            return;
        }
        let job = self.job.clone();
        let output = self.output.clone();
        let archive = self.prefs.archive.clone();
        let move_original = self.move_original;
        let (tx, rx) = mpsc::channel();
        self.receiver = Some(rx);
        self.findings.clear();
        self.progress = (0, 0);
        self.preview_requested = false;
        self.preview_due = None;
        self.zoom = None;
        self.workspace = Workspace::Check;
        self.set_status(
            self.language.t("Auftrag wird geprüft …", "Checking job …"),
            false,
        );
        let ctx = ctx.clone();
        thread::spawn(move || {
            let r = preflight::check(
                &job,
                output.as_deref(),
                if move_original {
                    ArchiveRequest::Enabled(archive.as_deref())
                } else {
                    ArchiveRequest::Disabled
                },
            );
            let _ = tx.send(Event::Checked(r));
            ctx.request_repaint();
        });
    }
    fn continue_checked(&mut self, ctx: &egui::Context) {
        if self.busy() || self.workspace != Workspace::Check {
            return;
        }
        let Some(checked) = self.checked.as_ref() else {
            return;
        };
        if checked.archive().is_some() {
            self.confirm_move = true;
            self.retry_pending = false;
        } else {
            self.start_batch(ctx);
        }
    }
    fn start_batch(&mut self, ctx: &egui::Context) {
        if self.busy() || self.workspace != Workspace::Check {
            return;
        }
        let Some(checked) = self.checked.take() else {
            return;
        };
        let consent = if checked.archive().is_some() {
            ArchiveConsent::Confirmed
        } else {
            ArchiveConsent::NotRequested
        };
        let total = checked.outputs().len();
        self.launch_execution(ctx, total, move |cancel, notify| {
            execution::execute(checked, consent, cancel, notify)
        });
    }
    fn request_retry(&mut self, ctx: &egui::Context) {
        if self.busy() || self.worker_failed {
            return;
        }
        let Some(report) = self.report.as_ref().filter(|r| r.can_retry()) else {
            return;
        };
        if report.archive_destination.is_some() {
            self.retry_pending = true;
            self.confirm_move = true;
        } else {
            self.start_retry(ctx);
        }
    }
    fn start_retry(&mut self, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        let Some(previous) = self.report.as_ref().cloned() else {
            return;
        };
        let consent = if previous.archive_destination.is_some() {
            ArchiveConsent::Confirmed
        } else {
            ArchiveConsent::NotRequested
        };
        let total = previous.progress.total;
        self.launch_execution(ctx, total, move |cancel, notify| {
            execution::retry(&previous, consent, cancel, notify)
        });
    }
    fn launch_execution<F>(&mut self, ctx: &egui::Context, total: usize, run: F)
    where
        F: FnOnce(
                Box<dyn Fn() -> bool + Send>,
                Box<dyn FnMut(execution::Event) + Send>,
            ) -> processing::Result<ExecutionReport>
            + Send
            + 'static,
    {
        let (tx, rx) = mpsc::channel();
        self.receiver = Some(rx);
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        self.executing = true;
        self.results.clear();
        self.progress = (0, total);
        self.workspace = Workspace::Results;
        self.zoom = None;
        self.preview_requested = false;
        self.preview_due = None;
        self.set_status(
            self.language.t("Konvertierung läuft …", "Converting …"),
            false,
        );
        let ctx = ctx.clone();
        let events = tx.clone();
        let repaint = ctx.clone();
        thread::spawn(move || {
            let result = run(
                Box::new(move || cancel.load(Ordering::Relaxed)),
                Box::new(move |event| {
                    let _ = events.send(Event::Execution(event));
                    repaint.request_repaint();
                }),
            );
            let _ = tx.send(Event::Finished(result));
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Some(rx) = &self.receiver {
            match rx.try_recv() {
                Ok(Event::Preview(path, result)) => {
                    self.receiver = None;
                    match result {
                        Ok(p) => {
                            let old = self.job.source_stamp(&path);
                            self.job.set_source(path.clone(), Some(p.stamp));
                            if old.is_some() && old != Some(p.stamp) {
                                self.preview = None;
                                self.thumbs.remove(&path);
                                self.findings.clear();
                                self.queue_preview();
                                self.set_status(
                                    self.language.t(
                                        "Original verändert – Zuschnitte erneut prüfen.",
                                        "Original changed – review crops again.",
                                    ),
                                    true,
                                );
                                continue;
                            }
                            let (output, output_size, output_bytes) = match p.output {
                                Ok((image, dims, bytes)) => {
                                    self.set_status(
                                        self.language.t("Vorschau bereit", "Preview ready"),
                                        false,
                                    );
                                    (
                                        Some(ctx.load_texture(
                                            "output",
                                            image,
                                            egui::TextureOptions::LINEAR,
                                        )),
                                        dims,
                                        bytes,
                                    )
                                }
                                Err(e) => {
                                    let message = self.preview_error(&e.to_string());
                                    self.set_status(message, true);
                                    (None, (0, 0), 0)
                                }
                            };
                            self.preview = Some(Preview {
                                original: ctx.load_texture(
                                    "original",
                                    p.original,
                                    egui::TextureOptions::LINEAR,
                                ),
                                output,
                                original_size: p.original_size,
                                output_size,
                                input_bytes: p.input_bytes,
                                output_bytes,
                            });
                            self.crop_dirty = false;
                        }
                        Err(e) => {
                            self.job.set_source(path, None);
                            self.preview = None;
                            self.crop_dirty = false;
                            let message = self.preview_error(&e.to_string());
                            self.set_status(message, true);
                        }
                    }
                }
                Ok(Event::Checked(mut r)) => {
                    self.receiver = None;
                    self.findings = std::mem::take(&mut r.findings);
                    self.checked = r.into_checked();
                    if self.checked.is_none() {
                        self.workspace = Workspace::Check;
                        self.set_status(
                            self.language
                                .t("Auftrag enthält Konflikte", "Job has conflicts"),
                            true,
                        );
                    } else {
                        // Preflight must never start conversion. Even a warning-free job
                        // waits for a separate, explicit final conversion action.
                        self.workspace = Workspace::Check;
                        self.set_status(
                            if self.findings.is_empty() {
                                self.language.t(
                                    "Geprüft – bereit zur Konvertierung",
                                    "Checked – ready to convert",
                                )
                            } else {
                                self.language
                                    .t("Geprüft – Hinweise beachten", "Checked – review warnings")
                            },
                            false,
                        );
                    }
                }
                Ok(Event::Execution(event)) => match event {
                    execution::Event::Output {
                        key,
                        state,
                        progress,
                    } => {
                        self.progress = (progress.processed(), progress.total);
                        let name = format!(
                            "{} · {}",
                            filename(&key.source),
                            self.profile_key(key.profile)
                                .map(|k| self.profile_name(k))
                                .unwrap_or_default()
                        );
                        let line = match state {
                            OutputState::Succeeded(r) => {
                                Some((format!("{name}: {}", display_path(&r.path)), false))
                            }
                            OutputState::Failed(e) | OutputState::Invalidated(_, e) => {
                                Some((format!("{name}: {e}"), true))
                            }
                            OutputState::NotRun => Some((
                                format!(
                                    "{name}: {}",
                                    self.language.t("Nicht ausgeführt", "Not run")
                                ),
                                false,
                            )),
                            OutputState::Running => {
                                self.set_status(name, false);
                                None
                            }
                            OutputState::Pending => None,
                        };
                        if let Some(line) = line {
                            self.results.push(line);
                        }
                    }
                    execution::Event::SourceFinished { progress, .. } => {
                        self.progress = (progress.processed(), progress.total)
                    }
                },
                Ok(Event::Finished(result)) => {
                    self.receiver = None;
                    self.executing = false;
                    self.workspace = Workspace::Results;
                    match result {
                        Ok(report) => {
                            let p = report.progress;
                            self.progress = (p.processed(), p.total);
                            let error = p.failed > 0
                                || p.not_run > 0
                                || report.sources.iter().any(|s| {
                                    s.retry_error.is_some()
                                        || matches!(s.archive, ArchiveState::Failed(_))
                                });
                            let l = self.language;
                            self.set_status(
                                format!(
                                    "{} · {} {} · {} {} · {} {}",
                                    if report.cancelled {
                                        l.t("Abgebrochen", "Cancelled")
                                    } else {
                                        l.t("Abgeschlossen", "Finished")
                                    },
                                    p.successful,
                                    l.t("erfolgreich", "successful"),
                                    p.failed,
                                    l.t("Fehler", "failed"),
                                    p.not_run,
                                    l.t("offen", "not run")
                                ),
                                error,
                            );
                            for source in &report.sources {
                                if matches!(source.archive, ArchiveState::Archived(_)) {
                                    self.files.retain(|p| p != &source.source);
                                    self.thumbs.remove(&source.source);
                                    self.job.remove_source(&source.source);
                                }
                            }
                            self.selected = if self.files.is_empty() { None } else { Some(0) };
                            self.preview = None;
                            self.zoom = None;
                            self.preview_requested = false;
                            self.results.clear();
                            self.thumbs.clear();
                            self.report = Some(report);
                        }
                        Err(e) => {
                            self.set_status(e.to_string(), true);
                            self.worker_failed = self.report.is_none();
                        }
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.receiver = None;
                    if self.executing {
                        self.executing = false;
                        self.worker_failed = true;
                        self.workspace = Workspace::Results;
                    }
                    self.set_status(
                        self.language.t(
                            "Verarbeitung unerwartet beendet.",
                            "Worker stopped unexpectedly.",
                        ),
                        true,
                    );
                }
            }
        }
    }

    // Only visible rows request thumbnails; one bounded decoder worker at a time.
    fn poll_thumbnail(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.thumb_receiver else {
            return;
        };
        match rx.try_recv() {
            Ok((path, data)) => {
                self.thumb_receiver = None;
                let discarded = std::mem::take(&mut self.discard_thumbnail);
                if !discarded && self.files.contains(&path) && !self.locked() {
                    let stamp = data.as_ref().map(|d| d.stamp);
                    let old = self.job.source_stamp(&path);
                    self.job.set_source(path.clone(), stamp);
                    if old.is_some()
                        && old != stamp
                        && self.selected.and_then(|i| self.files.get(i)) == Some(&path)
                    {
                        self.preview = None;
                        self.queue_preview();
                    }
                    let thumb = data.map(|d| Thumb {
                        texture: ctx.load_texture(
                            "file-thumbnail",
                            d.image,
                            egui::TextureOptions::LINEAR,
                        ),
                        dimensions: d.dimensions,
                        bytes: d.bytes,
                    });
                    self.thumbs.insert(path, thumb);
                }
            }
            Err(TryRecvError::Disconnected) => {
                self.thumb_receiver = None;
                self.discard_thumbnail = false;
            }
            Err(TryRecvError::Empty) => {}
        }
    }

    fn start_thumbnail(&mut self, ctx: &egui::Context) {
        if self.busy() || self.locked() || self.thumb_receiver.is_some() || self.confirm_move {
            return;
        }
        // Inspect all imports eventually, not only currently visible thumbnails.
        let path = self
            .thumb_next
            .take()
            .filter(|p| self.files.contains(p) && !self.thumbs.contains_key(p))
            .or_else(|| {
                self.files
                    .iter()
                    .find(|p| !self.thumbs.contains_key(*p))
                    .cloned()
            });
        let Some(path) = path else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.thumb_receiver = Some(rx);
        self.discard_thumbnail = false;
        let ctx = ctx.clone();
        thread::spawn(move || {
            let data = processing::load_identified(&path)
                .ok()
                .map(|(img, bytes, digest)| {
                    let dimensions = (img.width(), img.height());
                    let thumb = img.thumbnail(112, 80).to_rgba8();
                    let image = ColorImage::from_rgba_unmultiplied(
                        [thumb.width() as usize, thumb.height() as usize],
                        thumb.as_raw(),
                    );
                    ThumbData {
                        stamp: SourceStamp { dimensions, digest },
                        image,
                        dimensions,
                        bytes,
                    }
                });
            let _ = tx.send((path, data));
            ctx.request_repaint();
        });
    }

    fn library(&mut self, ui: &mut egui::Ui) {
        let l = self.language;
        theme::heading(
            ui,
            l.t(
                "Welche Bilder möchtest du bearbeiten?",
                "Which images do you want to process?",
            ),
        );
        ui.label(RichText::new(image_count(l, self.files.len())).color(theme::MUTED))
            .on_hover_text(format!("{} {MAX_FILES}", l.t("Maximal", "Maximum")));
        ui.add_space(6.0);
        ui.add_enabled_ui(self.editable(), |ui| {
            let (r, hit) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 106.0),
                egui::Sense::click(),
            );
            let hovered = hit.hovered() || ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
            let p = ui.painter();
            p.rect_filled(
                r,
                8,
                if hovered {
                    egui::Color32::from_rgb(15, 41, 49)
                } else {
                    theme::FIELD
                },
            );
            dashed_border(p, r.shrink(1.0), theme::CYAN);
            theme::symbol(
                p,
                egui::Rect::from_center_size(
                    egui::pos2(r.center().x, r.top() + 28.0),
                    egui::vec2(28.0, 28.0),
                ),
                "upload",
                theme::TEXT,
            );
            p.text(
                egui::pos2(r.center().x, r.top() + 63.0),
                egui::Align2::CENTER_CENTER,
                l.t("Bilder hier ablegen", "Drop images here"),
                egui::FontId::proportional(14.0),
                theme::TITLE,
            );
            p.text(
                egui::pos2(r.center().x, r.top() + 82.0),
                egui::Align2::CENTER_CENTER,
                l.t("oder auswählen", "or browse"),
                egui::FontId::proportional(12.0),
                theme::MUTED,
            );
            if hit.clicked() {
                self.queue_dialog(DialogAction::Images);
            }
            if ui
                .add_sized(
                    [ui.available_width(), 34.0],
                    egui::Button::new(l.t("Ordner hinzufügen", "Add folder")),
                )
                .clicked()
            {
                self.queue_dialog(DialogAction::ImportFolder);
            }
            ui.checkbox(
                &mut self.recursive,
                l.t("Unterordner einbeziehen", "Include subfolders"),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        self.selected.is_some(),
                        egui::Button::new(l.t("Entfernen", "Remove")),
                    )
                    .clicked()
                {
                    self.remove_selected();
                }
                if ui
                    .add_enabled(
                        !self.files.is_empty(),
                        egui::Button::new(l.t("Leeren", "Clear")),
                    )
                    .clicked()
                {
                    self.job.clear_sources();
                    self.files.clear();
                    self.strip_start = 0;
                    self.thumbs.clear();
                    self.discard_thumbnail = self.thumb_receiver.is_some();
                    self.thumb_next = None;
                    self.findings.clear();
                    self.crop_dirty = false;
                    self.selected = None;
                    self.preview = None;
                    self.preview_requested = false;
                    self.preview_due = None;
                    self.zoom = None;
                }
            });
            egui::ScrollArea::vertical()
                .id_salt("files")
                .auto_shrink([false, false])
                .show_rows(ui, 60.0, self.files.len(), |ui, range| {
                    for i in range {
                        let path = &self.files[i];
                        if !self.thumbs.contains_key(path) && self.thumb_next.is_none() {
                            self.thumb_next = Some(path.clone());
                        }
                        let thumb = self.thumbs.get(path).and_then(|v| v.as_ref());
                        let (r, hit) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 60.0),
                            egui::Sense::click(),
                        );
                        let hit = hit.on_hover_text(display_path(path));
                        let selected = self.selected == Some(i);
                        let p = ui.painter();
                        p.rect(
                            r,
                            7,
                            if selected || hit.hovered() {
                                egui::Color32::from_rgb(25, 38, 45)
                            } else {
                                egui::Color32::from_rgb(24, 30, 35)
                            },
                            egui::Stroke::new(
                                1.0_f32,
                                if selected { theme::CYAN } else { theme::BORDER },
                            ),
                            egui::StrokeKind::Inside,
                        );
                        let image_rect = egui::Rect::from_min_size(
                            r.min + egui::vec2(8.0, 8.0),
                            egui::vec2(62.0, 44.0),
                        );
                        p.rect_filled(image_rect, 4, theme::FIELD);
                        if let Some(t) = thumb {
                            let s = t.texture.size_vec2();
                            let scale = (image_rect.width() / s.x).min(image_rect.height() / s.y);
                            let dst = egui::Rect::from_center_size(image_rect.center(), s * scale);
                            p.image(
                                t.texture.id(),
                                dst,
                                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                                egui::Color32::WHITE,
                            );
                        } else {
                            theme::symbol(p, image_rect.shrink(13.0), "image", theme::MUTED);
                        }
                        let text_rect = egui::Rect::from_min_max(
                            egui::pos2(image_rect.right() + 9.0, r.top() + 4.0),
                            r.max - egui::vec2(7.0, 4.0),
                        );
                        let text_p = p.with_clip_rect(text_rect.intersect(ui.clip_rect()));
                        text_p.text(
                            egui::pos2(text_rect.left(), r.top() + 21.0),
                            egui::Align2::LEFT_CENTER,
                            filename(path),
                            egui::FontId::proportional(13.0),
                            theme::TITLE,
                        );
                        let info = thumb
                            .map(|t| {
                                format!(
                                    "{} × {} · {}",
                                    t.dimensions.0,
                                    t.dimensions.1,
                                    size(t.bytes)
                                )
                            })
                            .unwrap_or_else(|| {
                                path.extension()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .to_uppercase()
                            });
                        text_p.text(
                            egui::pos2(text_rect.left(), r.top() + 41.0),
                            egui::Align2::LEFT_CENTER,
                            info,
                            egui::FontId::proportional(11.0),
                            theme::MUTED,
                        );
                        if hit.clicked() && !selected {
                            self.selected = Some(i);
                            self.strip_start = i;
                            self.preview = None;
                            self.preview_requested = true;
                            self.preview_due = None;
                            self.zoom = None;
                        }
                    }
                });
        });
    }

    fn open_profile(&mut self, index: Option<usize>, quick: bool) {
        self.temporary = None;
        self.editing_quick = quick;
        self.edit_preset = index;
        self.profile_error.clear();
        self.draft = if quick {
            OutputProfile {
                name: self.language.t("Direktausgabe", "Quick output").into(),
                settings: self.settings.clone(),
                output: None,
                suffix: self.prefs.quick_suffix.clone(),
                enabled: !self.prefs.quick_disabled,
            }
        } else if let Some(i) = index {
            self.prefs.profiles[i].clone()
        } else {
            OutputProfile::default()
        };
        self.zoom = None;
        self.preset_dialog = true;
    }
    fn configuration_workspace(&mut self, ui: &mut egui::Ui) {
        let width = (ui.available_width() - 12.0).clamp(100.0, 1080.0);
        let inset = ((ui.available_width() - width) / 2.0).max(0.0);
        ui.horizontal_top(|ui| {
            if inset > 0.0 {
                ui.add_space(inset);
            }
            ui.allocate_ui_with_layout(
                egui::vec2(width, ui.available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_min_width(width);
                    ui.set_max_width(width);
                    ui.add_enabled_ui(self.editable(), |ui| {
                        if self.workspace == Workspace::Export {
                            self.export_header(ui);
                            // Keep the summary and mode selection visible while the list scrolls.
                            let list_height = (ui.available_height() - 82.0).max(72.0);
                            egui::ScrollArea::vertical()
                                .id_salt("guided-profile-list")
                                .max_height(list_height)
                                .auto_shrink([false, true])
                                .show(ui, |ui| self.export_menu(ui));
                            self.export_summary(ui);
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt(("workspace-settings", self.workspace as u8))
                                .auto_shrink([false, false])
                                .show(ui, |ui| match self.workspace {
                                    Workspace::Profiles => self.profiles_menu(ui),
                                    Workspace::Folders => self.folders_menu(ui),
                                    _ => {}
                                });
                        }
                    });
                },
            );
        });
    }

    fn navigation(&mut self, ui: &mut egui::Ui) {
        let l = self.language;
        let current = self.management_return.unwrap_or(self.workspace);
        let stage = Self::stage_index(current);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for (i, label) in [
                l.t("Bilder", "Images"),
                l.t("Ausgaben", "Outputs"),
                l.t("Zuschnitt", "Crop"),
                l.t("Prüfung", "Review"),
                l.t("Ergebnis", "Results"),
            ]
            .into_iter()
            .enumerate()
            {
                let skipped = i == 2 && stage > 2 && !self.has_manual_outputs();
                let complete = i < stage && !skipped;
                let selected = i == stage && self.management_return.is_none();
                let color = if selected {
                    theme::CYAN
                } else if complete {
                    theme::SUCCESS
                } else {
                    theme::MUTED
                };
                // Draw the completed check mark instead of relying on a font glyph.
                if complete {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(12.0, 16.0), egui::Sense::hover());
                    let c = rect.center();
                    ui.painter().line_segment(
                        [c + egui::vec2(-4.0, 0.0), c + egui::vec2(-1.0, 3.0)],
                        egui::Stroke::new(1.7_f32, color),
                    );
                    ui.painter().line_segment(
                        [c + egui::vec2(-1.0, 3.0), c + egui::vec2(5.0, -4.0)],
                        egui::Stroke::new(1.7_f32, color),
                    );
                    ui.label(RichText::new(label).size(14.0).color(color).strong());
                } else {
                    ui.label(
                        RichText::new(format!(
                            "{}  {label}",
                            if skipped {
                                "–".into()
                            } else {
                                format!("{:02}", i + 1)
                            }
                        ))
                        .size(14.0)
                        .color(color)
                        .strong(),
                    );
                }
                if i < 4 {
                    ui.label(RichText::new("›").color(theme::BORDER));
                }
            }
            ui.add_space(16.0);
            ui.label(
                RichText::new(l.t("Verwaltung", "Manage"))
                    .small()
                    .color(theme::MUTED),
            );
            for (page, label) in [
                (Workspace::Profiles, l.t("Profile", "Profiles")),
                (Workspace::Folders, l.t("Speicherorte", "Locations")),
            ] {
                if ui
                    .add_enabled(
                        self.editable(),
                        egui::Button::new(label)
                            .frame(false)
                            .selected(self.workspace == page),
                    )
                    .clicked()
                {
                    self.open_management(page);
                }
            }
        });
    }

    fn stage_index(page: Workspace) -> usize {
        match page {
            Workspace::Images => 0,
            Workspace::Export => 1,
            Workspace::Preview => 2,
            Workspace::Check => 3,
            Workspace::Results => 4,
            Workspace::Profiles | Workspace::Folders => 0,
        }
    }
    fn open_management(&mut self, page: Workspace) {
        if !self.editable() || !matches!(page, Workspace::Profiles | Workspace::Folders) {
            return;
        }
        if self.management_return.is_none() {
            self.management_return = Some(self.workspace);
        }
        self.workspace = page;
        self.zoom = None;
    }
    fn leave_management(&mut self) {
        if let Some(page) = self.management_return.take() {
            self.workspace = page;
        } else {
            self.workspace = Workspace::Export;
        }
        self.zoom = None;
    }
    fn has_manual_outputs(&self) -> bool {
        if let Some(report) = &self.report {
            return report.sources.iter().any(|s| {
                s.outputs
                    .iter()
                    .any(|o| o.config.settings.resize == Resize::Manual)
            });
        }
        self.job.active_keys().any(|key| {
            self.job
                .output(key)
                .is_some_and(|p| p.config().settings.resize == Resize::Manual)
        })
    }
    fn current_pending_crop(&self) -> Option<OutputKey> {
        if !self.prefs.export_keys().contains(&self.preview_profile) {
            return None;
        }
        self.current_key().filter(|key| {
            self.job
                .output(key)
                .is_some_and(|p| p.config().settings.resize == Resize::Manual && !p.confirmed())
        })
    }
    fn can_confirm_current_crop(&self) -> bool {
        self.current_pending_crop().is_some()
            && self.editable()
            && !self.crop_dirty
            && !self.preview_requested
            && self.preview.as_ref().is_some_and(|p| p.output.is_some())
    }
    fn confirm_current_crop(&mut self) {
        if !self.can_confirm_current_crop() {
            return;
        }
        let Some(key) = self.current_pending_crop() else {
            return;
        };
        let l = self.language;
        match self.job.confirm_crop(&key) {
            Ok(()) => {
                self.findings.clear();
                if let Some(next) = self.next_unconfirmed_crop() {
                    self.jump_to_output(&next);
                    self.set_status(
                        l.t(
                            "Nächsten Zuschnitt wählen und bestätigen.",
                            "Choose and confirm the next crop.",
                        ),
                        false,
                    );
                } else {
                    self.set_status(
                        l.t(
                            "Alle manuellen Zuschnitte bestätigt.",
                            "All manual crops confirmed.",
                        ),
                        false,
                    );
                }
            }
            Err(e) => self.set_status(e.to_string(), true),
        }
    }
    fn workflow_back(&mut self) {
        if self.busy()
            || self.report.is_some()
            || self.worker_failed
            || self.confirm_move
            || self.preset_dialog
            || self.system_settings
            || self.confirm_reset
        {
            return;
        }
        if self.management_return.is_some() {
            self.leave_management();
            return;
        }
        if self.checked.take().is_some() {
            self.findings.clear();
        }
        self.zoom = None;
        self.workspace = match self.workspace {
            Workspace::Export => Workspace::Images,
            Workspace::Preview => Workspace::Export,
            Workspace::Check => {
                if self.has_manual_outputs() {
                    Workspace::Preview
                } else {
                    Workspace::Export
                }
            }
            page => page,
        };
        if self.workspace == Workspace::Preview {
            self.queue_preview();
        }
    }
    fn workflow_next(&mut self, ctx: &egui::Context) {
        if self.busy()
            || self.confirm_move
            || self.preset_dialog
            || self.system_settings
            || self.confirm_reset
        {
            return;
        }
        if self.report.is_some() || self.worker_failed {
            self.new_job();
            return;
        }
        if self.management_return.is_some() {
            self.leave_management();
            return;
        }
        match self.workspace {
            Workspace::Images if !self.files.is_empty() => {
                self.workspace = Workspace::Export;
                self.sync_preview_selection();
            }
            Workspace::Export if !self.files.is_empty() && self.active_count() > 0 => {
                if let Some(key) = self.next_unconfirmed_crop() {
                    self.jump_to_output(&key);
                } else {
                    self.workspace = Workspace::Check;
                    self.zoom = None;
                }
            }
            Workspace::Preview => {
                if self.current_pending_crop().is_some() {
                    self.confirm_current_crop();
                } else if let Some(key) = self.next_unconfirmed_crop() {
                    self.jump_to_output(&key);
                } else if self.active_count() > 0 && !self.files.is_empty() {
                    self.workspace = Workspace::Check;
                    self.zoom = None;
                }
            }
            Workspace::Check => {
                if self.checked.is_some() {
                    self.continue_checked(ctx);
                } else {
                    self.request_batch(ctx);
                }
            }
            _ => {}
        }
    }

    fn image_strip(&mut self, ui: &mut egui::Ui) {
        let l = self.language;
        if self.files.is_empty() {
            ui.label(
                RichText::new(l.t("Keine Bilder importiert", "No images imported"))
                    .small()
                    .color(theme::MUTED),
            );
            return;
        }
        let count = self.files.len();
        let capacity = (((ui.available_width() - 132.0) / 76.0).floor() as usize).max(1);
        let last = count.saturating_sub(capacity);
        self.strip_start = self.strip_start.min(last);
        let mut pick = None;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    self.strip_start > 0,
                    egui::Button::new("‹").min_size(egui::vec2(24.0, 42.0)),
                )
                .on_hover_text(l.t("Vorherige Bilder", "Previous images"))
                .clicked()
            {
                self.strip_start = self.strip_start.saturating_sub(capacity);
            }
            let end = (self.strip_start + capacity).min(count);
            for i in self.strip_start..end {
                let path = &self.files[i];
                if !self.thumbs.contains_key(path) && self.thumb_next.is_none() {
                    self.thumb_next = Some(path.clone());
                }
                let selected = self.selected == Some(i);
                let (r, hit) = ui.allocate_exact_size(egui::vec2(68.0, 44.0), egui::Sense::click());
                let hit = hit.on_hover_text(display_path(path));
                let painter = ui.painter();
                painter.rect_filled(r, 4, theme::FIELD);
                if let Some(t) = self.thumbs.get(path).and_then(|v| v.as_ref()) {
                    let s = t.texture.size_vec2();
                    let scale = ((r.width() - 6.0) / s.x).min((r.height() - 6.0) / s.y);
                    painter.image(
                        t.texture.id(),
                        egui::Rect::from_center_size(r.center(), s * scale),
                        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                } else {
                    theme::symbol(painter, r.shrink(12.0), "image", theme::MUTED);
                }
                if selected || hit.hovered() || hit.has_focus() {
                    painter.rect_stroke(
                        r,
                        4,
                        egui::Stroke::new(
                            1.0_f32,
                            if selected { theme::CYAN } else { theme::MUTED },
                        ),
                        egui::StrokeKind::Inside,
                    );
                }
                if hit.clicked() && self.editable() {
                    pick = Some(i);
                }
            }
            if ui
                .add_enabled(
                    self.strip_start < last,
                    egui::Button::new("›").min_size(egui::vec2(24.0, 42.0)),
                )
                .on_hover_text(l.t("Weitere Bilder", "More images"))
                .clicked()
            {
                self.strip_start = (self.strip_start + capacity).min(last);
            }
            ui.label(
                RichText::new(format!("{}/{}", self.selected.map_or(0, |i| i + 1), count))
                    .small()
                    .color(theme::MUTED),
            );
        });
        if let Some(i) = pick {
            if self.selected != Some(i) {
                self.selected = Some(i);
                self.preview = None;
                self.queue_preview();
            }
            self.zoom = None;
        }
    }

    fn preset_window(&mut self, ctx: &egui::Context) {
        if !self.preset_dialog {
            return;
        }
        let l = self.language;
        let mut save = false;
        let mut apply_saved = false;
        let mut delete = false;
        let mut close = false;
        let response = egui::Modal::new(egui::Id::new("output-profile")).show(ctx, |ui| {
            if self.dialog_pending() {
                ui.disable();
            }
            ui.set_width((ctx.screen_rect().width() - 60.0).min(540.0));
            theme::heading(
                ui,
                if self.temporary.is_some() {
                    l.t("Nur diesen Auftrag anpassen", "Customize current job only")
                } else if self.editing_quick {
                    l.t("Direktausgabe bearbeiten", "Edit quick output")
                } else {
                    l.t("Ausgabeprofil bearbeiten", "Edit output profile")
                },
            );
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("profile-editor-scroll")
                .max_height((ctx.screen_rect().height() - 190.0).max(160.0))
                .show(ui, |ui| {
                    if !self.editing_quick && self.temporary.is_none() {
                        ui.label(l.t("Profilname", "Profile name"));
                        ui.text_edit_singleline(&mut self.draft.name);
                    }
                    ui.label(
                        RichText::new(l.t("Abmessungen & Anpassung", "Dimensions & resize"))
                            .strong(),
                    );
                    egui::ComboBox::from_id_salt("profile-dimensions")
                        .width(ui.available_width())
                        .selected_text(l.t("Standardgröße wählen …", "Choose standard size …"))
                        .show_ui(ui, |ui| {
                            for &(name, w, h) in BUILTIN_PRESETS {
                                if ui
                                    .selectable_label(false, format!("{name} · {w} × {h}"))
                                    .clicked()
                                {
                                    self.draft.settings.width = w;
                                    self.draft.settings.height = h;
                                    if self.draft.settings.resize == Resize::Original {
                                        self.draft.settings.resize = Resize::Fit;
                                    }
                                }
                            }
                        });
                    let s = &mut self.draft.settings;
                    egui::ComboBox::from_id_salt("profile-resize")
                        .width(ui.available_width())
                        .selected_text(resize_label(l, s.resize))
                        .show_ui(ui, |ui| {
                            for mode in [
                                Resize::Original,
                                Resize::Fit,
                                Resize::Crop,
                                Resize::Manual,
                                Resize::Pad,
                            ] {
                                ui.selectable_value(&mut s.resize, mode, resize_label(l, mode));
                            }
                        });
                    if s.resize != Resize::Original {
                        ui.columns(2, |cols| {
                            cols[0].label(l.t("Breite (px)", "Width (px)"));
                            cols[0].add(egui::DragValue::new(&mut s.width).range(1..=MAX_EDGE));
                            cols[1].label(l.t("Höhe (px)", "Height (px)"));
                            cols[1].add(egui::DragValue::new(&mut s.height).range(1..=MAX_EDGE));
                        });
                        ui.checkbox(
                            &mut s.upscale,
                            l.t("Hochskalierung erlauben", "Allow upscaling"),
                        );
                    }
                    ui.separator();
                    ui.label(RichText::new(l.t("Dateiformat", "File format")).strong());
                    egui::ComboBox::from_id_salt("profile-format")
                        .width(ui.available_width())
                        .selected_text(s.format.label())
                        .show_ui(ui, |ui| {
                            for f in [Format::WebP, Format::Jpeg, Format::Png] {
                                ui.selectable_value(&mut s.format, f, f.label());
                            }
                        });
                    if s.format == Format::WebP {
                        ui.checkbox(&mut s.lossless, l.t("Verlustfrei", "Lossless"));
                    }
                    if s.format == Format::Jpeg || (s.format == Format::WebP && !s.lossless) {
                        ui.label(l.t("Qualität", "Quality"));
                        ui.add(egui::Slider::new(&mut s.quality, 1..=100).suffix(" %"));
                    }
                    if s.format == Format::Jpeg || s.resize == Resize::Pad {
                        ui.horizontal(|ui| {
                            ui.label(l.t("Hintergrund", "Background"));
                            ui.color_edit_button_srgb(&mut s.background);
                        });
                    }
                    if !self.editing_quick || self.temporary.is_some() {
                        ui.separator();
                        ui.label(RichText::new(l.t("Zielordner", "Output folder")).strong());
                        if !self.editing_quick && self.draft.output.is_none() {
                            ui.label(
                                RichText::new(l.t(
                                    "Verwendet den Standard-Zielordner.",
                                    "Uses the default output folder.",
                                ))
                                .small()
                                .color(theme::MUTED),
                            );
                        }
                        if folder_button(ui, self.draft.output.as_deref(), l) {
                            self.queue_dialog(DialogAction::DraftOutput);
                        }
                        if !self.editing_quick
                            && self.draft.output.is_some()
                            && ui
                                .button(l.t("Standardordner verwenden", "Use default folder"))
                                .clicked()
                        {
                            self.draft.output = None;
                        }
                    }
                    ui.label(l.t(
                        "Dateinamenszusatz (optional, z. B. -cover)",
                        "Filename suffix (optional, e.g. -cover)",
                    ));
                    ui.text_edit_singleline(&mut self.draft.suffix);
                });
            if !self.profile_error.is_empty() {
                ui.label(RichText::new(&self.profile_error).color(theme::ERROR));
            }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if ui.add(theme::primary(l.t("Speichern", "Save"))).clicked() {
                    save = true;
                }
                if self.temporary.is_none()
                    && !self.files.is_empty()
                    && (self.editing_quick || self.edit_preset.is_some())
                    && ui
                        .button(l.t("Speichern & im Auftrag übernehmen", "Save & apply to job"))
                        .clicked()
                {
                    save = true;
                    apply_saved = true;
                }
                if ui.button(l.t("Abbrechen", "Cancel")).clicked() {
                    close = true;
                }
                if self.temporary.is_none()
                    && !self.editing_quick
                    && self.edit_preset.is_some()
                    && ui.button(l.t("Profil löschen", "Delete profile")).clicked()
                {
                    delete = true;
                }
            });
        });
        if response.should_close() && !self.dialog_pending() {
            close = true;
        }
        if self.dialog_pending() {
            return;
        }
        if save {
            self.draft.name = self.draft.name.trim().to_owned();
            let validation = preferences::validate_profile(&self.draft);
            if let Err(e) = validation {
                self.profile_error = e.to_string();
            } else if let Some(edit) = self.temporary.clone() {
                let result = match edit {
                    TemporaryEdit::Profile(id) => self.job.override_profile(id, self.draft.clone()),
                    TemporaryEdit::Output(key) => {
                        self.job.override_output(&key, self.draft.clone())
                    }
                };
                match result {
                    Ok(()) => {
                        self.findings.clear();
                        self.queue_preview();
                        close = true;
                    }
                    Err(e) => self.profile_error = e.to_string(),
                }
            } else if !self.editing_quick
                && self.prefs.profiles.iter().enumerate().any(|(i, p)| {
                    Some(i) != self.edit_preset && p.name.eq_ignore_ascii_case(&self.draft.name)
                })
            {
                self.profile_error = l
                    .t(
                        "Profilname bereits vorhanden.",
                        "Profile name already exists.",
                    )
                    .into();
            } else {
                let mut changed_key = None;
                if self.editing_quick {
                    self.settings = self.draft.settings.clone();
                    self.prefs.quick_suffix = self.draft.suffix.clone();
                    self.selected_preset = None;
                    self.manage_profile = None;
                    changed_key = Some(None);
                } else if let Some(i) = self.edit_preset {
                    self.prefs.profiles[i] = self.draft.clone();
                    self.manage_profile = Some(i);
                    changed_key = Some(Some(i));
                } else {
                    let i = self.prefs.profiles.len();
                    match self.job.add_profile(&self.draft) {
                        Ok(id) => {
                            self.profile_ids.insert(Some(i), id);
                            self.prefs.profiles.push(self.draft.clone());
                            self.manage_profile = Some(i);
                        }
                        Err(e) => {
                            self.profile_error = e.to_string();
                            return;
                        }
                    }
                }
                if self.files.is_empty() || apply_saved {
                    if let Some(key) = changed_key {
                        if let Some(id) = self.profile_ids.get(&key).copied() {
                            let saved = self.saved_profile(key);
                            if let Err(e) = self.job.override_profile(id, saved) {
                                self.profile_error = e.to_string();
                                return;
                            }
                        }
                    }
                }
                self.sync_preview_selection();
                self.save_preferences();
                self.queue_preview();
                close = true;
                if apply_saved {
                    self.set_status(
                        l.t(
                            "Vorlage gespeichert und im Auftrag übernommen.",
                            "Template saved and applied to job.",
                        ),
                        false,
                    );
                } else if !self.files.is_empty() && changed_key.is_some() {
                    self.set_status(
                        l.t(
                            "Vorlage gespeichert – aktueller Auftrag unverändert.",
                            "Template saved – current job unchanged.",
                        ),
                        false,
                    );
                }
            }
        }
        if delete {
            if let Some(i) = self.edit_preset.take() {
                if let Some(id) = self.profile_ids.remove(&Some(i)) {
                    self.job.remove_profile(id);
                }
                self.profile_ids = std::mem::take(&mut self.profile_ids)
                    .into_iter()
                    .map(|(key, id)| (key.map(|k| if k > i { k - 1 } else { k }), id))
                    .collect();
                self.prefs.remove_profile(i);
                self.manage_profile = None;
                self.preview_profile = match self.preview_profile {
                    Some(k) if k == i => None,
                    Some(k) if k > i => Some(k - 1),
                    other => other,
                };
                self.sync_preview_selection();
                self.save_preferences();
                self.queue_preview();
            }
            close = true;
        }
        if close {
            self.preset_dialog = false;
            self.temporary = None;
        }
    }

    fn center(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let l = self.language;
        ui.horizontal(|ui| {
            theme::heading(
                ui,
                l.t(
                    "Bilder und Ausschnitte vorbereiten",
                    "Prepare images and crops",
                ),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        self.selected.is_some() && self.editable(),
                        egui::Button::new(if self.preview.is_some() {
                            l.t("Vorschau aktualisieren", "Refresh preview")
                        } else {
                            l.t("Vorschau erstellen", "Generate preview")
                        }),
                    )
                    .clicked()
                {
                    self.preview_requested = true;
                    self.preview_due = None;
                    self.start_preview(ctx);
                }
            });
        });
        if let Some(path) = self.selected.and_then(|i| self.files.get(i)) {
            ui.label(
                RichText::new(format!(
                    "{} / {}  ·  {}",
                    self.selected.unwrap_or(0) + 1,
                    self.files.len(),
                    filename(path)
                ))
                .small()
                .color(theme::MUTED),
            )
            .on_hover_text(display_path(path));
        }
        let keys = self.prefs.export_keys();
        let has_output = !keys.is_empty();
        let mut choice = self.preview_profile;
        ui.horizontal_wrapped(|ui| {
            ui.label(l.t("Ausgabeprofil", "Output profile"));
            ui.add_enabled_ui(self.editable(), |ui| {
                if has_output {
                    egui::ComboBox::from_id_salt("preview-profile")
                        .width(200.0)
                        .selected_text(self.profile_name(choice))
                        .show_ui(ui, |ui| {
                            for key in &keys {
                                ui.selectable_value(&mut choice, *key, self.profile_name(*key));
                            }
                        });
                } else {
                    ui.label(
                        RichText::new(l.t("Keine Ausgabe gewählt", "No output selected"))
                            .small()
                            .color(theme::MUTED),
                    );
                }
            });
        });
        if choice != self.preview_profile {
            self.select_preview(choice);
        }
        // Expose the method in the actual preview, not only in profile settings.
        if has_output {
            if let Some(key) = self.current_key() {
                let mut mode = self.preview_settings().resize;
                let before = mode;
                ui.horizontal_wrapped(|ui| {
                    ui.label(l.t("Anpassung", "Resize"));
                    ui.add_enabled_ui(self.editable(), |ui| {
                        egui::ComboBox::from_id_salt("preview-resize-method")
                            .selected_text(resize_label(l, mode))
                            .show_ui(ui, |ui| {
                                for m in [
                                    Resize::Original,
                                    Resize::Fit,
                                    Resize::Crop,
                                    Resize::Manual,
                                    Resize::Pad,
                                ] {
                                    ui.selectable_value(&mut mode, m, resize_label(l, m));
                                }
                            });
                        if mode != Resize::Manual
                            && ui.button(l.t("Ausschnitt wählen", "Choose crop")).clicked()
                        {
                            mode = Resize::Manual;
                        }
                    });
                    let s = self.preview_settings();
                    if s.resize != Resize::Original {
                        ui.label(
                            RichText::new(format!("{} × {} px", s.width, s.height))
                                .small()
                                .color(theme::MUTED),
                        );
                    }
                    ui.label(
                        RichText::new(upscale_permission(l, s))
                            .small()
                            .color(theme::MUTED),
                    );
                    ui.label(
                        RichText::new(l.t("Nur diese Ausgabe", "This output only"))
                            .small()
                            .color(theme::MUTED),
                    );
                });
                if mode != before {
                    if let Err(e) = self.change_output_resize(&key, mode) {
                        self.set_status(self.preview_error(&e.to_string()), true);
                    }
                }
            }
        }
        let settings = self.preview_settings().clone();
        ui.add_space(4.0);
        let space = ctx.screen_rect().height();
        let height = (space - 475.0).clamp(110.0, 1100.0);
        let format = if settings.format == Format::Png
            || settings.lossless && settings.format == Format::WebP
        {
            settings.format.label().to_owned()
        } else {
            format!("{}, {} %", settings.format.label(), settings.quality)
        };
        let mut zoom = None;
        let manual = has_output && settings.resize == Resize::Manual;
        let selected = self.current_key();
        let mut crop = selected
            .as_ref()
            .and_then(|key| self.job.output(key))
            .map(|p| p.crop())
            .unwrap_or_default();
        let previous = crop;
        let can_edit = self.editable();
        ui.columns(2, |cols| {
            let p = self.preview.as_ref();
            if manual {
                if let Some(p) = p {
                    crop_editor(&mut cols[0], p, &settings, &mut crop, height, l, can_edit);
                } else {
                    image_panel(
                        &mut cols[0],
                        l.t("Original", "Original"),
                        None,
                        height,
                        l.t("Bild auswählen", "Select an image"),
                    );
                }
            } else if image_panel(
                &mut cols[0],
                l.t("Original", "Original"),
                p.map(|p| (&p.original, p.original_size)),
                height,
                if self.selected.is_some() {
                    l.t("Vorschau erstellen", "Generate preview")
                } else {
                    l.t("Bild auswählen", "Select an image")
                },
            ) {
                zoom = Some(false);
            }
            let output = p
                .filter(|_| has_output && !self.crop_dirty)
                .and_then(|p| p.output.as_ref().map(|t| (t, p.output_size)));
            if image_panel(
                &mut cols[1],
                &format!("{} ({format})", l.t("Ausgabe", "Output")),
                output,
                height,
                if !has_output {
                    l.t("Ausgabe auswählen", "Select an output")
                } else if self.selected.is_none() {
                    l.t("Bild auswählen", "Select an image")
                } else if self.busy() && self.progress.1 == 0 {
                    l.t("Vorschau wird erstellt …", "Generating preview …")
                } else if self.preview_requested {
                    l.t("Vorschau wird aktualisiert …", "Updating preview …")
                } else {
                    l.t("Vorschau aktualisieren", "Refresh preview")
                },
            ) {
                zoom = Some(true);
            }
        });
        if manual && crop != previous {
            if let Some(key) = &selected {
                if let Err(e) = self.job.set_crop(key, crop) {
                    self.set_status(e.to_string(), true);
                }
            }
            self.findings.clear();
            self.queue_preview();
        }
        if let Some(key) = selected {
            if has_output {
                let confirmed = self.job.output(&key).is_some_and(|p| p.confirmed());
                ui.horizontal_wrapped(|ui|{
                    if manual{
                        ui.label(RichText::new(if confirmed{l.t("Zuschnitt bestätigt","Crop confirmed")}else{l.t("Zuschnitt offen","Crop pending")})
                            .color(if confirmed{theme::SUCCESS}else{theme::WARNING}));
                        if !confirmed{
                            ui.label(RichText::new(l.t("Ausschnitt unten bestätigen, sobald die Ausgabevorschau bereit ist.","Confirm the crop below when the output preview is ready.")).small().color(theme::MUTED));
                        }
                    }
                    if ui.add_enabled(self.editable(),egui::Button::new(l.t("Weitere Einstellungen","More settings"))).clicked(){
                        self.open_temporary(self.preview_profile,true);
                    }
                });
            }
        }
        let pending = self
            .job
            .active_keys()
            .filter(|key| {
                self.job
                    .output(key)
                    .is_some_and(|p| p.config().settings.resize == Resize::Manual && !p.confirmed())
            })
            .count();
        if pending > 0 {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{pending} {}",
                        l.t("offene Zuschnitte", "pending crops")
                    ))
                    .small()
                    .color(theme::WARNING),
                );
                // The contextual footer is the only forward action in this step.
            });
        }
        if zoom.is_some() {
            self.zoom = zoom;
        }
        ui.add_space(6.0);
        ui.columns(3, |cols| {
            let p = self.preview.as_ref();
            let out = p.filter(|p| has_output && !self.crop_dirty && p.output.is_some());
            metric(
                &mut cols[0],
                l.t("Originaldatei", "Original size"),
                p.map(|p| size(p.input_bytes)),
                p.map(|p| format!("{} × {} px", p.original_size.0, p.original_size.1)),
                theme::TEXT,
                "file",
            );
            metric(
                &mut cols[1],
                l.t("Ausgabedatei", "Output size"),
                out.map(|p| size(p.output_bytes)),
                out.map(|p| format!("{} × {} px", p.output_size.0, p.output_size.1)),
                theme::TEXT,
                "file",
            );
            let saving = out
                .filter(|p| p.input_bytes > 0)
                .map(|p| 100.0 - p.output_bytes as f64 / p.input_bytes as f64 * 100.0);
            metric(
                &mut cols[2],
                l.t("Ersparnis", "Savings"),
                saving.map(|x| format!("{x:.1} %")),
                out.map(|p| {
                    if p.input_bytes >= p.output_bytes {
                        size(p.input_bytes - p.output_bytes)
                    } else {
                        format!("+{}", size(p.output_bytes - p.input_bytes))
                    }
                }),
                match saving {
                    Some(x) if x < 0.0 => theme::WARNING,
                    Some(_) => theme::SUCCESS,
                    None => theme::MUTED,
                },
                "chart",
            );
        });
    }

    fn footer(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let l = self.language;
        let busy = self.busy();
        let modal =
            self.confirm_move || self.preset_dialog || self.confirm_reset || self.system_settings;
        let (ready, total) = if self.report.is_none()
            && !self.executing
            && matches!(
                self.workspace,
                Workspace::Export | Workspace::Preview | Workspace::Check
            ) {
            self.prepared_count()
        } else {
            (0, 0)
        };
        let status = if self.status.is_empty() {
            l.t("Lokale Verarbeitung", "Local processing").to_owned()
        } else {
            self.status.clone()
        };
        let (action, allowed) = if self.report.is_some() || self.worker_failed {
            (l.t("Neuer Auftrag", "New job"), true)
        } else if self.management_return.is_some() {
            (l.t("Zurück zum Auftrag", "Return to job"), true)
        } else {
            match self.workspace {
                Workspace::Images => (
                    l.t("Weiter zu Ausgaben", "Next: outputs"),
                    !self.files.is_empty(),
                ),
                Workspace::Export => (
                    if self.next_unconfirmed_crop().is_some() {
                        l.t("Weiter zum Zuschnitt", "Next: crop")
                    } else {
                        l.t("Weiter zur Prüfung", "Next: review")
                    },
                    !self.files.is_empty() && self.active_count() > 0,
                ),
                Workspace::Preview => {
                    if self.current_pending_crop().is_some() {
                        (
                            l.t("Ausschnitt bestätigen", "Confirm crop"),
                            self.can_confirm_current_crop(),
                        )
                    } else {
                        (
                            if self.next_unconfirmed_crop().is_some() {
                                l.t("Nächster Zuschnitt", "Next crop")
                            } else {
                                l.t("Weiter zur Prüfung", "Next: review")
                            },
                            !self.files.is_empty() && self.active_count() > 0,
                        )
                    }
                }
                Workspace::Check => {
                    if self.checked.is_some() {
                        (l.t("Konvertieren", "Convert"), true)
                    } else {
                        (
                            l.t("Auftrag prüfen", "Check job"),
                            total > 0 && self.thumb_receiver.is_none(),
                        )
                    }
                }
                _ => (l.t("Weiter", "Next"), false),
            }
        };
        ui.horizontal(|ui| {
            let (mark, _) = ui.allocate_exact_size(egui::vec2(10.0, 16.0), egui::Sense::hover());
            ui.painter().line_segment(
                [mark.left_bottom(), mark.right_top()],
                egui::Stroke::new(3.0_f32, theme::CYAN),
            );
            ui.label(
                RichText::new("by RendoXar")
                    .font(theme::bold(12.0))
                    .color(theme::TEXT),
            );
            let label = if self.updater.available() {
                l.t("Update verfügbar", "Update available")
            } else {
                l.t("Einstellungen", "Settings")
            };
            if ui
                .add_enabled(
                    !busy && !modal && !self.locked(),
                    egui::Button::new(label).frame(false),
                )
                .clicked()
            {
                self.zoom = None;
                self.system_settings = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.executing {
                    if ui.button(l.t("Abbrechen", "Cancel")).clicked() {
                        self.cancel.store(true, Ordering::Relaxed);
                    }
                } else if ui
                    .add_enabled(allowed && !busy && !modal, theme::primary(action))
                    .clicked()
                {
                    self.workflow_next(ctx);
                }
                if self.management_return.is_none()
                    && !matches!(self.workspace, Workspace::Images | Workspace::Results)
                    && ui
                        .add_enabled(
                            !busy && !modal,
                            egui::Button::new(l.t("Zurück", "Back")).frame(false),
                        )
                        .clicked()
                {
                    self.workflow_back();
                }
                if total > 0
                    && self.report.is_none()
                    && !self.executing
                    && matches!(
                        self.workspace,
                        Workspace::Export | Workspace::Preview | Workspace::Check
                    )
                {
                    ui.label(
                        RichText::new(format!("{ready}/{total} {}", l.t("bereit", "ready"))).color(
                            if ready == total && !self.findings.iter().any(|f| f.blocking) {
                                theme::SUCCESS
                            } else {
                                theme::MUTED
                            },
                        ),
                    )
                    .on_hover_text(l.t("Vorbereitete Ausgaben", "Prepared outputs"));
                }
                if busy {
                    ui.spinner();
                }
            });
        });
        if self.executing && self.progress.1 > 0 {
            ui.add(
                egui::ProgressBar::new(self.progress.0 as f32 / self.progress.1 as f32)
                    .text(format!("{} / {}", self.progress.0, self.progress.1)),
            );
        } else if self.workspace != Workspace::Results {
            ui.add(
                egui::Label::new(RichText::new(&status).small().color(if self.status_error {
                    theme::ERROR
                } else {
                    theme::MUTED
                }))
                .truncate(),
            )
            .on_hover_text(&status);
        }
    }
}

fn folder_button(ui: &mut egui::Ui, path: Option<&Path>, l: Language) -> bool {
    let name = path
        .map(|p| {
            p.file_name()
                .unwrap_or(p.as_os_str())
                .to_string_lossy()
                .into_owned()
        })
        .unwrap_or_else(|| l.t("Ordner wählen …", "Choose folder …").into());
    let full = path.map(display_path).unwrap_or_else(|| name.clone());
    let clicked = ui
        .add_sized(
            [ui.available_width(), 32.0],
            egui::Button::new(format!("{name}  …")).truncate(),
        )
        .on_hover_text(full)
        .clicked();
    if path.is_some_and(|p| !p.is_dir()) {
        ui.label(
            RichText::new(l.t("Ordner nicht verfügbar", "Folder unavailable"))
                .small()
                .color(theme::WARNING),
        );
    }
    clicked
}

fn image_count(l: Language, n: usize) -> String {
    format!(
        "{n} {}",
        if n == 1 {
            l.t("Bild", "image")
        } else {
            l.t("Bilder", "images")
        }
    )
}

fn upscale_permission(l: Language, s: &Settings) -> &'static str {
    if s.resize == Resize::Original {
        l.t("Keine Größenanpassung", "No resizing")
    } else if s.upscale {
        l.t("Hochskalierung erlaubt", "Upscaling allowed")
    } else {
        l.t("Hochskalierung aus", "Upscaling off")
    }
}

fn geometry_upscaled(g: processing::Geometry, source: (u32, u32)) -> bool {
    let pixels = g.crop.map(|(_, _, w, h)| (w, h)).unwrap_or(source);
    g.fitted.0 > pixels.0 || g.fitted.1 > pixels.1
}

fn settings_summary(l: Language, s: &Settings) -> String {
    let dims = if s.resize == Resize::Original {
        l.t("Originalgröße", "Original size").into()
    } else if s.resize == Resize::Fit {
        format!("{} {} × {}", l.t("max.", "max."), s.width, s.height)
    } else {
        format!("{} × {}", s.width, s.height)
    };
    let quality = if s.format == Format::Png || (s.format == Format::WebP && s.lossless) {
        l.t("verlustfrei", "lossless").into()
    } else {
        format!("{} %", s.quality)
    };
    format!("{dims} · {} · {quality}", s.format.label())
}

fn resize_label(l: Language, mode: Resize) -> &'static str {
    match mode {
        Resize::Original => l.t("Originalgröße", "Original size"),
        Resize::Fit => l.t("Proportional einpassen", "Fit proportionally"),
        Resize::Crop => l.t("Zentriert zuschneiden", "Centered crop"),
        Resize::Manual => l.t("Manuell zuschneiden", "Manual crop"),
        Resize::Pad => l.t("Mit Hintergrund auffüllen", "Pad with background"),
    }
}

fn dashed_border(p: &egui::Painter, r: egui::Rect, color: egui::Color32) {
    let stroke = egui::Stroke::new(1.0_f32, color);
    for (a, b) in [
        (r.left_top(), r.right_top()),
        (r.right_top(), r.right_bottom()),
        (r.right_bottom(), r.left_bottom()),
        (r.left_bottom(), r.left_top()),
    ] {
        let delta = b - a;
        let len = delta.length();
        let mut x = 3.0;
        while x < len - 3.0 {
            p.line_segment(
                [
                    a + delta * (x / len),
                    a + delta * ((x + 5.0).min(len - 3.0) / len),
                ],
                stroke,
            );
            x += 9.0;
        }
    }
}

fn image_panel(
    ui: &mut egui::Ui,
    title: &str,
    data: Option<(&TextureHandle, (u32, u32))>,
    height: f32,
    placeholder: &str,
) -> bool {
    ui.label(RichText::new(title).strong().color(theme::TITLE));
    let width = ui.available_width();
    let (r, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let p = ui.painter();
    p.rect(
        r,
        8,
        theme::FIELD,
        egui::Stroke::new(1.0_f32, theme::BORDER),
        egui::StrokeKind::Inside,
    );
    let mut zoom = false;
    if let Some((texture, (w, h))) = data {
        let s = texture.size_vec2();
        let scale = ((r.width() - 12.0) / s.x)
            .min((r.height() - 12.0) / s.y)
            .max(0.01);
        let dst = egui::Rect::from_center_size(r.center(), s * scale);
        p.image(
            texture.id(),
            dst,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        let z = egui::Rect::from_min_size(r.max - egui::vec2(37.0, 37.0), egui::vec2(29.0, 29.0));
        let hit = ui.interact(z, ui.id().with("zoom-preview"), egui::Sense::click());
        ui.painter().rect(
            z,
            5,
            theme::FIELD,
            egui::Stroke::new(
                1.0_f32,
                if hit.hovered() {
                    theme::CYAN
                } else {
                    theme::BORDER
                },
            ),
            egui::StrokeKind::Inside,
        );
        theme::symbol(ui.painter(), z.shrink(6.0), "zoom", theme::TEXT);
        zoom = hit.clicked();
        ui.label(
            RichText::new(format!("{w} × {h} px"))
                .small()
                .color(theme::MUTED),
        );
    } else {
        p.text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            placeholder,
            egui::FontId::proportional(13.0),
            theme::MUTED,
        );
        ui.label(RichText::new("—").small().color(theme::MUTED));
    }
    zoom
}

/// The overlay uses the exact same integer crop bounds as the encoder.
fn crop_editor(
    ui: &mut egui::Ui,
    preview: &Preview,
    settings: &Settings,
    crop: &mut CropSelection,
    height: f32,
    l: Language,
    enabled: bool,
) {
    use egui::{pos2, vec2, Color32, Rect, Sense, Stroke, StrokeKind};
    let texture = &preview.original;
    let source = preview.original_size;
    ui.label(RichText::new(l.t("Original · Bildausschnitt", "Original · Crop")).strong());
    let width = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let p = ui.painter();
    p.rect(
        r,
        8,
        theme::FIELD,
        Stroke::new(1.0_f32, theme::BORDER),
        StrokeKind::Inside,
    );
    let s = texture.size_vec2();
    let scale = ((r.width() - 12.0) / s.x)
        .min((r.height() - 12.0) / s.y)
        .max(0.01);
    let image = Rect::from_center_size(r.center(), s * scale);
    p.image(
        texture.id(),
        image,
        Rect::from_min_max(egui::Pos2::ZERO, pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    let bounds = |crop: CropSelection| {
        processing::crop_bounds(source.0, source.1, settings, crop)
            .ok()
            .map(|(x, y, w, h)| {
                let at = |x: u32, y: u32| {
                    pos2(
                        image.left() + image.width() * x as f32 / source.0 as f32,
                        image.top() + image.height() * y as f32 / source.1 as f32,
                    )
                };
                Rect::from_min_max(at(x, y), at(x + w, y + h))
            })
    };
    if let Some(selection) = bounds(*crop) {
        let move_hit = ui
            .interact(selection, ui.id().with("crop-move"), Sense::drag())
            .on_hover_cursor(egui::CursorIcon::Grab);
        let delta = ui.input(|i| i.pointer.delta());
        let mut resizing = false;
        let minimum = 0.01_f32;
        for (index, corner, sx, sy, cursor) in [
            (
                0,
                selection.left_top(),
                -1.0_f32,
                -1.0_f32,
                egui::CursorIcon::ResizeNwSe,
            ),
            (
                1,
                selection.right_bottom(),
                1.0,
                1.0,
                egui::CursorIcon::ResizeNwSe,
            ),
            (
                2,
                selection.right_top(),
                1.0,
                -1.0,
                egui::CursorIcon::ResizeNeSw,
            ),
            (
                3,
                selection.left_bottom(),
                -1.0,
                1.0,
                egui::CursorIcon::ResizeNeSw,
            ),
        ] {
            let handle = Rect::from_center_size(corner, vec2(16.0, 16.0));
            let hit = ui
                .interact(handle, ui.id().with(("crop-corner", index)), Sense::drag())
                .on_hover_cursor(cursor);
            if enabled && hit.dragged() {
                resizing = true;
                let normalized = delta.x * sx / selection.width().max(1.0)
                    + delta.y * sy / selection.height().max(1.0);
                crop.x = ((selection.center().x - image.left()) / image.width()).clamp(0.0, 1.0);
                crop.y = ((selection.center().y - image.top()) / image.height()).clamp(0.0, 1.0);
                crop.scale =
                    (crop.scale.clamp(minimum, 1.0) * (1.0 + normalized)).clamp(minimum, 1.0);
            }
        }
        if enabled && !resizing && move_hit.dragged() {
            crop.x =
                ((selection.center().x - image.left() + delta.x) / image.width()).clamp(0.0, 1.0);
            crop.y =
                ((selection.center().y - image.top() + delta.y) / image.height()).clamp(0.0, 1.0);
        }
        let selection = bounds(*crop).unwrap_or(selection);
        let p = ui.painter().with_clip_rect(image.intersect(ui.clip_rect()));
        for shade in [
            Rect::from_min_max(image.min, pos2(image.right(), selection.top())),
            Rect::from_min_max(pos2(image.left(), selection.bottom()), image.max),
            Rect::from_min_max(pos2(image.left(), selection.top()), selection.left_bottom()),
            Rect::from_min_max(
                selection.right_top(),
                pos2(image.right(), selection.bottom()),
            ),
        ] {
            p.rect_filled(shade, 0, Color32::from_black_alpha(155));
        }
        p.rect_stroke(
            selection,
            0,
            Stroke::new(2.0_f32, theme::CYAN),
            StrokeKind::Inside,
        );
        for f in [1.0_f32 / 3.0, 2.0 / 3.0] {
            let x = selection.left() + selection.width() * f;
            let y = selection.top() + selection.height() * f;
            let stroke = Stroke::new(1.0_f32, Color32::from_white_alpha(85));
            p.line_segment(
                [pos2(x, selection.top()), pos2(x, selection.bottom())],
                stroke,
            );
            p.line_segment(
                [pos2(selection.left(), y), pos2(selection.right(), y)],
                stroke,
            );
        }
        for corner in [
            selection.left_top(),
            selection.right_bottom(),
            selection.right_top(),
            selection.left_bottom(),
        ] {
            p.rect_filled(
                Rect::from_center_size(corner, vec2(9.0, 9.0)),
                1,
                theme::CYAN,
            );
        }
    }
    ui.add_enabled_ui(enabled, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = (ui.available_width() - 100.0).max(40.0);
            ui.spacing_mut().interact_size.y = 18.0;
            let minimum = 0.01_f32;
            let mut size = crop.scale.clamp(minimum, 1.0);
            if ui
                .add_enabled(
                    minimum < 1.0,
                    egui::Slider::new(&mut size, minimum..=1.0)
                        .show_value(false)
                        .trailing_fill(true),
                )
                .on_hover_text(l.t("Ausschnitt vergrößern oder verkleinern", "Resize crop area"))
                .changed()
            {
                crop.scale = size;
            }
            if ui.button(l.t("Zurücksetzen", "Reset")).clicked() {
                *crop = CropSelection::default();
            }
        });
    });
    if let Ok((_, _, w, h)) = processing::crop_bounds(source.0, source.1, settings, *crop) {
        let needs = w < settings.width || h < settings.height;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("{w} × {h} px · {}", l.t("Auswahl", "Selection")))
                    .small()
                    .color(theme::MUTED),
            );
            if needs {
                ui.label(
                    RichText::new(if settings.upscale {
                        l.t("Wird hochskaliert", "Will be upscaled")
                    } else {
                        l.t("Zu klein für Zielgröße", "Too small for target size")
                    })
                    .small()
                    .color(if settings.upscale {
                        theme::WARNING
                    } else {
                        theme::ERROR
                    }),
                );
            }
        });
    }
}

fn metric(
    ui: &mut egui::Ui,
    label: &str,
    value: Option<String>,
    detail: Option<String>,
    color: egui::Color32,
    _icon: &str,
) {
    ui.label(RichText::new(label).small().color(theme::MUTED));
    ui.label(
        RichText::new(value.unwrap_or_else(|| "—".into()))
            .font(theme::bold(18.0))
            .color(color),
    );
    if let Some(detail) = detail {
        ui.label(RichText::new(detail).small().color(theme::MUTED));
    }
}

impl eframe::App for ImageXar {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.updating {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.poll(ctx);
        self.updater.poll(ctx, self.prefs.auto_update);
        let closing = ctx.input(|i| i.viewport().close_requested());
        #[cfg(windows)]
        if closing {
            drop(self.dialog.take());
            self.queued_dialog = None;
        } else {
            self.poll_dialog();
        }
        if closing
            && !self.busy()
            && (self.conversion_preferences_changed() || self.preferences_unsaved)
        {
            self.save_preferences();
            if self.preferences_unsaved {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }
        if self.busy() && closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.set_status(
                self.language.t(
                    "Bitte Verarbeitung beenden oder abbrechen, bevor du das Fenster schließt.",
                    "Finish or cancel processing before closing the window.",
                ),
                false,
            );
        }
        self.poll_thumbnail(ctx);
        if self.editable() {
            let dropped = ctx.input(|i| i.raw.dropped_files.clone());
            if !dropped.is_empty() {
                let mut paths = Vec::new();
                for path in dropped.into_iter().filter_map(|f| f.path) {
                    if path.is_dir() {
                        paths.extend(folder_images(
                            &path,
                            self.recursive,
                            MAX_FILES.saturating_sub(paths.len()),
                        ));
                    } else {
                        paths.push(path);
                    }
                }
                self.add_files(paths);
                self.workspace = Workspace::Images;
                self.management_return = None;
                self.zoom = None;
            }
        }
        chrome::show(
            ctx,
            "ImageXar",
            env!("CARGO_PKG_VERSION"),
            self.language == Language::German,
        );
        egui::TopBottomPanel::top("seamless-navigation")
            .show_separator_line(false)
            .frame(theme::seamless(12, 2))
            .show(ctx, |ui| self.navigation(ui));
        egui::TopBottomPanel::bottom("footer")
            .show_separator_line(false)
            .frame(theme::seamless(12, 8))
            .show(ctx, |ui| self.footer(ui, ctx));
        if self.workspace == Workspace::Preview {
            egui::TopBottomPanel::bottom("image-strip")
                .show_separator_line(false)
                .frame(theme::seamless(12, 4))
                .show(ctx, |ui| self.image_strip(ui));
        }
        egui::CentralPanel::default()
            .frame(theme::seamless(16, 8))
            .show(ctx, |ui| match self.workspace {
                Workspace::Images => self.library(ui),
                Workspace::Preview => {
                    egui::ScrollArea::vertical()
                        .id_salt("preview-workspace")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.center(ui, ctx))
                        .inner
                }
                Workspace::Export | Workspace::Profiles | Workspace::Folders => {
                    self.configuration_workspace(ui)
                }
                Workspace::Check => self.check_workspace(ui),
                Workspace::Results => self.results_workspace(ui, ctx),
            });
        if self.preset_dialog && (!self.busy() || self.dialog_pending()) {
            self.preset_window(ctx);
        }
        if self.confirm_move && !self.busy() {
            let l = self.language;
            let mut confirm = false;
            let modal=egui::Modal::new(egui::Id::new("confirm-move")).show(ctx,|ui|{
                ui.set_width((ctx.screen_rect().width()-60.0).min(520.0));theme::heading(ui,l.t("Originale verschieben?","Move originals?"));
                ui.label(l.t("Erst nach allen erfolgreichen, geprüften Ausgaben wird das jeweilige Original verschoben. Bei Fehler oder Abbruch bleibt es erhalten, sofern es noch nicht verschoben wurde.","Only after all outputs for an original succeed and verify is it moved. On failure or cancellation it is retained if not already moved."));
                let mut destinations=std::collections::BTreeSet::new();
                let archive=if self.retry_pending{
                    self.report.as_ref().and_then(|r|{
                        for s in &r.sources{for o in &s.outputs{destinations.insert(o.config.output.clone());}}
                        r.archive_destination.clone()
                    })
                }else{
                    self.checked.as_ref().and_then(|c|{
                        for (_,_,o) in c.outputs(){destinations.insert(o.output.clone());}
                        c.archive().map(Path::to_path_buf)
                    })
                };
                egui::ScrollArea::vertical().max_height(160.0).show(ui,|ui|{
                    for d in destinations{ui.label(format!("{}: {}",l.t("Ausgabe","Output"),display_path(&d)));}
                    if let Some(p)=archive{ui.label(format!("{}: {}",l.t("Originale","Originals"),display_path(&p)));}
                });
                ui.horizontal(|ui|{
                    if ui.add(theme::primary(l.t("Exportieren & verschieben","Export & move"))).clicked(){confirm=true;}
                    if ui.button(l.t("Abbrechen","Cancel")).clicked(){self.confirm_move=false;}
                });
            });
            if modal.should_close() || confirm {
                self.confirm_move = false;
            }
            if confirm {
                if self.retry_pending {
                    self.start_retry(ctx);
                } else {
                    self.start_batch(ctx);
                }
                self.retry_pending = false;
            } else if !self.confirm_move {
                self.checked = None;
                self.retry_pending = false;
            }
        }
        if self.system_settings {
            let l = self.language;
            let en = l == Language::English;
            let mut open = self.system_settings;
            let mut close = false;
            let mut reset = false;
            let mut install = false;
            let old_language = self.language;
            let old_auto = self.prefs.auto_update;
            crate::updater::settings_window(
                ctx,
                &mut open,
                l.t("ImageXar · Programmeinstellungen", "ImageXar · Settings"),
                |ui| {
                    theme::heading(ui, l.t("Programmeinstellungen", "Program settings"));
                    ui.separator();
                    ui.label(
                        RichText::new(l.t("Allgemein", "General"))
                            .strong()
                            .color(theme::CYAN),
                    );
                    egui::ComboBox::from_id_salt("settings-language")
                        .selected_text(if self.language == Language::German {
                            "Deutsch"
                        } else {
                            "English"
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.language, Language::German, "Deutsch");
                            ui.selectable_value(&mut self.language, Language::English, "English");
                        });
                    ui.separator();
                    let can_install = !self.busy()
                        && !self.confirm_move
                        && !self.preset_dialog
                        && !self.confirm_reset;
                    install = self
                        .updater
                        .ui(ui, en, &mut self.prefs.auto_update, can_install);
                    ui.separator();
                    ui.label(
                        RichText::new(l.t("Wartung", "Maintenance"))
                            .strong()
                            .color(theme::CYAN),
                    );
                    reset = ui
                        .add_enabled(
                            can_install,
                            egui::Button::new(
                                l.t("Lokale Einstellungen entfernen", "Remove local settings"),
                            ),
                        )
                        .clicked();
                    ui.separator();
                    ui.label(RichText::new("by RendoXar").small().color(theme::MUTED));
                    close = ui.button(l.t("Schließen", "Close")).clicked();
                },
            );
            self.system_settings = open && !close && !reset;
            if old_language != self.language || old_auto != self.prefs.auto_update {
                self.save_preferences();
            }
            if reset {
                self.confirm_reset = true;
            }
            if install && !self.busy() {
                self.save_preferences();
                if self.preferences_unsaved {
                    self.updater.error("Settings could not be saved");
                } else {
                    match self.updater.install(self.language == Language::English) {
                        Ok(()) => {
                            self.updating = true;
                            self.system_settings = false;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            return;
                        }
                        Err(e) => self.updater.error(e),
                    }
                }
            }
        }
        if self.confirm_reset && !self.busy() {
            let l = self.language;
            let mut reset = false;
            let modal=egui::Modal::new(egui::Id::new("confirm-reset")).show(ctx,|ui|{
                ui.set_width((ctx.screen_rect().width()-60.0).min(500.0));theme::heading(ui,l.t("Lokale Einstellungen entfernen?","Remove local settings?"));
                    ui.label(l.t("Löscht ImageXar-Ausgabeprofile, Ordnerwahl, Sprache und Konvertierungseinstellungen einschließlich der Verschiebeoption. Bilder bleiben erhalten.","Deletes ImageXar output profiles, folder choices, language and conversion settings including the move option. Images are not touched."));
                    ui.horizontal(|ui|{
                        if ui.button(l.t("Einstellungen entfernen","Remove settings")).clicked(){reset=true;}
                        if ui.button(l.t("Abbrechen","Cancel")).clicked(){self.confirm_reset=false;}
                    });
                });
            if reset {
                match Preferences::remove_local() {
                    Ok(()) => {
                        self.prefs = Preferences::default();
                        self.prefs.profiles_migrated = true;
                        self.prefs.initialize_export_mode();
                        self.output = None;
                        self.move_original = false;
                        self.preview_profile = None;
                        self.manage_profile = None;
                        self.workspace = Workspace::Images;
                        self.management_return = None;
                        self.strip_start = 0;
                        self.thumbs.clear();
                        self.discard_thumbnail = self.thumb_receiver.is_some();
                        self.language = Language::German;
                        self.settings = Settings::default();
                        self.recursive = false;
                        self.selected_preset = None;
                        self.rebuild_job();
                        self.preferences_unsaved = false;
                        self.queue_preview();
                        self.set_status("Lokale Einstellungen entfernt.", false);
                    }
                    Err(e) => self.set_status(e.to_string(), true),
                }
                self.confirm_reset = false;
            }
            if modal.should_close() {
                self.confirm_reset = false;
            }
        }
        if self.workspace == Workspace::Preview
            && self.preview_requested
            && self.editable()
            && self.thumb_receiver.is_none()
        {
            if self.selected.is_none() {
                self.preview_requested = false;
                self.preview_due = None;
            } else if !ctx.input(|i| i.pointer.any_down()) {
                let delay = self
                    .preview_due
                    .map(|due| due.saturating_duration_since(Instant::now()))
                    .unwrap_or_default();
                if delay.is_zero() {
                    self.start_preview(ctx);
                } else {
                    ctx.request_repaint_after(delay);
                }
            }
        }
        // Write only after a real preference change, and not during a slider drag.
        if !self.preset_dialog
            && !ctx.input(|i| i.pointer.any_down())
            && self.conversion_preferences_changed()
        {
            self.save_preferences();
        }
        if self.workspace != Workspace::Preview
            || !self.preview_requested
            || self.preview_due.is_some_and(|due| due > Instant::now())
        {
            self.start_thumbnail(ctx);
        }
        if let (Some(output), Some(preview)) = (self.zoom, self.preview.as_ref()) {
            let mut open = true;
            let texture = if output {
                preview.output.as_ref()
            } else {
                Some(&preview.original)
            };
            let title = if output {
                self.language.t("Ausgabevorschau", "Output preview")
            } else {
                self.language.t("Originalvorschau", "Original preview")
            };
            egui::Window::new(title)
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_width((ctx.screen_rect().width() * 0.7).min(1000.0))
                .show(ctx, |ui| {
                    if let Some(texture) = texture {
                        let s = texture.size_vec2();
                        let scale = (ui.available_width() / s.x)
                            .min((ctx.screen_rect().height() * 0.72) / s.y)
                            .min(1.0);
                        ui.image((texture.id(), s * scale.max(0.01)));
                    }
                });
            if !open {
                self.zoom = None;
            }
        }
        chrome::resize_edges(ctx);
        if !closing {
            self.start_dialog(ctx, frame);
        }
        crate::updater::acknowledge_start();
    }
}

#[cfg(test)]
mod seamless_integration_tests {
    use super::*;
    fn configured() -> ImageXar {
        let mut prefs = Preferences {
            quick_disabled: true,
            multi_mode: Some(true),
            profiles_migrated: true,
            ..Default::default()
        };
        for (name, w, h) in [("Card", 640, 360), ("Cover", 800, 1200)] {
            prefs.profiles.push(OutputProfile {
                name: name.into(),
                enabled: true,
                settings: Settings {
                    width: w,
                    height: h,
                    resize: Resize::Manual,
                    ..Default::default()
                },
                ..Default::default()
            });
        }
        let mut app = ImageXar::from_preferences(prefs, String::new());
        app.output = Some(PathBuf::from("output"));
        let path = PathBuf::from("test.png");
        app.files.push(path.clone());
        app.selected = Some(0);
        app.job.set_source(
            path,
            Some(SourceStamp {
                dimensions: (2400, 1800),
                digest: [7; 32],
            }),
        );
        app
    }
    #[test]
    fn loaded_profiles_initialize_independent_working_copies() {
        let mut app = configured();
        let card = app.profile_ids[&Some(0)];
        let cover = app.profile_ids[&Some(1)];
        assert_ne!(card, cover);
        assert_eq!(app.prepared_count(), (0, 2));
        let key = OutputKey {
            source: app.files[0].clone(),
            profile: card,
        };
        let mut temporary = app.job.output(&key).unwrap().config().clone();
        temporary.settings.quality = 37;
        app.job.override_output(&key, temporary).unwrap();
        app.job.confirm_crop(&key).unwrap();
        assert_eq!(app.prepared_count(), (1, 2));
        assert_eq!(app.prefs.profiles[0].settings.quality, 90);
        app.preview_profile = Some(0);
        assert_eq!(app.preview_settings().quality, 37);
        app.select_preview(Some(1));
        assert_eq!(app.preview_settings().quality, 90);
        assert_eq!(app.preview_settings().width, 800);
    }
    #[test]
    fn mode_switch_keeps_manual_crop_and_active_sets() {
        let mut app = configured();
        let card = app.profile_ids[&Some(0)];
        let key = OutputKey {
            source: app.files[0].clone(),
            profile: card,
        };
        app.job.confirm_crop(&key).unwrap();
        app.prefs.multi_mode = Some(false);
        app.prefs.single_profile = Some(1);
        app.sync_preview_selection();
        assert_eq!(app.prepared_count(), (0, 1));
        assert_eq!(app.preview_profile, Some(1));
        app.prefs.multi_mode = Some(true);
        app.sync_preview_selection();
        assert_eq!(app.prepared_count(), (1, 2));
        assert!(app.job.output(&key).unwrap().confirmed());
    }
    #[test]
    fn new_job_discards_session_not_saved_profiles() {
        let mut app = configured();
        let template = app.prefs.profiles[0].clone();
        let mut temporary = template.clone();
        temporary.settings.quality = 30;
        app.job
            .override_profile(app.profile_ids[&Some(0)], temporary)
            .unwrap();
        app.new_job();
        assert!(app.files.is_empty());
        assert_eq!(app.prepared_count(), (0, 0));
        assert_eq!(&app.prefs.profiles[0], &template);
        assert_eq!(app.working_profile(Some(0)), Some(&template));
    }
    #[test]
    fn preview_manual_method_only_changes_selected_output() {
        let mut app = configured();
        let card = app.profile_ids[&Some(0)];
        let cover = app.profile_ids[&Some(1)];
        let key = OutputKey {
            source: app.files[0].clone(),
            profile: card,
        };
        let other = OutputKey {
            source: app.files[0].clone(),
            profile: cover,
        };
        app.job.confirm_crop(&other).unwrap();
        app.change_output_resize(&key, Resize::Crop).unwrap();
        assert_eq!(app.prepared_count(), (2, 2));
        app.change_output_resize(&key, Resize::Manual).unwrap();
        assert_eq!(app.prepared_count(), (1, 2));
        assert_eq!(app.next_unconfirmed_crop(), Some(key.clone()));
        assert!(app.job.output(&other).unwrap().confirmed());
        assert_eq!(app.prefs.profiles[0].settings.resize, Resize::Manual);
        assert_eq!(
            app.job.profile(card).unwrap().settings.resize,
            Resize::Manual
        );
        app.job.confirm_crop(&key).unwrap();
        assert_eq!(app.prepared_count(), (2, 2));
    }
    #[test]
    fn windows_path_display_preserves_drive_and_unc_names() {
        assert_eq!(
            display_path(Path::new(r"\\?\F:\Pictures\cover.webp")),
            r"F:\Pictures\cover.webp"
        );
        assert_eq!(
            display_path(Path::new(r"\\?\UNC\server\share\a.png")),
            r"\\server\share\a.png"
        );
        assert_eq!(
            display_path(Path::new(r"\\?\Volume{abc}\a.png")),
            r"\\?\Volume{abc}\a.png"
        );
    }

    #[test]
    fn incomplete_manual_job_start_routes_to_crop_without_worker() {
        let mut app = configured();
        let card = app.profile_ids[&Some(0)];
        let cover = app.profile_ids[&Some(1)];
        let key = OutputKey {
            source: app.files[0].clone(),
            profile: card,
        };
        let other = OutputKey {
            source: app.files[0].clone(),
            profile: cover,
        };
        app.job.confirm_crop(&other).unwrap();
        app.workspace = Workspace::Export;
        app.request_batch(&egui::Context::default());
        assert_eq!(app.workspace, Workspace::Preview);
        assert_eq!(app.current_key(), Some(key));
        assert!(app.receiver.is_none() && app.checked.is_none() && !app.executing);
        assert_eq!(app.prepared_count(), (1, 2));
    }
    #[test]
    fn explicit_job_profile_manual_preserves_individual_overrides() {
        let mut app = configured();
        let card = app.profile_ids[&Some(0)];
        let key = OutputKey {
            source: app.files[0].clone(),
            profile: card,
        };
        let mut custom = app.job.output(&key).unwrap().config().clone();
        custom.settings.resize = Resize::Fit;
        custom.settings.quality = 37;
        app.job.override_output(&key, custom).unwrap();
        app.make_profile_manual(card).unwrap();
        assert_eq!(
            app.job.output(&key).unwrap().config().settings.resize,
            Resize::Manual
        );
        assert_eq!(app.job.output(&key).unwrap().config().settings.quality, 37);
        assert!(!app.job.output(&key).unwrap().confirmed());
        assert_eq!(app.prefs.profiles[0].settings.quality, 90);
        assert_eq!(app.prepared_count(), (0, 2));
    }

    #[test]
    fn workflow_requires_images_then_outputs_then_each_manual_crop() {
        let mut app = configured();
        let ctx = egui::Context::default();
        assert_eq!(app.workspace, Workspace::Images);
        app.workflow_next(&ctx);
        assert_eq!(app.workspace, Workspace::Export);
        app.workflow_next(&ctx);
        assert_eq!(app.workspace, Workspace::Preview);
        let first = app.current_key().unwrap();
        app.workflow_next(&ctx);
        assert_eq!(app.current_key(), Some(first.clone()));
        app.job.confirm_crop(&first).unwrap();
        app.workflow_next(&ctx);
        let second = app.current_key().unwrap();
        assert_ne!(first, second);
        assert!(app.receiver.is_none() && app.checked.is_none());
        app.job.confirm_crop(&second).unwrap();
        app.workflow_next(&ctx);
        assert_eq!(app.workspace, Workspace::Check);
        assert!(app.receiver.is_none() && app.checked.is_none());
        app.workflow_back();
        assert_eq!(app.workspace, Workspace::Preview);
        assert_eq!(app.prepared_count(), (2, 2));
    }

    #[test]
    fn workflow_skips_crop_for_automatic_outputs_and_management_returns() {
        let mut app = configured();
        let ctx = egui::Context::default();
        for key in app.job.active_keys().cloned().collect::<Vec<_>>() {
            app.change_output_resize(&key, Resize::Crop).unwrap();
        }
        app.workflow_next(&ctx);
        assert_eq!(app.workspace, Workspace::Export);
        app.open_management(Workspace::Profiles);
        assert_eq!(app.workspace, Workspace::Profiles);
        app.open_management(Workspace::Folders);
        app.workflow_next(&ctx);
        assert_eq!(app.workspace, Workspace::Export);
        app.workflow_next(&ctx);
        assert_eq!(app.workspace, Workspace::Check);
        app.workflow_back();
        assert_eq!(app.workspace, Workspace::Export);
        assert!(app.receiver.is_none());
    }

    #[test]
    fn ready_job_cannot_start_preflight_from_earlier_steps() {
        let mut app = configured();
        let ctx = egui::Context::default();
        for key in app.job.active_keys().cloned().collect::<Vec<_>>() {
            app.job.confirm_crop(&key).unwrap();
        }
        for page in [
            Workspace::Images,
            Workspace::Export,
            Workspace::Preview,
            Workspace::Profiles,
            Workspace::Folders,
        ] {
            app.workspace = page;
            app.request_batch(&ctx);
            assert!(app.receiver.is_none());
        }
    }

    #[test]
    fn warning_free_preflight_waits_for_explicit_conversion_and_back_discards_snapshot() {
        let root = std::env::temp_dir().join(format!(
            "imagexar-review-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let src = root.join("source.png");
        let dest = root.join("out");
        fs::create_dir(&dest).unwrap();
        image::DynamicImage::new_rgb8(40, 30).save(&src).unwrap();
        let mut prefs = Preferences::default();
        prefs.settings.resize = Resize::Original;
        prefs.profiles_migrated = true;
        prefs.multi_mode = Some(false);
        prefs.single_profile = None;
        let mut app = ImageXar::from_preferences(prefs, String::new());
        app.files.push(src.clone());
        app.selected = Some(0);
        app.output = Some(dest.clone());
        app.move_original = false;
        app.job
            .set_source(src.clone(), Some(SourceStamp::inspect(&src).unwrap()));
        let report = preflight::check(&app.job, Some(&dest), ArchiveRequest::Disabled);
        assert!(report.checked().is_some());
        let (tx, rx) = mpsc::channel();
        app.receiver = Some(rx);
        tx.send(Event::Checked(report)).ok().unwrap();
        let ctx = egui::Context::default();
        app.poll(&ctx);
        assert_eq!(app.workspace, Workspace::Check);
        assert!(app.checked.is_some());
        assert!(!app.executing && app.receiver.is_none());
        assert!(fs::read_dir(&dest).unwrap().next().is_none());
        app.workflow_back();
        assert!(app.checked.is_none());
        assert_eq!(app.workspace, Workspace::Export);
        assert!(src.exists());
    }

    #[test]
    fn guided_job_exports_two_originals_three_profiles_only_after_review() {
        let root = std::env::temp_dir().join(format!(
            "imagexar-guided-e2e-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let dest = root.join("out");
        fs::create_dir(&dest).unwrap();
        let mut prefs = Preferences {
            quick_disabled: true,
            multi_mode: Some(true),
            profiles_migrated: true,
            ..Default::default()
        };
        for (name, w, h, resize, suffix) in [
            ("Card", 16, 9, Resize::Manual, "-card"),
            ("Cover", 12, 18, Resize::Manual, "-cover"),
            ("News", 32, 24, Resize::Fit, "-news"),
        ] {
            prefs.profiles.push(OutputProfile {
                name: name.into(),
                enabled: true,
                suffix: suffix.into(),
                settings: Settings {
                    width: w,
                    height: h,
                    resize,
                    format: Format::Png,
                    upscale: false,
                    ..Default::default()
                },
                ..Default::default()
            });
        }
        let mut app = ImageXar::from_preferences(prefs, String::new());
        app.output = Some(dest.clone());
        app.move_original = false;
        let mut originals = HashMap::new();
        for (n, w, h) in [(0u32, 80u32, 60u32), (1, 64, 96)] {
            let path = root.join(format!("source{n}.png"));
            let img = image::RgbaImage::from_fn(w, h, |x, y| {
                image::Rgba([
                    (x * 3 + n * 41) as u8,
                    (y * 5 + n * 17) as u8,
                    (x + y) as u8,
                    255,
                ])
            });
            img.save(&path).unwrap();
            originals.insert(path.clone(), fs::read(&path).unwrap());
            app.job
                .set_source(path.clone(), Some(SourceStamp::inspect(&path).unwrap()));
            app.files.push(path);
        }
        app.selected = Some(0);
        let occupied = dest.join("source0-card.png");
        fs::write(&occupied, b"never overwrite").unwrap();
        let ctx = egui::Context::default();
        app.workflow_next(&ctx);
        assert_eq!(app.workspace, Workspace::Export);
        app.workflow_next(&ctx);
        assert_eq!(app.workspace, Workspace::Preview);
        let mut completed = 0;
        while let Some(key) = app.next_unconfirmed_crop() {
            assert_eq!(app.current_key(), Some(key.clone()));
            let crop = CropSelection {
                x: 0.35 + completed as f32 * 0.07,
                y: 0.5,
                scale: 0.8,
            };
            app.job.set_crop(&key, crop).unwrap();
            app.queue_preview();
            // The real UI gate must reject confirmation while the encoded preview is stale.
            app.workflow_next(&ctx);
            assert!(!app.job.output(&key).unwrap().confirmed());
            let p = make_preview(&key.source, &app.preview_settings().clone(), crop).unwrap();
            let (output, dims, bytes) = p.output.unwrap();
            app.preview = Some(Preview {
                original: ctx.load_texture(
                    "e2e-original",
                    p.original,
                    egui::TextureOptions::LINEAR,
                ),
                output: Some(ctx.load_texture("e2e-output", output, egui::TextureOptions::LINEAR)),
                original_size: p.original_size,
                output_size: dims,
                input_bytes: p.input_bytes,
                output_bytes: bytes,
            });
            app.preview_requested = false;
            app.preview_due = None;
            app.crop_dirty = false;
            assert!(app.can_confirm_current_crop());
            app.workflow_next(&ctx);
            assert!(app.job.output(&key).unwrap().confirmed());
            completed += 1;
        }
        assert_eq!(completed, 4);
        assert_eq!(app.prepared_count(), (6, 6));
        assert_eq!(app.workspace, Workspace::Preview);
        app.workflow_next(&ctx);
        assert_eq!(app.workspace, Workspace::Check);
        assert!(app.receiver.is_none() && app.checked.is_none());
        let drain = |app: &mut ImageXar| {
            let deadline = Instant::now() + Duration::from_secs(30);
            while app.receiver.is_some() {
                app.poll(&ctx);
                assert!(Instant::now() < deadline, "worker did not finish");
                thread::sleep(Duration::from_millis(5));
            }
        };
        app.workflow_next(&ctx);
        drain(&mut app);
        assert!(app.checked.is_some() && !app.executing);
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 1);
        assert!(app.findings.iter().any(|f| f.code == Code::NameCollision));
        app.workflow_next(&ctx);
        drain(&mut app);
        assert_eq!(app.workspace, Workspace::Results);
        let report = app.report.as_ref().unwrap();
        assert_eq!(report.progress.successful, 6);
        assert_eq!(report.progress.failed, 0);
        assert_eq!(report.sources.len(), 2);
        for source in &report.sources {
            assert_eq!(fs::read(&source.source).unwrap(), originals[&source.source]);
            let original = image::load_from_memory(&originals[&source.source]).unwrap();
            assert_eq!(source.outputs.len(), 3);
            for output in &source.outputs {
                let OutputState::Succeeded(receipt) = &output.state else {
                    panic!("output not successful")
                };
                let expected = processing::transform_with_crop(
                    &original,
                    &output.config.settings,
                    output.config.crop,
                )
                .unwrap();
                let actual = image::open(&receipt.path).unwrap();
                assert_eq!(actual.to_rgba8(), expected.to_rgba8());
            }
        }
        assert_eq!(fs::read(&occupied).unwrap(), b"never overwrite");
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 7);
    }

    #[test]
    fn guided_workspaces_render_headless_at_compact_standard_and_wide_sizes() {
        for language in [Language::German, Language::English] {
            let mut app = configured();
            app.language = language;
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            for (w, h) in [(760.0, 560.0), (1120.0, 760.0), (1920.0, 1080.0)] {
                for workspace in [
                    Workspace::Images,
                    Workspace::Export,
                    Workspace::Preview,
                    Workspace::Check,
                    Workspace::Profiles,
                    Workspace::Folders,
                    Workspace::Results,
                ] {
                    app.workspace = workspace;
                    app.management_return =
                        if matches!(workspace, Workspace::Profiles | Workspace::Folders) {
                            Some(Workspace::Export)
                        } else {
                            None
                        };
                    let frame = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(w, h),
                            )),
                            ..Default::default()
                        },
                        |ctx| {
                            egui::TopBottomPanel::top("test-nav")
                                .show(ctx, |ui| app.navigation(ui));
                            egui::TopBottomPanel::bottom("test-footer")
                                .show(ctx, |ui| app.footer(ui, ctx));
                            if workspace == Workspace::Preview {
                                egui::TopBottomPanel::bottom("test-strip")
                                    .show(ctx, |ui| app.image_strip(ui));
                            }
                            egui::CentralPanel::default().show(ctx, |ui| {
                                egui::ScrollArea::vertical().show(ui, |ui| match workspace {
                                    Workspace::Images => app.library(ui),
                                    Workspace::Export
                                    | Workspace::Profiles
                                    | Workspace::Folders => app.configuration_workspace(ui),
                                    Workspace::Preview => app.center(ui, ctx),
                                    Workspace::Check => app.check_workspace(ui),
                                    Workspace::Results => app.results_workspace(ui, ctx),
                                });
                            });
                        },
                    );
                    assert!(!frame.shapes.is_empty());
                    assert!(!ctx
                        .tessellate(frame.shapes, frame.pixels_per_point)
                        .is_empty());
                }
            }
        }
    }

    #[test]
    fn actual_upscaling_uses_crop_or_fitted_pixels_not_canvas() {
        let s = Settings {
            width: 960,
            height: 499,
            resize: Resize::Manual,
            upscale: true,
            ..Default::default()
        };
        let g = processing::plan_geometry(832, 1248, &s, CropSelection::default()).unwrap();
        assert!(geometry_upscaled(g, (832, 1248)));
        let fit = Settings {
            resize: Resize::Fit,
            upscale: false,
            ..s.clone()
        };
        let g = processing::plan_geometry(832, 1248, &fit, CropSelection::default()).unwrap();
        assert_eq!(g.output, (333, 499));
        assert!(!geometry_upscaled(g, (832, 1248)));
        let pad = Settings {
            width: 960,
            height: 1200,
            resize: Resize::Pad,
            upscale: false,
            ..s
        };
        let g = processing::plan_geometry(100, 100, &pad, CropSelection::default()).unwrap();
        assert_eq!(g.output, (960, 1200));
        assert!(!geometry_upscaled(g, (100, 100)));
        assert_eq!(image_count(Language::German, 1), "1 Bild");
    }
}
