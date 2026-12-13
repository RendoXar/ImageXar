use crate::{chrome, theme};
use imagexar::preferences::{self, Preferences, Preset, PresetChoice, BUILTIN_PRESETS};
use eframe::egui::{self, ColorImage, RichText, TextureHandle};
use image::DynamicImage;
use imagexar::processing::{self, CropSelection, Format, Resize, Settings, EXTENSIONS, MAX_EDGE};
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
enum Language { German, English }

impl Language {
    fn t<'a>(self, de: &'a str, en: &'a str) -> &'a str {
        match self { Self::German => de, Self::English => en }
    }
}

struct PreviewData {
    original: ColorImage,
    output: processing::Result<(ColorImage, (u32,u32), u64)>,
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
    Preview(processing::Result<PreviewData>),
    Progress { done: usize, total: usize, name: String, error: bool, moved: Option<PathBuf> },
    Finished { successful: usize, failed: usize, cancelled: bool },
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
    cancel: Arc<AtomicBool>,
    progress: (usize, usize),
    status: String,
    status_error: bool,
    results: Vec<(String, bool)>,
    banner: Option<TextureHandle>,
    thumbs: HashMap<PathBuf, Option<Thumb>>,
    thumb_receiver: Option<ThumbReceiver>,
    thumb_next: Option<PathBuf>,
    preview_requested: bool,
    preview_due: Option<Instant>,
    zoom: Option<bool>,
    prefs: Preferences,
    move_original: bool,
    preset_name: String,
    edit_preset: Option<usize>,
    preset_dialog: bool,
    confirm_move: bool,
    crops: HashMap<PathBuf,CropSelection>,
    crop_dirty: bool,
    confirm_reset: bool,
    preferences_unsaved: bool,
    selected_preset: Option<PresetChoice>,
    system_settings: bool,
    updating:bool,
    updater: crate::updater::Updater,
}

impl Default for ImageXar {
    fn default() -> Self {
        let (prefs, status) = match Preferences::load() {
            Ok(p) => (p, String::new()),
            Err(e) => (Preferences::default(), format!("Settings could not be loaded: {e}")),
        };
        let status_error = !status.is_empty();
        Self {
            language: if prefs.english {Language::English} else {Language::German}, files: Vec::new(), selected: None,
            output: prefs.output.clone(), settings: prefs.settings.clone(), recursive: prefs.recursive,
            preview: None, receiver: None, cancel: Arc::new(AtomicBool::new(false)),
            progress: (0, 0), status, status_error, results: Vec::new(),
            banner: None, thumbs: HashMap::new(), thumb_receiver: None, thumb_next: None,
            preview_requested: false, preview_due: None, zoom: None,
            selected_preset:prefs.selected_preset.clone(),
            move_original:prefs.move_original,
            prefs, preset_name: String::new(), edit_preset: None,
            preset_dialog: false, confirm_move: false,
            crops: HashMap::new(), crop_dirty: false, confirm_reset: false,
            preferences_unsaved: false,
            system_settings:false,updating:false,updater:Default::default(),
        }
    }
}

fn filename(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

fn size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 { format!("{:.1} MB", bytes as f64 / 1048576.0) }
    else if bytes >= 1024 { format!("{:.1} KB", bytes as f64 / 1024.0) }
    else { format!("{bytes} B") }
}

fn preview_image(img: &DynamicImage) -> ColorImage {
    let thumb = img.thumbnail(1200, 1200).to_rgba8();
    ColorImage::from_rgba_unmultiplied([thumb.width() as usize, thumb.height() as usize], thumb.as_raw())
}

fn make_preview(path: &Path, settings: &Settings,crop:CropSelection) -> processing::Result<PreviewData> {
    let (source, input_bytes) = processing::load(path)?;
    let output=(||->processing::Result<_>{
        let transformed=processing::transform_with_crop(&source,settings,crop)?;
        let encoded=processing::encode(&transformed,settings)?;
        let output=image::load_from_memory(&encoded)?;
        Ok((preview_image(&output),(output.width(),output.height()),encoded.len() as u64))
    })();
    Ok(PreviewData {
        original:preview_image(&source),output,
        original_size:(source.width(),source.height()),input_bytes,
    })
}

fn folder_images(root: &Path, recursive: bool, limit: usize) -> Vec<PathBuf> {
    let mut result = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            if result.len() >= limit { return result; }
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_file() && processing::supported(&entry.path()) { result.push(entry.path()); }
            else if recursive && kind.is_dir() { dirs.push(entry.path()); }
        }
    }
    result.sort();
    result
}

impl ImageXar {
    fn busy(&self) -> bool { self.receiver.is_some() }

    fn set_status(&mut self, text: impl Into<String>, error: bool) {
        self.status = text.into();
        self.status_error = error;
    }

    fn add_files(&mut self, paths: Vec<PathBuf>) {
        let mut count = 0;
        for path in paths {
            if self.files.len() >= MAX_FILES { break; }
            if !processing::supported(&path) || !fs::symlink_metadata(&path).is_ok_and(|m|m.is_file()) { continue; }
            let path = path.canonicalize().unwrap_or(path);
            if !self.files.contains(&path) { self.files.push(path); count += 1; }
        }
        if self.selected.is_none() && !self.files.is_empty() {
            self.selected = Some(0);
            self.preview = None;
            self.preview_requested = true;
            self.preview_due = None;
        }
        let l = self.language;
        self.set_status(format!("{count} {}", l.t("Bilder hinzugefügt", "images added")), false);
    }

    fn remove_selected(&mut self) {
        if let Some(i) = self.selected {
            let removed = self.files.remove(i);
            self.thumbs.remove(&removed);
            self.crops.remove(&removed);self.crop_dirty=false;
            self.selected = if self.files.is_empty() { None } else { Some(i.min(self.files.len()-1)) };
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
        match self.prefs.save(){
            Ok(())=>self.preferences_unsaved=false,
            Err(e)=>{
                self.preferences_unsaved=true;
                self.set_status(format!("{}: {e}", self.language.t("Einstellungen nicht gespeichert","Settings not saved")), true);
            }
        }
    }

    fn conversion_preferences_changed(&self)->bool{
        self.prefs.settings!=self.settings || self.prefs.recursive!=self.recursive
            || self.prefs.selected_preset!=self.selected_preset || self.prefs.move_original!=self.move_original
    }

    fn choose_archive(&mut self) -> bool {
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.prefs.archive = Some(dir);
            self.save_preferences();
            true
        } else { false }
    }

