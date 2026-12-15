//! Compact branded header and native window commands.
use crate::theme;
use eframe::egui::{self, Align2, Color32, FontId, Rect, Sense, Stroke, Vec2};

pub const HEIGHT: f32 = 44.0;

fn button(
    ui: &mut egui::Ui,
    rect: Rect,
    id: &str,
    label: &str,
    kind: &str,
    maximized: bool,
) -> bool {
    let response = ui
        .interact(rect, ui.id().with(id), Sense::click())
        .on_hover_text(label);
    let p = ui.painter();
    if response.hovered() {
        p.rect_filled(
            rect,
            4,
            if kind == "close" {
                Color32::from_rgb(152, 48, 57)
            } else {
                Color32::from_rgb(45, 57, 65)
            },
        );
    }
    let c = rect.center();
    let stroke = Stroke::new(1.4_f32, theme::TEXT);
    match kind {
        "min" => {
            p.line_segment(
                [c + egui::vec2(-5.0, 0.0), c + egui::vec2(5.0, 0.0)],
                stroke,
            );
        }
        "max" => {
            let r = Rect::from_center_size(c, egui::vec2(10.0, 10.0));
            if maximized {
                p.rect_stroke(
                    r.translate(egui::vec2(2.5, -2.5)),
                    0,
                    stroke,
                    egui::StrokeKind::Inside,
                );
                p.rect_filled(r, 0, theme::PANEL);
            }
            p.rect_stroke(r, 0, stroke, egui::StrokeKind::Inside);
        }
        _ => {
            p.line_segment(
                [c + egui::vec2(-4.5, -4.5), c + egui::vec2(4.5, 4.5)],
                stroke,
            );
            p.line_segment(
                [c + egui::vec2(-4.5, 4.5), c + egui::vec2(4.5, -4.5)],
                stroke,
            );
        }
    }
    response.clicked()
}

pub fn show(ctx: &egui::Context, product: &str, version: &str, german: bool) {
    egui::TopBottomPanel::top("xar_header")
        .show_separator_line(false)
        .exact_height(HEIGHT)
        .frame(egui::Frame::default().fill(theme::WINDOW))
        .show(ctx, |ui| {
            let (r, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), HEIGHT), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 0, theme::WINDOW);
            theme::logo(
                p,
                Rect::from_min_size(r.left_top() + egui::vec2(14.0, 8.0), egui::vec2(28.0, 28.0)),
            );
            let name = product.strip_suffix("Xar").unwrap_or(product);
            let name_pos = r.left_top() + egui::vec2(50.0, 22.0);
            let base = p.text(
                name_pos,
                Align2::LEFT_CENTER,
                name,
                theme::bold(22.0),
                theme::TITLE,
            );
            let mark = p.text(
                egui::pos2(base.right(), name_pos.y),
                Align2::LEFT_CENTER,
                "Xar",
                theme::bold(22.0),
                theme::CYAN,
            );
            p.text(
                egui::pos2(mark.right() + 12.0, name_pos.y + 2.0),
                Align2::LEFT_CENTER,
                version,
                FontId::proportional(11.0),
                theme::MUTED,
            );
            let right = r.right() - 6.0;
            let controls_y = r.top() + 9.0;
            let control = |i: f32| {
                Rect::from_min_size(
                    egui::pos2(right - i * 34.0, controls_y),
                    egui::vec2(32.0, 25.0),
                )
            };
            let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            // Reserve the entire control area before registering the draggable region.
            let drag = Rect::from_min_max(r.min, egui::pos2(right - 138.0, r.bottom()));
            let response = ui.interact(drag, ui.id().with("drag"), Sense::click_and_drag());
            if response.double_clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
            } else if response.drag_started_by(egui::PointerButton::Primary) {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            if button(
                ui,
                control(1.0),
                "close",
                if german { "Schließen" } else { "Close" },
                "close",
                maximized,
            ) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if button(
                ui,
                control(2.0),
                "max",
                if german {
                    "Maximieren / Wiederherstellen"
                } else {
                    "Maximize / Restore"
                },
                "max",
                maximized,
            ) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
            }
            if button(
                ui,
                control(3.0),
                "min",
                if german { "Minimieren" } else { "Minimize" },
                "min",
                maximized,
            ) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
        });
}

/// Native resize commands on the eight borders of the undecorated viewport.
pub fn resize_edges(ctx: &egui::Context) {
    use egui::{CursorIcon as C, ResizeDirection as D};
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let r = ctx.screen_rect();
    let b = 5.0;
    let corner = 12.0;
    let edges = [
        (
            "nw",
            Rect::from_min_size(r.min, Vec2::splat(corner)),
            D::NorthWest,
            C::ResizeNwSe,
        ),
        (
            "ne",
            Rect::from_min_size(egui::pos2(r.right() - corner, r.top()), Vec2::splat(corner)),
            D::NorthEast,
            C::ResizeNeSw,
        ),
        (
            "sw",
            Rect::from_min_size(
                egui::pos2(r.left(), r.bottom() - corner),
                Vec2::splat(corner),
            ),
            D::SouthWest,
            C::ResizeNeSw,
        ),
        (
            "se",
            Rect::from_min_size(r.max - Vec2::splat(corner), Vec2::splat(corner)),
            D::SouthEast,
            C::ResizeNwSe,
        ),
        (
            "n",
            Rect::from_min_max(
                r.min + egui::vec2(corner, 0.0),
                egui::pos2(r.right() - corner, r.top() + b),
            ),
            D::North,
            C::ResizeVertical,
        ),
        (
            "s",
            Rect::from_min_max(
                egui::pos2(r.left() + corner, r.bottom() - b),
                r.max - egui::vec2(corner, 0.0),
            ),
            D::South,
            C::ResizeVertical,
        ),
        (
            "w",
            Rect::from_min_max(
                r.min + egui::vec2(0.0, corner),
                egui::pos2(r.left() + b, r.bottom() - corner),
            ),
            D::West,
            C::ResizeHorizontal,
        ),
        (
            "e",
            Rect::from_min_max(
                egui::pos2(r.right() - b, r.top() + corner),
                r.max - egui::vec2(0.0, corner),
            ),
            D::East,
            C::ResizeHorizontal,
        ),
    ];
    for (name, rect, direction, cursor) in edges {
        egui::Area::new(egui::Id::new(("resize", name)))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .movable(false)
            .constrain(false)
            .show(ctx, |ui| {
                let (_, hit) = ui.allocate_exact_size(rect.size(), Sense::click_and_drag());
                let hit = hit.on_hover_cursor(cursor);
                if hit.is_pointer_button_down_on() && ctx.input(|i| i.pointer.primary_pressed()) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
                }
            });
    }
}
