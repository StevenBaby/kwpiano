use super::*;

impl kwp {
    pub(super) fn hit_piano(&self, pos: Pos2) -> Option<PianoKey> {
        for k in &self.piano_keys {
            if k.black && k.rect.contains(pos) {
                return Some(*k);
            }
        }
        for k in &self.piano_keys {
            if !k.black && k.rect.contains(pos) {
                return Some(*k);
            }
        }
        None
    }

    /// Hit-test the piano in either the flat 2D or the projected 3D view.
    /// Returns the key plus the 0..1 velocity fraction (back/top → front/bottom).
    pub(super) fn hit_piano_at(&self, pos: Pos2) -> Option<(PianoKey, f32)> {
        if self.piano_view == PianoView::Perspective {
            for k in self.piano_3d_keys.iter().filter(|k| k.black) {
                if k.contains(pos) {
                    return Some((
                        PianoKey {
                            note: k.note,
                            rect: Rect::NOTHING,
                            black: true,
                        },
                        k.velocity_frac(pos.y),
                    ));
                }
            }
            for k in self.piano_3d_keys.iter().filter(|k| !k.black) {
                if k.contains(pos) {
                    return Some((
                        PianoKey {
                            note: k.note,
                            rect: Rect::NOTHING,
                            black: false,
                        },
                        k.velocity_frac(pos.y),
                    ));
                }
            }
            return None;
        }
        let k = self.hit_piano(pos)?;
        let frac = ((pos.y - k.rect.top()) / k.rect.height().max(1.0)).clamp(0.0, 1.0);
        Some((k, frac))
    }

