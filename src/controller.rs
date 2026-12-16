//! SEAMLESS controller. The existing Job, preflight and execution modules
//! remain authoritative; durable preferences use the established ImageXar path.
mod workflow;
mod updates;
use crate::{FileRow, MainWindow, ProfileRow};
use image::DynamicImage;
use imagexar::{
    job::{Job, OutputKey, ProfileId, SourceStamp},
    preferences::{OutputProfile, Preferences},
    preflight::CheckedJob,
    execution::ExecutionReport,
    processing::{self, CropSelection, Resize, Settings},
};
use slint::{ComponentHandle, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{mpsc, Arc, atomic::{AtomicBool, Ordering}},
};

use slint::winit_030::{winit, EventResult, WinitWindowAccessor};

const MAX_FILES: usize = 1000;
const IMAGES: i32 = 0;
const OUTPUTS: i32 = 1;
const PREVIEW: i32 = 2;
const PROFILES: i32 = 3;
const REVIEW: i32 = 5;
const RESULTS: i32 = 6;

fn t(english: bool, de: &'static str, en: &'static str) -> &'static str {
    if english { en } else { de }
}

#[derive(Clone, Copy)]
enum PickKind {
    Images,
    Folder,
    Output,
    Archive,
    DraftOutput,
}

#[cfg(windows)]
struct PendingDialog {
    request: crate::native_dialog::Request,
    receiver: mpsc::Receiver<crate::native_dialog::Selection>,
    kind: PickKind,
}

struct Raster {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}
impl Raster {
    fn new(image: &DynamicImage) -> Self {
        Self::bounded(image, 1100, 760)
    }

    fn bounded(image: &DynamicImage, width: u32, height: u32) -> Self {
        let image = image.thumbnail(width, height).into_rgba8();
        let (width, height) = image.dimensions();
        Self {
            width,
            height,
            pixels: image.into_raw(),
        }
    }

    fn into_slint(self) -> slint::Image {
        slint::Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
            &self.pixels,
            self.width,
            self.height,
        ))
    }
}

struct Preview {
    original: Raster,
    output: Result<Raster, String>,
    stamp: SourceStamp,
    detail: String,
}

