use crate::theme;
use eframe::egui::{self, ColorImage, RichText, TextureHandle};
use image::DynamicImage;
use imagexar::processing::{self, Format, Resize, Settings, EXTENSIONS, MAX_EDGE};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
        Arc,
    },
    thread,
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
    output: ColorImage,
    original_size: (u32, u32),
    output_size: (u32, u32),
    input_bytes: u64,
    output_bytes: u64,
}

struct Preview {
    original: TextureHandle,
    output: TextureHandle,
    original_size: (u32, u32),
    output_size: (u32, u32),
    input_bytes: u64,
    output_bytes: u64,
}

enum Event {
    Preview(processing::Result<PreviewData>),
    Progress { done: usize, total: usize, name: String, error: bool },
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
}

impl Default for ImageXar {
    fn default() -> Self {
        Self {
            language: Language::German, files: Vec::new(), selected: None,
            output: None, settings: Settings::default(), recursive: false,
            preview: None, receiver: None, cancel: Arc::new(AtomicBool::new(false)),
            progress: (0, 0), status: String::new(), status_error: false, results: Vec::new(),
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

fn make_preview(path: &Path, settings: &Settings) -> processing::Result<PreviewData> {
    let (source, input_bytes) = processing::load(path)?;
    let transformed = processing::transform(&source, settings)?;
    let encoded = processing::encode(&transformed, settings)?;
    // Display the actual encoded result, including compression artifacts.
    let output = image::load_from_memory(&encoded)?;
    Ok(PreviewData {
        original: preview_image(&source), output: preview_image(&output),
        original_size: (source.width(), source.height()),
        output_size: (output.width(), output.height()),
        input_bytes, output_bytes: encoded.len() as u64,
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
            if !processing::supported(&path) || !path.is_file() { continue; }
            let path = path.canonicalize().unwrap_or(path);
            if !self.files.contains(&path) { self.files.push(path); count += 1; }
        }
        if self.selected.is_none() && !self.files.is_empty() {
            self.selected = Some(0);
            self.preview = None;
        }
        let l = self.language;
        self.set_status(format!("{count} {}", l.t("Bilder hinzugefügt", "images added")), false);
    }

    fn remove_selected(&mut self) {
        if let Some(i) = self.selected {
            self.files.remove(i);
            self.selected = if self.files.is_empty() { None } else { Some(i.min(self.files.len()-1)) };
            self.preview = None;
        }
    }

    fn choose_output(&mut self) -> bool {
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.output = Some(dir);
            true
        } else { false }
    }

    fn start_preview(&mut self, ctx: &egui::Context) {
        if self.busy() { return; }
        let Some(path) = self.selected.and_then(|i| self.files.get(i)).cloned() else { return };
        let settings = self.settings.clone();
        let (tx, rx) = mpsc::channel();
        self.receiver = Some(rx);
        self.preview = None;
        self.progress = (0, 0);
        self.set_status(self.language.t("Vorschau wird erstellt …", "Generating preview …"), false);
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(Event::Preview(make_preview(&path, &settings)));
            ctx.request_repaint();
        });
    }

