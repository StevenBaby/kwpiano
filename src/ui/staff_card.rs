use super::*;

/// Map a MIDI note to its diatonic staff step (C4 = 28, D4 = 29 …) and
/// accidental (-1/0/+1) using the current key's sharp/flat spelling.
fn spell_staff_note(note: u8, fifths: i32) -> (i32, i8, i32) {
    let pc = note % 12;
    let octave = note as i32 / 12 - 1;
    let (letter, acc): (i32, i8) = if fifths >= 0 {
        match pc {
            0 => (0, 0),
            1 => (0, 1),
            2 => (1, 0),
            3 => (1, 1),
            4 => (2, 0),
            5 => (3, 0),
            6 => (3, 1),
            7 => (4, 0),
            8 => (4, 1),
            9 => (5, 0),
            10 => (5, 1),
            _ => (6, 0),
        }
    } else {
        match pc {
            0 => (0, 0),
            1 => (1, -1),
            2 => (1, 0),
            3 => (2, -1),
            4 => (2, 0),
            5 => (3, 0),
            6 => (4, -1),
            7 => (4, 0),
            8 => (5, -1),
            9 => (5, 0),
            10 => (6, -1),
            _ => (6, 0),
        }
    };
    (octave * 7 + letter, acc, letter)
}

/// Whether an accidental is already supplied by the key signature.
fn accidental_in_key(letter: i32, acc: i8, fifths: i32) -> bool {
    if fifths > 0 && acc == 1 {
        let order = [3, 0, 4, 1, 5, 2, 6]; // F C G D A E B
        order
            .iter()
            .take(fifths.min(7) as usize)
            .any(|l| *l == letter)
    } else if fifths < 0 && acc == -1 {
        let order = [6, 2, 5, 1, 4, 0, 3]; // B E A D G C F
        order
            .iter()
            .take((-fifths).min(7) as usize)
            .any(|l| *l == letter)
    } else {
        false
    }
}

fn draw_polyline(p: &egui::Painter, pts: &[Pos2], stroke: Stroke) {
    if pts.len() >= 2 {
        p.add(egui::Shape::line(pts.to_vec(), stroke));
    }
}

fn draw_treble_clef(p: &egui::Painter, cx: f32, gy: f32, g: f32, col: Color32, stroke_w: f32) {
    let stroke = Stroke::new(stroke_w, col);
    let mut spiral = Vec::with_capacity(42);
    let n = 40;
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let ang = -std::f32::consts::PI * 0.85 + t * 1.85 * std::f32::consts::TAU;
        let r = g * (0.12 + 0.66 * t.powf(0.85));
        spiral.push(Pos2::new(
            cx + ang.cos() * r * 0.95,
            gy + ang.sin() * r * 0.95,
        ));
    }
    draw_polyline(p, &spiral, stroke);
    // Stem + upper loop + lower hook.
    let stem = [
        Pos2::new(cx + 0.48 * g, gy - 3.25 * g),
        Pos2::new(cx + 0.68 * g, gy - 2.72 * g),
        Pos2::new(cx + 0.42 * g, gy - 2.08 * g),
        Pos2::new(cx + 0.08 * g, gy - 1.55 * g),
        Pos2::new(cx + 0.02 * g, gy - 0.15 * g),
        Pos2::new(cx - 0.06 * g, gy + 1.45 * g),
        Pos2::new(cx - 0.30 * g, gy + 2.25 * g),
        Pos2::new(cx - 0.68 * g, gy + 1.88 * g),
    ];
    draw_polyline(p, &stem, stroke);
    p.circle_filled(Pos2::new(cx - 0.68 * g, gy + 1.88 * g), 0.20 * g, col);
}

