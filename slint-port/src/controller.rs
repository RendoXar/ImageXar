//! Initial read-only port of the import/preview slice. The existing library
//! is authoritative; this candidate cannot export, archive or update files.
use crate::MainWindow;
use image::DynamicImage;
use imagexar::processing::{self, CropSelection, Settings};
use slint::{ComponentHandle, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel};
use std::{
    cell::RefCell,
    collections::HashSet,
    path::{Path, PathBuf},
    rc::Rc,
};

const MAX_FILES: usize = 1000;

#[cfg(windows)]
use slint::winit_030::WinitWindowAccessor;

#[cfg(windows)]
struct PendingDialog {
    request: crate::native_dialog::Request,
    receiver: std::sync::mpsc::Receiver<crate::native_dialog::Selection>,
    folder: bool,
}

struct Raster {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Raster {
    fn new(image: &DynamicImage) -> Self {
        let image = image.thumbnail(1100, 760).into_rgba8();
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
    output: Raster,
    detail: String,
}

fn preview(path: &Path) -> processing::Result<Preview> {
    let (source, input_bytes, _) = processing::load_identified(path)?;
    let (encoded, dimensions) =
        processing::encode_transformed(&source, &Settings::default(), CropSelection::default())?;
    let original_dimensions = (source.width(), source.height());
    let original = Raster::new(&source);
    drop(source);
    let decoded = image::load_from_memory(&encoded)?;
    Ok(Preview {
        original,
        output: Raster::new(&decoded),
        detail: format!(
            "{} × {} px · {:.2} MiB   →   {} × {} px · {:.2} MiB",
            original_dimensions.0,
            original_dimensions.1,
            input_bytes as f64 / 1048576.0,
            dimensions.0,
            dimensions.1,
            encoded.len() as f64 / 1048576.0,
        ),
    })
}

pub struct Controller {
    ui: slint::Weak<MainWindow>,
    files: Vec<PathBuf>,
    #[cfg(windows)]
    pending: Option<PendingDialog>,
}

impl Controller {
    pub fn attach(ui: &MainWindow) -> Rc<RefCell<Self>> {
        let controller = Rc::new(RefCell::new(Self {
            ui: ui.as_weak(),
            files: Vec::new(),
            #[cfg(windows)]
            pending: None,
        }));
        let state = controller.clone();
        ui.on_pick(move |folder| state.borrow_mut().pick(folder));
        let state = controller.clone();
        ui.on_select_image(move |index| {
            if let Ok(index) = usize::try_from(index) {
                state.borrow_mut().select(index);
            }
        });
        let state = controller.clone();
        ui.on_clear(move || state.borrow_mut().clear());
        #[cfg(windows)]
        {
            let state = controller.clone();
            ui.on_dialog_finished(move || state.borrow_mut().dialog_finished());
        }
        controller
    }

    fn clear(&mut self) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        if ui.get_busy() {
            return;
        }
        self.files.clear();
        ui.set_names(ModelRc::new(VecModel::<SharedString>::default()));
        ui.set_selected(-1);
        ui.set_original(slint::Image::default());
        ui.set_output(slint::Image::default());
        ui.set_detail("".into());
        ui.set_status("Keine Bilder ausgewählt.".into());
    }

    fn select(&mut self, index: usize) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        if ui.get_busy() || index >= self.files.len() {
            return;
        }
        let path = self.files[index].clone();
        ui.set_selected(index as i32);
        ui.set_busy(true);
        ui.set_original(slint::Image::default());
        ui.set_output(slint::Image::default());
        ui.set_detail("".into());
        ui.set_status("Vorschau wird erstellt …".into());
        let weak = self.ui.clone();
        let spawn = std::thread::Builder::new()
            .name("imagexar-preview".into())
            .spawn(move || {
                let result = preview(&path).map_err(|error| error.to_string());
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    ui.set_busy(false);
                    match result {
                        Ok(data) => {
                            ui.set_original(data.original.into_slint());
                            ui.set_output(data.output.into_slint());
                            ui.set_detail(data.detail.into());
                            ui.set_status("Vorschau bereit.".into());
                        }
                        Err(error) => ui.set_status(error.into()),
                    }
                });
            });
        if let Err(error) = spawn {
            ui.set_busy(false);
            ui.set_status(error.to_string().into());
        }
    }

    fn import(&mut self, paths: Vec<PathBuf>, folder: bool) {
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        let mut known: HashSet<_> = self.files.iter().cloned().collect();
        let mut add = |path: PathBuf| {
            if self.files.len() >= MAX_FILES
                || !processing::supported(&path)
                || !std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file())
            {
                return;
            }
            let path = path.canonicalize().unwrap_or(path);
            if known.insert(path.clone()) {
                self.files.push(path);
            }
        };
        for path in paths {
            if folder {
                match std::fs::read_dir(&path) {
                    Ok(entries) => {
                        for entry in entries.flatten().take(MAX_FILES * 10) {
                            add(entry.path());
                        }
                    }
                    Err(error) => ui.set_status(error.to_string().into()),
                }
            } else {
                add(path);
            }
        }
        let names: Vec<SharedString> = self
            .files
            .iter()
            .map(|path| {
                path.file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
                    .as_ref()
                    .into()
            })
            .collect();
        ui.set_names(ModelRc::new(VecModel::from(names)));
        if !self.files.is_empty() && ui.get_selected() < 0 {
            self.select(0);
        }
    }

    #[cfg(windows)]
    fn pick(&mut self, folder: bool) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Some(ui) = self.ui.upgrade() else {
            return;
        };
        if ui.get_busy() || self.pending.is_some() {
            return;
        }
        let owner = ui
            .window()
            .with_winit_window(|window| match window.window_handle().ok()?.as_raw() {
                RawWindowHandle::Win32(handle) => Some(handle.hwnd),
                _ => None,
            })
            .flatten();
        let Some(owner) = owner else {
            ui.set_status("Native Fensterkennung nicht verfügbar.".into());
            return;
        };
        let (tx, receiver) = std::sync::mpsc::channel();
        let weak = self.ui.clone();
        let result = crate::native_dialog::Request::start(owner, false, !folder, move |result| {
            let _ = tx.send(result);
            let _ = weak.upgrade_in_event_loop(|ui| ui.invoke_dialog_finished());
        });
        match result {
            Ok(request) => {
                self.pending = Some(PendingDialog {
                    request,
                    receiver,
                    folder,
                });
                ui.set_busy(true);
            }
            Err(error) => ui.set_status(error.into()),
        }
    }

    #[cfg(not(windows))]
    fn pick(&mut self, folder: bool) {
        let picker = rfd::FileDialog::new();
        let paths = if folder {
            picker.pick_folder().into_iter().collect()
        } else {
            picker
                .add_filter("Bilder", processing::EXTENSIONS)
                .pick_files()
                .unwrap_or_default()
        };
        self.import(paths, folder);
    }

    #[cfg(windows)]
    fn dialog_finished(&mut self) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        let result = pending.receiver.try_recv();
        drop(pending.request);
        if let Some(ui) = self.ui.upgrade() {
            ui.set_busy(false);
            match result {
                Ok(Ok(paths)) => self.import(paths, pending.folder),
                Ok(Err(error)) => ui.set_status(error.into()),
                Err(error) => ui.set_status(error.to_string().into()),
            }
        }
    }
}