    fn start_batch(&mut self, ctx: &egui::Context) {
        if self.busy() || self.files.is_empty() { return; }
        if self.output.is_none() && !self.choose_output() { return; }
        let Some(output) = self.output.clone() else { return };
        let paths = self.files.clone();
        let settings = self.settings.clone();
        let (tx, rx) = mpsc::channel();
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        self.receiver = Some(rx);
        self.results.clear();
        self.progress = (0, paths.len());
        self.set_status(self.language.t("Konvertierung läuft …", "Converting …"), false);
        let ctx = ctx.clone();
        thread::spawn(move || {
            let total = paths.len();
            let (mut successful, mut failed) = (0, 0);
            for (i, path) in paths.iter().enumerate() {
                if cancel.load(Ordering::Relaxed) { break; }
                let (name, error) = match processing::convert(path, &output, &settings) {
                    Ok(out) => { successful += 1; (filename(&out), false) }
                    Err(e) => { failed += 1; (format!("{}: {e}", filename(path)), true) }
                };
                if tx.send(Event::Progress { done: i + 1, total, name, error }).is_err() { return; }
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
                            self.preview = Some(Preview {
                                original: ctx.load_texture("original", p.original, egui::TextureOptions::LINEAR),
                                output: ctx.load_texture("output", p.output, egui::TextureOptions::LINEAR),
                                original_size: p.original_size, output_size: p.output_size,
                                input_bytes: p.input_bytes, output_bytes: p.output_bytes,
                            });
                            self.set_status(self.language.t("Vorschau bereit", "Preview ready"), false);
                        }
                        Err(e) => self.set_status(e.to_string(), true),
                    }
                }
                Ok(Event::Progress { done, total, name, error }) => {
                    self.progress = (done, total);
                    self.results.push((name, error));
                }
                Ok(Event::Finished { successful, failed, cancelled }) => {
                    self.receiver = None;
                    let l = self.language;
                    let state = if cancelled { l.t("Abgebrochen", "Cancelled") } else { l.t("Abgeschlossen", "Finished") };
                    self.set_status(format!("{state}: {successful} {}, {failed} {}",
                        l.t("exportiert", "exported"), l.t("Fehler", "errors")), failed > 0);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.receiver = None;
                    self.set_status(self.language.t("Verarbeitung unerwartet beendet.", "Worker stopped unexpectedly."), true);
                }
            }
        }
    }

    fn library(&mut self, ui: &mut egui::Ui) {
        let l = self.language;
        theme::heading(ui, l.t("Dateien", "Files"));
        ui.label(RichText::new(format!("{} {}", self.files.len(), l.t("Bilder", "images"))).color(theme::MUTED))
            .on_hover_text(format!("{} {MAX_FILES}", l.t("Maximal", "Maximum")));
        ui.separator();
        ui.add_enabled_ui(!self.busy(), |ui| {
            let drop = egui::Button::new(RichText::new(l.t("+  Bilder hier ablegen\noder auswählen", "+  Drop images here\nor browse")).size(14.0))
                .fill(theme::FIELD).stroke(egui::Stroke::new(1.0, theme::BORDER));
            if ui.add_sized([ui.available_width(), 88.0], drop).clicked() {
                if let Some(paths) = rfd::FileDialog::new().add_filter(l.t("Bilder", "Images"), EXTENSIONS).pick_files() {
                    self.add_files(paths);
                }
            }
            if ui.button(l.t("Ordner hinzufügen", "Add folder")).clicked() {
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
                    self.files.clear(); self.selected = None; self.preview = None;
                }
            });
            egui::ScrollArea::vertical().id_salt("files").auto_shrink([false, false]).show(ui, |ui| {
                for (i, path) in self.files.iter().enumerate() {
                    let response = ui.selectable_label(self.selected == Some(i), filename(path))
                        .on_hover_text(path.display().to_string());
                    if response.clicked() && self.selected != Some(i) {
                        self.selected = Some(i);
                        self.preview = None;
                    }
                    ui.add_space(3.0);
                }
            });
        });
    }

    fn options(&mut self, ui: &mut egui::Ui) {
        let l = self.language;
        let old = self.settings.clone();
        theme::heading(ui, l.t("Ausgabe", "Output"));
        ui.separator();
        egui::ScrollArea::vertical().id_salt("options").auto_shrink([false, false]).show(ui, |ui| {
            ui.add_enabled_ui(!self.busy(), |ui| {
                ui.label(RichText::new(l.t("Abmessungen", "Dimensions")).strong());
                egui::ComboBox::from_id_salt("preset").width(ui.available_width())
                    .selected_text(l.t("Vorlage wählen", "Choose preset")).show_ui(ui, |ui| {
                        for (label, w, h) in [("HD", 1280, 720), ("Full HD", 1920, 1080), ("QHD", 2560, 1440),
                            ("Ultrawide", 3440, 1440), ("4K", 3840, 2160), ("Square", 1080, 1080)] {
                            if ui.selectable_label(false, label).clicked() {
                                self.settings.width = w; self.settings.height = h; self.settings.resize = Resize::Fit;
                            }
                        }
                    });
                ui.label(l.t("Größenanpassung", "Resize mode"));
                egui::ComboBox::from_id_salt("resize").width(ui.available_width())
                    .selected_text(resize_label(l, self.settings.resize)).show_ui(ui, |ui| {
                        for mode in [Resize::Original, Resize::Fit, Resize::Crop, Resize::Pad] {
                            ui.selectable_value(&mut self.settings.resize, mode, resize_label(l, mode));
                        }
                    });
                ui.add_enabled_ui(self.settings.resize != Resize::Original, |ui| {
                    ui.columns(2, |cols| {
                        cols[0].label(l.t("Breite (px)", "Width (px)"));
                        cols[0].add(egui::DragValue::new(&mut self.settings.width).range(1..=MAX_EDGE));
                        cols[1].label(l.t("Höhe (px)", "Height (px)"));
                        cols[1].add(egui::DragValue::new(&mut self.settings.height).range(1..=MAX_EDGE));
                    });
                    ui.checkbox(&mut self.settings.upscale, l.t("Hochskalierung erlauben", "Allow upscaling"));
                });
                ui.separator();
                ui.label(RichText::new(l.t("Dateiformat", "File format")).strong());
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
                    ui.label(l.t("Qualität", "Quality"));
                    ui.scope(|ui| {
                        let width = (ui.available_width() - 70.0).max(64.0);
                        ui.spacing_mut().slider_width = width;
                        ui.add(egui::Slider::new(&mut self.settings.quality, 1..=100).suffix(" %"));
                    });
                }
                if self.settings.format == Format::Jpeg || self.settings.resize == Resize::Pad {
                    ui.horizontal(|ui| {
                        ui.label(l.t("Hintergrund", "Background"));
                        ui.color_edit_button_srgb(&mut self.settings.background);
                    });
                }
                ui.separator();
                ui.label(RichText::new(l.t("Zielordner", "Output folder")).strong());
                if let Some(dir) = &self.output {
                    ui.label(RichText::new(dir.display().to_string()).small().color(theme::MUTED));
                } else {
                    ui.label(RichText::new(l.t("Noch nicht gewählt", "Not selected")).color(theme::MUTED));
                }
                if ui.button(l.t("Ordner wählen", "Choose folder")).clicked() { self.choose_output(); }
                ui.separator();
                ui.collapsing(l.t("Weitere Informationen", "More information"), |ui| {
                    ui.label(l.t("Originale bleiben unverändert. Ausgaben erhalten bei Namenskonflikten eine Nummer. Metadaten werden nicht übernommen.", "Originals remain unchanged. Output names are numbered on conflicts. Source metadata is not copied."));
                    ui.label(l.t("Animationen: nur erstes Bild. Zuschnitt: zentriert. Ausgabe: 8 Bit pro Kanal.", "Animations: first frame only. Crop: centered. Output: 8 bits per channel."));
                });
            });
        });
        if old != self.settings { self.preview = None; }
    }

    fn center(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let l = self.language;
        ui.horizontal(|ui| {
            theme::heading(ui, l.t("Vorschau", "Preview"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(self.selected.is_some() && !self.busy(),
                    egui::Button::new(if self.preview.is_some() {
                        l.t("Vorschau aktualisieren", "Refresh preview")
                    } else { l.t("Vorschau erstellen", "Generate preview") })).clicked() {
                    self.start_preview(ctx);
                }
            });
        });
        ui.separator();
        let height = (ui.available_height() * 0.52).clamp(160.0, 420.0);
        ui.columns(2, |cols| {
            let p = self.preview.as_ref();
            image_panel(&mut cols[0], l.t("Original", "Original"),
                p.map(|p| (&p.original, p.original_size)), height, if self.selected.is_some() { l.t("Vorschau erstellen", "Generate preview") } else { l.t("Bild auswählen", "Select an image") });
            image_panel(&mut cols[1], l.t("Ausgabe", "Output"),
                p.map(|p| (&p.output, p.output_size)), height, l.t("Vorschau erstellen", "Generate preview"));
        });
        ui.add_space(4.0);
        ui.columns(3, |cols| {
            let p = self.preview.as_ref();
            metric(&mut cols[0], l.t("Originaldatei", "Original size"), p.map(|p| size(p.input_bytes)), theme::TEXT);
            metric(&mut cols[1], l.t("Ausgabedatei", "Output size"), p.map(|p| size(p.output_bytes)), theme::TEXT);
            let saving = p.filter(|p| p.input_bytes > 0).map(|p| 100.0 - p.output_bytes as f64 / p.input_bytes as f64 * 100.0);
            metric(&mut cols[2], l.t("Ersparnis", "Savings"), saving.map(|x| format!("{x:.1} %")),
                match saving { Some(x) if x < 0.0 => theme::WARNING, Some(_) => theme::SUCCESS, None => theme::MUTED });
        });
        ui.separator();
        theme::heading(ui, l.t("Ergebnisse", "Results"));
        egui::ScrollArea::vertical().id_salt("results").auto_shrink([false, false]).show(ui, |ui| {
            if self.results.is_empty() {
                ui.label(RichText::new(l.t("Noch kein Export ausgeführt.", "No export yet.")).color(theme::MUTED));
            }
            for (name, error) in &self.results {
                ui.label(RichText::new(name).color(if *error { theme::ERROR } else { theme::SUCCESS }));
            }
        });
    }

    fn footer(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let l = self.language;
        let busy = self.busy();
        ui.horizontal(|ui| {
            ui.label(RichText::new("by RendoXar").small().color(theme::MUTED));
            ui.separator();
            if busy { ui.spinner(); }
            ui.label(format!("{} {}", self.files.len(), l.t("Bilder", "images")));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(!busy && !self.files.is_empty(), theme::primary(l.t("Konvertieren", "Convert"))).clicked() {
                    self.start_batch(ctx);
                }
                if ui.add_enabled(busy && self.progress.1 > 0, egui::Button::new(l.t("Abbrechen", "Cancel"))).clicked() {
                    self.cancel.store(true, Ordering::Relaxed);
                }
            });
        });
        if self.progress.1 > 0 {
            ui.add(egui::ProgressBar::new(self.progress.0 as f32 / self.progress.1 as f32)
                .text(format!("{} / {}", self.progress.0, self.progress.1)));
        }
        ui.label(RichText::new(if self.status.is_empty() { l.t("Bereit · lokale Verarbeitung", "Ready · local processing") } else { &self.status })
            .small().color(if self.status_error { theme::ERROR } else { theme::MUTED }));
    }
}

