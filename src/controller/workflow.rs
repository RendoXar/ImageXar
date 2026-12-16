//! UI adapters for the established, framework-independent ImageXar contracts.
//! No second encoder, no bypass of preflight or archive confirmation.
use super::*;
use crate::{ProfileRow, TextRow};
use imagexar::{
    execution::{self, ArchiveConsent, ArchiveState, Event, OutputState},
    job::Readiness,
    preferences::{self, MAX_PROFILES},
    preflight::{self, ArchiveRequest, Code, Finding, Scope},
    processing::Format,
};

pub(super) struct Thumbnail {
    pub(super) image: slint::Image,
    pub(super) detail: String,
    pub(super) valid: bool,
}
pub(super) struct Imported {
    path: PathBuf,
    result: Result<(Raster, SourceStamp, String), String>,
}

#[derive(Clone, Copy)]
enum Target {
    Work(usize),
    Single(usize, usize),
    Template(usize),
    New,
}
pub(super) struct Draft {
    target: Target,
    pub(super) config: OutputProfile,
}

fn resize_index(resize: Resize) -> i32 {
    match resize {
        Resize::Original => 0,
        Resize::Fit => 1,
        Resize::Crop => 2,
        Resize::Manual => 3,
        Resize::Pad => 4,
    }
}
fn resize_from(index: i32) -> processing::Result<Resize> {
    [Resize::Original, Resize::Fit, Resize::Crop, Resize::Manual, Resize::Pad]
        .get(usize::try_from(index)?).copied().ok_or_else(|| "Invalid resize method".into())
}
fn format_index(format: Format) -> i32 {
    match format {
        Format::WebP => 0,
        Format::Jpeg => 1,
        Format::Png => 2,
    }
}
fn format_from(index: i32) -> processing::Result<Format> {
    [Format::WebP, Format::Jpeg, Format::Png]
        .get(usize::try_from(index)?).copied().ok_or_else(|| "Invalid output format".into())
}
fn readiness_text(readiness: Readiness, english: bool) -> String {
    use processing::GeometryError;
    match readiness {
        Readiness::Ready(_) => t(english, "Bereit", "Ready"),
        Readiness::CropRequired => t(english, "Zuschnitt bestätigen", "Confirm crop"),
        Readiness::SourceUnavailable => t(english, "Original nicht verfügbar", "Source unavailable"),
        Readiness::InvalidGeometry(GeometryError::UpscalingRequired) => t(english, "Hochskalierung erforderlich: Ausschnitt vergrößern, Zielgröße reduzieren oder Hochskalierung erlauben.", "Upscaling required: enlarge the crop, reduce target dimensions or allow upscaling."),
        Readiness::InvalidGeometry(GeometryError::InvalidDimensions) => t(english, "Abmessungen außerhalb der unterstützten Grenzen.", "Dimensions exceed the supported limits."),
        Readiness::InvalidGeometry(GeometryError::InvalidQuality) => t(english, "Qualität muss 1–100 betragen.", "Quality must be 1–100."),
        Readiness::InvalidGeometry(GeometryError::InvalidCrop) => t(english, "Ungültiger manueller Zuschnitt.", "Invalid manual crop."),
        Readiness::InvalidProfile => t(english, "Ungültiges Profil", "Invalid profile"),
        Readiness::MissingDestination => t(english, "Zielordner fehlt", "Missing destination"),
    }.into()
}

fn finding_row(finding: &Finding, english: bool) -> TextRow {
    let title = match finding.code {
        Code::EmptyJob => t(english, "Keine aktiven Ausgaben", "No active outputs"),
        Code::SourceUnreadable => t(english, "Original nicht lesbar", "Source unreadable"),
        Code::SourceChanged => t(english, "Original verändert", "Source changed"),
        Code::Preparation(_) => t(english, "Ausgabe nicht vorbereitet", "Output not prepared"),
        Code::MissingDirectory => t(english, "Zielordner nicht verfügbar", "Destination unavailable"),
        Code::NotWritable => t(english, "Schreibprüfung fehlgeschlagen", "Write check failed"),
        Code::InvalidFilename => t(english, "Ungültiger Dateiname", "Invalid filename"),
        Code::NameCollision => t(english, "Namenskonflikt – sichere Nummerierung", "Name collision – safe numbering"),
        Code::ArchiveMissing => t(english, "Archivordner fehlt", "Archive folder missing"),
        Code::ArchiveConflict => t(english, "Archivordner kollidiert mit Quelle oder Ausgabe", "Archive conflicts with source or output"),
        Code::SpaceUnknown => t(english, "Freier Speicherplatz unbekannt", "Free space unknown"),
        Code::SpaceEstimateLow => t(english, "Geschätzter Speicherbedarf möglicherweise zu hoch", "Estimated storage may exceed available space"),
    };
    let target = match &finding.scope {
        Scope::Source(path) | Scope::Directory(path) => display_path(path),
        Scope::Output(key) => display_path(&key.source),
        Scope::Job | Scope::Archive => String::new(),
    };
    let detail = match finding.code {
        Code::NameCollision => {
            let path = finding.detail.strip_suffix(": a numbered name will be reserved at export").unwrap_or(&finding.detail);
            format!("{} · {}", display_path(Path::new(path)),
                t(english, "Beim Export wird ein freier nummerierter Dateiname verwendet.", "A free numbered filename will be reserved at export."))
        }
        Code::Preparation(reason) => readiness_text(reason, english),
        Code::SourceChanged => t(english, "Original erneut prüfen und Zuschnitt bestätigen.", "Inspect the source again and confirm the crop.").into(),
        Code::ArchiveConflict => t(english, "Archivordner muss sich von allen Quell- und Zielordnern unterscheiden.", "Archive must differ from every source and output directory.").into(),
        Code::ArchiveMissing => t(english, "Verfügbaren Archivordner auswählen.", "Choose an available original archive folder.").into(),
        Code::InvalidFilename => t(english, "Dateinamen und Dateinamenszusatz prüfen.", "Check filename and suffix.").into(),
        Code::SpaceUnknown => t(english, "Verfügbarer Speicherplatz konnte nicht ermittelt werden.", "Available disk space could not be determined.").into(),
        Code::EmptyJob => title.into(),
        // Keep OS/encoder diagnostics available where they give concrete detail.
        _ => finding.detail.clone(),
    };
    let detail = if target.is_empty() || finding.code == Code::NameCollision {
        detail
    } else {
        format!("{target} · {detail}")
    };
    TextRow {
        title: title.into(),
        detail: detail.into(),
        status: if finding.blocking { t(english, "Blockiert", "Blocked") } else { t(english, "Hinweis", "Notice") }.into(),
        severity: if finding.blocking { 2 } else { 1 },
    }
}

