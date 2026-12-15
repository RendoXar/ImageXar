//! Xar Design Master: shared graphite surfaces, cyan accents and window chrome.
use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, TextStyle};

pub const WINDOW: Color32 = Color32::from_rgb(17, 23, 28);
pub const PANEL: Color32 = Color32::from_rgb(19, 24, 29);
pub const FIELD: Color32 = Color32::from_rgb(10, 15, 19);
pub const BORDER: Color32 = Color32::from_rgb(49, 59, 67);
pub const TEXT: Color32 = Color32::from_rgb(229, 234, 237);
pub const TITLE: Color32 = Color32::from_rgb(245, 248, 250);
pub const CYAN: Color32 = Color32::from_rgb(30, 207, 238);
pub const MUTED: Color32 = Color32::from_rgb(154, 168, 178);
pub const SUCCESS: Color32 = Color32::from_rgb(107, 221, 130);
pub const WARNING: Color32 = Color32::from_rgb(197, 163, 107);
pub const ERROR: Color32 = Color32::from_rgb(225, 125, 125);

/// Use the system's installed Segoe UI on Windows. Do not redistribute fonts.
/// egui's bundled proportional font remains the fallback on every platform.
pub fn bold(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("XarBold".into()))
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut bold_family = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("WINDIR") {
        let directory = std::path::PathBuf::from(root).join("Fonts");
        if let Ok(bytes) = std::fs::read(directory.join("segoeui.ttf")) {
            fonts.font_data.insert(
                "XarRegular".into(),
                egui::FontData::from_owned(bytes).into(),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "XarRegular".into());
        }
        if let Ok(bytes) = std::fs::read(directory.join("segoeuib.ttf")) {
            fonts
                .font_data
                .insert("XarBold".into(), egui::FontData::from_owned(bytes).into());
            bold_family.insert(0, "XarBold".into());
        }
    }
    fonts
        .families
        .insert(egui::FontFamily::Name("XarBold".into()), bold_family);
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 9.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.spacing.interact_size.y = 32.0;
    style.spacing.indent = 16.0;
    style.spacing.icon_width = 16.0;
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(13.0));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(11.0));
    style.text_styles.insert(TextStyle::Heading, bold(19.0));

    let mut v = egui::Visuals::dark();
    v.panel_fill = WINDOW;
    v.window_fill = PANEL;
    v.extreme_bg_color = FIELD;
    v.faint_bg_color = Color32::from_rgb(25, 32, 38);
    v.selection.bg_fill = Color32::from_rgb(20, 52, 62);
    v.selection.stroke = Stroke::new(1.0_f32, CYAN);
    v.widgets.noninteractive.bg_fill = PANEL;
    v.widgets.noninteractive.weak_bg_fill = PANEL;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    for (widget, fill, border) in [
        (
            &mut v.widgets.inactive,
            Color32::from_rgb(29, 36, 42),
            BORDER,
        ),
        (&mut v.widgets.hovered, Color32::from_rgb(35, 48, 57), CYAN),
        (&mut v.widgets.active, Color32::from_rgb(25, 58, 68), CYAN),
        (&mut v.widgets.open, Color32::from_rgb(30, 40, 47), CYAN),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0_f32, border);
        widget.fg_stroke = Stroke::new(1.5_f32, TEXT);
        widget.corner_radius = CornerRadius::same(6);
    }
    style.visuals = v;
    ctx.set_style(style);
}

pub fn seamless(x: i8, y: i8) -> egui::Frame {
    egui::Frame::default()
        .fill(WINDOW)
        .inner_margin(egui::Margin::symmetric(x, y))
}

pub fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(
        egui::RichText::new(text)
            .font(bold(14.0))
            .color(Color32::from_rgb(4, 22, 30)),
    )
    .fill(CYAN)
    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(100, 235, 250)))
    .min_size(egui::vec2(136.0, 32.0))
}

pub fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).heading().strong().color(TITLE));
}

/// Two interlocking chevrons. The geometry is shared by the header and icon.
const LEFT: [[f32; 2]; 6] = [
    [0.08, 0.12],
    [0.31, 0.12],
    [0.61, 0.5],
    [0.31, 0.88],
    [0.08, 0.88],
    [0.38, 0.5],
];
const RIGHT: [[f32; 2]; 6] = [
    [0.92, 0.12],
    [0.69, 0.12],
    [0.39, 0.5],
    [0.69, 0.88],
    [0.92, 0.88],
    [0.62, 0.5],
];

