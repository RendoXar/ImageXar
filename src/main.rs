#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod chrome;
#[cfg(windows)]
mod native_dialog;
mod theme;
mod updater;
mod updater_core;

fn main() -> eframe::Result<()> {
    #[cfg(windows)]
    native_dialog::helper_mode();
    if updater::helper_mode() {
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_icon(theme::window_icon())
            .with_inner_size([1120.0, 760.0])
            .with_min_inner_size([760.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "ImageXar",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::ImageXar::default()))
        }),
    )
}