fn background_from(text: &str) -> processing::Result<[u8; 3]> {
    let text = text.trim().trim_start_matches('#');
    if text.len() != 6 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Background must be a six-digit RGB hex color".into());
    }
    let bytes = u32::from_str_radix(text, 16)?.to_be_bytes();
    Ok([bytes[1], bytes[2], bytes[3]])
}

pub(super) fn attach(ui: &MainWindow, controller: &Rc<RefCell<Controller>>) {
    let state = controller.clone();
    ui.on_import_finished(move || state.borrow_mut().finish_import());
    let state = controller.clone();
    ui.on_next(move || state.borrow_mut().next());
    let state = controller.clone();
    ui.on_back(move || state.borrow_mut().back());
    let state = controller.clone();
    ui.on_manual_profile(move |i| state.borrow_mut().make_manual(i));
    let state = controller.clone();
    ui.on_apply_template(move |i| state.borrow_mut().apply_template(i));
    let state = controller.clone();
    ui.on_edit_profile(move |i, template| state.borrow_mut().open_draft(i, template));
    let state = controller.clone();
    ui.on_save_profile(move || state.borrow_mut().save_draft());
    let ui_weak_for_quality = ui.as_weak();
    ui.on_draft_quality_changed(move |value| {
        if let Some(ui) = ui_weak_for_quality.upgrade() {
            if ui.get_edit_open() && !ui.get_busy() {
                ui.set_draft_quality((value.round().clamp(1.0, 100.0) as u32).to_string().into());
            }
        }
    });
    let ui_weak_for_preset = ui.as_weak();
    ui.on_draft_preset(move |index| {
        if let Ok(index) = usize::try_from(index) {
            if let Some((_, width, height)) = preferences::BUILTIN_PRESETS.get(index) {
                if let Some(ui) = ui_weak_for_preset.upgrade() {
                    ui.set_draft_width(width.to_string().into());
                    ui.set_draft_height(height.to_string().into());
                    if ui.get_draft_resize() == 0 { ui.set_draft_resize(1); }
                }
            }
        }
    });
    let state = controller.clone();
    ui.on_close_profile(move || {
        let mut state = state.borrow_mut();
        if state.ui.upgrade().is_some_and(|ui| !ui.get_busy()) {
            state.draft = None;
            if let Some(ui) = state.ui.upgrade() {
                ui.set_edit_open(false);
                ui.set_delete_confirm(false);
            }
        }
    });
    let state = controller.clone();
    ui.on_delete_profile(move || state.borrow_mut().delete_template());
    let state = controller.clone();
    ui.on_default_draft_folder(move || {
        let mut state = state.borrow_mut();
        if let Some(draft) = &mut state.draft {
            draft.config.output = None;
        }
        if let Some(ui) = state.ui.upgrade() {
            state.render_draft_folder(&ui);
        }
    });
    let state = controller.clone();
    ui.on_resize_current(move |i| state.borrow_mut().resize_current(i));
    let state = controller.clone();
    ui.on_crop_position(move |x, y| state.borrow_mut().crop_position(x, y));
    let state = controller.clone();
    ui.on_crop_scale_changed(move |scale| state.borrow_mut().crop_scale(scale));
    let state = controller.clone();
    ui.on_archive_changed(move |value| {
        let mut state = state.borrow_mut();
        if let Some(ui) = state.ui.upgrade() {
            if !ui.get_busy() && ui.get_page() == REVIEW && !ui.get_archive_confirm() {
                state.archive_requested = value;
                state.prefs.move_original = value;
                state.invalidate_check();
                state.render_workflow(&ui);
                state.save_preferences();
            }
        }
    });
    let state = controller.clone();
    ui.on_check_finished(move || state.borrow_mut().finish_check());
    let state = controller.clone();
    ui.on_execution_finished(move || state.borrow_mut().finish_execution());
    let state = controller.clone();
    ui.on_cancel_execution(move || {
        let state = state.borrow();
        state.cancel.store(true, Ordering::Relaxed);
        state.status(t(state.prefs.english, "Abbruch angefordert …", "Cancellation requested …"));
    });
    let state = controller.clone();
    ui.on_retry_job(move || state.borrow_mut().request_execution(true));
    let state = controller.clone();
    ui.on_accept_archive(move || {
        let mut state = state.borrow_mut();
        if let Some(ui) = state.ui.upgrade() {
            if ui.get_archive_confirm() && !ui.get_busy() {
                ui.set_archive_confirm(false);
                let retry = state.retry_consent;
                state.begin_execution(retry, ArchiveConsent::Confirmed);
            }
        }
    });
    let state = controller.clone();
    ui.on_reset_preferences(move || state.borrow_mut().reset_preferences());
}

impl Controller {
    pub(super) fn save_preferences(&self) {
        if let Err(error) = self.persist_preferences() {
            self.status(error.to_string());
        }
    }

    fn saved_profile(&self, index: usize) -> Option<OutputProfile> {
        if index == 0 {
            Some(OutputProfile {
                name: "Quick output".into(),
                settings: self.prefs.settings.clone(),
                output: None,
                suffix: self.prefs.quick_suffix.clone(),
                subfolder: false,
                enabled: !self.prefs.quick_disabled,
            })
        } else {
            self.prefs.profiles.get(index - 1).cloned()
        }
    }

