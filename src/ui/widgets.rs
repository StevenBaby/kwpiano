use super::*;

/// Custom knob volume slider, kept for future use (header now uses the
/// standard egui slider).
#[allow(dead_code)]
pub(super) fn volume_slider(
    ui: &mut egui::Ui,
    pal: &Palette,
    value: &mut f32,
    width: f32,
    scale: f32,
    knob_scale: f32,
) -> egui::Response {
    let s = (scale * knob_scale).max(0.5);
    let accent = pal.accent;
    let knob_r = 13.0 * s;
    let glow = 4.5 * s; // largest halo ring + anti-aliasing
    let pad_x = knob_r + glow;
    let pad_y = glow + 0.5 * s;
    let height = knob_r * 2.0 + pad_y * 2.0;
    let (rect, mut resp) = ui.allocate_exact_size(
        Vec2::new(width.max(40.0 * s), height),
        Sense::click_and_drag(),
    );

    let cy = rect.center().y;
    let track_h = 8.0 * s;
    let track_left = rect.left() + pad_x;
    let track_right = rect.right() - pad_x;
    let track_w = (track_right - track_left).max(1.0);
    let track_rect = Rect::from_min_max(
        Pos2::new(track_left, cy - track_h * 0.5),
        Pos2::new(track_right, cy + track_h * 0.5),
    );

    // Click / drag anywhere on the widget sets the value (snaps to 1 % steps).
    if resp.is_pointer_button_down_on() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let frac = ((pos.x - track_left) / track_w).clamp(0.0, 1.0);
            let new = (frac * 100.0).round() / 100.0;
            if (*value - new).abs() > 1e-4 {
                *value = new;
                resp.mark_changed();
            }
        }
    }
    let active = resp.is_pointer_button_down_on();
    if resp.hovered() || active {
        ui.ctx().set_cursor_icon(if active {
            egui::CursorIcon::Grabbing
        } else {
            egui::CursorIcon::Grab
        });
    }

    let frac = value.clamp(0.0, 1.0);
    let knob_x = track_left + frac * track_w;
    let p = ui.painter_at(rect);

    // Track + filled part.
    let track_r = CornerRadius::same(cr_u(track_h * 0.5));
    p.rect_filled(track_rect, track_r, pal.grid);
    let fill_rect = Rect::from_min_max(
        track_rect.min,
        Pos2::new(
            knob_x.max(track_rect.left() + track_h * 0.5),
            track_rect.max.y,
        ),
    );
    p.rect_filled(fill_rect, track_r, accent);

    // Knob with the numeric value printed inside.
    let c = Pos2::new(knob_x, cy);
    let ring = if active {
        4.0 * s
    } else if resp.hovered() {
        3.0 * s
    } else {
        2.0 * s
    };
    p.circle_filled(c, knob_r + ring, rgba(accent, if active { 70 } else { 46 }));
    p.circle_filled(c, knob_r, accent);
    let text = format!("{}", (frac * 100.0).round() as i32);
    let g = p.layout_no_wrap(text, FontId::monospace(10.5 * s), Color32::WHITE);
    p.galley(
        Pos2::new(c.x - g.size().x * 0.5, c.y - g.size().y * 0.5),
        g,
        Color32::WHITE,
    );
    resp
}

pub(super) const FORM_LABEL_W: f32 = 96.0;

/// Fixed-width, left-aligned label column for a form row built inside a
/// `ui.horizontal` closure: `[label........] [control..............]`.
pub(super) fn form_label(ui: &mut egui::Ui, text: &str) {
    let h = ui.spacing().interact_size.y.max(24.0);
    // Global styles are scaled by the dialog scale (`item_spacing.x` is 8 * ds),
    // so keep the label column proportional to the scaled controls too.
    let ds = (ui.spacing().item_spacing.x / 8.0).max(0.5);
    ui.allocate_ui_with_layout(
        egui::vec2(FORM_LABEL_W * ds, h),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.label(text);
        },
    );
}

/// Small pill used in the header (MIDI device / audio status).
pub(super) fn chip(
    ui: &mut egui::Ui,
    s: f32,
    text: &str,
    color: Color32,
    text_color: Color32,
) -> egui::Response {
    let font = FontId::monospace(9.5 * s);
    let g = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, text_color);
    let w = g.size().x + 26.0 * s;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0 * s), Sense::click());
    let p = ui.painter_at(rect);
    let r = cr(12.0 * s);
    p.rect_filled(rect, r, rgba(color, 24));
    p.rect_stroke(
        rect,
        r,
        Stroke::new(1.0, rgba(color, 120)),
        StrokeKind::Inside,
    );
    p.circle_filled(
        Pos2::new(rect.left() + 11.0 * s, rect.center().y),
        3.0 * s,
        color,
    );
    p.galley(
        Pos2::new(rect.left() + 18.0 * s, rect.center().y - g.size().y * 0.5),
        g,
        text_color,
    );
    resp
}

/// Fixed-width numeric value box used beside sliders (Master volume / Reverb):
/// the box width is reserved so dragging never jitters the row, and the number
/// is centred inside it.
pub(super) fn fixed_value_box(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    speed: f64,
    decimals: usize,
    width: f32,
    height: f32,
) -> egui::Response {
    ui.spacing_mut().button_padding = egui::vec2(2.0, 0.0);
    ui.allocate_ui_with_layout(
        Vec2::new(width, height),
        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
        |ui| {
            ui.add(
                egui::DragValue::new(value)
                    .range(range)
                    .speed(speed)
                    .fixed_decimals(decimals)
                    .min_size(egui::vec2(width, (height - 4.0).max(14.0))),
            )
        },
    )
    .inner
}

/// Bring an already-open secondary window back to the front.
///
/// Windows: raise it (focus + a brief always-on-top flick).
/// Wayland (Linux): an existing surface cannot be raised — winit's
/// `focus_window` is a no-op there, `set_visible` and un-minimize are
/// unsupported, and there is no always-on-top. Close it and re-open it next
/// frame instead: a fresh surface gets activated by the compositor.
pub(super) fn raise_existing_window(
    show: &mut bool,
    reopen: &mut Option<&'static str>,
    ctx: &egui::Context,
    key: &str,
    name: &'static str,
) {
    crate::os::ui::window::raise_existing_window(show, reopen, ctx, key, name);
}

/// Small custom-painted gear button (fonts often lack a usable `⚙` glyph).
pub(super) fn gear_button(ui: &mut egui::Ui, pal: Palette) -> egui::Response {
    let size = egui::vec2(28.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() || resp.is_pointer_button_down_on() {
        ui.painter()
            .rect_filled(rect, cr(4.0), ui.visuals().widgets.hovered.weak_bg_fill);
    }
    let color = if resp.hovered() { pal.text } else { pal.dim };
    let c = rect.center();
    let stroke = egui::Stroke::new(1.8, color);
    let r_ring = 5.2f32;
    let r_tooth_in = 5.2f32;
    let r_tooth_out = 8.2f32;
    let teeth = 8usize;
    for i in 0..teeth {
        let a = std::f32::consts::TAU * i as f32 / teeth as f32;
        let dir = egui::vec2(a.cos(), a.sin());
        ui.painter().line_segment(
            [c + dir * r_tooth_in, c + dir * r_tooth_out],
            egui::Stroke::new(2.2, color),
        );
    }
    ui.painter().circle_stroke(c, r_ring, stroke);
    ui.painter()
        .circle_stroke(c, 2.2, egui::Stroke::new(1.4, color));
    resp
}