    fn choose_output(&mut self) -> bool {
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.output = Some(dir);
            self.save_preferences();
            true
        } else { false }
    }

    // Coalesce rapid settings edits instead of encoding each intermediate value.
    fn queue_preview(&mut self) {
        self.zoom = None;
        self.crop_dirty = true;
        self.preview_requested = self.selected.is_some();
        self.preview_due = self.preview_requested.then(|| Instant::now()+Duration::from_millis(220));
    }

    fn preview_error(&self, error: &str) -> String {
        match error {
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
        if self.busy() { return; }
        let Some(path) = self.selected.and_then(|i| self.files.get(i)).cloned() else { return };
        let settings = self.settings.clone();
        let crop=self.crops.get(&path).copied().unwrap_or_default();
        let (tx, rx) = mpsc::channel();
        self.receiver = Some(rx);
        self.preview_requested = false;
        self.preview_due = None;
        self.zoom = None;
        self.crop_dirty=true;
        self.progress = (0, 0);
        self.set_status(self.language.t("Vorschau wird erstellt …", "Generating preview …"), false);
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(Event::Preview(make_preview(&path, &settings,crop)));
            ctx.request_repaint();
        });
    }

    // Choose all destinations before asking for consent to relocate originals.
    fn request_batch(&mut self, ctx:&egui::Context){
        if self.busy() || self.files.is_empty(){return;}
        if self.output.as_ref().is_none_or(|p|!p.is_dir()) && !self.choose_output(){return;}
        if self.move_original{
            if self.prefs.archive.as_ref().is_none_or(|p|!p.is_dir()) && !self.choose_archive(){return;}
            self.confirm_move=true;
        }else{self.start_batch(ctx);}
    }

    fn start_batch(&mut self, ctx: &egui::Context) {
        if self.busy() || self.files.is_empty() { return; }
        let Some(output) = self.output.clone() else { return };
        if !output.is_dir() {
            self.set_status(self.language.t("Zielordner nicht verfügbar.","Output folder unavailable."),true);
            return;
        }
        let archive = if self.move_original {
            let Some(archive) = self.prefs.archive.clone() else {return;};
            if !archive.is_dir(){
                self.set_status(self.language.t("Originalordner nicht verfügbar.","Original destination unavailable."),true);
                return;
            }
            if archive.canonicalize().ok() == output.canonicalize().ok() {
                self.set_status(self.language.t("Ausgabe und Originale benötigen unterschiedliche Ordner.","Output and originals need different folders."),true);
                return;
            }
            Some(archive)
        } else {None};
        let paths = self.files.clone();
        let crops=self.crops.clone();
        let settings = self.settings.clone();
        let (tx, rx) = mpsc::channel();
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        self.receiver = Some(rx);
        self.results.clear();
        self.preview_requested=false;self.preview_due=None;
        self.progress = (0, paths.len());
        self.set_status(self.language.t("Konvertierung läuft …", "Converting …"), false);
        let ctx = ctx.clone();
        thread::spawn(move || {
            let total = paths.len();
            let (mut successful, mut failed) = (0, 0);
            for (i, path) in paths.iter().enumerate() {
                if cancel.load(Ordering::Relaxed) { break; }
                let (name, error, moved) = match processing::export_with_crop(path, &output, archive.as_deref(), &settings,crops.get(path).copied().unwrap_or_default()) {
                    Ok(out) => {
                        if let Some(error) = out.move_error {
                            failed += 1;
                            (format!("{} → {} | {error}", filename(path),out.output.display()),true,None)
                        } else {
                            successful += 1;
                            let moved=out.original.as_ref().map(|_|path.clone());
                            let name=if let Some(original)=out.original {
                                format!("{} · → {}",filename(&out.output),original.display())
                            } else {filename(&out.output)};
                            (name,false,moved)
                        }
                    }
                    Err(e) => { failed += 1; (format!("{}: {e}", filename(path)), true,None) }
                };
                if tx.send(Event::Progress { done: i + 1, total, name, error, moved }).is_err() { return; }
                ctx.request_repaint();
            }
            let _ = tx.send(Event::Finished {
                successful, failed, cancelled: cancel.load(Ordering::Relaxed) && successful + failed < total,
            });
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        loop {
            let Some(rx) = &self.receiver else { break };
            match rx.try_recv() {
                Ok(Event::Preview(result)) => {
                    self.receiver = None;
                    match result {
                        Ok(p) => {
                            let (output,output_size,output_bytes)=match p.output {
                                Ok((image,dims,bytes))=>{
                                    self.set_status(self.language.t("Vorschau bereit","Preview ready"),false);
                                    (Some(ctx.load_texture("output",image,egui::TextureOptions::LINEAR)),dims,bytes)
                                }
                                Err(e)=>{let message=self.preview_error(&e.to_string());self.set_status(message,true);(None,(0,0),0)}
                            };
                            self.preview = Some(Preview {
                                original: ctx.load_texture("original", p.original, egui::TextureOptions::LINEAR),
                                output, original_size:p.original_size, output_size,
                                input_bytes:p.input_bytes,output_bytes,
                            });
                            self.crop_dirty=false;
                        }
                        Err(e) => { self.preview=None; self.crop_dirty=false; let message=self.preview_error(&e.to_string());self.set_status(message,true); }
                    }
                }
                Ok(Event::Progress { done, total, name, error, moved }) => {
                    self.progress = (done, total);
                    self.results.push((name, error));
                    if let Some(path)=moved {
                        self.files.retain(|p|p!=&path);
                        self.thumbs.remove(&path);self.crops.remove(&path);
                        self.selected=if self.files.is_empty(){None}else{Some(0)};
                        self.preview=None;self.zoom=None;self.crop_dirty=false;self.preview_requested=false;
                    }
                }
                Ok(Event::Finished { successful, failed, cancelled }) => {
                    self.receiver = None;
                    let l = self.language;
                    let state = if cancelled { l.t("Abgebrochen", "Cancelled") } else { l.t("Abgeschlossen", "Finished") };
                    self.set_status(format!("{state}: {successful} {}, {failed} {}",
                        l.t("exportiert", "exported"), l.t("Fehler", "errors")), failed > 0);
                    if self.selected.is_some() && (self.preview.is_none() || self.crop_dirty) {self.queue_preview();}
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.receiver = None;
                    self.set_status(self.language.t("Verarbeitung unerwartet beendet.", "Worker stopped unexpectedly."), true);
                }
            }
        }
    }

    // Only visible rows request thumbnails; one bounded decoder worker at a time.
    fn poll_thumbnail(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.thumb_receiver else { return };
        match rx.try_recv() {
            Ok((path, data)) => {
                self.thumb_receiver = None;
                if self.files.contains(&path) {
                    let thumb = data.map(|d| Thumb {
                        texture: ctx.load_texture("file-thumbnail", d.image, egui::TextureOptions::LINEAR),
                        dimensions: d.dimensions, bytes: d.bytes,
                    });
                    self.thumbs.insert(path, thumb);
                }
            }
            Err(TryRecvError::Disconnected) => { self.thumb_receiver = None; }
            Err(TryRecvError::Empty) => {}
        }
    }

    fn start_thumbnail(&mut self, ctx: &egui::Context) {
        let Some(path) = self.thumb_next.take() else { return };
        if self.busy() || self.thumb_receiver.is_some() || self.thumbs.contains_key(&path) { return; }
        let (tx, rx) = mpsc::channel();
        self.thumb_receiver = Some(rx);
        let ctx = ctx.clone();
        thread::spawn(move || {
            let data = processing::load(&path).ok().map(|(img, bytes)| {
                let dimensions = (img.width(), img.height());
                let thumb = img.thumbnail(112, 80).to_rgba8();
                let image = ColorImage::from_rgba_unmultiplied([thumb.width() as usize, thumb.height() as usize], thumb.as_raw());
                ThumbData { image, dimensions, bytes }
            });
            let _ = tx.send((path, data));
            ctx.request_repaint();
        });
    }

    fn library(&mut self, ui: &mut egui::Ui) {
        let l = self.language;
        theme::section(ui, "image", l.t("Bilder", "Images"));
        ui.label(RichText::new(format!("{} {}", self.files.len(), l.t("Bilder", "images"))).color(theme::MUTED))
            .on_hover_text(format!("{} {MAX_FILES}", l.t("Maximal", "Maximum")));
        ui.separator();
        ui.add_enabled_ui(!self.busy() && !self.confirm_move && !self.preset_dialog && !self.confirm_reset, |ui| {
            let (r, hit) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 106.0), egui::Sense::click());
            let hovered = hit.hovered() || ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
            let p = ui.painter();
            p.rect_filled(r, 8, if hovered { egui::Color32::from_rgb(15, 41, 49) } else { theme::FIELD });
            dashed_border(p, r.shrink(1.0), theme::CYAN);
            theme::symbol(p, egui::Rect::from_center_size(egui::pos2(r.center().x,r.top()+28.0),egui::vec2(28.0,28.0)), "upload", theme::TEXT);
            p.text(egui::pos2(r.center().x,r.top()+63.0),egui::Align2::CENTER_CENTER,
                l.t("Bilder hier ablegen", "Drop images here"),egui::FontId::proportional(14.0),theme::TITLE);
            p.text(egui::pos2(r.center().x,r.top()+82.0),egui::Align2::CENTER_CENTER,
                l.t("oder auswählen", "or browse"),egui::FontId::proportional(12.0),theme::MUTED);
            if hit.clicked() {
                if let Some(paths) = rfd::FileDialog::new().add_filter(l.t("Bilder", "Images"), EXTENSIONS).pick_files() {
                    self.add_files(paths);
                }
            }
            if ui.add_sized([ui.available_width(), 34.0], egui::Button::new(l.t("Ordner hinzufügen", "Add folder"))).clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.add_files(folder_images(&dir, self.recursive, MAX_FILES - self.files.len()));
                }
            }
            ui.checkbox(&mut self.recursive, l.t("Unterordner einbeziehen", "Include subfolders"));
            ui.separator();
            ui.horizontal(|ui| {
                if ui.add_enabled(self.selected.is_some(), egui::Button::new(l.t("Entfernen", "Remove"))).clicked() {
                    self.remove_selected();
                }
                if ui.add_enabled(!self.files.is_empty(), egui::Button::new(l.t("Leeren", "Clear"))).clicked() {
                    self.files.clear(); self.thumbs.clear(); self.crops.clear(); self.crop_dirty=false; self.selected = None; self.preview = None;
                    self.preview_requested = false; self.preview_due=None; self.zoom = None;
                }
            });
            egui::ScrollArea::vertical().id_salt("files").auto_shrink([false, false])
                .show_rows(ui, 60.0, self.files.len(), |ui, range| {
                    for i in range {
                        let path = &self.files[i];
                        if !self.thumbs.contains_key(path) && self.thumb_next.is_none() {
                            self.thumb_next = Some(path.clone());
                        }
                        let thumb = self.thumbs.get(path).and_then(|v| v.as_ref());
                        let (r, hit) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 60.0), egui::Sense::click());
                        let hit = hit.on_hover_text(path.display().to_string());
                        let selected = self.selected == Some(i);
                        let p = ui.painter();
                        p.rect(r, 7, if selected || hit.hovered() { egui::Color32::from_rgb(25, 38, 45) } else { egui::Color32::from_rgb(24, 30, 35) },
                            egui::Stroke::new(1.0_f32, if selected { theme::CYAN } else { theme::BORDER }), egui::StrokeKind::Inside);
                        let image_rect = egui::Rect::from_min_size(r.min + egui::vec2(8.0, 8.0), egui::vec2(62.0, 44.0));
                        p.rect_filled(image_rect,4,theme::FIELD);
                        if let Some(t) = thumb {
                            let s = t.texture.size_vec2();
                            let scale = (image_rect.width()/s.x).min(image_rect.height()/s.y);
                            let dst = egui::Rect::from_center_size(image_rect.center(),s*scale);
                            p.image(t.texture.id(),dst,egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(1.0,1.0)),egui::Color32::WHITE);
                        } else {
                            theme::symbol(p, image_rect.shrink(13.0), "image", theme::MUTED);
                        }
                        let text_rect=egui::Rect::from_min_max(egui::pos2(image_rect.right()+9.0,r.top()+4.0),r.max-egui::vec2(7.0,4.0));
                        let text_p=p.with_clip_rect(text_rect.intersect(ui.clip_rect()));
                        text_p.text(egui::pos2(text_rect.left(),r.top()+21.0),egui::Align2::LEFT_CENTER,filename(path),
                            egui::FontId::proportional(13.0),theme::TITLE);
                        let info=thumb.map(|t|format!("{} × {} · {}",t.dimensions.0,t.dimensions.1,size(t.bytes)))
                            .unwrap_or_else(||path.extension().unwrap_or_default().to_string_lossy().to_uppercase());
                        text_p.text(egui::pos2(text_rect.left(),r.top()+41.0),egui::Align2::LEFT_CENTER,info,
                            egui::FontId::proportional(11.0),theme::MUTED);
                        if hit.clicked() && !selected {
                            self.selected=Some(i); self.preview=None; self.preview_requested=true; self.preview_due=None; self.zoom=None;
                        }
                    }
                });
        });
    }

    fn options(&mut self, ui: &mut egui::Ui) {
        let l = self.language;
        let old = self.settings.clone();
        // A quiet overlay keeps the full content width and remains draggable.
        let scroll = &mut ui.spacing_mut().scroll;
        *scroll = egui::style::ScrollStyle::floating();
        scroll.bar_width=5.0;
        scroll.floating_width=1.5;
        scroll.bar_inner_margin=2.0;
        scroll.foreground_color=false;
        scroll.active_background_opacity=0.0;
        scroll.active_handle_opacity=0.20;
        scroll.interact_background_opacity=0.0;
        scroll.interact_handle_opacity=0.65;
        theme::section(ui, "sliders", l.t("Ausgabe", "Output"));
        ui.separator();
        egui::ScrollArea::vertical().id_salt("options").auto_shrink([false, false]).show(ui, |ui| {
            ui.add_enabled_ui(!self.busy() && !self.confirm_move && !self.preset_dialog && !self.confirm_reset, |ui| {
                ui.label(RichText::new(l.t("Abmessungen", "Dimensions")).font(theme::bold(14.0)));
                let label=if self.settings.resize==Resize::Original {
                    l.t("Original behalten","Keep original size").to_owned()
                }else{
                    self.selected_preset.as_ref().filter(|choice|choice.matches_dimensions(&self.prefs.presets,&self.settings))
                        .map(|choice|choice.label().to_owned()).unwrap_or_else(||l.t("Eigene Abmessungen","Custom dimensions").to_owned())
                };
                egui::ComboBox::from_id_salt("preset").width(ui.available_width())
                    .selected_text(label).show_ui(ui, |ui| {
                        if ui.selectable_label(self.settings.resize==Resize::Original,l.t("Original behalten","Keep original size")).clicked(){
                            self.settings.resize=Resize::Original;
                        }
                        ui.separator();
                        for &(label,w,h) in BUILTIN_PRESETS {
                            let choice=PresetChoice::Standard(label.to_owned());
                            let selected=self.settings.resize!=Resize::Original && self.selected_preset.as_ref()==Some(&choice);
                            if ui.selectable_label(selected,format!("{label} · {w} × {h}")).clicked() {
                                self.selected_preset=Some(choice);
                                self.settings.width=w;self.settings.height=h;
                                if self.settings.resize!=Resize::Manual {self.settings.resize=Resize::Fit;}
                            }
                        }
                        if !self.prefs.presets.is_empty() {ui.separator();}
                        for p in &self.prefs.presets {
                            let choice=PresetChoice::Custom(p.name.clone());
                            let selected=self.settings.resize!=Resize::Original && self.selected_preset.as_ref()==Some(&choice);
                            if ui.selectable_label(selected,format!("{} · {} × {}",p.name,p.width,p.height)).clicked() {
                                self.selected_preset=Some(choice);
                                self.settings.width=p.width;self.settings.height=p.height;
                                if self.settings.resize!=Resize::Manual {self.settings.resize=Resize::Fit;}
                            }
                        }
                    });
                if ui.button(l.t("Eigene Vorlagen verwalten","Manage custom presets")).clicked() {
                    self.preset_dialog=true;self.edit_preset=None;self.preset_name.clear();
                }
                ui.label(RichText::new(l.t("Größenanpassung", "Resize mode")).font(theme::bold(14.0)));
                egui::ComboBox::from_id_salt("resize").width(ui.available_width())
                    .selected_text(resize_label(l, self.settings.resize)).show_ui(ui, |ui| {
                        for mode in [Resize::Original, Resize::Fit, Resize::Crop, Resize::Manual, Resize::Pad] {
                            ui.selectable_value(&mut self.settings.resize, mode, resize_label(l, mode));
                        }
                    });
                if self.settings.resize==Resize::Original {
                    ui.label(RichText::new(l.t("Originalabmessungen je Bild","Original dimensions per image")).small().color(theme::MUTED));
                }else{
                    ui.columns(2, |cols| {
                        cols[0].label(l.t("Breite (px)", "Width (px)"));
                        cols[0].add(egui::DragValue::new(&mut self.settings.width).range(1..=MAX_EDGE));
                        cols[1].label(l.t("Höhe (px)", "Height (px)"));
                        cols[1].add(egui::DragValue::new(&mut self.settings.height).range(1..=MAX_EDGE));
                    });
                    ui.checkbox(&mut self.settings.upscale, l.t("Hochskalierung erlauben", "Allow upscaling"));
                }
                ui.separator();
                ui.label(RichText::new(l.t("Dateiformat", "File format")).font(theme::bold(14.0)));
                egui::ComboBox::from_id_salt("format").width(ui.available_width())
                    .selected_text(self.settings.format.label()).show_ui(ui, |ui| {
                        for format in [Format::WebP, Format::Jpeg, Format::Png] {
                            ui.selectable_value(&mut self.settings.format, format, format.label());
                        }
                    });
                if self.settings.format == Format::WebP {
                    ui.checkbox(&mut self.settings.lossless, l.t("Verlustfrei", "Lossless"));
                }
                if self.settings.format == Format::Jpeg || (self.settings.format == Format::WebP && !self.settings.lossless) {
                    ui.label(RichText::new(l.t("Qualität", "Quality")).font(theme::bold(14.0)));
                    ui.scope(|ui| {
                        let width = (ui.available_width() - 70.0).max(64.0);
                        ui.spacing_mut().slider_width = width;
                        ui.spacing_mut().interact_size.y = 18.0;
                        ui.visuals_mut().selection.bg_fill = theme::CYAN;
                        ui.add(egui::Slider::new(&mut self.settings.quality, 1..=100).suffix(" %").trailing_fill(true));
                    });
                }
                if self.settings.format == Format::Jpeg || self.settings.resize == Resize::Pad {
                    ui.horizontal(|ui| {
                        ui.label(l.t("Hintergrund", "Background"));
                        ui.color_edit_button_srgb(&mut self.settings.background);
                    });
                }
                ui.separator();
                ui.label(RichText::new(l.t("Zielordner", "Output folder")).font(theme::bold(14.0)));
                let path=self.output.as_ref().map(|p|p.display().to_string())
                    .unwrap_or_else(||l.t("Ordner wählen …","Choose folder …").to_owned());
                if ui.add_sized([ui.available_width(),34.0],egui::Button::new(&path).truncate())
                    .on_hover_text(&path).clicked() {self.choose_output();}
                ui.checkbox(&mut self.move_original,l.t("Originale nach Export verschieben","Move originals after export"));
                if self.move_original {
                    let path=self.prefs.archive.as_ref().map(|p|p.display().to_string())
                        .unwrap_or_else(||l.t("Originalordner wählen …","Choose originals folder …").to_owned());
                    if ui.add_sized([ui.available_width(),34.0],egui::Button::new(&path).truncate())
                        .on_hover_text(&path).clicked() {self.choose_archive();}
                    ui.label(RichText::new(l.t("Erst nach erfolgreicher Prüfung.","Only after successful verification.")).small().color(theme::MUTED));
                }
                ui.separator();
                ui.collapsing(l.t("Weitere Informationen", "More information"), |ui| {
                    ui.label(l.t("Originale bleiben unverändert, sofern Verschieben deaktiviert ist. Namenskonflikte werden nummeriert. Metadaten werden nicht übernommen.", "Originals remain unchanged unless moving is enabled. Conflicting names are numbered. Source metadata is not copied."));
                    ui.label(l.t("Animationen: nur erstes Bild. Ausgabe: 8 Bit pro Kanal.", "Animations: first frame only. Output: 8 bits per channel."));
                });
            });
        });
        if self.selected_preset.as_ref().is_some_and(|choice|!choice.matches_dimensions(&self.prefs.presets,&self.settings)) {
            self.selected_preset=None;
        }
        if old != self.settings { self.queue_preview(); }
    }

    fn preset_window(&mut self, ctx:&egui::Context) {
        if !self.preset_dialog {return;}
        let l=self.language;
        let previous_settings=self.settings.clone();
        let mut open=true;
        let mut save=false;
        let mut delete=false;
        egui::Window::new(l.t("Eigene Abmessungen","Custom dimensions")).open(&mut open)
            .collapsible(false).resizable(true).default_width(400.0).show(ctx,|ui|{
            ui.label(l.t("Vorlage zum Bearbeiten auswählen oder neue anlegen.","Select a preset to edit or create a new one."));
            egui::ScrollArea::vertical().max_height(190.0).show(ui,|ui|{
                for (i,p) in self.prefs.presets.iter().enumerate() {
                    if ui.selectable_label(self.edit_preset==Some(i),format!("{} · {} × {}",p.name,p.width,p.height)).clicked() {
                        self.edit_preset=Some(i);self.preset_name=p.name.clone();
                        self.selected_preset=Some(PresetChoice::Custom(p.name.clone()));
                        self.settings.width=p.width;self.settings.height=p.height;
                        self.settings.resize=Resize::Fit;self.crop_dirty=true;self.zoom=None;
                    }
                }
            });
            if ui.button(l.t("+ Neue Vorlage","+ New preset")).clicked() {
                self.edit_preset=None;self.preset_name.clear();
            }
            ui.separator();
            ui.label(l.t("Name","Name"));
            ui.text_edit_singleline(&mut self.preset_name);
            let before=(self.settings.width,self.settings.height);
            ui.columns(2,|cols|{
                cols[0].label(l.t("Breite (px)","Width (px)"));
                cols[0].add(egui::DragValue::new(&mut self.settings.width).range(1..=MAX_EDGE));
                cols[1].label(l.t("Höhe (px)","Height (px)"));
                cols[1].add(egui::DragValue::new(&mut self.settings.height).range(1..=MAX_EDGE));
            });
            if before!=(self.settings.width,self.settings.height) {self.crop_dirty=true;self.zoom=None;}
            ui.horizontal(|ui|{
                if ui.add(theme::primary(l.t("Speichern","Save"))).clicked(){save=true;}
                if ui.add_enabled(self.edit_preset.is_some(),egui::Button::new(l.t("Löschen","Delete"))).clicked(){delete=true;}
            });
        });
        if save {
            let p=Preset{name:self.preset_name.trim().to_owned(),width:self.settings.width,height:self.settings.height};
            if let Err(e)=preferences::validate(&p){self.set_status(e.to_string(),true);}
            else if self.prefs.presets.iter().enumerate().any(|(i,x)|Some(i)!=self.edit_preset&&x.name.eq_ignore_ascii_case(&p.name)){
                self.set_status(l.t("Vorlagenname bereits vorhanden.","Preset name already exists."),true);
            } else {
                self.selected_preset=Some(PresetChoice::Custom(p.name.clone()));
                if let Some(i)=self.edit_preset {self.prefs.presets[i]=p;}
                else {self.prefs.presets.push(p);self.edit_preset=Some(self.prefs.presets.len()-1);}
                self.save_preferences();
            }
        }
        if delete {
            if let Some(i)=self.edit_preset.take(){
                let removed=self.prefs.presets.remove(i);
                if self.selected_preset.as_ref()==Some(&PresetChoice::Custom(removed.name)){self.selected_preset=None;}
                self.preset_name.clear();self.save_preferences();
            }
        }
        self.preset_dialog=open;
        if self.selected_preset.as_ref().is_some_and(|choice|!choice.matches_dimensions(&self.prefs.presets,&self.settings)){
            self.selected_preset=None;
        }
        if previous_settings != self.settings {self.queue_preview();}
    }

    fn center(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let l = self.language;
        ui.horizontal(|ui| {
            theme::section(ui, "image", l.t("Vorschau", "Preview"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(self.selected.is_some() && !self.busy() && !self.confirm_move && !self.preset_dialog && !self.confirm_reset,
                    egui::Button::new(if self.preview.is_some() {
                        l.t("Vorschau aktualisieren", "Refresh preview")
                    } else { l.t("Vorschau erstellen", "Generate preview") })).clicked() {
                    self.start_preview(ctx);
                }
            });
        });
        ui.separator();
        let height = (ui.available_height() * 0.58).clamp(150.0, 520.0);
        let format = if self.settings.format == Format::Png || self.settings.lossless && self.settings.format == Format::WebP {
            self.settings.format.label().to_owned()
        } else { format!("{}, {} %",self.settings.format.label(),self.settings.quality) };
        let mut zoom = None;
        let manual=self.settings.resize==Resize::Manual;
        let selected=self.selected.and_then(|i|self.files.get(i)).cloned();
        let mut crop=selected.as_ref().and_then(|p|self.crops.get(p)).copied().unwrap_or_default();
        let previous=crop;
        let can_edit=!self.busy()&&!self.confirm_move&&!self.preset_dialog&&!self.confirm_reset;
        ui.columns(2, |cols| {
            let p = self.preview.as_ref();
            if manual {
                if let Some(p)=p {
                    crop_editor(&mut cols[0],&p.original,p.original_size,&self.settings,&mut crop,height,l,can_edit);
                } else {
                    image_panel(&mut cols[0],l.t("Original","Original"),None,height,l.t("Bild auswählen","Select an image"));
                }
            } else if image_panel(&mut cols[0], l.t("Original", "Original"),
                p.map(|p| (&p.original, p.original_size)), height,
                if self.selected.is_some() { l.t("Vorschau erstellen", "Generate preview") } else { l.t("Bild auswählen", "Select an image") }) { zoom=Some(false); }
            let output=p.filter(|_|!self.crop_dirty).and_then(|p|p.output.as_ref().map(|t|(t,p.output_size)));
            if image_panel(&mut cols[1], &format!("{} ({format})",l.t("Ausgabe","Output")),
                output, height, if self.selected.is_none(){l.t("Bild auswählen","Select an image")}else if self.busy()&&self.progress.1==0 {l.t("Vorschau wird erstellt …","Generating preview …")}else if self.preview_requested {l.t("Vorschau wird aktualisiert …","Updating preview …")}else{l.t("Vorschau aktualisieren","Refresh preview")}) { zoom=Some(true); }
        });
        if manual && crop!=previous {
            if let Some(path)=selected{self.crops.insert(path,crop);}
            self.queue_preview();
        }
        if zoom.is_some() { self.zoom=zoom; }
        ui.add_space(6.0);
        ui.columns(3, |cols| {
            let p = self.preview.as_ref();
            let out=p.filter(|p|!self.crop_dirty && p.output.is_some());
            metric(&mut cols[0], l.t("Originaldatei", "Original size"), p.map(|p| size(p.input_bytes)),
                p.map(|p|format!("{} × {} px",p.original_size.0,p.original_size.1)), theme::TEXT,"file");
            metric(&mut cols[1], l.t("Ausgabedatei", "Output size"), out.map(|p| size(p.output_bytes)),
                out.map(|p|format!("{} × {} px",p.output_size.0,p.output_size.1)), theme::TEXT,"file");
            let saving = out.filter(|p| p.input_bytes > 0).map(|p| 100.0 - p.output_bytes as f64 / p.input_bytes as f64 * 100.0);
            metric(&mut cols[2], l.t("Ersparnis", "Savings"), saving.map(|x| format!("{x:.1} %")),
                out.map(|p|if p.input_bytes>=p.output_bytes {size(p.input_bytes-p.output_bytes)} else {format!("+{}",size(p.output_bytes-p.input_bytes))}),
                match saving { Some(x) if x < 0.0 => theme::WARNING, Some(_) => theme::SUCCESS, None => theme::MUTED },"chart");
        });
        ui.separator();
        theme::section(ui, "chart", l.t("Ergebnisse", "Results"));
        egui::ScrollArea::vertical().id_salt("results").auto_shrink([false, false]).show(ui, |ui| {
            if self.results.is_empty() {
                ui.label(RichText::new(if self.files.is_empty() { l.t("Noch kein Export ausgeführt.", "No export yet.") } else { l.t("Bereit zur Konvertierung. Wähle einen Zielordner und starte den Export.", "Ready to convert. Select an output folder and start export.") }).color(theme::MUTED));
            }
            for (name, error) in &self.results {
                ui.label(RichText::new(name).color(if *error { theme::ERROR } else { theme::SUCCESS }));
            }
        });
    }

    fn footer(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let l=self.language;
        let busy=self.busy();
        let status=if self.status.is_empty() {l.t("Bereit · lokale Verarbeitung","Ready · local processing").to_owned()}else{self.status.clone()};
        ui.horizontal(|ui|{
            let (mark,_)=ui.allocate_exact_size(egui::vec2(12.0,20.0),egui::Sense::hover());
            ui.painter().line_segment([mark.left_bottom(),mark.right_top()],egui::Stroke::new(3.0_f32,theme::CYAN));
            ui.label(RichText::new("by RendoXar").font(theme::bold(12.0)).color(theme::TEXT));
            ui.separator();
            let label=if self.updater.available(){l.t("Update verfügbar","Update available")}else{l.t("Einstellungen","Settings")};
            if ui.button(label).clicked(){self.system_settings=true;}
            ui.separator();
            if busy {ui.spinner();}else {
                let (r,_)=ui.allocate_exact_size(egui::vec2(13.0,13.0),egui::Sense::hover());
                ui.painter().circle_stroke(r.center(),5.0,egui::Stroke::new(1.5_f32,if self.status_error{theme::ERROR}else{theme::SUCCESS}));
            }
            ui.label(format!("{} {}",self.files.len(),l.t("Bilder","images")));
            let width=(ui.available_width()-310.0).max(40.0);
            ui.add_sized([width,32.0],egui::Label::new(RichText::new(&status)
                .color(if self.status_error{theme::ERROR}else{theme::MUTED})).truncate()).on_hover_text(&status);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                if ui.add_enabled(!busy && !self.files.is_empty() && !self.confirm_move && !self.preset_dialog && !self.confirm_reset,theme::primary(l.t("Konvertieren","Convert"))).clicked(){
                    self.request_batch(ctx);
                }
                if ui.add_enabled(busy && self.progress.1>0,egui::Button::new(l.t("Abbrechen","Cancel")).min_size(egui::vec2(108.0,36.0))).clicked(){
                    self.cancel.store(true,Ordering::Relaxed);
                }
            });
        });
        if self.progress.1>0 {
            ui.add(egui::ProgressBar::new(self.progress.0 as f32/self.progress.1 as f32)
                .text(format!("{} / {}",self.progress.0,self.progress.1)));
        }
    }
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