fn resize_label(l: Language, mode: Resize) -> &'static str {
    match mode {
        Resize::Original => l.t("Originalgröße", "Original size"),
        Resize::Fit => l.t("Proportional einpassen", "Fit proportionally"),
        Resize::Crop => l.t("Exakt zuschneiden", "Crop to size"),
        Resize::Pad => l.t("Mit Hintergrund auffüllen", "Pad with background"),
    }
}

fn image_panel(ui: &mut egui::Ui, title: &str, data: Option<(&TextureHandle, (u32, u32))>, height: f32, placeholder: &str) {
    ui.label(RichText::new(title).strong());
    let width = ui.available_width();
    theme::card().fill(theme::FIELD)
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(egui::vec2((width - 2.0).max(1.0), height),
                egui::Layout::centered_and_justified(egui::Direction::TopDown), |ui| {
                if let Some((texture, _)) = data {
                    let original = texture.size_vec2();
                    let scale = ((width - 8.0) / original.x).min((height - 8.0) / original.y).min(1.0).max(0.01);
                    ui.image((texture.id(), original * scale));
                } else {
                    ui.label(RichText::new(placeholder).color(theme::MUTED));
                }
            });
        });
    if let Some((_, (w, h))) = data {
        ui.label(RichText::new(format!("{w} × {h} px")).small().color(theme::MUTED));
    }
}