    /// Status bar inside the computer-keyboard card: `唱名法 = 固定调唱名法 ▾ ·
    /// Key = C ▾ · Velocity = L / R ▾ · Octave = L / R ▾ · Sustain = Off`.
    /// Clicking 唱名法 picks 固定调唱名法 / 首调唱名法; Key opens the 12-key
    /// dropdown; Velocity opens sliders for both hands; Octave opens −/+ steppers;
    /// Sustain toggles a latched pedal that stays down until clicked again.
    pub(super) fn paint_piano(
        &mut self,
        ui: &mut egui::Ui,
        s: f32,
        snap: &StatusSnapshot,
        rect: Rect,
    ) {
        let pal = self.pal;
        let accent = pal.accent;
        let active = crate::synth::channel_notes::active_channels();
        let last = crate::synth::channel_notes::last_channels();
        let mut note_colors = [accent; 128];
        for n in 0..128 {
            if let Some(ch) = active[n].or(last[n]) {
                note_colors[n] = self.channel_color(ch);
            }
        }
        crate::probe::scalar("piano_card_w", rect.width());
        crate::probe::scalar("piano_card_h", rect.height());
        crate::probe::section("piano_card", rect);
        let p = ui.painter_at(rect);
        let card_r = cr(12.0 * s);
        p.rect_filled(rect, card_r, pal.panel);
        p.rect_stroke(
            rect,
            card_r,
            Stroke::new(1.0, pal.border),
            StrokeKind::Inside,
        );

        let pad_x = 14.0 * s;
        let pad_y = 12.0 * s;
        let strip_h = 6.0 * s;
        let strip_rect = Rect::from_min_size(
            Pos2::new(rect.left() + pad_x, rect.top() + pad_y),
            Vec2::new((rect.width() - 2.0 * pad_x).max(10.0), strip_h),
        );
        let kb_rect = Rect::from_min_max(
            Pos2::new(rect.left() + pad_x, strip_rect.bottom() + 8.0 * s),
            Pos2::new(rect.right() - pad_x, rect.bottom() - pad_y),
        );
        build_piano(kb_rect, &mut self.piano_keys);
        crate::probe::section("piano_kb", kb_rect);
        crate::probe::scalar("piano_white_w", kb_rect.width() / 52.0);
        crate::probe::scalar("piano_kb_h", kb_rect.height());
        if self.piano_keys.is_empty() {
            return;
        }
        if self.piano_view == PianoView::Perspective {
            let cache_hit = self
                .piano_3d_cache
                .is_some_and(|(r, ss)| r == kb_rect && (ss - s).abs() < 0.001);
            if !cache_hit {
                build_piano_3d(kb_rect, s, &mut self.piano_3d_keys);
                self.piano_3d_cache = Some((kb_rect, s));
            }
        }

        // Pointer: click / drag across the piano plays it; the vertical position
        // inside a key sets the velocity.
        let resp = ui.interact(
            kb_rect,
            ui.scope_id().with("kwpiano-piano"),
            Sense::click_and_drag(),
        );
        let pick_edit_note = self
            .keymap_dialog
            .as_ref()
            .is_some_and(|d| d.mode == KeyEditorMode::Note);
        let primary_down = ui.input(|i| i.pointer.primary_down());
        let pressing = primary_down && resp.is_pointer_button_down_on();
        if pick_edit_note {
            if let Some(old) = self.piano_note.take() {
                self.ui_note_off_src(old, "Piano mouse");
            }
            if pressing
                && let Some(pos) = resp
                    .interact_pointer_pos()
                    .or_else(|| ui.input(|i| i.pointer.interact_pos()))
                && kb_rect.contains(pos)
                && let Some((h, _)) = self.hit_piano_at(pos)
            {
                // Keymap editor open on a note binding: clicking the piano
                // picks the note instead of playing it.
                if let Some(d) = self.keymap_dialog.as_mut() {
                    d.set_from_midi(h.note);
                }
                self.keymap_edit_dirty = true;
                ui.ctx().request_repaint();
            }
        } else if pressing {
            let pos = resp
                .interact_pointer_pos()
                .or_else(|| ui.input(|i| i.pointer.interact_pos()));
            let hit = pos.and_then(|q| {
                if kb_rect.contains(q) {
                    self.hit_piano_at(q)
                } else {
                    None
                }
            });
            let new_note = hit.map(|(h, _)| h.note);
            if new_note != self.piano_note {
                if let Some(old) = self.piano_note.take() {
                    self.ui_note_off_src(old, "Piano mouse");
                }
                if let Some((h, frac)) = hit {
                    let top_v = if h.black { 0.45 } else { 0.30 };
                    let vel = (top_v + (1.0 - top_v) * frac).clamp(0.05, 1.0);
                    let vel = (vel * 127.0).round().clamp(1.0, 127.0) as u8;
                    self.piano_note = Some(h.note);
                    self.ui_note_on_src(h.note, vel, "Piano mouse");
                }
            }
        } else if let Some(old) = self.piano_note.take() {
            self.ui_note_off_src(old, "Piano mouse");
        }

        let hover = if !pressing && resp.hovered() {
            ui.input(|i| i.pointer.hover_pos())
                .and_then(|q| self.hit_piano_at(q).map(|(k, _)| k.note))
        } else {
            None
        };
        if hover.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        let ww = kb_rect.width() / 52.0;

        // Keyboard bed (gaps between the white keys show this colour). The 3D
        // view uses a dark piano rail/bed in both themes (Synthesia-like).
        let bed = if self.piano_view == PianoView::Perspective {
            if self.dark {
                Color32::from_rgb(0x06, 0x08, 0x0c)
            } else {
                Color32::from_rgb(0x1b, 0x1f, 0x28)
            }
        } else if self.dark {
            Color32::from_rgb(0x06, 0x08, 0x0d)
        } else {
            Color32::from_rgb(0xd5, 0xdc, 0xe8)
        };
        let bed_rect = kb_rect.expand((ww * 0.06).max(1.0));
        p.rect_filled(bed_rect, cr(5.0 * s), bed);
        if self.piano_view == PianoView::Perspective {
            p.rect_stroke(
                bed_rect,
                cr(5.0 * s),
                Stroke::new(1.0, rgba(Color32::from_rgb(255, 255, 255), 24)),
                StrokeKind::Inside,
            );
        }

        // Light strip above the keys: lit segments for notes still glowing.
        p.rect_filled(strip_rect, cr(strip_h * 0.5), pal.grid);
        if self.piano_view == PianoView::Perspective {
            // Align each strip segment with the projected center/width of the
            // 3D key below it (white keys are narrower than the 2D layout).
            for k in &self.piano_3d_keys {
                let va = vel_alpha(snap, k.note);
                let h = self.heat[k.note as usize] * va;
                if h <= 0.015 {
                    continue;
                }
                let tint = self.velocity_color(note_colors[k.note as usize], va);
                let cx = (k.top[0].x + k.top[1].x + k.top[2].x + k.top[3].x) * 0.25;
                let key_w = ((k.top[1].x - k.top[0].x) + (k.top[2].x - k.top[3].x)) * 0.5;
                let seg_w = key_w * if k.black { 0.75 } else { 0.82 };
                let r = Rect::from_min_max(
                    Pos2::new(cx - seg_w * 0.5, strip_rect.top() + 1.0 * s),
                    Pos2::new(cx + seg_w * 0.5, strip_rect.bottom() - 1.0 * s),
                );
                soft_glow(
                    &p,
                    r,
                    2.5 * s,
                    rgba(tint, (80.0 * h) as u8),
                    4.0 * s,
                    self.graphics_quality,
                );
                p.rect_filled(r, cr(2.5 * s), rgba(tint, (50.0 + 190.0 * h) as u8));
            }
        } else {
            for k in &self.piano_keys {
                let va = vel_alpha(snap, k.note);
                let h = self.heat[k.note as usize] * va;
                if h <= 0.015 {
                    continue;
                }
                let tint = self.velocity_color(note_colors[k.note as usize], va);
                let seg_w = ww * if k.black { 0.45 } else { 0.78 };
                let cx = k.rect.center().x;
                let r = Rect::from_min_max(
                    Pos2::new(cx - seg_w * 0.5, strip_rect.top() + 1.0 * s),
                    Pos2::new(cx + seg_w * 0.5, strip_rect.bottom() - 1.0 * s),
                );
                soft_glow(
                    &p,
                    r,
                    2.5 * s,
                    rgba(tint, (80.0 * h) as u8),
                    4.0 * s,
                    self.graphics_quality,
                );
                p.rect_filled(r, cr(2.5 * s), rgba(tint, (50.0 + 190.0 * h) as u8));
            }
        }

        if self.piano_view == PianoView::Perspective {
            self.paint_piano_3d(&p, s, hover, snap);
            return;
        }

        // Colours for the piano keys.
        let (wk_base, wk_border, bk_base, bk_border, label_dim, black_shadow_alpha) = if self.dark {
            (
                Color32::from_rgb(0xea, 0xee, 0xf5),
                Color32::from_rgb(0xa9, 0xb2, 0xc2),
                Color32::from_rgb(0x1b, 0x20, 0x2b),
                Color32::from_rgb(0x05, 0x07, 0x0b),
                Color32::from_rgb(0x7d, 0x87, 0x98),
                110u8,
            )
        } else {
            (
                Color32::from_rgb(0xff, 0xff, 0xff),
                Color32::from_rgb(0xc3, 0xcb, 0xd8),
                Color32::from_rgb(0x20, 0x25, 0x31),
                Color32::from_rgb(0x06, 0x08, 0x0d),
                Color32::from_rgb(0x8b, 0x95, 0xa6),
                90u8,
            )
        };
        let label_lit = Color32::from_rgb(0xff, 0xff, 0xff);

        // Halo behind currently lit keys.
        for k in &self.piano_keys {
            let va = vel_alpha(snap, k.note);
            let h = self.heat[k.note as usize] * va;
            if h <= 0.015 {
                continue;
            }
            let tint = self.velocity_color(note_colors[k.note as usize], va);
            soft_glow(
                &p,
                k.rect.expand(1.5 * s),
                5.0 * s,
                rgba(tint, (90.0 * h) as u8),
                5.0 * s,
                self.graphics_quality,
            );
        }

        // White keys.
        let wk_radius = CornerRadius {
            nw: cr_u(1.5 * s),
            ne: cr_u(1.5 * s),
            sw: cr_u(5.0 * s),
            se: cr_u(5.0 * s),
        };
        for k in &self.piano_keys {
            if k.black {
                continue;
            }
            let r = k.rect;
            let raw_h = self.heat[k.note as usize];
            let va = vel_alpha(snap, k.note);
            let h = raw_h * va;
            let tint = self.velocity_color(note_colors[k.note as usize], va);
            let mut fill = mix_color(wk_base, tint, h * 0.90);
            if hover == Some(k.note) && raw_h < 0.05 {
                fill = mix_color(fill, accent, 0.12);
            }
            p.rect_filled(r, wk_radius, fill);
            if raw_h > 0.02 {
                let sheen = Rect::from_min_max(
                    Pos2::new(r.left() + 2.0 * s, r.bottom() - r.height() * 0.26),
                    Pos2::new(r.right() - 2.0 * s, r.bottom() - 2.5 * s),
                );
                p.rect_filled(
                    sheen,
                    cr(4.0 * s),
                    rgba(Color32::from_rgb(255, 255, 255), (36.0 * h) as u8),
                );
            } else {
                let line = Rect::from_min_max(
                    Pos2::new(r.left() + 1.0 * s, r.bottom() - 3.0 * s),
                    Pos2::new(r.right() - 1.0 * s, r.bottom() - 1.0 * s),
                );
                p.rect_filled(
                    line,
                    cr(2.0 * s),
                    rgba(Color32::from_rgb(0, 0, 0), if self.dark { 46 } else { 22 }),
                );
            }
            p.rect_stroke(
                r,
                wk_radius,
                Stroke::new(1.0, mix_color(wk_border, tint, h * 0.7)),
                StrokeKind::Inside,
            );
            if k.note % 12 == 0 && ww >= 16.0 * s {
                p.text(
                    Pos2::new(r.center().x, r.bottom() - 8.0 * s),
                    Align2::CENTER_BOTTOM,
                    format!("C{}", k.note / 12 - 1),
                    FontId::monospace(8.5 * s),
                    mix_color(label_dim, label_lit, h),
                );
            }
        }

        // Black keys (with shadows cast on the whites).
        let bk_radius = CornerRadius {
            nw: 0,
            ne: 0,
            sw: cr_u(4.0 * s),
            se: cr_u(4.0 * s),
        };
        for k in &self.piano_keys {
            if !k.black {
                continue;
            }
            let r = k.rect;
            let raw_h = self.heat[k.note as usize];
            let va = vel_alpha(snap, k.note);
            let h = raw_h * va;
            let tint = self.velocity_color(note_colors[k.note as usize], va);
            let sh = Rect::from_min_max(
                Pos2::new(r.left() - 1.5 * s, r.top() + 1.0 * s),
                Pos2::new(r.right() + 1.5 * s, r.bottom() + 4.0 * s),
            );
            if self.graphics_quality != GraphicsQuality::Low {
                p.rect_filled(
                    sh,
                    cr(5.0 * s),
                    rgba(Color32::from_rgb(0, 0, 0), black_shadow_alpha / 2),
                );
                if self.graphics_quality == GraphicsQuality::High {
                    let sh2 = Rect::from_min_max(
                        Pos2::new(r.left() - 0.5 * s, r.top() + 0.5 * s),
                        Pos2::new(r.right() + 0.5 * s, r.bottom() + 2.5 * s),
                    );
                    p.rect_filled(
                        sh2,
                        cr(4.5 * s),
                        rgba(Color32::from_rgb(0, 0, 0), black_shadow_alpha),
                    );
                }
            }
            let mut fill = mix_color(bk_base, tint, h * 0.92);
            if hover == Some(k.note) && raw_h < 0.05 {
                fill = mix_color(fill, accent, 0.18);
            }
            p.rect_filled(r, bk_radius, fill);
            // Lighter top plate of the black key (~85% of the height); the
            // remaining darker lower part reads as the shorter front side face.
            let hl = Rect::from_min_max(
                Pos2::new(r.left() + 2.5 * s, r.top() + 1.5 * s),
                Pos2::new(r.right() - 2.5 * s, r.top() + r.height() * 0.85),
            );
            let hl_a = (if self.dark { 20.0 } else { 26.0 } - 12.0 * h).max(0.0) as u8;
            p.rect_filled(
                hl,
                cr(3.0 * s),
                rgba(Color32::from_rgb(255, 255, 255), hl_a),
            );
            p.rect_stroke(
                r,
                bk_radius,
                Stroke::new(1.0, mix_color(bk_border, tint, h * 0.6)),
                StrokeKind::Inside,
            );
        }
    }