fn dashed_border(p: &egui::Painter,r:egui::Rect,color:egui::Color32){
    let stroke=egui::Stroke::new(1.0_f32,color);
    for (a,b) in [(r.left_top(),r.right_top()),(r.right_top(),r.right_bottom()),(r.right_bottom(),r.left_bottom()),(r.left_bottom(),r.left_top())] {
        let delta=b-a; let len=delta.length(); let mut x=3.0;
        while x<len-3.0 {
            p.line_segment([a+delta*(x/len),a+delta*((x+5.0).min(len-3.0)/len)],stroke);
            x+=9.0;
        }
    }
}

fn image_panel(ui: &mut egui::Ui, title: &str, data: Option<(&TextureHandle, (u32, u32))>, height: f32, placeholder: &str)->bool {
    ui.label(RichText::new(title).strong().color(theme::TITLE));
    let width=ui.available_width();
    let (r, _) = ui.allocate_exact_size(egui::vec2(width,height),egui::Sense::hover());
    let p=ui.painter();
    p.rect(r,8,theme::FIELD,egui::Stroke::new(1.0_f32,theme::BORDER),egui::StrokeKind::Inside);
    let mut zoom=false;
    if let Some((texture,(w,h)))=data {
        let s=texture.size_vec2();
        let scale=((r.width()-12.0)/s.x).min((r.height()-12.0)/s.y).max(0.01);
        let dst=egui::Rect::from_center_size(r.center(),s*scale);
        p.image(texture.id(),dst,egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(1.0,1.0)),egui::Color32::WHITE);
        let z=egui::Rect::from_min_size(r.max-egui::vec2(37.0,37.0),egui::vec2(29.0,29.0));
        let hit=ui.interact(z,ui.id().with("zoom-preview"),egui::Sense::click());
        ui.painter().rect(z,5,theme::FIELD,egui::Stroke::new(1.0_f32,if hit.hovered(){theme::CYAN}else{theme::BORDER}),egui::StrokeKind::Inside);
        theme::symbol(ui.painter(),z.shrink(6.0),"zoom",theme::TEXT);
        zoom=hit.clicked();
        ui.label(RichText::new(format!("{w} × {h} px")).small().color(theme::MUTED));
    } else {
        p.text(r.center(),egui::Align2::CENTER_CENTER,placeholder,egui::FontId::proportional(13.0),theme::MUTED);
        ui.label(RichText::new("—").small().color(theme::MUTED));
    }
    zoom
}

