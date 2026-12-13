//! Shared Xar visual foundation: neutral graphite, no branding graphics.
use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, TextStyle};

pub const WINDOW: Color32 = Color32::from_rgb(25, 25, 25);
pub const PANEL: Color32 = Color32::from_rgb(33, 33, 33);
pub const FIELD: Color32 = Color32::from_rgb(28, 28, 28);
pub const BORDER: Color32 = Color32::from_rgb(56, 56, 56);
pub const TEXT: Color32 = Color32::from_rgb(224, 224, 224);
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
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(18.0));

    let mut v = egui::Visuals::dark();
    v.panel_fill = WINDOW;
    v.window_fill = PANEL;
    v.extreme_bg_color = FIELD;
    v.faint_bg_color = Color32::from_gray(38);
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = Color32::from_gray(70);
    v.selection.stroke = Stroke::new(1.0, TEXT);
    v.widgets.noninteractive.bg_fill = PANEL;
    v.widgets.noninteractive.weak_bg_fill = PANEL;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    for (widget, shade) in [
        (&mut v.widgets.inactive, 43),
        (&mut v.widgets.hovered, 57),
        (&mut v.widgets.active, 70),
        (&mut v.widgets.open, 52),
    ] {
        widget.bg_fill = Color32::from_gray(shade);
        widget.weak_bg_fill = widget.bg_fill;
        widget.bg_stroke = Stroke::new(1.0, BORDER);
        widget.fg_stroke = Stroke::new(1.0, TEXT);
        widget.corner_radius = CornerRadius::same(6);
    }
    style.visuals = v;
    ctx.set_style(style);
}

pub fn panel() -> egui::Frame {
    egui::Frame::default().fill(PANEL).inner_margin(12)
        .stroke(Stroke::new(1.0, BORDER))
}

pub fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(text).color(WINDOW).strong())
        .fill(TEXT).min_size(egui::vec2(132.0, 32.0))
}