    /// Synthesia-style projected 3D piano: dark rail, rounded glossy white/black
    /// keys with bevel shading, soft black-key shadows and lit faces.
    fn paint_piano_3d(&self, p: &egui::Painter, s: f32, hover: Option<u8>, snap: &StatusSnapshot) {
        let accent = self.pal.accent;
        let active = crate::synth::channel_notes::active_channels();
        let last = crate::synth::channel_notes::last_channels();
        let mut note_colors = [accent; 128];
        for n in 0..128 {
            if let Some(ch) = active[n].or(last[n]) {
                note_colors[n] = self.channel_color(ch);
            }
        }
        let (wk_top, wk_front, bk_top, bk_front, bk_side) = if self.dark {
            (
                Color32::from_rgb(0xf2, 0xf5, 0xfa),
                Color32::from_rgb(0xdb, 0xe1, 0xec),
                Color32::from_rgb(0x1d, 0x22, 0x2b),
                Color32::from_rgb(0x0d, 0x10, 0x17),
                Color32::from_rgb(0x06, 0x08, 0x0c),
            )
        } else {
            (
                Color32::from_rgb(0xfb, 0xfc, 0xfe),
                Color32::from_rgb(0xe6, 0xea, 0xf2),
                Color32::from_rgb(0x1f, 0x24, 0x2f),
                Color32::from_rgb(0x0d, 0x10, 0x17),
                Color32::from_rgb(0x06, 0x08, 0x0c),
            )
        };
        let back_shade = if self.dark { 46 } else { 26 };
        let q = self.graphics_quality;
        let medium_plus = q != GraphicsQuality::Low;

        // White keys first.
        for k in self.piano_3d_keys.iter().filter(|k| !k.black) {
            let raw_h = self.heat[k.note as usize].clamp(0.0, 1.0);
            let va = vel_alpha(snap, k.note);
            let h = raw_h * va;
            let tint = self.velocity_color(note_colors[k.note as usize], va);
            let mut top_fill = mix_color(wk_top, tint, h * 0.88);
            if hover == Some(k.note) && raw_h < 0.05 {
                top_fill = mix_color(top_fill, accent, 0.10);
            }
            let front_fill = mix_color(wk_front, tint, h * 0.62);
            // Thin, light front lip tucked under the rounded top face (inset
            // horizontally so the top cap covers its corners).
            let fw = ((k.front[1].x - k.front[0].x) + (k.front[2].x - k.front[3].x)) * 0.5;
            let fu = (1.5 * s / fw.max(1.0)).min(0.18);
            let fq = sub_quad(&k.front, fu, 1.0 - fu, 0.0, 1.0);
            fill_rounded_quad(p, fq, [0.5 * s, 0.5 * s, 1.4 * s, 1.4 * s], front_fill);
            if medium_plus {
                overlay_gradient(
                    p,
                    fq,
                    rgba(
                        Color32::from_rgb(255, 255, 255),
                        if raw_h > 0.1 { 35 } else { 75 },
                    ),
                    rgba(
                        Color32::from_rgb(22, 32, 48),
                        if self.dark { 42 } else { 24 },
                    ),
                    0.5 * s,
                    0.6 * s,
                    1.5 * s,
                );
            }
            fill_rounded_quad(p, k.top, [1.5 * s, 1.5 * s, 4.5 * s, 4.5 * s], top_fill);
            if medium_plus {
                // Gentle shading toward the back (top edge) of the white key.
                overlay_gradient(
                    p,
                    k.top,
                    rgba(Color32::from_rgb(18, 28, 48), back_shade),
                    rgba(Color32::from_rgb(18, 28, 48), 0),
                    0.5 * s,
                    2.0 * s,
                    5.0 * s,
                );
            }
        }

        // Tight contact shadows around the black keys. Keep the expansion and
        // offset small: a shifted/large shadow quad used to spill ~0.4 white
        // key width onto the white key on the right and look like a vertical
        // crack (especially D4/G4/G5, which sit right of a black key).
        let sh_a = if self.dark { 64 } else { 36 };
        if medium_plus {
            for k in self.piano_3d_keys.iter().filter(|k| k.black) {
                let c = quad_centroid(&k.top);
                let layers: &[(f32, f32, f32, u8)] = if q == GraphicsQuality::High {
                    &[
                        (1.05, 0.6 * s, 1.6 * s, sh_a / 3),
                        (1.02, 0.3 * s, 0.9 * s, (sh_a * 2) / 3),
                    ]
                } else {
                    &[(1.03, 0.4 * s, 1.1 * s, sh_a / 2)]
                };
                for &(scale, dx, dy, alpha) in layers {
                    let qq = k.top.map(|p| {
                        Pos2::new(
                            c.x + (p.x - c.x) * scale + dx,
                            c.y + (p.y - c.y) * scale + dy,
                        )
                    });
                    fill_rounded_quad(p, qq, [2.0 * s; 4], rgba(Color32::from_rgb(0, 0, 0), alpha));
                }
            }
        }

        // Raised glossy black keys.
        for k in self.piano_3d_keys.iter().filter(|k| k.black) {
            let raw_h = self.heat[k.note as usize].clamp(0.0, 1.0);
            let va = vel_alpha(snap, k.note);
            let h = raw_h * va;
            let tint = self.velocity_color(note_colors[k.note as usize], va);
            let mut top_fill = mix_color(bk_top, tint, h * 0.92);
            if hover == Some(k.note) && raw_h < 0.05 {
                top_fill = mix_color(top_fill, accent, 0.16);
            }
            let front_fill = mix_color(bk_front, tint, h * 0.70);
            let side_fill = mix_color(bk_side, tint, h * 0.55);
            if let Some(side) = k.side {
                // The side face is an extremely thin sliver in the near-
                // orthographic view (acute corners); a rounded/epaint-path
                // polygon here produces huge AA miter spikes upward. Draw it
                // as a plain un-feathered quad mesh instead.
                fill_quad_mesh(p, side, side_fill);
            }
            fill_rounded_quad(p, k.front, [0.5 * s, 0.5 * s, 1.2 * s, 1.2 * s], front_fill);
            if medium_plus {
                overlay_gradient(
                    p,
                    k.front,
                    rgba(
                        Color32::from_rgb(150, 175, 215),
                        if raw_h > 0.1 { 26 } else { 48 },
                    ),
                    rgba(Color32::from_rgb(0, 0, 0), if self.dark { 85 } else { 65 }),
                    0.5 * s,
                    0.6 * s,
                    1.4 * s,
                );
            }
            fill_rounded_quad(p, k.top, [3.2 * s; 4], top_fill);
            if medium_plus {
                overlay_gradient(
                    p,
                    k.top,
                    rgba(
                        Color32::from_rgb(175, 198, 232),
                        if raw_h > 0.1 { 18 } else { 40 },
                    ),
                    rgba(Color32::from_rgb(0, 0, 0), if self.dark { 115 } else { 90 }),
                    0.5 * s,
                    4.0 * s,
                    4.0 * s,
                );
            }
            if q == GraphicsQuality::High {
                // Glossy vertical reflection stripe.
                let streak = sub_quad(&k.top, 0.17, 0.33, 0.12, 0.78);
                fill_rounded_quad(
                    p,
                    streak,
                    [1.4 * s; 4],
                    rgba(
                        Color32::from_rgb(205, 222, 250),
                        if h > 0.1 { 20 } else { 42 },
                    ),
                );
            }
        }
    }
}

