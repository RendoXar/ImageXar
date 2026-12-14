use crate::{chrome, theme};
use imagexar::preferences::{self, Preferences, OutputProfile, PresetChoice, BUILTIN_PRESETS};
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

#[derive(Clone,Copy,PartialEq,Eq)]
enum Workspace { Images, Preview, Export, Profiles, Folders, Results }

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
    thumbs: HashMap<PathBuf, Option<Thumb>>,
    thumb_receiver: Option<ThumbReceiver>,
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
    strip_start: usize,
    manage_profile: Option<usize>,
    profile_error: String,
    preset_dialog: bool,
    confirm_move: bool,
    crops: HashMap<(PathBuf,Option<usize>),CropSelection>,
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
        let (mut prefs, status) = match Preferences::load() {
            Ok(p) => (p, String::new()),
            Err(e) => (Preferences::default(), format!("Settings could not be loaded: {e}")),
        };
        let status_error = !status.is_empty();
        prefs.profiles_migrated=true;
        prefs.initialize_export_mode();
        let preview_profile=prefs.export_keys().first().copied().flatten();
        Self {
            language: if prefs.english {Language::English} else {Language::German}, files: Vec::new(), selected: None,
            output: prefs.output.clone(), settings: prefs.settings.clone(), recursive: prefs.recursive,
            preview: None, receiver: None, cancel: Arc::new(AtomicBool::new(false)),
            progress: (0, 0), status, status_error, results: Vec::new(),
            thumbs: HashMap::new(), thumb_receiver: None, thumb_next: None,
            preview_requested: false, preview_due: None, zoom: None,
            selected_preset:prefs.selected_preset.clone(),
            move_original:prefs.move_original,
            prefs, draft:OutputProfile::default(), edit_preset: None, editing_quick:false, preview_profile, workspace:Workspace::Images,strip_start:0,manage_profile:None,profile_error:String::new(),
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
            self.crops.retain(|(p,_),_|p!=&removed);self.crop_dirty=false;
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
        if self.busy() { return; }
        let Some(path) = self.selected.and_then(|i| self.files.get(i)).cloned() else { return };
        let settings = self.preview_settings().clone();
        let crop=self.crops.get(&(path.clone(),self.preview_profile)).copied().unwrap_or_default();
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

    fn preview_settings(&self)->&Settings {
        self.preview_profile.and_then(|i|self.prefs.profiles.get(i)).map(|p|&p.settings).unwrap_or(&self.settings)
    }
    fn select_preview(&mut self,index:Option<usize>){
        if self.preview_profile!=index{self.preview_profile=index;self.queue_preview();}
    }
    fn profile_name(&self,key:Option<usize>)->String{
        key.and_then(|i|self.prefs.profiles.get(i)).map(|p|p.name.clone())
            .unwrap_or_else(||self.language.t("Individuelle Ausgabe","Quick output").into())
    }
    fn sync_preview_selection(&mut self){
        let keys=self.prefs.export_keys();
        if !keys.contains(&self.preview_profile){self.select_preview(keys.first().copied().flatten());}
        if keys.is_empty(){self.queue_preview();}
    }
    fn active_count(&self)->usize{self.prefs.export_keys().len()}
    fn active_outputs(&self)->Vec<(Option<usize>,OutputProfile)>{
        self.prefs.export_keys().into_iter().map(|key|{
            let profile=if let Some(i)=key{self.prefs.profiles[i].clone()}
                else{OutputProfile{name:self.profile_name(None),settings:self.settings.clone(),
                    output:None,suffix:self.prefs.quick_suffix.clone(),enabled:true}};
            (key,profile)
        }).collect()
    }
    fn request_batch(&mut self, ctx:&egui::Context){
        if self.busy() || self.files.is_empty() || self.active_count()==0{return;}
        if self.active_outputs().iter().any(|(_,p)|p.output.is_none()) &&
            self.output.as_ref().is_none_or(|p|!p.is_dir()) && !self.choose_output(){return;}
        if self.active_outputs().iter().any(|(_,p)|p.output.as_ref().or(self.output.as_ref()).is_none_or(|d|!d.is_dir())){
            self.set_status(self.language.t("Ein Profil-Zielordner ist nicht verfügbar.","A profile destination is unavailable."),true);return;
        }
        if self.move_original{
            if self.prefs.archive.as_ref().is_none_or(|p|!p.is_dir()) && !self.choose_archive(){return;}
            self.zoom=None;self.confirm_move=true;
        }else{self.start_batch(ctx);}
    }

    fn start_batch(&mut self, ctx:&egui::Context){
        if self.busy() || self.files.is_empty() || self.active_count()==0{return;}
        let active=self.active_outputs();
        let mut outputs=Vec::new();
        for (index,p) in active {
            let Some(dir)=p.output.clone().or_else(||self.output.clone()) else {return;};
            if !dir.is_dir(){self.set_status(self.language.t("Zielordner nicht verfügbar.","Output folder unavailable."),true);return;}
            outputs.push((index,p,dir));
        }
        let archive=if self.move_original{self.prefs.archive.clone()}else{None};
        if self.move_original && archive.as_ref().is_none_or(|a|!a.is_dir()){return;}
        if let Some(a)=&archive{
            let Ok(a)=a.canonicalize()else{return;};
            if outputs.iter().any(|(_,_,d)|d.canonicalize().is_ok_and(|d|d==a)) ||
                self.files.iter().any(|p|p.parent().and_then(|d|d.canonicalize().ok()).is_some_and(|d|d==a)){
                self.set_status(self.language.t("Originalordner muss von allen Ausgabe- und Quellordnern verschieden sein.","Original folder must differ from every output and source folder."),true);return;
            }
        }
        let paths=self.files.clone();let crops=self.crops.clone();
        let (tx,rx)=mpsc::channel();self.cancel=Arc::new(AtomicBool::new(false));
        let cancel=self.cancel.clone();self.receiver=Some(rx);self.results.clear();
        self.preview_requested=false;self.preview_due=None;
        self.progress=(0,paths.len());self.workspace=Workspace::Results;
        self.set_status(self.language.t("Konvertierung läuft …","Converting …"),false);
        let ctx=ctx.clone();let l=self.language;
        thread::spawn(move||{
            let total=paths.len();let(mut successful,mut failed)=(0,0);
            let mut cancelled=false;
            for (i,path) in paths.iter().enumerate(){
                if cancel.load(Ordering::Relaxed){cancelled=true;break;}
                let jobs:Vec<_>=outputs.iter().map(|(index,p,dir)|processing::OutputJob{
                    name:p.name.clone(),output:dir.clone(),settings:p.settings.clone(),suffix:p.suffix.clone(),
                    crop:crops.get(&(path.clone(),*index)).copied().unwrap_or_default()
                }).collect();
                let mut moved=None;let mut error=false;
                let mut lines=Vec::new();
                match processing::export_many(path,&jobs,archive.as_deref(),||cancel.load(Ordering::Relaxed)){
                    Ok(out)=>{
                        for (job,res) in jobs.iter().zip(out.outputs){
                            match res{Ok(dest)=>lines.push(format!("{}: {}",job.name,dest.display())),
                                Err(e)=>{error=true;lines.push(format!("{}: {e}",job.name));}}
                        }
                        if let Some(e)=out.move_error{error=true;lines.push(e);}
                        if let Some(dest)=out.original{moved=Some(path.clone());lines.push(format!("{}: {}",l.t("Original","Original"),dest.display()));}
                        if out.cancelled{cancelled=true;error=true;lines.push(l.t("Abgebrochen; Original ggf. erhalten.","Cancelled; original retained if not yet moved.").into());}
                        else if error && archive.is_some(){lines.push(l.t("Original bleibt erhalten.","Original retained.").into());}
                    }
                    Err(e)=>{error=true;lines.push(e.to_string());}
                }
                if error{failed+=1;}else{successful+=1;}
                if tx.send(Event::Progress{done:i+1,total,name:format!("{} · {}",filename(path),lines.join(" | ")),error,moved}).is_err(){return;}
                ctx.request_repaint();if cancelled{break;}
            }
            let _=tx.send(Event::Finished{successful,failed,cancelled:cancelled||(cancel.load(Ordering::Relaxed)&&successful+failed<total)});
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
                        self.thumbs.remove(&path);self.crops.retain(|(p,_),_|p!=&path);
                        self.selected=if self.files.is_empty(){None}else{Some(0)};
                        self.preview=None;self.zoom=None;self.crop_dirty=false;self.preview_requested=false;
                    }
                }
                Ok(Event::Finished { successful, failed, cancelled }) => {
                    self.receiver = None;
                    let l = self.language;
                    let state = if cancelled { l.t("Abgebrochen", "Cancelled") } else { l.t("Abgeschlossen", "Finished") };
                    self.set_status(format!("{state}: {successful} {}, {failed} {}",
                        l.t("Originale vollständig exportiert", "originals fully exported"), l.t("Fehler", "errors")), failed > 0);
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
        ui.add_space(6.0);
        ui.add_enabled_ui(!self.busy() && !self.confirm_move && !self.preset_dialog && !self.confirm_reset && !self.system_settings, |ui| {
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
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(self.selected.is_some(), egui::Button::new(l.t("Entfernen", "Remove"))).clicked() {
                    self.remove_selected();
                }
                if ui.add_enabled(!self.files.is_empty(), egui::Button::new(l.t("Leeren", "Clear"))).clicked() {
                    self.files.clear(); self.strip_start=0; self.thumbs.clear(); self.crops.clear(); self.crop_dirty=false; self.selected = None; self.preview = None;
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
                            self.selected=Some(i); self.strip_start=i; self.preview=None; self.preview_requested=true; self.preview_due=None; self.zoom=None;
                        }
                    }
                });
        });
    }

    fn open_profile(&mut self,index:Option<usize>,quick:bool){
        self.editing_quick=quick;self.edit_preset=index;self.profile_error.clear();
        self.draft=if quick{
            OutputProfile{name:self.language.t("Direktausgabe","Quick output").into(),settings:self.settings.clone(),
                output:self.output.clone(),suffix:self.prefs.quick_suffix.clone(),enabled:!self.prefs.quick_disabled}
        }else if let Some(i)=index{self.prefs.profiles[i].clone()}
        else{OutputProfile{settings:self.preview_settings().clone(),..Default::default()}};
        self.zoom=None;self.preset_dialog=true;
    }
    fn navigation(&mut self,ui:&mut egui::Ui){
        let l=self.language;
        ui.horizontal(|ui|{
            ui.spacing_mut().item_spacing.x=12.0;
            for (page,label) in [
                (Workspace::Images,l.t("Bilder","Images")),
                (Workspace::Preview,l.t("Vorschau","Preview")),
                (Workspace::Export,"Export"),
                (Workspace::Profiles,l.t("Profile","Profiles")),
                (Workspace::Folders,l.t("Ordner","Folders")),
            ]{
                let selected=self.workspace==page;
                let response=ui.add(egui::Button::new(RichText::new(label).size(14.0)
                    .color(if selected{theme::CYAN}else{theme::MUTED})).frame(false)
                    .min_size(egui::vec2(48.0,28.0)));
                if selected{
                    let c=response.rect.center();
                    ui.painter().line_segment([egui::pos2(c.x-10.0,response.rect.bottom()-1.0),
                        egui::pos2(c.x+10.0,response.rect.bottom()-1.0)],egui::Stroke::new(2.0_f32,theme::CYAN));
                }
                if response.has_focus(){
                    ui.painter().rect_stroke(response.rect,3,egui::Stroke::new(1.0_f32,theme::MUTED),egui::StrokeKind::Inside);
                }
                if response.clicked(){self.workspace=page;self.zoom=None;}
            }
        });
    }

    fn image_strip(&mut self,ui:&mut egui::Ui){
        let l=self.language;
        if self.files.is_empty(){
            ui.label(RichText::new(l.t("Keine Bilder importiert","No images imported")).small().color(theme::MUTED));
            return;
        }
        let count=self.files.len();
        let capacity=(((ui.available_width()-132.0)/76.0).floor() as usize).max(1);
        let last=count.saturating_sub(capacity);
        self.strip_start=self.strip_start.min(last);
        let mut pick=None;
        ui.horizontal(|ui|{
            if ui.add_enabled(self.strip_start>0,egui::Button::new("‹").min_size(egui::vec2(24.0,42.0)))
                .on_hover_text(l.t("Vorherige Bilder","Previous images")).clicked(){
                self.strip_start=self.strip_start.saturating_sub(capacity);
            }
            let end=(self.strip_start+capacity).min(count);
            for i in self.strip_start..end{
                let path=&self.files[i];
                if !self.thumbs.contains_key(path)&&self.thumb_next.is_none(){self.thumb_next=Some(path.clone());}
                let selected=self.selected==Some(i);
                let (r,hit)=ui.allocate_exact_size(egui::vec2(68.0,44.0),egui::Sense::click());
                let hit=hit.on_hover_text(path.display().to_string());
                let painter=ui.painter();
                painter.rect_filled(r,4,theme::FIELD);
                if let Some(t)=self.thumbs.get(path).and_then(|v|v.as_ref()){
                    let s=t.texture.size_vec2();
                    let scale=((r.width()-6.0)/s.x).min((r.height()-6.0)/s.y);
                    painter.image(t.texture.id(),egui::Rect::from_center_size(r.center(),s*scale),
                        egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(1.0,1.0)),egui::Color32::WHITE);
                }else{theme::symbol(painter,r.shrink(12.0),"image",theme::MUTED);}
                if selected||hit.hovered()||hit.has_focus(){
                    painter.rect_stroke(r,4,egui::Stroke::new(1.0_f32,if selected{theme::CYAN}else{theme::MUTED}),egui::StrokeKind::Inside);
                }
                if hit.clicked()&&!self.busy()&&!self.confirm_move&&!self.preset_dialog&&!self.confirm_reset&&!self.system_settings{pick=Some(i);}
            }
            if ui.add_enabled(self.strip_start<last,egui::Button::new("›").min_size(egui::vec2(24.0,42.0)))
                .on_hover_text(l.t("Weitere Bilder","More images")).clicked(){
                self.strip_start=(self.strip_start+capacity).min(last);
            }
            ui.label(RichText::new(format!("{}/{}",self.selected.map_or(0,|i|i+1),count)).small().color(theme::MUTED));
        });
        if let Some(i)=pick{
            if self.selected!=Some(i){self.selected=Some(i);self.preview=None;self.queue_preview();}
            self.workspace=Workspace::Preview;self.zoom=None;
        }
    }

    fn results_workspace(&mut self,ui:&mut egui::Ui){
        let l=self.language;
        theme::heading(ui,l.t("Ergebnisse","Results"));
        ui.label(RichText::new(&self.status).color(if self.status_error{theme::ERROR}else{theme::MUTED}));
        egui::ScrollArea::vertical().id_salt("results-workspace").auto_shrink([false,false]).show(ui,|ui|{
            if self.results.is_empty(){ui.label(l.t("Noch kein Export ausgeführt.","No export yet."));}
            for (name,error) in &self.results{
                ui.label(RichText::new(name).color(if *error{theme::ERROR}else{theme::SUCCESS}));
            }
        });
    }

    fn export_menu(&mut self,ui:&mut egui::Ui){
        let l=self.language;
        theme::heading(ui,l.t("Aktueller Auftrag","Current job"));
        ui.label(RichText::new(l.t("Verarbeitungsmodus","Export mode")).strong());
        let mut multi=self.prefs.multi_mode.unwrap_or(false);
        let before=multi;
        ui.radio_value(&mut multi,false,l.t("Einzelausgabe","Single output"));
        ui.radio_value(&mut multi,true,l.t("Mehrfachausgabe","Multiple outputs"));
        if before!=multi{self.prefs.multi_mode=Some(multi);self.sync_preview_selection();self.save_preferences();}
        ui.add_space(6.0);
        ui.label(RichText::new(l.t("Ausgabeprofil","Output profile")).strong());
        if multi{
            // The profile list alone scrolls. Leave room for archive and summary.
            let height=220.0;
            let mut changed=false;
            egui::ScrollArea::vertical().id_salt("export-selection").max_height(height).auto_shrink([false,true]).show(ui,|ui|{
                let mut quick=!self.prefs.quick_disabled;
                if ui.checkbox(&mut quick,l.t("Individuelle Ausgabe","Quick output")).changed(){self.prefs.quick_disabled=!quick;changed=true;}
                for p in &mut self.prefs.profiles{
                    if ui.checkbox(&mut p.enabled,&p.name).changed(){changed=true;}
                }
            });
            if changed{self.sync_preview_selection();self.save_preferences();}
        }else{
            let mut key=self.prefs.single_profile;
            egui::ComboBox::from_id_salt("single-export-profile").width(ui.available_width())
                .selected_text(self.profile_name(key)).show_ui(ui,|ui|{
                    ui.selectable_value(&mut key,None,l.t("Individuelle Ausgabe","Quick output"));
                    for (i,p) in self.prefs.profiles.iter().enumerate(){ui.selectable_value(&mut key,Some(i),&p.name);}
                });
            if key!=self.prefs.single_profile{self.prefs.single_profile=key;self.sync_preview_selection();self.save_preferences();}
            if key.is_none(){
                if ui.button(l.t("Ausgabe anpassen","Customize output")).clicked(){self.open_profile(None,true);}
            }
        }
        ui.add_space(6.0);
        if ui.checkbox(&mut self.move_original,l.t("Originale archivieren","Archive originals")).changed(){self.save_preferences();}
        ui.add_space(6.0);
        ui.label(RichText::new(l.t("Auftragsübersicht","Job summary")).strong());
        ui.horizontal(|ui|{
            ui.label(l.t("Ausgaben je Bild","Outputs per image"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                ui.label(RichText::new(self.active_count().to_string()).strong().color(theme::CYAN));
            });
        });
        ui.horizontal(|ui|{
            ui.label(l.t("Originale","Originals"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                ui.label(RichText::new(if self.move_original{l.t("Verschieben","Move")}else{l.t("Behalten","Keep")}).small().color(theme::MUTED));
            });
        });
    }

    fn profiles_menu(&mut self,ui:&mut egui::Ui){
        let l=self.language;
        theme::heading(ui,l.t("Gespeicherte Profile","Saved profiles"));
        let height=260.0;
        egui::ScrollArea::vertical().id_salt("manage-profile-list").max_height(height).auto_shrink([false,true]).show(ui,|ui|{
            let quick=l.t("Individuelle Ausgabe","Quick output");
            if ui.add_sized([ui.available_width(),26.0],egui::Button::new(quick).selected(self.manage_profile.is_none()).truncate()).clicked(){self.manage_profile=None;}
            ui.label(RichText::new(settings_summary(l,&self.settings)).small().color(theme::MUTED));
            ui.add_space(6.0);
            for (i,p) in self.prefs.profiles.iter().enumerate(){
                if ui.add_sized([ui.available_width(),26.0],egui::Button::new(&p.name).selected(self.manage_profile==Some(i)).truncate()).on_hover_text(&p.name).clicked(){self.manage_profile=Some(i);}
                ui.label(RichText::new(settings_summary(l,&p.settings)).small().color(theme::MUTED));
                ui.add_space(6.0);
            }
        });
        if ui.add_sized([ui.available_width(),30.0],egui::Button::new(l.t("Auswahl bearbeiten","Edit selection"))).clicked(){self.open_profile(self.manage_profile,self.manage_profile.is_none());}
        if ui.add_enabled(self.prefs.profiles.len()<preferences::MAX_PROFILES,egui::Button::new(l.t("+ Neues Profil","+ New profile")).min_size(egui::vec2(ui.available_width(),30.0))).clicked(){self.open_profile(None,false);}
    }

    fn folders_menu(&mut self,ui:&mut egui::Ui){
        let l=self.language;
        theme::heading(ui,l.t("Speicherorte","Locations"));
        ui.label(RichText::new(l.t("Standard-Zielordner","Default output folder")).strong());
        if folder_button(ui,self.output.as_deref(),l){self.choose_output();}
        ui.add_space(6.0);
        ui.label(RichText::new(l.t("Originalordner","Originals folder")).strong());
        if folder_button(ui,self.prefs.archive.as_deref(),l){self.choose_archive();}
        ui.add_space(6.0);
        ui.label(RichText::new(l.t("Individuelle Zielordner werden im jeweiligen Ausgabeprofil festgelegt.","Individual destinations are set in each output profile.")).small().color(theme::MUTED));
    }

    fn preset_window(&mut self,ctx:&egui::Context){
        if !self.preset_dialog{return;}
        let l=self.language;
        let mut save=false;let mut delete=false;let mut close=false;
        let response=egui::Modal::new(egui::Id::new("output-profile")).show(ctx,|ui|{
            ui.set_width((ctx.screen_rect().width()-60.0).min(540.0));
            theme::heading(ui,if self.editing_quick{l.t("Direktausgabe bearbeiten","Edit quick output")}else{l.t("Ausgabeprofil bearbeiten","Edit output profile")});
            ui.separator();
            egui::ScrollArea::vertical().id_salt("profile-editor-scroll")
                .max_height((ctx.screen_rect().height()-190.0).max(160.0)).show(ui,|ui|{
                if !self.editing_quick{ui.label(l.t("Profilname","Profile name"));ui.text_edit_singleline(&mut self.draft.name);}
                ui.label(RichText::new(l.t("Abmessungen & Anpassung","Dimensions & resize")).strong());
                egui::ComboBox::from_id_salt("profile-dimensions").width(ui.available_width())
                    .selected_text(l.t("Standardgröße wählen …","Choose standard size …")).show_ui(ui,|ui|{
                        for &(name,w,h) in BUILTIN_PRESETS{
                            if ui.selectable_label(false,format!("{name} · {w} × {h}")).clicked(){
                                self.draft.settings.width=w;self.draft.settings.height=h;
                                if self.draft.settings.resize==Resize::Original{self.draft.settings.resize=Resize::Fit;}
                            }
                        }
                    });
                let s=&mut self.draft.settings;
                egui::ComboBox::from_id_salt("profile-resize").width(ui.available_width())
                    .selected_text(resize_label(l,s.resize)).show_ui(ui,|ui|{
                        for mode in [Resize::Original,Resize::Fit,Resize::Crop,Resize::Manual,Resize::Pad]{
                            ui.selectable_value(&mut s.resize,mode,resize_label(l,mode));
                        }
                    });
                if s.resize!=Resize::Original{
                    ui.columns(2,|cols|{
                        cols[0].label(l.t("Breite (px)","Width (px)"));cols[0].add(egui::DragValue::new(&mut s.width).range(1..=MAX_EDGE));
                        cols[1].label(l.t("Höhe (px)","Height (px)"));cols[1].add(egui::DragValue::new(&mut s.height).range(1..=MAX_EDGE));
                    });
                    ui.checkbox(&mut s.upscale,l.t("Hochskalierung erlauben","Allow upscaling"));
                }
                ui.separator();
                ui.label(RichText::new(l.t("Dateiformat","File format")).strong());
                egui::ComboBox::from_id_salt("profile-format").width(ui.available_width())
                    .selected_text(s.format.label()).show_ui(ui,|ui|{
                        for f in [Format::WebP,Format::Jpeg,Format::Png]{ui.selectable_value(&mut s.format,f,f.label());}
                    });
                if s.format==Format::WebP{ui.checkbox(&mut s.lossless,l.t("Verlustfrei","Lossless"));}
                if s.format==Format::Jpeg||(s.format==Format::WebP&&!s.lossless){
                    ui.label(l.t("Qualität","Quality"));ui.add(egui::Slider::new(&mut s.quality,1..=100).suffix(" %"));
                }
                if s.format==Format::Jpeg||s.resize==Resize::Pad{
                    ui.horizontal(|ui|{ui.label(l.t("Hintergrund","Background"));ui.color_edit_button_srgb(&mut s.background);});
                }
                ui.separator();ui.label(RichText::new(l.t("Zielordner","Output folder")).strong());
                if !self.editing_quick&&self.draft.output.is_none(){ui.label(RichText::new(l.t("Verwendet den Standard-Zielordner.","Uses the default output folder.")).small().color(theme::MUTED));}
                if folder_button(ui,self.draft.output.as_deref(),l){
                    if let Some(dir)=rfd::FileDialog::new().pick_folder(){self.draft.output=Some(dir);}
                }
                if !self.editing_quick && self.draft.output.is_some() && ui.button(l.t("Standardordner verwenden","Use default folder")).clicked(){self.draft.output=None;}
                ui.label(l.t("Dateinamenszusatz (optional, z. B. -cover)","Filename suffix (optional, e.g. -cover)"));
                ui.text_edit_singleline(&mut self.draft.suffix);
            });
            if !self.profile_error.is_empty(){ui.label(RichText::new(&self.profile_error).color(theme::ERROR));}
            ui.separator();
            ui.horizontal_wrapped(|ui|{
                if ui.add(theme::primary(l.t("Speichern","Save"))).clicked(){save=true;}
                if ui.button(l.t("Abbrechen","Cancel")).clicked(){close=true;}
                if !self.editing_quick&&self.edit_preset.is_some()&&ui.button(l.t("Profil löschen","Delete profile")).clicked(){delete=true;}
            });
        });
        if response.should_close(){close=true;}
        if save{
            self.draft.name=self.draft.name.trim().to_owned();
            let validation=preferences::validate_profile(&self.draft);
            if let Err(e)=validation{self.profile_error=e.to_string();}
            else if !self.editing_quick&&self.prefs.profiles.iter().enumerate().any(|(i,p)|Some(i)!=self.edit_preset&&p.name.eq_ignore_ascii_case(&self.draft.name)){
                self.profile_error=l.t("Profilname bereits vorhanden.","Profile name already exists.").into();
            }else{
                if self.editing_quick{
                    if self.settings!=self.draft.settings{self.crops.retain(|(_,i),_|i.is_some());}
                    self.settings=self.draft.settings.clone();self.output=self.draft.output.clone();
                    self.prefs.quick_suffix=self.draft.suffix.clone();self.selected_preset=None;
                    self.manage_profile=None;
                }else if let Some(i)=self.edit_preset{
                    if self.prefs.profiles[i].settings!=self.draft.settings{self.crops.retain(|(_,key),_|*key!=Some(i));}
                    self.prefs.profiles[i]=self.draft.clone();self.manage_profile=Some(i);
                }else{
                    self.prefs.profiles.push(self.draft.clone());self.manage_profile=Some(self.prefs.profiles.len()-1);
                }
                self.sync_preview_selection();self.save_preferences();self.queue_preview();close=true;
            }
        }
        if delete{
            if let Some(i)=self.edit_preset.take(){self.prefs.remove_profile(i);self.manage_profile=None;
                self.crops=std::mem::take(&mut self.crops).into_iter().filter_map(|((path,key),crop)|match key{
                    Some(k) if k==i=>None,Some(k) if k>i=>Some(((path,Some(k-1)),crop)),_=>Some(((path,key),crop))
                }).collect();
                self.preview_profile=match self.preview_profile{Some(k) if k==i=>None,Some(k) if k>i=>Some(k-1),other=>other};self.sync_preview_selection();self.save_preferences();self.queue_preview();}
            close=true;
        }
        if close{self.preset_dialog=false;}
    }

    fn center(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let l = self.language;
        ui.horizontal(|ui| {
            theme::section(ui, "image", l.t("Vorschau", "Preview"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(self.selected.is_some() && !self.busy() && !self.confirm_move && !self.preset_dialog && !self.confirm_reset && !self.system_settings,
                    egui::Button::new(if self.preview.is_some() {
                        l.t("Vorschau aktualisieren", "Refresh preview")
                    } else { l.t("Vorschau erstellen", "Generate preview") })).clicked() {
                    self.start_preview(ctx);
                }
            });
        });
        let keys=self.prefs.export_keys();
        let has_output=!keys.is_empty();
        let mut choice=self.preview_profile;
        ui.columns(2,|cols|{
            cols[0].label(RichText::new(l.t("Bildvergleich","Image comparison")).small().color(theme::MUTED));
            cols[1].add_enabled_ui(!self.busy()&&!self.preset_dialog&&!self.confirm_move&&!self.confirm_reset&&!self.system_settings,|ui|{
                if has_output{
                    egui::ComboBox::from_id_salt("preview-profile").width(ui.available_width())
                        .selected_text(self.profile_name(choice)).show_ui(ui,|ui|{
                            for key in &keys{ui.selectable_value(&mut choice,*key,self.profile_name(*key));}
                        });
                }else{ui.label(RichText::new(l.t("Keine Ausgabe gewählt","No output selected")).small().color(theme::MUTED));}
            });
        });
        if choice!=self.preview_profile{self.select_preview(choice);}
        let settings=self.preview_settings().clone();
        ui.add_space(4.0);
        let space=ctx.screen_rect().height();
        let height=(space-380.0).clamp(100.0,650.0);
        let format = if settings.format == Format::Png || settings.lossless && settings.format == Format::WebP {
            settings.format.label().to_owned()
        } else { format!("{}, {} %",settings.format.label(),settings.quality) };
        let mut zoom = None;
        let manual=has_output&&settings.resize==Resize::Manual;
        let selected=self.selected.and_then(|i|self.files.get(i)).cloned();
        let mut crop=selected.as_ref().and_then(|p|self.crops.get(&(p.clone(),self.preview_profile))).copied().unwrap_or_default();
        let previous=crop;
        let can_edit=!self.busy()&&!self.confirm_move&&!self.preset_dialog&&!self.confirm_reset&&!self.system_settings;
        ui.columns(2, |cols| {
            let p = self.preview.as_ref();
            if manual {
                if let Some(p)=p {
                    crop_editor(&mut cols[0],&p.original,p.original_size,&settings,&mut crop,height,l,can_edit);
                } else {
                    image_panel(&mut cols[0],l.t("Original","Original"),None,height,l.t("Bild auswählen","Select an image"));
                }
            } else if image_panel(&mut cols[0], l.t("Original", "Original"),
                p.map(|p| (&p.original, p.original_size)), height,
                if self.selected.is_some() { l.t("Vorschau erstellen", "Generate preview") } else { l.t("Bild auswählen", "Select an image") }) { zoom=Some(false); }
            let output=p.filter(|_|has_output&&!self.crop_dirty).and_then(|p|p.output.as_ref().map(|t|(t,p.output_size)));
            if image_panel(&mut cols[1], &format!("{} ({format})",l.t("Ausgabe","Output")),
                output, height, if !has_output{l.t("Ausgabe auswählen","Select an output")}else if self.selected.is_none(){l.t("Bild auswählen","Select an image")}else if self.busy()&&self.progress.1==0 {l.t("Vorschau wird erstellt …","Generating preview …")}else if self.preview_requested {l.t("Vorschau wird aktualisiert …","Updating preview …")}else{l.t("Vorschau aktualisieren","Refresh preview")}) { zoom=Some(true); }
        });
        if manual && crop!=previous {
            if let Some(path)=selected{self.crops.insert((path,self.preview_profile),crop);}
            self.queue_preview();
        }
        if zoom.is_some() { self.zoom=zoom; }
        ui.add_space(6.0);
        ui.columns(3, |cols| {
            let p = self.preview.as_ref();
            let out=p.filter(|p|has_output&&!self.crop_dirty && p.output.is_some());
            metric(&mut cols[0], l.t("Originaldatei", "Original size"), p.map(|p| size(p.input_bytes)),
                p.map(|p|format!("{} × {} px",p.original_size.0,p.original_size.1)), theme::TEXT,"file");
            metric(&mut cols[1], l.t("Ausgabedatei", "Output size"), out.map(|p| size(p.output_bytes)),
                out.map(|p|format!("{} × {} px",p.output_size.0,p.output_size.1)), theme::TEXT,"file");
            let saving = out.filter(|p| p.input_bytes > 0).map(|p| 100.0 - p.output_bytes as f64 / p.input_bytes as f64 * 100.0);
            metric(&mut cols[2], l.t("Ersparnis", "Savings"), saving.map(|x| format!("{x:.1} %")),
                out.map(|p|if p.input_bytes>=p.output_bytes {size(p.input_bytes-p.output_bytes)} else {format!("+{}",size(p.output_bytes-p.input_bytes))}),
                match saving { Some(x) if x < 0.0 => theme::WARNING, Some(_) => theme::SUCCESS, None => theme::MUTED },"chart");
        });
    }

    fn footer(&mut self,ui:&mut egui::Ui,ctx:&egui::Context){
        let l=self.language;let busy=self.busy();
        let modal=self.confirm_move||self.preset_dialog||self.confirm_reset||self.system_settings;
        let status=if self.status.is_empty(){l.t("Lokale Verarbeitung","Local processing").to_owned()}else{self.status.clone()};
        ui.horizontal(|ui|{
            let (mark,_)=ui.allocate_exact_size(egui::vec2(10.0,16.0),egui::Sense::hover());
            ui.painter().line_segment([mark.left_bottom(),mark.right_top()],egui::Stroke::new(3.0_f32,theme::CYAN));
            ui.label(RichText::new("by RendoXar").font(theme::bold(12.0)).color(theme::TEXT));
            let label=if self.updater.available(){l.t("Update verfügbar","Update available")}else{l.t("Einstellungen","Settings")};
            if ui.add_enabled(!busy&&!modal,egui::Button::new(label).frame(false)).clicked(){self.zoom=None;self.system_settings=true;}
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                if busy&&self.progress.1>0{
                    if ui.button(l.t("Abbrechen","Cancel")).clicked(){self.cancel.store(true,Ordering::Relaxed);}
                }else if ui.add_enabled(!busy&&!modal&&!self.files.is_empty()&&self.active_count()>0,
                    theme::primary(l.t("Konvertieren","Convert"))).clicked(){self.request_batch(ctx);}
                if ui.add(egui::Button::new(l.t("Ergebnisse","Results")).frame(false)).clicked(){self.workspace=Workspace::Results;self.zoom=None;}
                if busy{ui.spinner();}
                let width=ui.available_width().max(0.0);
                if width>25.0{
                    ui.add_sized([width,25.0],egui::Label::new(RichText::new(&status)
                        .small().color(if self.status_error{theme::ERROR}else{theme::MUTED})).truncate()).on_hover_text(&status);
                }
            });
        });
        if self.progress.1>0{
            ui.add(egui::ProgressBar::new(self.progress.0 as f32/self.progress.1 as f32)
                .text(format!("{} / {}",self.progress.0,self.progress.1)));
        }
    }

}

