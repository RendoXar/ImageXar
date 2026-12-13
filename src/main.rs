#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod updater;
mod chrome;
mod theme;

fn main() -> eframe::Result<()> {
    if updater::helper_mode(){return Ok(());}
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_icon(theme::window_icon())
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1050.0, 650.0]),
        ..Default::default()
    };
    eframe::run_native("ImageXar", options, Box::new(|cc| {
        theme::apply(&cc.egui_ctx);
        Ok(Box::new(app::ImageXar::default()))
    }))
}