fn metric(ui: &mut egui::Ui, label: &str, value: Option<String>, color: egui::Color32) {
    theme::card().inner_margin(8).show(ui, |ui| {
        ui.set_min_width((ui.available_width() - 2.0).max(0.0));
        ui.label(RichText::new(label).small().color(theme::MUTED));
        ui.label(RichText::new(value.unwrap_or_else(|| "—".into())).size(18.0).color(color).strong());
    });
}

impl eframe::App for ImageXar {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        if !self.busy() {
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
        egui::TopBottomPanel::top("header").frame(theme::header()).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("ImageXar").size(18.0).color(theme::TITLE));
                ui.label(RichText::new(env!("CARGO_PKG_VERSION")).small().color(theme::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.selectable_value(&mut self.language, Language::English, "EN");
                    ui.selectable_value(&mut self.language, Language::German, "DE");
                });
            });
        });
        egui::TopBottomPanel::bottom("footer").frame(theme::panel()).show(ctx, |ui| self.footer(ui, ctx));
        egui::SidePanel::left("library").default_width(238.0).min_width(190.0).max_width(330.0)
            .resizable(true).frame(theme::panel()).show(ctx, |ui| self.library(ui));
        egui::SidePanel::right("output").default_width(290.0).min_width(240.0).max_width(360.0)
            .resizable(true).frame(theme::panel()).show(ctx, |ui| self.options(ui));
        egui::CentralPanel::default().frame(egui::Frame::default().fill(theme::WINDOW).inner_margin(16))
            .show(ctx, |ui| self.center(ui, ctx));
    }
}