fn draw_bass_clef(p: &egui::Painter, cx: f32, fy: f32, g: f32, col: Color32, stroke_w: f32) {
    let stroke = Stroke::new(stroke_w, col);
    let mut curve = Vec::with_capacity(34);
    let n = 32;
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let ang = -std::f32::consts::PI * 0.55 + t * std::f32::consts::PI * 1.32;
        let r = g * (0.55 + 0.24 * (t - 0.5).abs() * 2.0);
        curve.push(Pos2::new(
            cx + ang.cos() * r * 0.72,
            fy + ang.sin() * r * 0.95,
        ));
    }
    draw_polyline(p, &curve, stroke);
    p.circle_filled(Pos2::new(cx + 0.42 * g, fy - 1.10 * g), 0.22 * g, col);
    for dy in [-0.5 * g, 0.5 * g] {
        p.circle_filled(Pos2::new(cx + 0.95 * g, fy + dy), 0.14 * g, col);
    }
}

impl kwp {
    pub(super) fn paint_staff_card(
        &mut self,
        ui: &mut egui::Ui,
        s: f32,
        snap: &StatusSnapshot,
        rect: Rect,
    ) {
        let pal = self.pal;
        let accent = pal.accent;
        crate::probe::scalar("staff_card_w", rect.width());
        crate::probe::scalar("staff_card_h", rect.height());
        crate::probe::section("staff_card", rect);
        let p = ui.painter_at(rect);
        let radius = cr(12.0 * s);
        p.rect_filled(rect, radius, pal.panel);
        p.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, pal.border),
            StrokeKind::Inside,
        );
        let inner = rect.shrink2(Vec2::new(16.0 * s, 12.0 * s));
        if inner.width() < 80.0 * s || inner.height() < 70.0 * s {
            return;
        }
        let fifths = key_index_to_fifths(self.kbd.key_sig());
        let header_font = FontId::monospace(9.0 * s);
        p.text(
            Pos2::new(inner.left(), inner.top()),
            Align2::LEFT_TOP,
            self.lang.pick("五线谱", "STAFF"),
            header_font.clone(),
            pal.dim,
        );
        p.text(
            Pos2::new(inner.right(), inner.top()),
            Align2::RIGHT_TOP,
            format!("Key = {}", key_name(self.kbd.key_sig())),
            header_font,
            pal.dim,
        );

        let staff_area = Rect::from_min_max(
            Pos2::new(inner.left() + 3.0 * s, inner.top() + 17.0 * s),
            Pos2::new(inner.right(), inner.bottom()),
        );
        if staff_area.height() < 46.0 * s || staff_area.width() < 120.0 * s {
            return;
        }
        let g = (staff_area.height() / 10.0).min(11.0 * s).max(4.2 * s);
        let total_h = 10.0 * g;
        let y0 = staff_area.center().y - total_h * 0.5;
        let treble_top = y0;
        let bass_top = y0 + 6.0 * g;
        let bass_bottom = y0 + 10.0 * g;
        let x_left = staff_area.left() + 5.0 * s;
        let x_right = (staff_area.right() - 3.0 * s).max(x_left + 60.0 * s);
        let line_col = rgba(pal.dim, 150);
        let line_w = (1.0 * s).max(0.8);
        for i in 0..5 {
            let dy = i as f32 * g;
            p.line_segment(
                [
                    Pos2::new(x_left, treble_top + dy),
                    Pos2::new(x_right, treble_top + dy),
                ],
                Stroke::new(line_w, line_col),
            );
            p.line_segment(
                [
                    Pos2::new(x_left, bass_top + dy),
                    Pos2::new(x_right, bass_top + dy),
                ],
                Stroke::new(line_w, line_col),
            );
        }
        // End barline + left curly brace.
        p.line_segment(
            [
                Pos2::new(x_right, treble_top),
                Pos2::new(x_right, bass_bottom),
            ],
            Stroke::new(line_w, line_col),
        );
        let brace_col = rgba(pal.dim, 180);
        let mut brace = Vec::with_capacity(36);
        let bx = (x_left - 3.0 * s).max(staff_area.left());
        for i in 0..=32 {
            let t = i as f32 / 32.0;
            let bulge = (std::f32::consts::PI * t).sin();
            let pinch = ((t - 0.5).abs() * 2.0).powf(2.2);
            let x = bx - (0.85 * bulge - 0.28 * pinch) * g;
            brace.push(Pos2::new(x, y0 + t * total_h));
        }
        draw_polyline(&p, &brace, Stroke::new((1.4 * s).max(1.0), brace_col));

        let clef_w = (3.1 * g).max(18.0 * s);
        let clef_col = rgba(pal.text, 220);
        let clef_stroke = (1.5 * s).max(1.0);
        let treble_cx = x_left + clef_w * 0.48;
        draw_treble_clef(
            &p,
            treble_cx,
            treble_top + 3.0 * g,
            g,
            clef_col,
            clef_stroke,
        );
        let bass_cx = x_left + clef_w * 0.50;
        draw_bass_clef(&p, bass_cx, bass_top + g, g, clef_col, clef_stroke);

        // Key signature accidentals.
        let treble_y = |step: f32| treble_top + 4.0 * g - (step - 30.0) * (g * 0.5);
        let bass_y = |step: f32| bass_top + (26.0 - step) * (g * 0.5);
        let ks_font = FontId::monospace((g * 1.05).max(8.0 * s));
        let mut ks_count = 0usize;
        let mut ks_x = x_left + clef_w + 0.35 * g;
        if fifths > 0 {
            let treble_steps = [38.0f32, 35.0, 39.0, 36.0, 33.0, 37.0, 34.0];
            let bass_steps = [24.0f32, 21.0, 25.0, 22.0, 19.0, 23.0, 20.0];
            let n = fifths.min(7) as usize;
            for i in 0..n {
                let x = ks_x + i as f32 * 0.85 * g;
                p.text(
                    Pos2::new(x, treble_y(treble_steps[i])),
                    Align2::CENTER_CENTER,
                    "#",
                    ks_font.clone(),
                    pal.dim,
                );
                p.text(
                    Pos2::new(x, bass_y(bass_steps[i])),
                    Align2::CENTER_CENTER,
                    "#",
                    ks_font.clone(),
                    pal.dim,
                );
            }
            ks_count = n;
        } else if fifths < 0 {
            let treble_steps = [34.0f32, 37.0, 33.0, 36.0, 32.0, 35.0, 31.0];
            let bass_steps = [20.0f32, 23.0, 19.0, 22.0, 18.0, 21.0, 17.0];
            let n = (-fifths).min(7) as usize;
            for i in 0..n {
                let x = ks_x + i as f32 * 0.85 * g;
                p.text(
                    Pos2::new(x, treble_y(treble_steps[i])),
                    Align2::CENTER_CENTER,
                    "b",
                    ks_font.clone(),
                    pal.dim,
                );
                p.text(
                    Pos2::new(x, bass_y(bass_steps[i])),
                    Align2::CENTER_CENTER,
                    "b",
                    ks_font.clone(),
                    pal.dim,
                );
            }
            ks_count = n;
        }
        ks_x += ks_count as f32 * 0.85 * g;

        // Active notes (held/sustained), or the last note dimmed when idle.
        let active_ch = crate::synth::channel_notes::active_channels();
        let last_ch = crate::synth::channel_notes::last_channels();
        let mut notes: Vec<(u8, bool, Color32, bool)> = Vec::new();
        for n in NOTE_MIN..=NOTE_MAX {
            if snap.is_on(n) {
                let ch = active_ch[n as usize].or(last_ch[n as usize]);
                let col = ch.map(|c| self.channel_color(c)).unwrap_or(accent);
                notes.push((n, snap.is_held(n), col, false));
            }
        }
        if notes.is_empty() && snap.last_seq > 0 {
            let n = snap.last_note;
            let ch = active_ch[n as usize].or(last_ch[n as usize]);
            let col = ch.map(|c| self.channel_color(c)).unwrap_or(accent);
            notes.push((n, false, col, true));
        }

        if notes.is_empty() {
            p.text(
                Pos2::new((x_left + x_right) * 0.5, y0 + 5.0 * g),
                Align2::CENTER_CENTER,
                self.lang.pick("等待演奏…", "Play to see notes…"),
                FontId::proportional(10.5 * s),
                pal.dim,
            );
            return;
        }

        let note_x = (ks_x + 1.75 * g)
            .min(x_right - 1.4 * g)
            .max(x_left + clef_w + 1.2 * g);
        let rx = 0.62 * g;
        let ry = 0.46 * g;
        let ledger_half = rx * 2.15;
        let stem_len = 3.2 * g;
        for (note, held, col, ghost) in notes {
            let (step, acc, letter) = spell_staff_note(note, fifths);
            let on_treble = step >= 28;
            let y = if on_treble {
                treble_y(step as f32)
            } else {
                bass_y(step as f32)
            };
            // Ledger lines.
            if on_treble {
                if step < 30 {
                    let mut ls = 28;
                    while ls >= step {
                        let ly = treble_y(ls as f32);
                        p.line_segment(
                            [
                                Pos2::new(note_x - ledger_half, ly),
                                Pos2::new(note_x + ledger_half, ly),
                            ],
                            Stroke::new(line_w, line_col),
                        );
                        ls -= 2;
                    }
                } else if step > 38 {
                    let mut ls = 40;
                    while ls <= step {
                        let ly = treble_y(ls as f32);
                        p.line_segment(
                            [
                                Pos2::new(note_x - ledger_half, ly),
                                Pos2::new(note_x + ledger_half, ly),
                            ],
                            Stroke::new(line_w, line_col),
                        );
                        ls += 2;
                    }
                }
            } else if step < 18 {
                let mut ls = 16;
                while ls >= step {
                    let ly = bass_y(ls as f32);
                    p.line_segment(
                        [
                            Pos2::new(note_x - ledger_half, ly),
                            Pos2::new(note_x + ledger_half, ly),
                        ],
                        Stroke::new(line_w, line_col),
                    );
                    ls -= 2;
                }
            } else if step > 26 {
                let mut ls = 28;
                while ls <= step {
                    let ly = bass_y(ls as f32);
                    p.line_segment(
                        [
                            Pos2::new(note_x - ledger_half, ly),
                            Pos2::new(note_x + ledger_half, ly),
                        ],
                        Stroke::new(line_w, line_col),
                    );
                    ls += 2;
                }
            }
            // Accidental when not already in the key signature.
            if acc != 0 && !accidental_in_key(letter, acc, fifths) {
                let ch = if acc > 0 { "#" } else { "b" };
                p.text(
                    Pos2::new(note_x - rx - 0.55 * g, y),
                    Align2::RIGHT_CENTER,
                    ch,
                    FontId::monospace((g * 1.12).max(8.0 * s)),
                    if ghost { rgba(col, 180) } else { col },
                );
            }
            // Stem direction: up below the middle staff line, down above it.
            let mid_y = if on_treble {
                treble_top + 2.0 * g
            } else {
                bass_top + 2.0 * g
            };
            let stem_up = y >= mid_y;
            let sx = if stem_up {
                note_x + rx * 0.86
            } else {
                note_x - rx * 0.86
            };
            let sy = if stem_up { y - stem_len } else { y + stem_len };
            p.line_segment(
                [Pos2::new(sx, y), Pos2::new(sx, sy)],
                Stroke::new((1.3 * s).max(1.0), if ghost { rgba(col, 170) } else { col }),
            );
            // Rotated notehead ellipse.
            let mut pts = Vec::with_capacity(16);
            let rot = -0.32f32;
            let (rs, rc) = (rot.sin(), rot.cos());
            for i in 0..16 {
                let a = std::f32::consts::TAU * i as f32 / 16.0;
                let ex = a.cos() * rx;
                let ey = a.sin() * ry;
                pts.push(Pos2::new(note_x + ex * rc - ey * rs, y + ex * rs + ey * rc));
            }
            let hollow = !held || ghost;
            let fill = if hollow { pal.panel } else { col };
            let outline = if ghost { rgba(col, 200) } else { col };
            p.add(egui::Shape::convex_polygon(
                pts,
                fill,
                Stroke::new((1.35 * s).max(1.0), outline),
            ));
        }
    }
}