/// Bilinear interpolation inside a quad ordered TL, TR, BR, BL.
fn bilerp_quad(q: &[Pos2; 4], u: f32, v: f32) -> Pos2 {
    let top = q[0].lerp(q[1], u);
    let bot = q[3].lerp(q[2], u);
    top.lerp(bot, v)
}

fn sub_quad(q: &[Pos2; 4], u0: f32, u1: f32, v0: f32, v1: f32) -> [Pos2; 4] {
    [
        bilerp_quad(q, u0, v0),
        bilerp_quad(q, u1, v0),
        bilerp_quad(q, u1, v1),
        bilerp_quad(q, u0, v1),
    ]
}

fn quad_centroid(q: &[Pos2; 4]) -> Pos2 {
    Pos2::new(
        (q[0].x + q[1].x + q[2].x + q[3].x) * 0.25,
        (q[0].y + q[1].y + q[2].y + q[3].y) * 0.25,
    )
}

/// Build a rounded convex polygon from a quad (corner order around the quad).
fn rounded_quad_points(q: [Pos2; 4], radii: [f32; 4]) -> Vec<Pos2> {
    let mut pts = Vec::with_capacity(16);
    for i in 0..4 {
        let p = q[i];
        let prev = q[(i + 3) % 4];
        let next = q[(i + 1) % 4];
        let dp = prev - p;
        let dn = next - p;
        let lp = dp.length();
        let ln = dn.length();
        let r = radii[i].max(0.0).min(lp * 0.38).min(ln * 0.38);
        if r < 0.05 || lp < 1.0e-4 || ln < 1.0e-4 {
            pts.push(p);
            continue;
        }
        let e1 = p + dp / lp * r;
        let e2 = p + dn / ln * r;
        let mid = Pos2::new(
            e1.x * 0.25 + p.x * 0.5 + e2.x * 0.25,
            e1.y * 0.25 + p.y * 0.5 + e2.y * 0.25,
        );
        pts.push(e1);
        pts.push(mid);
        pts.push(e2);
    }
    pts
}