fn folder_button(ui:&mut egui::Ui,path:Option<&Path>,l:Language)->bool{
    let name=path.map(|p|p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned())
        .unwrap_or_else(||l.t("Ordner wählen …","Choose folder …").into());
    let full=path.map(|p|p.display().to_string()).unwrap_or_else(||name.clone());
    let clicked=ui.add_sized([ui.available_width(),32.0],egui::Button::new(format!("{name}  …")).truncate()).on_hover_text(full).clicked();
    if path.is_some_and(|p|!p.is_dir()){
        ui.label(RichText::new(l.t("Ordner nicht verfügbar","Folder unavailable")).small().color(theme::WARNING));
    }
    clicked
}

fn settings_summary(l:Language,s:&Settings)->String{
    let dims=if s.resize==Resize::Original{l.t("Originalgröße","Original size").into()}else{format!("{} × {}",s.width,s.height)};
    let quality=if s.format==Format::Png||(s.format==Format::WebP&&s.lossless){l.t("verlustfrei","lossless").into()}else{format!("{} %",s.quality)};
    format!("{dims} · {} · {quality}",s.format.label())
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

fn metric(ui:&mut egui::Ui,label:&str,value:Option<String>,detail:Option<String>,color:egui::Color32,_icon:&str){
    ui.label(RichText::new(label).small().color(theme::MUTED));
    ui.label(RichText::new(value.unwrap_or_else(||"—".into())).font(theme::bold(18.0)).color(color));
    if let Some(detail)=detail{ui.label(RichText::new(detail).small().color(theme::MUTED));}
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
        if !self.busy() && !self.confirm_move && !self.preset_dialog && !self.confirm_reset && !self.system_settings {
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
        chrome::show(ctx,"ImageXar",env!("CARGO_PKG_VERSION"),self.language==Language::German);
        egui::TopBottomPanel::top("seamless-navigation").frame(theme::seamless(12,2)).show(ctx,|ui|self.navigation(ui));
        egui::TopBottomPanel::bottom("footer").frame(theme::seamless(12,8)).show(ctx,|ui|self.footer(ui,ctx));
        egui::TopBottomPanel::bottom("image-strip").frame(theme::seamless(12,4)).show(ctx,|ui|self.image_strip(ui));
        egui::CentralPanel::default().frame(theme::seamless(16,8)).show(ctx,|ui|{
            match self.workspace{
                Workspace::Images=>self.library(ui),
                Workspace::Preview=>egui::ScrollArea::vertical().id_salt("preview-workspace").auto_shrink([false,false])
                    .show(ui,|ui|self.center(ui,ctx)).inner,
                Workspace::Export|Workspace::Profiles|Workspace::Folders=>{
                    egui::ScrollArea::vertical().id_salt(("workspace-settings",self.workspace as u8)).auto_shrink([false,false]).show(ui,|ui|{
                        ui.add_enabled_ui(!self.busy()&&!self.confirm_move&&!self.preset_dialog&&!self.confirm_reset&&!self.system_settings,|ui|{
                            // Keep individual controls comfortable instead of stretching them across an ultrawide display.
                            ui.set_max_width(740.0);
                            match self.workspace{
                                Workspace::Export=>self.export_menu(ui),
                                Workspace::Profiles=>self.profiles_menu(ui),
                                Workspace::Folders=>self.folders_menu(ui),
                                _=>{}
                            }
                        });
                    });
                }
                Workspace::Results=>self.results_workspace(ui),
            }
        });
        if self.preset_dialog && !self.busy(){self.preset_window(ctx);}
        if self.confirm_move && !self.busy() {
            let l=self.language;
            let mut confirm=false;
            let modal=egui::Modal::new(egui::Id::new("confirm-move")).show(ctx,|ui|{
                ui.set_width((ctx.screen_rect().width()-60.0).min(520.0));theme::heading(ui,l.t("Originale verschieben?","Move originals?"));
                ui.label(l.t("Erst nach allen erfolgreichen, geprüften Ausgaben wird das jeweilige Original verschoben. Bei Fehler oder Abbruch bleibt es erhalten, sofern es noch nicht verschoben wurde.","Only after all outputs for an original succeed and verify is it moved. On failure or cancellation it is retained if not already moved."));
                ui.label(format!("{} {}",self.files.len(),l.t("Bilder","images")));
                ui.label(format!("{} {}",self.active_count(),l.t("Ausgaben pro Original","outputs per original")));
                egui::ScrollArea::vertical().max_height(160.0).show(ui,|ui|{for (_,p) in self.active_outputs(){if let Some(d)=p.output.as_ref().or(self.output.as_ref()){ui.label(format!("{}: {}",p.name,d.display()));}}});
                if let Some(p)=&self.prefs.archive {ui.label(format!("{}: {}",l.t("Originale","Originals"),p.display()));}
                ui.horizontal(|ui|{
                    if ui.add(theme::primary(l.t("Exportieren & verschieben","Export & move"))).clicked(){confirm=true;}
                    if ui.button(l.t("Abbrechen","Cancel")).clicked(){self.confirm_move=false;}
                });
            });
            if modal.should_close() || confirm {self.confirm_move=false;}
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
            let l=self.language;let mut reset=false;
            let modal=egui::Modal::new(egui::Id::new("confirm-reset")).show(ctx,|ui|{
                ui.set_width((ctx.screen_rect().width()-60.0).min(500.0));theme::heading(ui,l.t("Lokale Einstellungen entfernen?","Remove local settings?"));
                    ui.label(l.t("Löscht ImageXar-Ausgabeprofile, Ordnerwahl, Sprache und Konvertierungseinstellungen einschließlich der Verschiebeoption. Bilder bleiben erhalten.","Deletes ImageXar output profiles, folder choices, language and conversion settings including the move option. Images are not touched."));
                    ui.horizontal(|ui|{
                        if ui.button(l.t("Einstellungen entfernen","Remove settings")).clicked(){reset=true;}
                        if ui.button(l.t("Abbrechen","Cancel")).clicked(){self.confirm_reset=false;}
                    });
                });
            if reset {
                match Preferences::remove_local(){
                    Ok(())=>{
                        self.prefs=Preferences::default();self.prefs.profiles_migrated=true;self.prefs.initialize_export_mode();self.output=None;self.move_original=false;self.preview_profile=None;self.manage_profile=None;self.workspace=Workspace::Images;self.strip_start=0;self.crops.clear();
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
            if modal.should_close(){self.confirm_reset=false;}
        }
        if self.preview_requested && !self.busy() && !self.preset_dialog && !self.confirm_move && !self.confirm_reset && !self.system_settings {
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