pub fn logo(p: &egui::Painter, rect: egui::Rect) {
    // Each chevron is split into two convex polygons.
    for (points, top, bottom) in [
        (
            LEFT,
            Color32::from_rgb(170, 182, 191),
            Color32::from_rgb(85, 100, 111),
        ),
        (RIGHT, Color32::from_rgb(212, 248, 255), CYAN),
    ] {
        let v = |i: usize| {
            rect.min + egui::vec2(points[i][0] * rect.width(), points[i][1] * rect.height())
        };
        p.add(egui::Shape::convex_polygon(
            vec![v(0), v(1), v(2), v(5)],
            top,
            Stroke::NONE,
        ));
        p.add(egui::Shape::convex_polygon(
            vec![v(5), v(2), v(3), v(4)],
            bottom,
            Stroke::NONE,
        ));
    }
}

fn inside(poly: &[[f32; 2]], x: f32, y: f32) -> bool {
    let mut result = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let [xi, yi] = poly[i];
        let [xj, yj] = poly[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            result = !result;
        }
        j = i;
    }
    result
}

pub fn window_icon() -> egui::IconData {
    const SIDE: usize = 64;
    let mut rgba = Vec::with_capacity(SIDE * SIDE * 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let px = (x as f32 + 0.5) / SIDE as f32;
            let py = (y as f32 + 0.5) / SIDE as f32;
            let pixel = if inside(&RIGHT, px, py) {
                if py < 0.5 {
                    [212, 248, 255, 255]
                } else {
                    [30, 207, 238, 255]
                }
            } else if inside(&LEFT, px, py) {
                if py < 0.5 {
                    [170, 182, 191, 255]
                } else {
                    [85, 100, 111, 255]
                }
            } else {
                [12, 16, 20, 255]
            };
            rgba.extend_from_slice(&pixel);
        }
    }
    egui::IconData {
        rgba,
        width: SIDE as u32,
        height: SIDE as u32,
    }
}

/// Lightweight geometric UI symbols: no icon font or additional dependencies.
pub fn symbol(p: &egui::Painter, r: egui::Rect, name: &str, color: Color32) {
    let at = |x: f32, y: f32| r.min + egui::vec2(x * r.width(), y * r.height());
    let stroke = Stroke::new(1.5_f32, color);
    let line = |a, b| {
        p.line_segment([a, b], stroke);
    };
    match name {
        "image" => {
            p.rect_stroke(r.shrink(2.0), 3, stroke, egui::StrokeKind::Inside);
            p.circle_filled(at(0.33, 0.31), 1.6, color);
            p.add(egui::Shape::line(
                vec![
                    at(0.13, 0.77),
                    at(0.42, 0.49),
                    at(0.59, 0.65),
                    at(0.76, 0.42),
                    at(0.88, 0.6),
                ],
                stroke,
            ));
        }
        "upload" => {
            line(at(0.5, 0.1), at(0.5, 0.68));
            p.add(egui::Shape::line(
                vec![at(0.25, 0.35), at(0.5, 0.1), at(0.75, 0.35)],
                stroke,
            ));
            p.add(egui::Shape::line(
                vec![
                    at(0.12, 0.64),
                    at(0.12, 0.88),
                    at(0.88, 0.88),
                    at(0.88, 0.64),
                ],
                stroke,
            ));
        }
        "sliders" => {
            for (y, x) in [(0.23, 0.38), (0.5, 0.68), (0.77, 0.45)] {
                line(at(0.08, y), at(0.92, y));
                p.circle_filled(at(x, y), 2.8, PANEL);
                p.circle_stroke(at(x, y), 2.8, stroke);
            }
        }
        "chart" => {
            for (x, y) in [(0.17, 0.63), (0.43, 0.4), (0.69, 0.16)] {
                p.rect_stroke(
                    egui::Rect::from_min_max(at(x, y), at(x + 0.15, 0.9)),
                    1,
                    stroke,
                    egui::StrokeKind::Inside,
                );
            }
        }
        "file" => {
            p.add(egui::Shape::closed_line(
                vec![
                    at(0.21, 0.08),
                    at(0.58, 0.08),
                    at(0.82, 0.32),
                    at(0.82, 0.91),
                    at(0.21, 0.91),
                ],
                stroke,
            ));
            p.add(egui::Shape::line(
                vec![at(0.58, 0.08), at(0.58, 0.32), at(0.82, 0.32)],
                stroke,
            ));
        }
        "zoom" => {
            p.circle_stroke(at(0.42, 0.42), r.width() * 0.26, stroke);
            line(at(0.61, 0.61), at(0.87, 0.87));
            line(at(0.29, 0.42), at(0.55, 0.42));
            line(at(0.42, 0.29), at(0.42, 0.55));
        }
        _ => {}
    }
}