    fn rebuild_job(&mut self) -> processing::Result<()> {
        let mut job = Job::default();
        let mut ids = Vec::new();
        for index in 0..=self.prefs.profiles.len() {
            ids.push(job.add_profile(&self.saved_profile(index).ok_or("Unknown template")?)?);
        }
        for path in &self.files {
            job.set_source(path.clone(), self.job.source_stamp(path));
        }
        self.job = job;
        self.profile_ids = ids;
        self.sync_active();
        Ok(())
    }

    pub(super) fn start_import(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if self.import_receiver.is_some() || ui.get_busy() || self.import_queue.is_empty() {
            return;
        }
        let queued = std::mem::take(&mut self.import_queue);
        let mut known: HashSet<_> = self.files.iter().cloned().collect();
        let available = MAX_FILES.saturating_sub(known.len());
        let recursive = self.prefs.recursive;
        let (tx, rx) = mpsc::channel();
        let weak = self.ui.clone();
        ui.set_busy(true);
        self.status(t(self.prefs.english, "Bilder werden gelesen …", "Reading images …"));
        let spawn = std::thread::Builder::new().name("imagexar-import".into()).spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut imported = Vec::new();
            for (path, folder) in queued {
                let paths = if folder { folder_images(&path, recursive, MAX_FILES) } else { vec![path] };
                for path in paths {
                    if imported.len() >= available { break; }
                    if !processing::supported(&path) || !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) { continue; }
                    let path = path.canonicalize().unwrap_or(path);
                    if !known.insert(path.clone()) { continue; }
                    let result = processing::load_identified(&path).map(|(image, bytes, digest)| {
                        let dimensions = (image.width(), image.height());
                        let stamp = SourceStamp { dimensions, digest };
                        let detail = format!("{} × {} · {:.2} MiB", dimensions.0, dimensions.1, bytes as f64 / 1048576.0);
                        (Raster::bounded(&image, 96, 64), stamp, detail)
                    }).map_err(|error| error.to_string());
                    imported.push(Imported { path, result });
                }
                if imported.len() >= available { break; }
            }
            imported
            }));
            if let Ok(imported) = result { let _ = tx.send(imported); }
            drop(tx);
            let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_import_finished());
        });
        match spawn {
            Ok(_) => self.import_receiver = Some(rx),
            Err(error) => {
                ui.set_busy(false);
                self.status(error.to_string());
            }
        }
    }

    fn finish_import(&mut self) {
        let Some(rx) = self.import_receiver.take() else { return; };
        let Some(ui) = self.ui.upgrade() else { return; };
        ui.set_busy(false);
        match rx.try_recv() {
            Ok(imported) => {
                let count = imported.len();
                for item in imported {
                    let path = item.path;
                    let thumbnail = match item.result {
                        Ok((raster, stamp, detail)) => {
                            self.job.set_source(path.clone(), Some(stamp));
                            Thumbnail { image: raster.into_slint(), detail, valid: true }
                        }
                        Err(detail) => {
                            self.job.set_source(path.clone(), None);
                            Thumbnail { image: slint::Image::default(), detail, valid: false }
                        }
                    };
                    self.thumbnails.insert(path.clone(), thumbnail);
                    self.files.push(path);
                }
                if !self.files.is_empty() && ui.get_selected() < 0 {
                    ui.set_selected(0);
                }
                self.invalidate_check();
                self.render_files(&ui);
                self.status(format!("{count} {}", if count == 1 { t(self.prefs.english, "Bild hinzugefügt", "image added") } else { t(self.prefs.english, "Bilder hinzugefügt", "images added") }));
            }
            Err(error) => self.status(error.to_string()),
        }
        self.start_import();
    }

    pub(super) fn invalidate_check(&mut self) {
        self.checked = None;
        if let Some(ui) = self.ui.upgrade() {
            ui.set_checked(false);
            ui.set_findings(ModelRc::new(VecModel::<TextRow>::default()));
        }
    }

    fn current_key(&self, ui: &MainWindow) -> Option<OutputKey> {
        let source = self.files.get(usize::try_from(ui.get_selected()).ok()?)?.clone();
        if !self.active_indices().contains(&self.preview_profile) {
            return None;
        }
        let profile = *self.profile_ids.get(self.preview_profile)?;
        Some(OutputKey { source, profile })
    }

    fn pending_crop(&self) -> Option<OutputKey> {
        self.job.active_keys().find(|key| self.job.output(key).is_some_and(|output| {
            output.config().settings.resize == Resize::Manual && !output.confirmed()
        })).cloned()
    }

    fn has_manual(&self) -> bool {
        self.job.active_keys().any(|key| self.job.output(key).is_some_and(|output| {
            output.config().settings.resize == Resize::Manual
        }))
    }

    fn jump_crop(&mut self, key: &OutputKey) {
        let Some(ui) = self.ui.upgrade() else { return; };
        let Some(index) = self.files.iter().position(|path| path == &key.source) else { return; };
        let Some(profile) = self.profile_ids.iter().position(|id| *id == key.profile) else { return; };
        self.preview_profile = profile;
        ui.set_selected(index as i32);
        if ui.get_page() != PREVIEW { self.status(""); }
        ui.set_page(PREVIEW);
        self.render_profiles(&ui);
        self.render_workflow(&ui);
        self.start_preview();
    }

    pub(super) fn render_crop(&self, ui: &MainWindow) {
        let Some(key) = self.current_key(ui) else { return; };
        let Some(output) = self.job.output(&key) else { return; };
        let settings = &output.config().settings;
        let crop = output.crop();
        ui.set_resize_choice(resize_index(settings.resize));
        ui.set_manual(settings.resize == Resize::Manual);
        ui.set_current_confirmed(output.confirmed());
        ui.set_crop_scale(crop.scale);
        if let Some(stamp) = self.job.source_stamp(&key.source) {
            let (w, h) = stamp.dimensions;
            ui.set_source_aspect(w as f32 / h as f32);
            if let Ok((x, y, cw, ch)) = processing::crop_bounds(w, h, settings, crop) {
                ui.set_crop_left(x as f32 / w as f32);
                ui.set_crop_top(y as f32 / h as f32);
                ui.set_crop_width(cw as f32 / w as f32);
                ui.set_crop_height(ch as f32 / h as f32);
                ui.set_crop_detail(format!("{cw} × {ch} px · {:.0} %", crop.scale * 100.0).into());
            }
        }
    }

    fn set_crop(&mut self, update: impl FnOnce(&mut CropSelection)) -> bool {
        let Some(ui) = self.ui.upgrade() else { return false; };
        if ui.get_busy() || ui.get_page() != PREVIEW { return false; }
        let Some(key) = self.current_key(&ui) else { return false; };
        let Some(output) = self.job.output(&key) else { return false; };
        if output.config().settings.resize != Resize::Manual { return false; }
        let was_confirmed = output.confirmed();
        let mut crop = output.crop();
        update(&mut crop);
        if crop == output.crop() { return false; }
        if let Err(error) = self.job.set_crop(&key, crop) {
            self.status(error.to_string());
            return false;
        }
        self.invalidate_check();
        ui.set_preview_ready(false);
        ui.set_output(slint::Image::default());
        ui.set_detail("".into());
        self.render_crop(&ui);
        ui.set_crop_needs_confirmation(true);
        if was_confirmed { self.render_profiles(&ui); }
        self.status(t(self.prefs.english, "Ausschnitt geändert – Vorschau aktualisieren.", "Crop changed – refresh preview."));
        true
    }

    fn crop_position(&mut self, x: f32, y: f32) {
        if x.is_finite() && y.is_finite() && self.set_crop(|crop| {
            crop.x = x.clamp(0.0, 1.0);
            crop.y = y.clamp(0.0, 1.0);
        }) {
            self.start_preview();
        }
    }

    fn crop_scale(&mut self, scale: f32) {
        if scale.is_finite() {
            self.set_crop(|crop| crop.scale = scale.clamp(0.01, 1.0));
        }
    }

    fn resize_current(&mut self, index: i32) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || ui.get_page() != PREVIEW { return; }
        let Some(key) = self.current_key(&ui) else { return; };
        let Some(output) = self.job.output(&key) else { return; };
        let mut config = output.config().clone();
        let result = resize_from(index).and_then(|mode| {
            config.settings.resize = mode;
            self.job.override_output(&key, config)
        });
        match result {
            Ok(()) => {
                self.invalidate_check();
                self.render_profiles(&ui);
                self.render_workflow(&ui);
                self.start_preview();
            }
            Err(error) => {
                self.render_crop(&ui);
                self.status(error.to_string());
            }
        }
    }

    fn make_manual(&mut self, index: i32) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || ui.get_page() != OUTPUTS { return; }
        let Ok(index) = usize::try_from(index) else { return; };
        let Some(&id) = self.profile_ids.get(index) else { return; };
        match self.job.set_profile_resize(id, Resize::Manual) {
            Ok(()) => {
                self.invalidate_check();
                self.render_profiles(&ui);
                self.render_workflow(&ui);
            }
            Err(error) => self.status(error.to_string()),
        }
    }

    fn apply_template(&mut self, index: i32) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || ui.get_page() != OUTPUTS { return; }
        let Ok(index) = usize::try_from(index) else { return; };
        let Some(&id) = self.profile_ids.get(index) else { return; };
        let Some(config) = self.saved_profile(index) else { return; };
        match self.job.override_profile(id, config) {
            Ok(()) => {
                self.invalidate_check();
                Self::clear_preview(&ui);
                self.render_profiles(&ui);
                self.render_workflow(&ui);
            }
            Err(error) => self.status(error.to_string()),
        }
    }

    pub(super) fn render_workflow(&self, ui: &MainWindow) {
        let page = ui.get_page();
        let stage = match if matches!(page, PROFILES) { self.return_page } else { page } {
            REVIEW => 3,
            RESULTS => 4,
            value => value,
        };
        ui.set_stage(stage);
        ui.set_skip_crop(stage > 2 && !self.has_manual());
        ui.set_checked(self.checked.is_some());
        ui.set_archive_requested(self.archive_requested);
        ui.set_retry_allowed(self.report.as_ref().is_some_and(ExecutionReport::can_retry));
        let current_pending = self.current_key(ui).and_then(|key| self.job.output(&key))
            .is_some_and(|output| output.config().settings.resize == Resize::Manual && !output.confirmed());
        ui.set_crop_needs_confirmation(current_pending);
        let templates: Vec<_> = (0..=self.prefs.profiles.len()).filter_map(|index| {
            let profile = self.saved_profile(index)?;
            Some(ProfileRow {
                name: self.profile_name(index).into(),
                detail: format!("{}{}", summary(&profile.settings, self.prefs.english),
                    if profile.subfolder { t(self.prefs.english, " · Unterordner", " · Subfolder") } else { "" }).into(),
                active: false,
                manual: profile.settings.resize == Resize::Manual,
            })
        }).collect();
        ui.set_templates(ModelRc::new(VecModel::from(templates)));
        if page == REVIEW {
            self.render_review(ui);
        }
    }

    fn render_review(&self, ui: &MainWindow) {
        let mut rows = Vec::new();
        let mut ready = 0;
        for key in self.job.active_keys() {
            let Some(output) = self.job.output(key) else { continue; };
            let config = output.config();
            let state = self.job.readiness(key, self.prefs.output.as_deref());
            let mut detail = summary(&config.settings, self.prefs.english);
            let (severity, status) = match state {
                Some(Readiness::Ready(geometry)) => {
                    ready += 1;
                    detail.push_str(&format!(" · {} × {} px", geometry.output.0, geometry.output.1));
                    (0, t(self.prefs.english, "Bereit", "Ready").to_owned())
                }
                Some(Readiness::CropRequired) => (1, t(self.prefs.english, "Zuschnitt offen", "Crop pending").into()),
                Some(Readiness::MissingDestination) => (2, t(self.prefs.english, "Zielordner fehlt", "Destination missing").into()),
                Some(reason) => (2, readiness_text(reason, self.prefs.english)),
                None => (2, t(self.prefs.english, "Unbekannte Ausgabe", "Unknown output").into()),
            };
            let destination = config.destination(self.prefs.output.as_deref()).as_deref()
                .map(display_path).unwrap_or_default();
            let stem = key.source.file_stem().unwrap_or_default().to_string_lossy();
            let name = format!("{stem}{}.{}", config.suffix, config.settings.format.extension());
            rows.push(TextRow {
                title: format!("{} · {}", display_name(&key.source), config.name).into(),
                detail: format!("{detail} · {destination} · {name}").into(),
                status: status.into(),
                severity,
            });
        }
        ui.set_ready_count(ready);
        ui.set_review_rows(ModelRc::new(VecModel::from(rows)));
    }

    pub(super) fn enter_review(&mut self) {
        if let Some(key) = self.pending_crop() {
            self.jump_crop(&key);
            return;
        }
        if let Some(ui) = self.ui.upgrade() {
            self.invalidate_check();
            if ui.get_page() != REVIEW { self.status(""); }
            ui.set_page(REVIEW);
            Self::clear_preview(&ui);
            self.render_workflow(&ui);
        }
    }

    fn next(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || ui.get_edit_open() || ui.get_settings_open() || ui.get_archive_confirm() { return; }
        match ui.get_page() {
            IMAGES if !self.files.is_empty() => self.navigate(OUTPUTS),
            OUTPUTS if self.job.active_keys().next().is_some() => self.enter_review(),
            PREVIEW => {
                if ui.get_crop_needs_confirmation() {
                    if !ui.get_preview_ready() { return; }
                    let Some(key) = self.current_key(&ui) else { return; };
                    if let Err(error) = self.job.confirm_crop(&key) {
                        self.status(error.to_string());
                        return;
                    }
                    self.invalidate_check();
                    self.render_profiles(&ui);
                }
                self.enter_review();
            }
            REVIEW if self.checked.is_some() => self.request_execution(false),
            REVIEW => self.request_check(),
            RESULTS if self.report.is_some() || ui.get_worker_failed() => self.new_job(),
            PROFILES => self.navigate(-1),
            _ => {}
        }
    }

    fn back(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || ui.get_edit_open() || ui.get_settings_open() || ui.get_archive_confirm() || self.report.is_some() { return; }
        match ui.get_page() {
            OUTPUTS => self.navigate(IMAGES),
            PREVIEW => self.navigate(OUTPUTS),
            REVIEW => {
                self.invalidate_check();
                if self.has_manual() { self.navigate(PREVIEW); } else { self.navigate(OUTPUTS); }
            }
            PROFILES => self.navigate(-1),
            _ => {}
        }
    }

    fn request_check(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || ui.get_page() != REVIEW { return; }
        if let Some(key) = self.pending_crop() {
            self.jump_crop(&key);
            return;
        }
        self.invalidate_check();
        let job = self.job.clone();
        let output = self.prefs.output.clone();
        let archive = self.prefs.archive.clone();
        let archive_requested = self.archive_requested;
        let (tx, rx) = mpsc::channel();
        let weak = self.ui.clone();
        ui.set_busy(true);
        self.status(t(self.prefs.english, "Auftrag wird geprüft …", "Checking job …"));
        let spawn = std::thread::Builder::new().name("imagexar-preflight".into()).spawn(move || {
            let request = if archive_requested { ArchiveRequest::Enabled(archive.as_deref()) } else { ArchiveRequest::Disabled };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| preflight::check(&job, output.as_deref(), request)));
            if let Ok(report) = result { let _ = tx.send(report); }
            drop(tx);
            let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_check_finished());
        });
        match spawn {
            Ok(_) => self.check_receiver = Some(rx),
            Err(error) => {
                ui.set_busy(false);
                self.status(error.to_string());
            }
        }
    }

    fn finish_check(&mut self) {
        let Some(rx) = self.check_receiver.take() else { return; };
        let Some(ui) = self.ui.upgrade() else { return; };
        ui.set_busy(false);
        match rx.try_recv() {
            Ok(report) => {
                // Merge only identical informational findings. Never hide blocking
                // errors or distinct destinations.
                let mut rows: Vec<TextRow> = Vec::new();
                let mut collisions = std::collections::BTreeMap::<String, usize>::new();
                for finding in &report.findings {
                    if finding.code == Code::NameCollision && !finding.blocking {
                        *collisions.entry(finding.detail.clone()).or_default() += 1;
                    } else {
                        rows.push(finding_row(finding, self.prefs.english));
                    }
                }
                for (detail, count) in collisions {
                    let mut row = finding_row(&Finding { scope: Scope::Job, code: Code::NameCollision, detail, blocking: false }, self.prefs.english);
                    if count > 1 {
                        row.status = format!("{} · {count}×", row.status).into();
                    }
                    rows.push(row);
                }
                ui.set_findings(ModelRc::new(VecModel::from(rows)));
                self.checked = report.into_checked();
                self.render_workflow(&ui);
                self.status(if self.checked.is_some() {
                    t(self.prefs.english, "Auftrag geprüft – Konvertierung noch nicht gestartet.", "Job checked – conversion has not started.")
                } else {
                    t(self.prefs.english, "Offene Prüfpunkte beheben.", "Resolve the remaining findings.")
                });
            }
            Err(error) => self.status(error.to_string()),
        }
    }

    fn request_execution(&mut self, retry: bool) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || ui.get_archive_confirm() || ui.get_edit_open() || ui.get_settings_open() { return; }
        let archive = if retry {
            let Some(report) = self.report.as_ref().filter(|r| r.can_retry()) else { return; };
            if ui.get_page() != RESULTS { return; }
            report.archive_destination.clone()
        } else {
            let Some(checked) = &self.checked else { return; };
            if ui.get_page() != REVIEW { return; }
            checked.archive().map(Path::to_path_buf)
        };
        if let Some(path) = archive {
            self.retry_consent = retry;
            let folders: std::collections::BTreeSet<String> = if retry {
                self.report.iter().flat_map(|report| report.sources.iter())
                    .flat_map(|source| source.outputs.iter())
                    .map(|output| display_path(&output.config.output)).collect()
            } else {
                self.checked.iter().flat_map(|checked| checked.outputs().iter())
                    .map(|(_, _, output)| display_path(&output.output)).collect()
            };
            let outputs = folders.into_iter().collect::<Vec<_>>().join("\n");
            ui.set_archive_message(format!("{}:\n{outputs}\n\n{}:\n{}",
                t(self.prefs.english, "Ausgabeordner", "Output folders"),
                t(self.prefs.english, "Archivordner", "Archive folder"),
                display_path(&path)).into());
            ui.set_archive_confirm(true);
        } else {
            self.begin_execution(retry, ArchiveConsent::NotRequested);
        }
    }

    fn begin_execution(&mut self, retry: bool, consent: ArchiveConsent) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() { return; }
        let (checked, previous) = if retry {
            let Some(report) = self.report.as_ref().filter(|r| r.can_retry()) else { return; };
            (None, Some(report.clone()))
        } else {
            let Some(checked) = self.checked.take() else { return; };
            (Some(checked), None)
        };
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        let (tx, rx) = mpsc::channel();
        let weak = self.ui.clone();
        let progress_ui = weak.clone();
        let total = if let Some(c) = &checked { c.outputs().len() } else { previous.as_ref().map_or(0, |p| p.progress.total) };
        ui.set_busy(true);
        ui.set_executing(true);
        ui.set_checked(false);
        ui.set_page(RESULTS);
        ui.set_stage(4);
        ui.set_progress_done(0);
        ui.set_progress_total(total as i32);
        ui.set_results(ModelRc::new(VecModel::<TextRow>::default()));
        Self::clear_preview(&ui);
        ui.set_review_rows(ModelRc::new(VecModel::<TextRow>::default()));
        ui.set_findings(ModelRc::new(VecModel::<TextRow>::default()));
        self.status(t(self.prefs.english, "Konvertierung läuft …", "Converting …"));
        let spawn = std::thread::Builder::new().name("imagexar-execution".into()).spawn(move || {
            let mut last = std::time::Instant::now() - std::time::Duration::from_secs(1);
            let notify = |event: Event| {
                let progress = match event {
                    Event::Output { progress, .. } | Event::SourceFinished { progress, .. } => progress,
                };
                if last.elapsed() >= std::time::Duration::from_millis(100) {
                    last = std::time::Instant::now();
                    let _ = progress_ui.upgrade_in_event_loop(move |ui| {
                        ui.set_progress_done(progress.processed() as i32);
                        ui.set_progress_total(progress.total as i32);
                    });
                }
            };
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if let Some(checked) = checked {
                    execution::execute(checked, consent, || cancel.load(Ordering::Relaxed), notify)
                } else if let Some(previous) = previous {
                    execution::retry(&previous, consent, || cancel.load(Ordering::Relaxed), notify)
                } else {
                    Err("No checked execution".into())
                }.map_err(|error| error.to_string())
            }));
            if let Ok(result) = result { let _ = tx.send(result); }
            drop(tx);
            let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_execution_finished());
        });
        match spawn {
            Ok(_) => self.execution_receiver = Some(rx),
            Err(error) => {
                ui.set_busy(false);
                ui.set_executing(false);
                ui.set_page(if retry { RESULTS } else { REVIEW });
                self.render_workflow(&ui);
                if retry { self.render_results(&ui); }
                self.status(error.to_string());
            }
        }
    }

    fn finish_execution(&mut self) {
        let Some(rx) = self.execution_receiver.take() else { return; };
        let Some(ui) = self.ui.upgrade() else { return; };
        ui.set_busy(false);
        ui.set_executing(false);
        match rx.try_recv() {
            Ok(Ok(report)) => {
                self.report = Some(report);
                self.thumbnails.clear();
                ui.set_files(ModelRc::new(VecModel::<FileRow>::default()));
                Self::clear_preview(&ui);
                self.render_results(&ui);
                self.render_workflow(&ui);
            }
            Ok(Err(error)) => {
                ui.set_page(if self.report.is_some() { RESULTS } else { REVIEW });
                self.render_workflow(&ui);
                self.render_results(&ui);
                self.status(error);
            }
            Err(error) => {
                // Unexpected worker exit must not imply that no files were written.
                // Keep the result view locked and warn before another job is started.
                ui.set_page(RESULTS);
                ui.set_worker_failed(true);
                ui.set_retry_allowed(false);
                self.report = None;
                self.status(format!("{}: {error}", t(self.prefs.english, "Worker unerwartet beendet – Ausgaben im Zielordner prüfen", "Worker exited unexpectedly – inspect destination outputs")));
            }
        }
    }

    fn render_results(&self, ui: &MainWindow) {
        let Some(report) = &self.report else { return; };
        let mut rows = Vec::new();
        let english = self.prefs.english;
        for source in &report.sources {
            for output in &source.outputs {
                let (status, detail, severity) = match &output.state {
                    OutputState::Succeeded(receipt) => (t(english, "Erfolgreich", "Succeeded"), display_path(&receipt.path), 0),
                    OutputState::Failed(error) => (t(english, "Fehlgeschlagen", "Failed"), error.clone(), 2),
                    OutputState::Invalidated(receipt, error) => (t(english, "Geändert", "Invalidated"), format!("{}: {error}", display_path(&receipt.path)), 2),
                    _ => (t(english, "Nicht ausgeführt", "Not run"), display_path(&output.config.output), 1),
                };
                rows.push(TextRow {
                    title: format!("{} · {}", display_name(&source.source), output.config.name).into(),
                    detail: detail.into(),
                    status: status.into(),
                    severity,
                });
            }
            let archive = match &source.archive {
                ArchiveState::NotRequested => None,
                ArchiveState::Archived(path) => Some((t(english, "Original archiviert", "Original archived"), display_path(path), 0)),
                ArchiveState::Retained => Some((t(english, "Original behalten", "Original retained"), display_path(&source.source), 1)),
                ArchiveState::Failed(error) => Some((t(english, "Archivierung fehlgeschlagen", "Archive failed"), error.clone(), 2)),
            };
            if let Some((status, detail, severity)) = archive {
                rows.push(TextRow { title: display_name(&source.source), detail: detail.into(), status: status.into(), severity });
            }
            if let Some(error) = &source.retry_error {
                rows.push(TextRow { title: display_name(&source.source), detail: error.as_str().into(), status: t(english, "Wiederholung blockiert", "Retry blocked").into(), severity: 2 });
            }
        }
        ui.set_results(ModelRc::new(VecModel::from(rows)));
        ui.set_progress_done(report.progress.processed() as i32);
        ui.set_progress_total(report.progress.total as i32);
        ui.set_result_summary(format!("{} {} · {} {} · {} {}", report.progress.successful, t(english, "erfolgreich", "succeeded"), report.progress.failed, t(english, "fehlgeschlagen", "failed"), report.progress.not_run, t(english, "offen", "not run")).into());
        self.status(if report.cancelled { t(english, "Auftrag abgebrochen – erfolgreiche Ausgaben bleiben erhalten.", "Job cancelled – successful outputs retained.") } else { t(english, "Auftrag abgeschlossen.", "Job finished.") });
    }

    fn new_job(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() { return; }
        self.report = None;
        self.invalidate_check();
        self.files.clear();
        self.thumbnails.clear();
        self.archive_requested = self.prefs.move_original;
        self.preview_profile = 0;
        self.return_page = IMAGES;
        self.job.clear_sources();
        if let Err(error) = self.rebuild_job() {
            self.status(error.to_string());
            return;
        }
        ui.set_worker_failed(false);
        ui.set_selected(-1);
        ui.set_page(IMAGES);
        ui.set_review_rows(ModelRc::new(VecModel::<TextRow>::default()));
        ui.set_results(ModelRc::new(VecModel::<TextRow>::default()));
        ui.set_result_summary("".into());
        ui.set_progress_done(0);
        ui.set_progress_total(0);
        Self::clear_preview(&ui);
        self.render_files(&ui);
        self.status(t(self.prefs.english, "Neuer Auftrag.", "New job."));
    }

    pub(crate) fn close_requested(&self) -> bool {
        if self.execution_receiver.is_some() {
            self.cancel.store(true, Ordering::Relaxed);
            self.status(t(self.prefs.english, "Abbruch angefordert – Abschluss abwarten.", "Cancellation requested – wait for completion."));
            false
        } else {
            true
        }
    }

    fn open_draft(&mut self, index: i32, template: bool) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || ui.get_edit_open() || self.report.is_some() { return; }
        let (target, config) = if index < 0 && template && ui.get_page() == PROFILES {
            if self.prefs.profiles.len() >= MAX_PROFILES { return; }
            let config = OutputProfile { name: t(self.prefs.english, "Neues Profil", "New profile").into(), settings: self.prefs.settings.clone(), ..Default::default() };
            (Target::New, config)
        } else if index == -1 && !template && ui.get_page() == PREVIEW {
            let Some(key) = self.current_key(&ui) else { return; };
            let Some(config) = self.job.output(&key).map(|p| p.config().clone()) else { return; };
            let Ok(source) = usize::try_from(ui.get_selected()) else { return; };
            (Target::Single(source, self.preview_profile), config)
        } else {
            let Ok(index) = usize::try_from(index) else { return; };
            if template && ui.get_page() == PROFILES {
                let Some(config) = self.saved_profile(index) else { return; };
                (Target::Template(index), config)
            } else if !template && ui.get_page() == OUTPUTS {
                let Some(config) = self.profile_ids.get(index).and_then(|id| self.job.profile(*id)).cloned() else { return; };
                (Target::Work(index), config)
            } else { return; }
        };
        ui.set_draft_subfolder(config.subfolder);
        ui.set_draft_category_allowed(matches!(target, Target::New | Target::Template(1..) | Target::Work(1..) | Target::Single(_, 1..)));
        ui.set_draft_name(config.name.as_str().into());
        ui.set_draft_width(config.settings.width.to_string().into());
        ui.set_draft_height(config.settings.height.to_string().into());
        ui.set_draft_quality(config.settings.quality.to_string().into());
        ui.set_draft_format(format_index(config.settings.format));
        ui.set_draft_resize(resize_index(config.settings.resize));
        ui.set_draft_suffix(config.suffix.as_str().into());
        ui.set_draft_upscale(config.settings.upscale);
        ui.set_draft_lossless(config.settings.lossless);
        let [r, g, b] = config.settings.background;
        ui.set_draft_background(format!("{r:02X}{g:02X}{b:02X}").into());
        ui.set_draft_name_editable(matches!(target, Target::New | Target::Template(1..)));
        ui.set_draft_deletable(matches!(target, Target::Template(1..)));
        ui.set_draft_template(template);
        ui.set_draft_apply(false);
        ui.set_draft_can_apply(matches!(target, Target::Template(_)) && !self.files.is_empty());
        ui.set_edit_error("".into());
        ui.set_delete_confirm(false);
        self.draft = Some(Draft { target, config });
        self.render_draft_folder(&ui);
        ui.set_edit_open(true);
    }

    pub(super) fn render_draft_folder(&self, ui: &MainWindow) {
        let text = self.draft.as_ref().and_then(|d| d.config.output.as_deref())
            .map(display_path)
            .unwrap_or_else(|| t(self.prefs.english, "Standard-Zielordner", "Default output folder").into());
        ui.set_draft_folder(text.into());
    }

    fn save_draft(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || !ui.get_edit_open() { return; }
        let Some(draft) = &self.draft else { return; };
        let target = draft.target;
        let mut config = draft.config.clone();
        let result = (|| -> processing::Result<()> {
            config.name = ui.get_draft_name().trim().to_owned();
            config.subfolder = ui.get_draft_category_allowed() && ui.get_draft_subfolder();
            config.settings.width = ui.get_draft_width().trim().parse()?;
            config.settings.height = ui.get_draft_height().trim().parse()?;
            config.settings.quality = ui.get_draft_quality().trim().parse()?;
            config.settings.format = format_from(ui.get_draft_format())?;
            config.settings.resize = resize_from(ui.get_draft_resize())?;
            config.settings.upscale = ui.get_draft_upscale();
            config.settings.lossless = ui.get_draft_lossless();
            config.settings.background = background_from(ui.get_draft_background().as_str())?;
            config.suffix = ui.get_draft_suffix().to_string();
            preferences::validate_profile(&config)?;
            if matches!(target, Target::New | Target::Template(1..)) &&
                self.prefs.profiles.iter().enumerate().any(|(i, p)| {
                    !matches!(target, Target::Template(index) if index == i + 1) && p.name.eq_ignore_ascii_case(&config.name)
                }) {
                return Err("Profile name already exists".into());
            }
            match target {
                Target::Work(index) => self.job.override_profile(*self.profile_ids.get(index).ok_or("Unknown job profile")?, config)?,
                Target::Single(source, index) => {
                    let key = OutputKey {
                        source: self.files.get(source).ok_or("Unknown source")?.clone(),
                        profile: *self.profile_ids.get(index).ok_or("Unknown job profile")?,
                    };
                    self.job.override_output(&key, config)?;
                }
                Target::Template(0) => {
                    if ui.get_draft_apply() {
                        let mut working = config.clone();
                        working.output = None;
                        self.job.override_profile(*self.profile_ids.first().ok_or("Unknown job profile")?, working)?;
                    }
                    self.prefs.settings = config.settings;
                    self.prefs.quick_suffix = config.suffix;
                    self.prefs.selected_preset = None;
                    if config.output.is_some() {
                        self.prefs.output = config.output;
                    }
                }
                Target::Template(index) => {
                    if ui.get_draft_apply() {
                        self.job.override_profile(*self.profile_ids.get(index).ok_or("Unknown job profile")?, config.clone())?;
                    }
                    *self.prefs.profiles.get_mut(index - 1).ok_or("Unknown template")? = config;
                }
                Target::New => {
                    if self.prefs.profiles.len() >= MAX_PROFILES { return Err("Profile limit".into()); }
                    config.enabled = false;
                    let id = self.job.add_profile(&config)?;
                    self.prefs.profiles.push(config);
                    self.profile_ids.push(id);
                }
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.draft = None;
                ui.set_edit_open(false);
                ui.set_delete_confirm(false);
                self.invalidate_check();
                self.sync_active();
                Self::clear_preview(&ui);
                self.render_profiles(&ui);
                self.render_locations(&ui);
                self.render_workflow(&ui);
                self.status(t(self.prefs.english, "Profil übernommen.", "Profile applied."));
                if !matches!(target, Target::Work(_) | Target::Single(_, _)) { self.save_preferences(); }
                if ui.get_page() == PREVIEW { self.start_preview(); }
            }
            Err(error) => ui.set_edit_error(error.to_string().into()),
        }
    }

    fn delete_template(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || !ui.get_edit_open() || !ui.get_delete_confirm() { return; }
        let Some(Draft { target: Target::Template(index), .. }) = &self.draft else { return; };
        let index = *index;
        if index == 0 || index >= self.profile_ids.len() { return; }
        self.job.remove_profile(self.profile_ids.remove(index));
        self.prefs.remove_profile(index - 1);
        self.preview_profile = 0;
        self.draft = None;
        ui.set_edit_open(false);
        ui.set_delete_confirm(false);
        self.invalidate_check();
        self.sync_active();
        Self::clear_preview(&ui);
        self.render_profiles(&ui);
        self.render_workflow(&ui);
        self.save_preferences();
    }

    fn reset_preferences(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return; };
        if ui.get_busy() || !ui.get_settings_open() || !ui.get_reset_confirm() || self.report.is_some() { return; }
        let mut prefs = Preferences::default();
        prefs.initialize_export_mode();
        // Explicit reset removes only this product's known preference files.
        // Images, export files, program files and other tools remain untouched.
        if let Err(error) = Preferences::remove_local() {
            self.status(error.to_string());
            return;
        }
        self.prefs = prefs;
        self.prefs_writable = true;
        self.archive_requested = false;
        self.preview_profile = 0;
        ui.set_english(self.prefs.english);
        ui.set_recursive(self.prefs.recursive);
        ui.set_settings_open(false);
        ui.set_reset_confirm(false);
        self.invalidate_check();
        Self::clear_preview(&ui);
        if let Err(error) = self.rebuild_job() {
            self.status(error.to_string());
            return;
        }
        ui.set_page(IMAGES);
        self.render_files(&ui);
        self.render_locations(&ui);
        self.render_workflow(&ui);
        self.render_updates();
        self.status(t(self.prefs.english, "Einstellungen zurückgesetzt.", "Settings reset."));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn localized_collision_preserves_name_and_removes_display_prefix() {
        let finding = Finding {
            scope: Scope::Job,
            code: Code::NameCollision,
            detail: r"\\?\C:\output\image.webp: a numbered name will be reserved at export".into(),
            blocking: false,
        };
        let row = finding_row(&finding, false);
        assert!(row.title.as_str().contains("Namenskonflikt"));
        assert!(row.detail.as_str().contains(r"C:\output\image.webp"));
        assert!(!row.detail.as_str().contains(r"\\?\"));
        assert!(!row.detail.as_str().contains("reserved"));
        assert_eq!(row.severity, 1);
        assert_eq!(display_path(Path::new(r"\\?\UNC\server\share\image.webp")), r"\\server\share\image.webp");
    }
    #[test]
    fn editor_indices_preserve_original_enum_values() {
        for mode in [Resize::Original, Resize::Fit, Resize::Crop, Resize::Manual, Resize::Pad] {
            assert_eq!(resize_from(resize_index(mode)).unwrap(), mode);
        }
        for format in [Format::WebP, Format::Jpeg, Format::Png] {
            assert_eq!(format_from(format_index(format)).unwrap(), format);
        }
        assert!(resize_from(-1).is_err());
        assert!(format_from(3).is_err());
    }
    #[test]
    fn editor_validates_rgb() {
        assert_eq!(background_from("#11CCEE").unwrap(), [17, 204, 238]);
        assert!(background_from("abc").is_err());
        assert!(background_from("GG0000").is_err());
    }
}