/// Velocity as an alpha/intensity factor (0..1); unknown velocity = full.
fn vel_alpha(snap: &StatusSnapshot, note: u8) -> f32 {
    let v = snap.vels[note as usize];
    if v == 0 { 1.0 } else { v as f32 / 127.0 }
}

fn fill_rounded_quad(p: &egui::Painter, q: [Pos2; 4], radii: [f32; 4], fill: Color32) {
    let mut pts = rounded_quad_points(q, radii);
    let mut area = 0.0f32;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        area += a.x * b.y - b.x * a.y;
    }
    if area < 0.0 {
        pts.reverse();
    }
    p.add(egui::Shape::convex_polygon(pts, fill, Stroke::NONE));
}

/// Flat quad without anti-aliased path feathering (safe for thin slivers).
fn fill_quad_mesh(p: &egui::Painter, q: [Pos2; 4], fill: Color32) {
    let mut mesh = egui::Mesh::default();
    for pt in q {
        mesh.colored_vertex(pt, fill);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(mesh));
}

/// Soft vertical gradient overlay drawn on a quad. Separate horizontal and
/// top/bottom insets keep it inside the rounded polygon underneath without a
/// visible vertical inset seam inside the key.
fn overlay_gradient(
    p: &egui::Painter,
    q: [Pos2; 4],
    top: Color32,
    bottom: Color32,
    inset_u_px: f32,
    inset_top_px: f32,
    inset_bottom_px: f32,
) {
    let w = ((q[1] - q[0]).length() + (q[2] - q[3]).length()) * 0.5;
    let h = ((q[3] - q[0]).length() + (q[2] - q[1]).length()) * 0.5;
    if w <= 2.0 || h <= 2.0 {
        return;
    }
    let u = (inset_u_px / w).min(0.35);
    let vt = (inset_top_px / h).min(0.35);
    let vb = (inset_bottom_px / h).min(0.35);
    if vt + vb >= 0.9 {
        return;
    }
    let sq = sub_quad(&q, u, 1.0 - u, vt, 1.0 - vb);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(sq[0], top);
    mesh.colored_vertex(sq[1], top);
    mesh.colored_vertex(sq[2], bottom);
    mesh.colored_vertex(sq[3], bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(mesh));
}
