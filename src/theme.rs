//! Shared Xar visual foundation: neutral graphite, no branding graphics.
use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, TextStyle};

pub const WINDOW: Color32 = Color32::from_gray(25);
pub const PANEL: Color32 = Color32::from_gray(37);
pub const FIELD: Color32 = Color32::from_gray(22);
pub const BORDER: Color32 = Color32::from_gray(66);
pub const TEXT: Color32 = Color32::from_gray(224);
pub const TITLE: Color32 = Color32::from_gray(245);
const CONTROL_BORDER: Color32 = Color32::from_gray(105);
pub const MUTED: Color32 = Color32::from_rgb(170, 170, 170);
pub const SUCCESS: Color32 = Color32::from_rgb(128, 168, 140);
pub const WARNING: Color32 = Color32::from_rgb(197, 163, 107);
pub const ERROR: Color32 = Color32::from_rgb(196, 119, 119);

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size.y = 32.0;
    style.spacing.indent = 16.0;
    style.text_styles.insert(TextStyle::Body, FontId::proportional(13.0));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(13.0));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(11.0));
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(19.0));

    let mut v = egui::Visuals::dark();
    v.panel_fill = WINDOW;
    v.window_fill = PANEL;
    v.extreme_bg_color = FIELD;
    v.faint_bg_color = Color32::from_gray(38);
    v.override_text_color = Some(TEXT);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.selection.bg_fill = Color32::from_gray(70);
    v.selection.stroke = Stroke::new(1.0, TEXT);
    v.widgets.noninteractive.bg_fill = PANEL;
    v.widgets.noninteractive.weak_bg_fill = PANEL;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    for (widget, shade) in [
        (&mut v.widgets.inactive, 48),
        (&mut v.widgets.hovered, 65),
        (&mut v.widgets.active, 78),
        (&mut v.widgets.open, 60),
    ] {
        widget.bg_fill = Color32::from_gray(shade);
        widget.weak_bg_fill = widget.bg_fill;
        widget.bg_stroke = Stroke::new(1.0, CONTROL_BORDER);
        widget.fg_stroke = Stroke::new(1.5, TITLE);
        widget.corner_radius = CornerRadius::same(4);
    }
    style.visuals = v;
    ctx.set_style(style);
}

pub fn panel() -> egui::Frame {
    egui::Frame::default().fill(PANEL).inner_margin(12)
        .stroke(Stroke::new(1.0, BORDER))
}

pub fn header() -> egui::Frame {
    panel().inner_margin(egui::Margin::symmetric(12, 5))
}

/// A lightly rounded surface for previews and metric cards.
pub fn card() -> egui::Frame {
    panel().inner_margin(0).corner_radius(CornerRadius::same(5))
}

pub fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(text).color(WINDOW).strong())
        .fill(TEXT).min_size(egui::vec2(132.0, 32.0))
}

/// Compact, high-contrast section headings shared by all Xar tools.
pub fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).heading().strong().color(TITLE));
}

/// The same monochrome X mark in the title bar and task switcher.
/// Drawn directly in pixels, so no additional image asset or dependency is needed.
pub fn window_icon() -> egui::IconData {
    const SIDE: usize = 64;
    let mut rgba = Vec::with_capacity(SIDE * SIDE * 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let dx = (px - 32.0).abs();
            let dy = (py - 32.0).abs();
            let edge = (dx - 20.0).max(0.0).hypot((dy - 20.0).max(0.0));
            let alpha = ((10.0 - edge + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
            let diagonal = (px - py).abs().min((px + py - 64.0).abs());
            let mark = diagonal <= 5.5 && dx <= 17.0 && dy <= 17.0;
            let gray = if mark { 235 } else { 51 };
            rgba.extend_from_slice(&[gray, gray, gray, alpha]);
        }
    }
    egui::IconData { rgba, width: SIDE as u32, height: SIDE as u32 }
}
