use super::*;

impl kwp {
    pub(super) fn hit_layout(&self, pos: Pos2) -> Option<LayoutKey> {
        self.keys.iter().copied().find(|k| k.rect.contains(pos))
    }

    pub(super) fn paint_layout(&mut self, ui: &mut egui::Ui, s: f32, card_h: f32) {
        let pal = self.pal;
        let accent = pal.accent;
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), card_h), Sense::hover());
        crate::probe::section("layout_card", rect);
        crate::probe::scalar("layout_card_h", rect.height());
        let p = ui.painter_at(rect);
        let card_r = cr(12.0 * s);
        p.rect_filled(rect, card_r, pal.panel);
        p.rect_stroke(
            rect,
            card_r,
            if self.keymap_edit {
                Stroke::new(2.0, pal.accent)
            } else {
                Stroke::new(1.0, pal.border)
            },
            StrokeKind::Inside,
        );

        let pad_x = 14.0 * s;
        let pad_y = 12.0 * s;
        let inner = rect.shrink2(Vec2::new(pad_x, pad_y));
        p.text(
            Pos2::new(inner.left(), inner.top()),
            Align2::LEFT_TOP,
            match self.lang {
                UiLang::Zh => format!(
                    "电脑键盘布局 · {}{}",
                    self.layout_kind.short(self.lang),
                    if self.keymap_edit {
                        " · 编辑中"
                    } else {
                        ""
                    }
                ),
                UiLang::En => format!(
                    "KEYBOARD LAYOUT · {}{}",
                    self.layout_kind.short(self.lang),
                    if self.keymap_edit { " · EDITING" } else { "" }
                ),
            },
            FontId::monospace(9.0 * s),
            pal.dim,
        );
        p.text(
            Pos2::new(inner.right(), inner.top()),
            Align2::RIGHT_TOP,
            if self.keymap_edit {
                self.lang.pick(
                    "编辑模式：左键选择并演奏 · 右键编辑绑定",
                    "Edit mode: left-click selects & plays · right-click edits its binding",
                )
            } else {
                self.lang.pick(
                    "点击键帽或用电脑键盘演奏 · 拖动滑奏",
                    "Click keycaps or play the computer keyboard · drag to glide",
                )
            },
            FontId::proportional(10.0 * s),
            pal.dim,
        );
        // The keyboard gets the card height minus a footer band; the footer
        // itself is centred in the space that actually remains below the keys.
        let area = Rect::from_min_max(
            Pos2::new(inner.left(), inner.top() + 22.0 * s),
            Pos2::new(inner.right(), inner.bottom() - FOOTER_H * s - 2.0 * s),
        );
        if area.width() < 60.0 || area.height() < 60.0 {
            let footer_rect = Rect::from_min_max(
                Pos2::new(inner.left(), inner.bottom() - FOOTER_H * s),
                Pos2::new(inner.right(), rect.bottom()),
            );
            self.paint_footer(ui, s, footer_rect);
            return;
        }

        let song_cfg = crate::song::display_config();
        let octaves = song_cfg
            .map(|c| {
                let mut o = [0i32; crate::keys::CHANNELS];
                o[0] = c.octave[0] as i32;
                o[1] = c.octave[1] as i32;
                o
            })
            .unwrap_or_else(|| {
                let hands = self.kbd.hand_channels();
                let mut o = [0i32; crate::keys::CHANNELS];
                for ch in 0..crate::keys::CHANNELS {
                    let mapped = if ch < 2 { hands[ch] as usize } else { ch };
                    o[ch] = self.kbd.octave(mapped);
                }
                o
            });
        let key_sig = song_cfg
            .map(|c| c.key_sig as i32)
            .unwrap_or_else(|| self.kbd.key_sig());
        let key_fifths = key_index_to_fifths(key_sig);
        // Prefer the .fpm's embedded keymap while a song is loaded.
        let song_keymap = crate::song::display_keymap();
        let keymap = song_keymap.as_deref().unwrap_or(&self.keymap);
        let u = build_layout(
            area,
            octaves,
            key_sig,
            self.layout_kind,
            keymap,
            &mut self.keys,
        );
        let hand_map = self.kbd.hand_channels();
        for k in &mut self.keys {
            k.channel = keymap.note_info(k.vk).map(|(_, hand)| {
                let internal = if (hand as usize) < hand_map.len() {
                    hand_map[hand as usize]
                } else {
                    hand
                };
                if internal == 0 {
                    crate::synth::channel_notes::LEFT_HAND_CHANNEL
                } else {
                    crate::synth::channel_notes::RIGHT_HAND_CHANNEL
                }
            });
        }

        // Pointer: click / drag across keycaps plays them; the − / = keycaps shift octave.
        let resp = ui.interact(
            area,
            ui.scope_id().with("kwpiano-layout"),
            Sense::click_and_drag(),
        );
        let primary_down = ui.input(|i| i.pointer.primary_down());
        let pressing = primary_down && resp.is_pointer_button_down_on();
        if pressing {
            let pos = resp
                .interact_pointer_pos()
                .or_else(|| ui.input(|i| i.pointer.interact_pos()));
            let hit = pos.and_then(|q| self.hit_layout(q));
            if let Some(h) = hit {
                self.mouse_layout_vk = Some(h.vk);
                if let Some(f) = h.func {
                    match f.kind {
                        FuncKind::Sustain => {
                            if !self.mouse_sustain {
                                self.mouse_sustain = true;
                                self.kbd.set_mouse_sustain(true);
                            }
                        }
                        _ => {
                            if !self.mouse_func {
                                self.mouse_func = true;
                                self.apply_key_func(f);
                            }
                        }
                    }
                    if let Some(old) = self.mouse_note.take() {
                        let ch = self
                            .mouse_note_channel
                            .take()
                            .unwrap_or(crate::synth::channel_notes::MIDI_INPUT_CHANNEL);
                        self.ui_note_off_src_ch(old, "PC mouse", ch);
                    }
                } else {
                    self.mouse_func = false;
                    if self.mouse_sustain {
                        self.mouse_sustain = false;
                        self.kbd.set_mouse_sustain(false);
                    }
                    if h.note != self.mouse_note {
                        if let Some(old) = self.mouse_note.take() {
                            let ch = self
                                .mouse_note_channel
                                .take()
                                .unwrap_or(crate::synth::channel_notes::MIDI_INPUT_CHANNEL);
                            self.ui_note_off_src_ch(old, "PC mouse", ch);
                        }
                        if let Some(note) = h.note {
                            let y = pos.map(|q| q.y).unwrap_or(h.rect.top());
                            let frac =
                                ((y - h.rect.top()) / h.rect.height().max(1.0)).clamp(0.0, 1.0);
                            let vel = (0.35 + 0.65 * frac).clamp(0.05, 1.0);
                            let vel = (vel * 127.0).round().clamp(1.0, 127.0) as u8;
                            let ch = h
                                .channel
                                .unwrap_or(crate::synth::channel_notes::MIDI_INPUT_CHANNEL);
                            self.mouse_note = Some(note);
                            self.mouse_note_channel = Some(ch);
                            self.ui_note_on_src_ch(note, vel, "PC mouse", ch);
                        }
                    }
                }
            } else {
                self.mouse_layout_vk = None;
                if let Some(old) = self.mouse_note.take() {
                    let ch = self
                        .mouse_note_channel
                        .take()
                        .unwrap_or(crate::synth::channel_notes::MIDI_INPUT_CHANNEL);
                    self.ui_note_off_src_ch(old, "PC mouse", ch);
                }
            }
        } else {
            self.mouse_layout_vk = None;
            self.mouse_func = false;
            if self.mouse_sustain {
                self.mouse_sustain = false;
                self.kbd.set_mouse_sustain(false);
            }
            if let Some(old) = self.mouse_note.take() {
                let ch = self
                    .mouse_note_channel
                    .take()
                    .unwrap_or(crate::synth::channel_notes::MIDI_INPUT_CHANNEL);
                self.ui_note_off_src_ch(old, "PC mouse", ch);
            }
        }
        if self.keymap_edit {
            // Edit mode: left click selects the keycap (and still plays it via
            // the normal pointer handling above); right click opens the dialog.
            let pos = ui.input(|i| i.pointer.interact_pos());
            let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
            if primary_pressed
                && let Some(p) = pos
                && area.contains(p)
                && let Some(h) = self.hit_layout(p)
            {
                self.keymap_edit_vk = Some(h.vk);
                ui.ctx().request_repaint();
            }
            let secondary_click =
                ui.input(|i| i.pointer.button_clicked(egui::PointerButton::Secondary));
            if secondary_click
                && let Some(p) = pos
                && area.contains(p)
                && let Some(h) = self.hit_layout(p)
            {
                self.open_key_editor(h.vk, h.label, Some((h.rect, ui.ctx().content_rect())));
                self.keymap_edit_context_opened = true;
                ui.ctx().request_repaint();
            }
        }
        let hover_vk = if resp.hovered() {
            ui.input(|i| i.pointer.hover_pos())
                .and_then(|q| self.hit_layout(q))
                .map(|k| k.vk)
        } else {
            None
        };
        if self.keymap_edit && hover_vk.is_some()
            || hover_vk
                .and_then(|vk| self.keys.iter().find(|k| k.vk == vk))
                .is_some_and(|k| k.note.is_some() || k.func.is_some())
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        let kc = KeyColors::for_theme(self.dark);
        let rad = cr(u * 0.13);
        let side_h = u * 0.075;
        let label_font = FontId::monospace((u * 0.16).max(7.0));
        let note_font = FontId::proportional((u * 0.31).max(10.0));
        let fn_font = FontId::proportional((u * 0.20).max(8.0));
        let wide_font = FontId::monospace((u * 0.15).max(7.0));

        // Soft glow behind lit keycaps (only physically pressed keys, tinted
        // by the channel colour of the note they trigger).
        for k in &self.keys {
            let h = self.key_heat[k.vk as usize];
            if h > 0.02 {
                let ka = k.channel.map(|ch| self.channel_color(ch)).unwrap_or(accent);
                soft_glow(
                    &p,
                    k.rect.expand(u * 0.03),
                    u * 0.13,
                    rgba(ka, (95.0 * h) as u8),
                    u * 0.12,
                    self.graphics_quality,
                );
            }
        }

        for k in &self.keys {
            let r = k.rect;
            let ka = k.channel.map(|ch| self.channel_color(ch)).unwrap_or(accent);
            let mapped = k.note.is_some();
            let is_fn = k.func.is_some();
            let is_black = k.note.map(|n| !is_white(n)).unwrap_or(false);
            let h = self.key_heat[k.vk as usize];
            let hov = hover_vk == Some(k.vk);

            let (face, side, border, text, corner) = if is_fn {
                (
                    kc.face_fn,
                    kc.side_fn,
                    kc.border_fn,
                    kc.text_fn,
                    kc.label_white,
                )
            } else if is_black {
                (
                    kc.face_black,
                    kc.side_black,
                    kc.border_black,
                    kc.text_black,
                    kc.label_black,
                )
            } else if mapped {
                (
                    kc.face_white,
                    kc.side_white,
                    kc.border_white,
                    kc.text_white,
                    kc.label_white,
                )
            } else {
                (
                    kc.face_blank,
                    kc.side_blank,
                    kc.border_blank,
                    kc.label_blank,
                    kc.label_blank,
                )
            };

            let mut face_fill = face;
            if hov && h < 0.05 {
                face_fill = mix_color(face_fill, ka, 0.10);
            }
            if h > 0.0 {
                face_fill = mix_color(face_fill, ka, h * 0.92);
            }
            let mut text_col = mix_color(text, Color32::from_rgb(0xff, 0xf4, 0xfa), h);
            let mut corner_col = mix_color(corner, Color32::from_rgb(0xff, 0xf4, 0xfa), h);
            let side_col = mix_color(side, ka, h * 0.55);
            let mut border_col = mix_color(border, ka, h * 0.7);
            if self.keymap_edit {
                if self.keymap_edit_vk == Some(k.vk) {
                    face_fill = mix_color(face_fill, accent, 0.50);
                    border_col = accent;
                    text_col = mix_color(text_col, Color32::from_rgb(0xff, 0xf4, 0xfa), 0.55);
                    corner_col = mix_color(corner_col, Color32::from_rgb(0xff, 0xf4, 0xfa), 0.55);
                } else if k.note.is_some() || k.func.is_some() {
                    face_fill = mix_color(face_fill, accent, 0.14);
                    border_col = mix_color(border_col, accent, 0.65);
                }
            }

            // Cap "thickness" underneath: it shrinks when the key is pressed.
            let sh = side_h * (1.0 - 0.6 * h);
            if sh > 0.5 {
                p.rect_filled(r.translate(Vec2::new(0.0, sh)), rad, side_col);
            }
            let face_r = r.translate(Vec2::new(0.0, sh * 0.15 * h));
            p.rect_filled(face_r, rad, face_fill);
            p.rect_stroke(
                face_r,
                rad,
                Stroke::new(1.0, border_col),
                StrokeKind::Inside,
            );

            if is_fn {
                p.text(
                    Pos2::new(face_r.left() + u * 0.09, face_r.top() + u * 0.05),
                    Align2::LEFT_TOP,
                    k.label,
                    label_font.clone(),
                    corner_col,
                );
                let t = match k.func {
                    Some(f) => func_text(f, self.lang),
                    None => "",
                };
                p.text(
                    face_r.center(),
                    Align2::CENTER_CENTER,
                    t,
                    fn_font.clone(),
                    text_col,
                );
            } else if let Some(note) = k.note {
                p.text(
                    Pos2::new(face_r.left() + u * 0.09, face_r.top() + u * 0.05),
                    Align2::LEFT_TOP,
                    k.label,
                    label_font.clone(),
                    corner_col,
                );
                match self.label_style {
                    KeyLabelStyle::Name => {
                        p.text(
                            Pos2::new(face_r.center().x, face_r.center().y + u * 0.05),
                            Align2::CENTER_CENTER,
                            note_name_in_key(note, key_fifths),
                            note_font.clone(),
                            text_col,
                        );
                    }
                    KeyLabelStyle::Number
                    | KeyLabelStyle::FixedNumber
                    | KeyLabelStyle::Syllable
                    | KeyLabelStyle::FixedSyllable => {
                        let tonic = self.label_style.label_tonic(key_sig);
                        let syllables = matches!(
                            self.label_style,
                            KeyLabelStyle::Syllable | KeyLabelStyle::FixedSyllable
                        );
                        let (deg, oct) = if syllables {
                            solfege_label(note, tonic)
                        } else {
                            jianpu_label(note, tonic)
                        };
                        let dots = (oct - 4).clamp(-3, 3);
                        let n_dots = dots.unsigned_abs() as usize;
                        let dot_r = (u * 0.028).max(1.1);
                        let gap = u * 0.035;
                        let pitch = 2.0 * dot_r + u * 0.028;
                        let glyph_h = u * 0.30;
                        let font = if syllables {
                            let chars = deg.chars().count();
                            let factor = if chars >= 4 {
                                0.72
                            } else if chars == 3 {
                                0.84
                            } else {
                                0.94
                            };
                            FontId::proportional(((u * 0.31).max(10.0) * factor).max(8.5))
                        } else {
                            note_font.clone()
                        };
                        // The label and its octave dots form one vertical block
                        // that stays centred in the keycap.
                        let extra = if n_dots > 0 {
                            gap + 2.0 * dot_r + (n_dots as f32 - 1.0) * pitch
                        } else {
                            0.0
                        };
                        let cx = face_r.center().x;
                        let cy = face_r.center().y;
                        let ty = if dots > 0 {
                            cy + extra * 0.5
                        } else if dots < 0 {
                            cy - extra * 0.5
                        } else {
                            cy
                        };
                        p.text(
                            Pos2::new(cx, ty),
                            Align2::CENTER_CENTER,
                            deg,
                            font,
                            text_col,
                        );
                        if dots > 0 {
                            for i in 0..n_dots {
                                let y = ty - glyph_h * 0.5 - gap - dot_r - i as f32 * pitch;
                                p.circle_filled(Pos2::new(cx, y), dot_r, text_col);
                            }
                        } else if dots < 0 {
                            for i in 0..n_dots {
                                let y = ty + glyph_h * 0.5 + gap + dot_r + i as f32 * pitch;
                                p.circle_filled(Pos2::new(cx, y), dot_r, text_col);
                            }
                        }
                    }
                }
            } else {
                // Every unmapped key shows its legend (Esc, F1, numpad, arrows,
                // modifiers, ...) like a real keyboard; short labels use the
                // bigger proportional font, long ones the compact monospace one.
                let col = if k.label == "Space" {
                    mix_color(kc.label_blank, accent, 0.45)
                } else {
                    kc.label_blank
                };
                let n_chars = k.label.chars().count();
                let is_fn_key = k.label.starts_with('F')
                    && k.label.len() > 1
                    && k.label[1..].chars().all(|c| c.is_ascii_digit());
                let font = if is_fn_key {
                    wide_font.clone()
                } else if n_chars <= 2 {
                    note_font.clone()
                } else {
                    wide_font.clone()
                };
                p.text(face_r.center(), Align2::CENTER_CENTER, k.label, font, col);
            }
        }
        // Centre the footer in the free space between the keyboard's bottom edge
        // and the card's bottom edge (not just a fixed strip at the border).
        let keys_bottom = self
            .keys
            .iter()
            .map(|k| k.rect.bottom())
            .fold(f32::NEG_INFINITY, f32::max);
        let footer_top = keys_bottom.min(inner.bottom() - FOOTER_H * s);
        let footer_rect = Rect::from_min_max(
            Pos2::new(inner.left(), footer_top),
            Pos2::new(inner.right(), rect.bottom()),
        );
        self.paint_footer(ui, s, footer_rect);
    }

    // ----- 88-key piano card (bottom) -----------------------------------------
}