/// The overlay uses the exact same integer crop bounds as the encoder.
fn crop_editor(ui:&mut egui::Ui,texture:&TextureHandle,source:(u32,u32),settings:&Settings,
    crop:&mut CropSelection,height:f32,l:Language,enabled:bool){
    use egui::{pos2,vec2,Rect,Color32,Sense,Stroke,StrokeKind};
    ui.label(RichText::new(l.t("Original · Bildausschnitt","Original · Crop")).strong());
    let width=ui.available_width();
    let (r,_)=ui.allocate_exact_size(vec2(width,height),Sense::hover());
    let p=ui.painter();
    p.rect(r,8,theme::FIELD,Stroke::new(1.0_f32,theme::BORDER),StrokeKind::Inside);
    let s=texture.size_vec2();
    let scale=((r.width()-12.0)/s.x).min((r.height()-12.0)/s.y).max(0.01);
    let image=Rect::from_center_size(r.center(),s*scale);
    p.image(texture.id(),image,Rect::from_min_max(egui::Pos2::ZERO,pos2(1.0,1.0)),Color32::WHITE);
    let bounds=|crop:CropSelection| processing::crop_bounds(source.0,source.1,settings,crop).ok().map(|(x,y,w,h)|{
        let at=|x:u32,y:u32|pos2(image.left()+image.width()*x as f32/source.0 as f32,
            image.top()+image.height()*y as f32/source.1 as f32);
        Rect::from_min_max(at(x,y),at(x+w,y+h))
    });
    if let Some(selection)=bounds(*crop) {
        let move_hit=ui.interact(selection,ui.id().with("crop-move"),Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
        let delta=ui.input(|i|i.pointer.delta());
        let mut resizing=false;
        let minimum=processing::crop_min_scale(source.0,source.1,settings);
        for (index,corner,sx,sy,cursor) in [
            (0,selection.left_top(),-1.0_f32,-1.0_f32,egui::CursorIcon::ResizeNwSe),
            (1,selection.right_bottom(),1.0,1.0,egui::CursorIcon::ResizeNwSe),
            (2,selection.right_top(),1.0,-1.0,egui::CursorIcon::ResizeNeSw),
            (3,selection.left_bottom(),-1.0,1.0,egui::CursorIcon::ResizeNeSw),
        ] {
            let handle=Rect::from_center_size(corner,vec2(16.0,16.0));
            let hit=ui.interact(handle,ui.id().with(("crop-corner",index)),Sense::drag())
                .on_hover_cursor(cursor);
            if enabled && hit.dragged() {
                resizing=true;
                let normalized=delta.x*sx/selection.width().max(1.0)+delta.y*sy/selection.height().max(1.0);
                crop.x=((selection.center().x-image.left())/image.width()).clamp(0.0,1.0);
                crop.y=((selection.center().y-image.top())/image.height()).clamp(0.0,1.0);
                crop.scale=(crop.scale.clamp(minimum,1.0)*(1.0+normalized)).clamp(minimum,1.0);
            }
        }
        if enabled && !resizing && move_hit.dragged(){
            crop.x=((selection.center().x-image.left()+delta.x)/image.width()).clamp(0.0,1.0);
            crop.y=((selection.center().y-image.top()+delta.y)/image.height()).clamp(0.0,1.0);
        }
        let selection=bounds(*crop).unwrap_or(selection);
        let p=ui.painter().with_clip_rect(image.intersect(ui.clip_rect()));
        for shade in [
            Rect::from_min_max(image.min,pos2(image.right(),selection.top())),
            Rect::from_min_max(pos2(image.left(),selection.bottom()),image.max),
            Rect::from_min_max(pos2(image.left(),selection.top()),selection.left_bottom()),
            Rect::from_min_max(selection.right_top(),pos2(image.right(),selection.bottom())),
        ] {p.rect_filled(shade,0,Color32::from_black_alpha(155));}
        p.rect_stroke(selection,0,Stroke::new(2.0_f32,theme::CYAN),StrokeKind::Inside);
        for f in [1.0_f32/3.0,2.0/3.0] {
            let x=selection.left()+selection.width()*f;
            let y=selection.top()+selection.height()*f;
            let stroke=Stroke::new(1.0_f32,Color32::from_white_alpha(85));
            p.line_segment([pos2(x,selection.top()),pos2(x,selection.bottom())],stroke);
            p.line_segment([pos2(selection.left(),y),pos2(selection.right(),y)],stroke);
        }
        for corner in [selection.left_top(),selection.right_bottom(),selection.right_top(),selection.left_bottom()] {
            p.rect_filled(Rect::from_center_size(corner,vec2(9.0,9.0)),1,theme::CYAN);
        }
    }
    ui.add_enabled_ui(enabled,|ui|{
        ui.horizontal(|ui|{
            ui.spacing_mut().slider_width=(ui.available_width()-100.0).max(40.0);
            ui.spacing_mut().interact_size.y=18.0;
            let minimum=processing::crop_min_scale(source.0,source.1,settings);
            let mut size=crop.scale.clamp(minimum,1.0);
            if ui.add_enabled(minimum<1.0,egui::Slider::new(&mut size,minimum..=1.0).show_value(false).trailing_fill(true))
                .on_hover_text(l.t("Ausschnitt vergrößern oder verkleinern","Resize crop area")).changed(){
                crop.scale=size;
            }
            if ui.button(l.t("Zurücksetzen","Reset")).clicked(){*crop=CropSelection::default();}
        });
    });
    if let Ok((_,_,w,h))=processing::crop_bounds(source.0,source.1,settings,*crop){
        ui.label(RichText::new(format!("{w} × {h} px · {}",l.t("Auswahl","Selection"))).small().color(theme::MUTED));
    }
}

fn metric(ui: &mut egui::Ui,label:&str,value:Option<String>,detail:Option<String>,color:egui::Color32,icon:&str){
    let (r,_)=ui.allocate_exact_size(egui::vec2(ui.available_width(),84.0),egui::Sense::hover());
    let p=ui.painter();
    p.rect(r,8,theme::PANEL,egui::Stroke::new(1.0_f32,theme::BORDER),egui::StrokeKind::Inside);
    theme::symbol(p,egui::Rect::from_min_size(r.min+egui::vec2(10.0,23.0),egui::vec2(22.0,22.0)),icon,theme::TEXT);
    let x=r.left()+42.0;
    let clip=egui::Rect::from_min_max(egui::pos2(x,r.top()),r.max-egui::vec2(5.0,0.0));
    let p=p.with_clip_rect(clip.intersect(ui.clip_rect()));
    p.text(egui::pos2(x,r.top()+17.0),egui::Align2::LEFT_CENTER,label,egui::FontId::proportional(12.0),theme::MUTED);
    p.text(egui::pos2(x,r.top()+40.0),egui::Align2::LEFT_CENTER,value.unwrap_or_else(||"—".into()),theme::bold(21.0),color);
    p.text(egui::pos2(x,r.top()+65.0),egui::Align2::LEFT_CENTER,detail.unwrap_or_default(),egui::FontId::proportional(12.0),theme::MUTED);
}

impl eframe::App for ImageXar {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.updating{ctx.send_viewport_cmd(egui::ViewportCommand::Close);return;}
        self.poll(ctx);
        self.updater.poll(ctx,self.prefs.auto_update);
        let closing=ctx.input(|i|i.viewport().close_requested());
        if closing && !self.busy() && (self.conversion_preferences_changed() || self.preferences_unsaved) {
            self.save_preferences();
            if self.preferences_unsaved {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }
        if self.busy() && closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.set_status(self.language.t("Bitte Verarbeitung beenden oder abbrechen, bevor du das Fenster schließt.","Finish or cancel processing before closing the window."),false);
        }
        self.poll_thumbnail(ctx);
        if self.banner.is_none() { self.banner=Some(chrome::banner(ctx)); }
        if !self.busy() && !self.confirm_move && !self.preset_dialog && !self.confirm_reset {
            let dropped = ctx.input(|i| i.raw.dropped_files.clone());
            if !dropped.is_empty() {
                let mut paths = Vec::new();
                for path in dropped.into_iter().filter_map(|f| f.path) {
                    if path.is_dir() { paths.extend(folder_images(&path, self.recursive, MAX_FILES.saturating_sub(paths.len()))); }
                    else { paths.push(path); }
                }
                self.add_files(paths);
            }
        }
        if let Some(banner)=&self.banner {
            let l=self.language;
            chrome::show(ctx,banner,"ImageXar",env!("CARGO_PKG_VERSION"),
                l.t("Bildverarbeitung · Konvertieren · Anpassen · Optimieren","Image processing · Convert · Resize · Optimize"),l==Language::German);
        }
        egui::TopBottomPanel::bottom("footer").frame(theme::footer()).show(ctx, |ui| self.footer(ui, ctx));
        egui::SidePanel::left("library").default_width(285.0).min_width(230.0).max_width(350.0)
            .resizable(true).frame(theme::panel()).show(ctx, |ui| self.library(ui));
        egui::SidePanel::right("output").default_width(310.0).min_width(260.0).max_width(370.0)
            .resizable(true).frame(theme::panel()).show(ctx, |ui| self.options(ui));
        egui::CentralPanel::default().frame(egui::Frame::default().fill(theme::WINDOW).inner_margin(16))
            .show(ctx, |ui| self.center(ui, ctx));
        if self.preset_dialog && !self.busy(){self.preset_window(ctx);}
        if self.confirm_move && !self.busy() {
            let l=self.language;
            let mut confirm=false;let mut open=true;
            egui::Window::new(l.t("Originale verschieben?","Move originals?")).open(&mut open)
                .collapsible(false).resizable(false).show(ctx,|ui|{
                ui.label(l.t("Nach erfolgreichem Export werden Originale in den gewählten Ordner verschoben. Die Quelldateien verschwinden aus ihrem bisherigen Ordner.","After successful export, originals are moved to the selected folder and removed from their former location."));
                ui.label(format!("{} {}",self.files.len(),l.t("Bilder","images")));
                if let Some(p)=&self.output {ui.label(format!("{}: {}",l.t("Ausgabe","Output"),p.display()));}
                if let Some(p)=&self.prefs.archive {ui.label(format!("{}: {}",l.t("Originale","Originals"),p.display()));}
                ui.horizontal(|ui|{
                    if ui.add(theme::primary(l.t("Exportieren & verschieben","Export & move"))).clicked(){confirm=true;}
                    if ui.button(l.t("Abbrechen","Cancel")).clicked(){self.confirm_move=false;}
                });
            });
            if !open || confirm {self.confirm_move=false;}
            if confirm {self.start_batch(ctx);}
        }
        if self.system_settings{
            let l=self.language;let en=l==Language::English;
            let mut open=self.system_settings;let mut close=false;let mut reset=false;let mut install=false;
            let old_language=self.language;let old_auto=self.prefs.auto_update;
            crate::updater::settings_window(ctx,&mut open,l.t("ImageXar · Programmeinstellungen","ImageXar · Settings"),|ui|{
                theme::heading(ui,l.t("Programmeinstellungen","Program settings"));ui.separator();
                ui.label(RichText::new(l.t("Allgemein","General")).strong().color(theme::CYAN));
                egui::ComboBox::from_id_salt("settings-language").selected_text(if self.language==Language::German{"Deutsch"}else{"English"}).show_ui(ui,|ui|{
                    ui.selectable_value(&mut self.language,Language::German,"Deutsch");
                    ui.selectable_value(&mut self.language,Language::English,"English");
                });
                ui.separator();
                let can_install=!self.busy()&&!self.confirm_move&&!self.preset_dialog&&!self.confirm_reset;
                install=self.updater.ui(ui,en,&mut self.prefs.auto_update,can_install);
                ui.separator();
                ui.label(RichText::new(l.t("Wartung","Maintenance")).strong().color(theme::CYAN));
                reset=ui.add_enabled(can_install,egui::Button::new(l.t("Lokale Einstellungen entfernen","Remove local settings"))).clicked();
                ui.separator();ui.label(RichText::new("by RendoXar").small().color(theme::MUTED));
                close=ui.button(l.t("Schließen","Close")).clicked();
            });
            self.system_settings=open&&!close&&!reset;
            if old_language!=self.language||old_auto!=self.prefs.auto_update{self.save_preferences();}
            if reset{self.confirm_reset=true;}
            if install && !self.busy(){
                self.save_preferences();
                if self.preferences_unsaved{self.updater.error("Settings could not be saved");}
                else{match self.updater.install(self.language==Language::English){
                    Ok(())=>{self.updating=true;self.system_settings=false;ctx.send_viewport_cmd(egui::ViewportCommand::Close);return;}
                    Err(e)=>self.updater.error(e),
                }}
            }
        }
        if self.confirm_reset && !self.busy(){
            let l=self.language;let mut open=true;let mut reset=false;
            egui::Window::new(l.t("Lokale Einstellungen entfernen?","Remove local settings?")).open(&mut open)
                .collapsible(false).resizable(false).show(ctx,|ui|{
                    ui.label(l.t("Löscht ImageXar-Vorlagen, Ordnerwahl, Sprache und Konvertierungseinstellungen einschließlich der Verschiebeoption. Bilder bleiben erhalten.","Deletes ImageXar presets, folder choices, language and conversion settings including the move option. Images are not touched."));
                    ui.horizontal(|ui|{
                        if ui.button(l.t("Einstellungen entfernen","Remove settings")).clicked(){reset=true;}
                        if ui.button(l.t("Abbrechen","Cancel")).clicked(){self.confirm_reset=false;}
                    });
                });
            if reset {
                match Preferences::remove_local(){
                    Ok(())=>{
                        self.prefs=Preferences::default();self.output=None;self.move_original=false;
                        self.language=Language::German;
                        self.settings=Settings::default();self.recursive=false;self.selected_preset=None;
                        self.preferences_unsaved=false;
                        self.queue_preview();
                        self.set_status("Lokale Einstellungen entfernt.",false);
                    }
                    Err(e)=>self.set_status(e.to_string(),true),
                }
                self.confirm_reset=false;
            }
            if !open{self.confirm_reset=false;}
        }
        if self.preview_requested && !self.busy() && !self.preset_dialog && !self.confirm_move && !self.confirm_reset {
            if self.selected.is_none(){
                self.preview_requested=false;
                self.preview_due=None;
            }else if !ctx.input(|i|i.pointer.any_down()){
                let delay=self.preview_due.map(|due|due.saturating_duration_since(Instant::now())).unwrap_or_default();
                if delay.is_zero(){self.start_preview(ctx);}
                else{ctx.request_repaint_after(delay);}
            }
        }
        // Write only after a real preference change, and not during a slider drag.
        if !self.preset_dialog && !ctx.input(|i|i.pointer.any_down())
            && self.conversion_preferences_changed(){
            self.save_preferences();
        }
        self.start_thumbnail(ctx);
        if let (Some(output),Some(preview))=(self.zoom,self.preview.as_ref()) {
            let mut open=true;
            let texture=if output {preview.output.as_ref()}else{Some(&preview.original)};
            let title=if output {self.language.t("Ausgabevorschau","Output preview")}else{self.language.t("Originalvorschau","Original preview")};
            egui::Window::new(title).open(&mut open).collapsible(false).resizable(true)
                .default_width((ctx.screen_rect().width()*0.7).min(1000.0)).show(ctx,|ui|{
                    if let Some(texture)=texture {
                        let s=texture.size_vec2();
                        let scale=(ui.available_width()/s.x).min((ctx.screen_rect().height()*0.72)/s.y).min(1.0);
                        ui.image((texture.id(),s*scale.max(0.01)));
                    }
                });
            if !open {self.zoom=None;}
        }
        chrome::resize_edges(ctx);
        crate::updater::acknowledge_start();
    }
}