fn preview(path: &Path, settings: &Settings, crop: CropSelection, expected: Option<SourceStamp>) -> processing::Result<Preview> {
    let (source, input_bytes, digest) = processing::load_identified(path)?;
    let dimensions = (source.width(), source.height());
    let stamp = SourceStamp { dimensions, digest };
    // A changed source invalidates the old crop. Encode the reset selection,
    // so the displayed preview and Job's new identity cannot disagree.
    let crop = if Some(stamp) == expected { crop } else { CropSelection::default() };
    let original = Raster::new(&source);
    let encoded = processing::encode_transformed(&source, settings, crop);
    drop(source);
    let mut detail = format!(
        "{} × {} px · {:.2} MiB",
        dimensions.0, dimensions.1, input_bytes as f64 / 1048576.0,
    );
    let output = encoded.map_err(|e| e.to_string()).and_then(|(bytes, size)| {
        let decoded = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
        detail.push_str(&format!(
            "   →   {} × {} px · {:.2} MiB",
            size.0, size.1, bytes.len() as f64 / 1048576.0,
        ));
        Ok(Raster::new(&decoded))
    });
    Ok(Preview {
        original,
        output,
        stamp: SourceStamp { dimensions, digest },
        detail,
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

fn display_name(path: &Path) -> SharedString {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .as_ref()
        .into()
}

// Presentation only: keep canonical paths unchanged in the job and filesystem.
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

fn summary(s: &Settings, english: bool) -> String {
    let mode = match s.resize {
        Resize::Original => t(english, "Originalgröße", "Original size"),
        Resize::Fit => t(english, "Einpassen", "Fit"),
        Resize::Crop => t(english, "Zuschneiden", "Crop"),
        Resize::Manual => t(english, "Manuell", "Manual"),
        Resize::Pad => t(english, "Auffüllen", "Pad"),
    };
    let dimensions = if s.resize == Resize::Original {
        String::new()
    } else {
        format!(" · {} × {}", s.width, s.height)
    };
    format!("{} · {mode}{dimensions}", s.format.label())
}

type PreviewResponse = (PathBuf, Result<Preview, String>);

pub struct Controller {
    ui: slint::Weak<MainWindow>,
    files: Vec<PathBuf>,
    job: Job,
    prefs: Preferences,
    profile_ids: Vec<ProfileId>,
    preview_profile: usize,
    return_page: i32,
    preview_receiver: Option<mpsc::Receiver<PreviewResponse>>,
    thumbnails: HashMap<PathBuf, workflow::Thumbnail>,
    import_queue: Vec<(PathBuf, bool)>,
    import_receiver: Option<mpsc::Receiver<Vec<workflow::Imported>>>,
    check_receiver: Option<mpsc::Receiver<imagexar::preflight::Report>>,
    execution_receiver: Option<mpsc::Receiver<Result<ExecutionReport, String>>>,
    checked: Option<CheckedJob>,
    report: Option<ExecutionReport>,
    cancel: Arc<AtomicBool>,
    draft: Option<workflow::Draft>,
    prefs_writable: bool,
    archive_requested: bool,
    retry_consent: bool,
    updates: updates::Updates,
    #[cfg(windows)]
    pending: Option<PendingDialog>,
}

impl Controller {
    pub fn attach(ui: &MainWindow) -> Rc<RefCell<Self>> {
        let (mut prefs, error) = match Preferences::load() {
            Ok(prefs) => (prefs, None),
            Err(error) => (Preferences::default(), Some(error.to_string())),
        };
        prefs.initialize_export_mode();
        let archive_requested = prefs.move_original;
        let prefs_writable = error.is_none();
        let mut job = Job::default();
        let quick = OutputProfile {
            name: "Quick output".into(),
            settings: prefs.settings.clone(),
            output: None,
            suffix: prefs.quick_suffix.clone(),
            subfolder: false,
            enabled: !prefs.quick_disabled,
        };
        let mut profile_ids = Vec::new();
        for profile in std::iter::once(&quick).chain(prefs.profiles.iter()) {
            match job.add_profile(profile) {
                Ok(id) => profile_ids.push(id),
                Err(error) => {
                    // The preferences parser validates templates. If a template
                    // cannot be installed, do not misalign the indices.
                    ui.set_status(error.to_string().into());
                    profile_ids.clear();
                    job = Job::default();
                    break;
                }
            }
        }
        ui.set_english(prefs.english);
        ui.set_recursive(prefs.recursive);
        let controller = Rc::new(RefCell::new(Self {
            ui: ui.as_weak(),
            files: Vec::new(),
            job,
            prefs,
            profile_ids,
            preview_profile: 0,
            return_page: IMAGES,
            preview_receiver: None,
            thumbnails: HashMap::new(),
            import_queue: Vec::new(),
            import_receiver: None,
            check_receiver: None,
            execution_receiver: None,
            checked: None,
            report: None,
            cancel: Arc::new(AtomicBool::new(false)),
            draft: None,
            prefs_writable,
            archive_requested,
            retry_consent: false,
            updates: updates::Updates::default(),
            #[cfg(windows)]
            pending: None,
        }));
        let state = controller.clone();
        ui.on_pick(move |kind| {
            let kind = match kind {
                0 => PickKind::Images,
                1 => PickKind::Folder,
                2 => PickKind::Output,
                3 => PickKind::Archive,
                4 => PickKind::DraftOutput,
                _ => return,
            };
            state.borrow_mut().pick(kind);
        });
        let state = controller.clone();
        ui.on_select_image(move |index| {
            if let Ok(index) = usize::try_from(index) {
                state.borrow_mut().select(index);
            }
        });
        let state = controller.clone();
        ui.on_clear(move || state.borrow_mut().clear());
        let state = controller.clone();
        ui.on_remove(move || state.borrow_mut().remove());
        let state = controller.clone();
        ui.on_recursive_changed(move |value| {
            let mut state = state.borrow_mut();
            state.prefs.recursive = value;
            if let Some(ui) = state.ui.upgrade() {
                ui.set_recursive(value);
            }
            state.save_preferences();
        });
        let state = controller.clone();
        ui.on_language_changed(move |english| {
            let mut state = state.borrow_mut();
            state.prefs.english = english;
            if let Some(ui) = state.ui.upgrade() {
                ui.set_english(english);
                state.render_profiles(&ui);
                state.render_locations(&ui);
                state.render_updates();
                state.status("");
            }
            state.save_preferences();
        });
        let state = controller.clone();
        ui.on_output_mode(move |multi| state.borrow_mut().set_mode(multi));
        let state = controller.clone();
        ui.on_toggle_profile(move |index| {
            if let Ok(index) = usize::try_from(index) {
                state.borrow_mut().toggle_profile(index);
            }
        });
        let state = controller.clone();
        ui.on_preview_profile(move |index| {
            if let Ok(index) = usize::try_from(index) {
                state.borrow_mut().select_preview_profile(index);
            }
        });
        let state = controller.clone();
        ui.on_refresh_preview(move || state.borrow_mut().start_preview());
        let state = controller.clone();
        ui.on_preview_finished(move || state.borrow_mut().finish_preview());
        let state = controller.clone();
        ui.on_navigate(move |page| state.borrow_mut().navigate(page));
        workflow::attach(ui, &controller);
        updates::attach(ui, &controller);
        #[cfg(windows)]
        {
            let state = controller.clone();
            ui.on_dialog_finished(move || state.borrow_mut().dialog_finished());
        }
        // Preserve the OS's PathBuf (including non-UTF8 paths) rather than
        // converting dropped files into strings and reparsing them.
        let state = Rc::downgrade(&controller);
        let ready_ui = ui.as_weak();
        let mut first_redraw = true;
        ui.window().on_winit_window_event(move |_, event| {
            if first_redraw && matches!(event, winit::event::WindowEvent::RedrawRequested) {
                first_redraw = false;
                let _ = ready_ui.upgrade_in_event_loop(|ui| ui.invoke_ui_ready());
            }
            if let Some(state) = state.upgrade() {
                match event {
                    winit::event::WindowEvent::DroppedFile(path) => {
                        let mut state = state.borrow_mut();
                        if state.ui.upgrade().is_some_and(|ui| {
                            ui.get_page() == IMAGES && (!ui.get_busy() || state.import_receiver.is_some())
                                && !ui.get_settings_open() && !ui.get_edit_open()
                        }) {
                            state.import(vec![path.clone()], path.is_dir());
                        }
                    }
                    winit::event::WindowEvent::HoveredFile(_) => {
                        if let Some(ui) = state.borrow().ui.upgrade() {
                            ui.set_drop_hovered(true);
                        }
                    }
                    winit::event::WindowEvent::HoveredFileCancelled => {
                        if let Some(ui) = state.borrow().ui.upgrade() {
                            ui.set_drop_hovered(false);
                        }
                    }
                    _ => {}
                }
            }
            EventResult::Propagate
        });
        {
            let mut state = controller.borrow_mut();
            state.sync_active();
            state.render_profiles(ui);
            state.render_locations(ui);
            state.render_workflow(ui);
            state.render_updates();
            if let Some(error) = error {
                state.status(error);
            } else {
                state.status("");
            }
        }
        controller
    }

    fn status(&self, message: impl Into<SharedString>) {
        if let Some(ui) = self.ui.upgrade() {
            ui.set_status(message.into());
        }
    }

    fn active_indices(&self) -> Vec<usize> {
        self.prefs.export_keys().into_iter()
            .map(|key| key.map_or(0, |i| i + 1))
            .filter(|&i| i < self.profile_ids.len())
            .collect()
    }

    fn sync_active(&mut self) {
        let indices = self.active_indices();
        let ids: Vec<_> = indices.iter().map(|&i| self.profile_ids[i]).collect();
        if let Err(error) = self.job.set_active(&ids) {
            self.status(error.to_string());
        }
        if !indices.contains(&self.preview_profile) {
            self.preview_profile = indices.first().copied().unwrap_or(0);
        }
    }

    fn profile_name(&self, index: usize) -> String {
        if index == 0 {
            t(self.prefs.english, "Individuelle Ausgabe", "Quick output").into()
        } else {
            self.prefs.profiles.get(index - 1).map(|p| p.name.clone()).unwrap_or_default()
        }
    }

    fn render_profiles(&self, ui: &MainWindow) {
        let active = self.active_indices();
        let rows: Vec<_> = self.profile_ids.iter().enumerate().filter_map(|(index, id)| {
            let template = self.job.profile(*id)?;
            Some(ProfileRow {
                name: self.profile_name(index).into(),
                detail: format!("{}{}", summary(&template.settings, self.prefs.english),
                    if template.subfolder { t(self.prefs.english, " · Unterordner", " · Subfolder") } else { "" }).into(),
                active: active.contains(&index),
                manual: template.settings.resize == Resize::Manual,
            })
        }).collect();
        let pending = self.job.active_keys().filter(|key| self.job.output(key).is_some_and(|p| {
            p.config().settings.resize == Resize::Manual && !p.confirmed()
        })).count();
        let names: Vec<SharedString> = active.iter().map(|&i| self.profile_name(i).into()).collect();
        ui.set_profiles(ModelRc::new(VecModel::from(rows)));
        ui.set_active_profiles(ModelRc::new(VecModel::from(names)));
        ui.set_preview_choice(active.iter().position(|&i| i == self.preview_profile)
            .map_or(-1, |i| i as i32));
        ui.set_multi(self.prefs.multi_mode.unwrap_or(true));
        ui.set_planned(self.job.active_keys().count() as i32);
        ui.set_pending_crops(pending as i32);
    }

    fn render_locations(&self, ui: &MainWindow) {
        let text = |path: Option<&Path>| -> SharedString {
            path.map(|p| display_path(p).into()).unwrap_or_else(|| {
                t(self.prefs.english, "Ordner wählen …", "Choose folder …").into()
            })
        };
        ui.set_output_folder(text(self.prefs.output.as_deref()));
        ui.set_archive_folder(text(self.prefs.archive.as_deref()));
    }

    fn render_files(&self, ui: &MainWindow) {
        let rows: Vec<_> = self.files.iter().map(|path| {
            let thumb = self.thumbnails.get(path);
            let detail = thumb.map(|t| t.detail.clone()).unwrap_or_else(|| {
                path.extension().unwrap_or_default().to_string_lossy().to_uppercase()
            });
            FileRow {
                name: display_name(path),
                detail: detail.into(),
                thumbnail: thumb.map(|t| t.image.clone()).unwrap_or_default(),
                has_thumbnail: thumb.is_some_and(|t| t.valid),
            }
        }).collect();
        ui.set_files(ModelRc::new(VecModel::from(rows)));
        self.render_profiles(ui);
        self.render_workflow(ui);
    }

    fn clear_preview(ui: &MainWindow) {
        ui.set_original(slint::Image::default());
        ui.set_output(slint::Image::default());
        ui.set_detail("".into());
        ui.set_preview_ready(false);
        ui.set_manual(false);
        ui.set_current_confirmed(false);
        ui.set_source_aspect(1.0);
    }

    fn clear(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() { return; }
        self.files.clear();
        self.thumbnails.clear();
        self.invalidate_check();
        self.job.clear_sources();
        ui.set_selected(-1);
        Self::clear_preview(&ui);
        self.render_files(&ui);
        self.status(t(self.prefs.english, "Keine Bilder ausgewählt.", "No images selected."));
    }

    fn remove(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() { return; }
        let Ok(index) = usize::try_from(ui.get_selected()) else { return; };
        if index >= self.files.len() { return; }
        let path = self.files.remove(index);
        self.thumbnails.remove(&path);
        self.invalidate_check();
        self.job.remove_source(&path);
        Self::clear_preview(&ui);
        ui.set_selected(if self.files.is_empty() { -1 } else { index.min(self.files.len() - 1) as i32 });
        self.render_files(&ui);
    }

    fn select(&mut self, index: usize) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || index >= self.files.len() { return; }
        if ui.get_selected() != index as i32 {
            ui.set_selected(index as i32);
            Self::clear_preview(&ui);
        }
        if ui.get_page() == PREVIEW {
            self.start_preview();
        }
    }

    fn navigate(&mut self, page: i32) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || ui.get_settings_open() || ui.get_edit_open()
            || ui.get_archive_confirm() || self.report.is_some() {
            return;
        }
        let current = ui.get_page();
        match page {
            IMAGES if current == OUTPUTS => { self.invalidate_check(); self.status(""); ui.set_page(IMAGES); }
            OUTPUTS if !self.files.is_empty() => {
                self.invalidate_check();
                if current != OUTPUTS { self.status(""); }
                ui.set_page(OUTPUTS);
            }
            PREVIEW if !self.files.is_empty() && !self.active_indices().is_empty() => {
                self.invalidate_check();
                if current != PREVIEW { self.status(""); }
                ui.set_page(PREVIEW);
                self.start_preview();
            }
            PROFILES => {
                if current != PROFILES {
                    self.return_page = current;
                    self.status("");
                }
                self.invalidate_check();
                ui.set_page(page);
            }
            -1 => {
                if current != self.return_page { self.status(""); }
                ui.set_page(self.return_page);
                if self.return_page == PREVIEW { self.start_preview(); }
            }
            REVIEW if self.job.active_keys().next().is_some() => {
                self.enter_review();
            }
            _ => return,
        }
        self.render_workflow(&ui);
    }

    fn set_mode(&mut self, multi: bool) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || ui.get_page() != OUTPUTS { return; }
        self.prefs.multi_mode = Some(multi);
        self.invalidate_check();
        self.sync_active();
        Self::clear_preview(&ui);
        self.render_profiles(&ui);
        self.render_workflow(&ui);
        self.save_preferences();
    }

    fn toggle_profile(&mut self, index: usize) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || ui.get_page() != OUTPUTS || index >= self.profile_ids.len() { return; }
        if self.prefs.multi_mode.unwrap_or(true) {
            if index == 0 {
                self.prefs.quick_disabled = !self.prefs.quick_disabled;
            } else if let Some(profile) = self.prefs.profiles.get_mut(index - 1) {
                profile.enabled = !profile.enabled;
            }
        } else {
            self.prefs.single_profile = index.checked_sub(1);
        }
        self.invalidate_check();
        self.sync_active();
        Self::clear_preview(&ui);
        self.render_profiles(&ui);
        self.render_workflow(&ui);
        self.save_preferences();
    }

    fn select_preview_profile(&mut self, index: usize) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || ui.get_page() != PREVIEW { return; }
        if let Some(&profile) = self.active_indices().get(index) {
            self.preview_profile = profile;
            self.render_profiles(&ui);
            Self::clear_preview(&ui);
            self.start_preview();
        }
    }

    fn start_preview(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || self.preview_receiver.is_some() || ui.get_page() != PREVIEW { return; }
        let Some(path) = usize::try_from(ui.get_selected()).ok().and_then(|i| self.files.get(i)).cloned() else { return; };
        let Some(&id) = self.profile_ids.get(self.preview_profile) else { return; };
        let key = OutputKey { source: path.clone(), profile: id };
        let Some(output) = self.job.output(&key) else { return; };
        let settings = output.config().settings.clone();
        let crop = output.crop();
        let expected = self.job.source_stamp(&path);
        Self::clear_preview(&ui);
        self.render_crop(&ui);
        ui.set_format(settings.format.label().into());
        ui.set_busy(true);
        self.status(t(self.prefs.english, "Vorschau wird erstellt …", "Generating preview …"));
        let weak = self.ui.clone();
        let (tx, rx) = mpsc::channel();
        let spawn = std::thread::Builder::new().name("imagexar-preview".into()).spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| preview(&path, &settings, crop, expected)))
                .map_err(|_| "Preview worker exited unexpectedly".to_owned())
                .and_then(|result| result.map_err(|error| error.to_string()));
            let _ = tx.send((path, result));
            let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_preview_finished());
        });
        match spawn {
            Ok(_) => self.preview_receiver = Some(rx),
            Err(error) => {
                ui.set_busy(false);
                self.status(error.to_string());
            }
        }
    }

    fn finish_preview(&mut self) {
        let Some(receiver) = self.preview_receiver.take() else { return; };
        let Some(ui) = self.ui.upgrade() else { return; };
        ui.set_busy(false);
        match receiver.try_recv() {
            Ok((path, Ok(data))) => {
                self.job.set_source(path, Some(data.stamp));
                self.render_crop(&ui);
                ui.set_original(data.original.into_slint());
                ui.set_detail(data.detail.into());
                match data.output {
                    Ok(raster) => {
                        ui.set_output(raster.into_slint());
                        ui.set_preview_ready(true);
                        self.status(t(self.prefs.english, "Vorschau bereit.", "Preview ready."));
                    }
                    Err(error) => self.status(error),
                }
                self.render_profiles(&ui);
                self.render_workflow(&ui);
            }
            Ok((path, Err(error))) => {
                self.job.set_source(path, None);
                self.render_profiles(&ui);
                self.render_workflow(&ui);
                self.status(error);
            }
            Err(error) => self.status(error.to_string()),
        }
    }

    fn import(&mut self, paths: Vec<PathBuf>, folder: bool) {
        let Some(ui) = self.ui.upgrade() else { return; };
        ui.set_drop_hovered(false);
        let slots = MAX_FILES.saturating_sub(self.import_queue.len());
        self.import_queue.extend(paths.into_iter().take(slots).map(|path| (path, folder)));
        self.start_import();
    }

    fn finish_pick(&mut self, kind: PickKind, mut paths: Vec<PathBuf>) {
        if paths.is_empty() { return; }
        match kind {
            PickKind::Images => self.import(paths, false),
            PickKind::Folder => self.import(paths, true),
            PickKind::DraftOutput => {
                if paths.len() == 1 {
                    if let Some(draft) = &mut self.draft {
                        draft.config.output = paths.pop();
                    }
                    if let Some(ui) = self.ui.upgrade() {
                        self.render_draft_folder(&ui);
                    }
                }
            }
            PickKind::Output | PickKind::Archive => {
                if paths.len() != 1 { return; }
                let path = paths.pop().expect("One selected folder");
                if matches!(kind, PickKind::Output) {
                    self.prefs.output = Some(path);
                } else {
                    self.prefs.archive = Some(path);
                }
                self.invalidate_check();
                if let Some(ui) = self.ui.upgrade() {
                    self.render_locations(&ui);
                    self.render_workflow(&ui);
                }
                self.save_preferences();
            }
        }
    }

    #[cfg(windows)]
    fn pick(&mut self, kind: PickKind) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || self.pending.is_some() || self.report.is_some()
            || ui.get_archive_confirm() || (ui.get_edit_open() && !matches!(kind, PickKind::DraftOutput)) { return; }
        let owner = ui.window().with_winit_window(|window| match window.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(handle.hwnd),
            _ => None,
        }).flatten();
        let Some(owner) = owner else {
            self.status(t(self.prefs.english, "Native Fensterkennung nicht verfügbar.", "Native window unavailable."));
            return;
        };
        let (tx, receiver) = mpsc::channel();
        let weak = self.ui.clone();
        let result = crate::native_dialog::Request::start(owner, self.prefs.english, matches!(kind, PickKind::Images), move |result| {
            let _ = tx.send(result);
            let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_dialog_finished());
        });
        match result {
            Ok(request) => {
                self.pending = Some(PendingDialog { request, receiver, kind });
                ui.set_busy(true);
            }
            Err(error) => self.status(error),
        }
    }

    #[cfg(not(windows))]
    fn pick(&mut self, kind: PickKind) {
        let picker = rfd::FileDialog::new();
        let paths = if matches!(kind, PickKind::Images) {
            picker.add_filter(t(self.prefs.english, "Bilder", "Images"), processing::EXTENSIONS).pick_files().unwrap_or_default()
        } else {
            picker.pick_folder().into_iter().collect()
        };
        self.finish_pick(kind, paths);
    }

    #[cfg(windows)]
    fn dialog_finished(&mut self) {
        let Some(pending) = self.pending.take() else { return; };
        let result = pending.receiver.try_recv();
        drop(pending.request);
        if let Some(ui) = self.ui.upgrade() {
            ui.set_busy(false);
            match result {
                Ok(Ok(paths)) => self.finish_pick(pending.kind, paths),
                Ok(Err(error)) => self.status(error),
                Err(error) => self.status(error.to_string()),
            }
        }
    }
}
