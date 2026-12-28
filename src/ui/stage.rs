use super::*;

impl kwp {
    fn display_key_code(&self) -> i32 {
        if let Some(cfg) = crate::song::display_config() {
            return (cfg.key_sig as i32).rem_euclid(15);
        }
        // MIDI files carry their key signature in metadata (FF 59); use its
        // tonic so key labels and degree display match the file's key.
        if let Some(prog) = crate::song::song_progress()
            && let Some(info) = prog.midi_info.as_ref()
            && let Some(k) = info.key_sig.as_deref()
        {
            let minor = k.ends_with("minor");
            let tonic = k.split_whitespace().next().unwrap_or("");
            if let Some(code) = midi_key_code(tonic, minor) {
                return code;
            }
            if let Some(pc) = key_pc_from_name(tonic) {
                let tonic_pc = if minor { (pc + 3) % 12 } else { pc };
                return tonic_pc;
            }
        }
        self.kbd.key_sig()
    }

    fn display_key_sig(&self) -> i32 {
        key_semitones(self.display_key_code())
    }

    fn display_key_fifths(&self) -> i32 {
        key_index_to_fifths(self.display_key_code())
    }

    fn active_note_parts(&self, n: u8) -> (String, i32) {
        match self.active_note_style {
            KeyLabelStyle::Name => (note_name_in_key(n, self.display_key_fifths()), 0),
            KeyLabelStyle::Number
            | KeyLabelStyle::FixedNumber
            | KeyLabelStyle::Syllable
            | KeyLabelStyle::FixedSyllable => {
                let tonic = match self.active_note_style {
                    KeyLabelStyle::Number | KeyLabelStyle::Syllable => 60 + self.display_key_sig(),
                    _ => 60,
                };
                let syllables = matches!(
                    self.active_note_style,
                    KeyLabelStyle::Syllable | KeyLabelStyle::FixedSyllable
                );
                let (text, oct) = if syllables {
                    solfege_label(n, tonic)
                } else {
                    jianpu_label(n, tonic)
                };
                (text.to_string(), (oct - 4).clamp(-3, 3))
            }
        }
    }

    pub(super) fn paint_stage(
        &mut self,
        ui: &mut egui::Ui,
        s: f32,
        snap: &StatusSnapshot,
        dt: f32,
    ) {
        let pal = self.pal;
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), STAGE_H * s), Sense::hover());
        crate::probe::section("stage_card", rect);
        crate::probe::scalar("stage_h", rect.height());
        crate::probe::scalar("stage_note_font", 36.0 * s);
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
        let accent = pal.accent;
        let lx = inner.left();
        let top = inner.top();
        let mx = inner.left() + 210.0 * s;

        // ---- left: tuning at the very top, big last note + Hz, then
        // LAST NOTE label and velocity on the bottom row.
        // The built-in engine follows the configured A4/temperament. VST and
        // GS sound sources have their own fixed tuning, so the top-left info
        // shows defaults for them instead of misleading custom values.
        let builtin_engine = self.source() == SoundSource::Synth;
        let (a4_hz, temperament) = if builtin_engine {
            self.shared.tuning()
        } else {
            (440.0, crate::synth::Temperament::Equal)
        };
        let tune_txt = format!(
            "A4={:.1}Hz · {}",
            a4_hz,
            temperament_name(temperament, self.lang)
        );
        let avail = (mx - lx - 4.0 * s).max(30.0 * s);
        let mut tune_size = 8.6 * s;
        let mut tune_g = p.layout_no_wrap(tune_txt.clone(), FontId::monospace(tune_size), pal.dim);
        while tune_g.size().x > avail && tune_size > 5.5 * s {
            tune_size -= 0.25 * s;
            tune_g = p.layout_no_wrap(tune_txt.clone(), FontId::monospace(tune_size), pal.dim);
        }
        p.galley(Pos2::new(lx, top), tune_g, pal.dim);
        if snap.last_seq > 0 {
            let note = snap.last_note;
            let name = note_name_in_key(note, self.display_key_fifths());
            let font = FontId::new(36.0 * s, egui::FontFamily::Proportional);
            let g = p.layout_no_wrap(name, font, pal.text);
            let gw = g.size().x;
            p.galley(Pos2::new(lx, top + 13.0 * s), g, pal.text);
            p.text(
                Pos2::new(lx + gw + 10.0 * s, top + 44.0 * s),
                Align2::LEFT_BOTTOM,
                format!(
                    "{:.2} Hz",
                    if builtin_engine {
                        self.shared.note_freq(note)
                    } else {
                        crate::synth::Temperament::Equal.freq_hz(440.0, note)
                    }
                ),
                FontId::monospace(11.5 * s),
                pal.dim,
            );
        } else {
            p.text(
                Pos2::new(lx, top + 16.0 * s),
                Align2::LEFT_TOP,
                "—",
                FontId::monospace(32.0 * s),
                pal.dim,
            );
        }
        // Bottom row: LAST NOTE label in front of velocity.
        let row_font = FontId::monospace(9.5 * s);
        let label_g = p.layout_no_wrap(
            self.lang.pick("最新音符", "LAST NOTE").to_string(),
            row_font.clone(),
            pal.dim,
        );
        let label_w = label_g.size().x;
        p.galley(Pos2::new(lx, top + 68.0 * s), label_g, pal.dim);
        if snap.last_seq > 0 {
            let vel_txt = match self.lang {
                UiLang::Zh => format!("力度 {:>3}", snap.last_vel),
                UiLang::En => format!("vel {:>3}", snap.last_vel),
            };
            p.text(
                Pos2::new(lx + label_w + 12.0 * s, top + 68.0 * s),
                Align2::LEFT_TOP,
                vel_txt,
                row_font,
                pal.dim,
            );
        }

        // ---- middle: active notes + chord (label inline with boxed chips)
        let right_w = 186.0 * s;
        let mr = inner.right() - right_w - 14.0 * s;
        let row_h = 22.0 * s;
        let row1_cy = top + 15.0 * s;
        let row2_cy = top + 42.5 * s;
        let label_font = FontId::monospace(9.0 * s);

        // Active notes: clickable ACTIVE NOTES ▾ label opens the display-style menu.
        let active_label = self.lang.pick("活动音符", "ACTIVE NOTES");
        let active_g = p.layout_no_wrap(format!("{active_label} ▾"), label_font.clone(), pal.dim);
        let active_label_w = active_g.size().x;
        let active_label_pos = Pos2::new(mx, row1_cy - active_g.size().y * 0.5);
        let active_resp = ui.interact(
            Rect::from_min_size(
                active_label_pos - Vec2::new(3.0 * s, 3.0 * s),
                active_g.size() + Vec2::new(6.0 * s, 6.0 * s),
            ),
            ui.scope_id().with("stage-active-note-style"),
            Sense::click(),
        );
        let active_col = if active_resp.hovered() {
            pal.text
        } else {
            pal.dim
        };
        p.galley_with_override_text_color(active_label_pos, active_g, active_col);
        let lang = self.lang;
        let cur_style = self.active_note_style;
        let mut pick_style: Option<KeyLabelStyle> = None;
        egui::Popup::menu(&active_resp)
            .id(egui::Id::unique("kwpiano-stage-active-note-menu"))
            .show(|ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                for st in KeyLabelStyle::ALL {
                    let row = (egui::Atom::grow(), st.label(lang), egui::Atom::grow());
                    if ui.selectable_label(cur_style == st, row).clicked() {
                        pick_style = Some(st);
                    }
                }
            });
        if let Some(st) = pick_style
            && st != self.active_note_style
        {
            self.active_note_style = st;
            crate::config::update(|c| c.active_note_style = Some(st.key().to_string()));
        }
        let chips_x = mx + active_label_w + 8.0 * s;
        let mut cx = chips_x;
        let chip_font = FontId::monospace(10.5 * s);
        let mut count = 0usize;
        let mut more = 0usize;
        let active_channels = crate::synth::channel_notes::active_channels();
        let last_channels = crate::synth::channel_notes::last_channels();
        let note_channel_color = |n: u8| -> Color32 {
            if let Some(ch) = active_channels[n as usize] {
                self.channel_color(ch)
            } else if let Some(ch) = last_channels[n as usize] {
                self.channel_color(ch)
            } else {
                accent
            }
        };
        for n in NOTE_MIN..=NOTE_MAX {
            let held = snap.is_held(n);
            let heat = self.heat[n as usize].clamp(0.0, 1.0);
            // Match the piano keyboard's visible glow threshold (its halo /
            // light strip disappear at 0.015): sustain-pedalled notes used to
            // keep an ACTIVE NOTES chip around long after the key looked normal.
            if !held && heat <= 0.015 {
                continue;
            }
            let fade = if held { 1.0 } else { heat };
            // Velocity drives the chip's alpha (0..1); 0 falls back to full
            // brightness for snapshots without velocity data.
            let v = snap.vels[n as usize];
            let vel_a = if v == 0 { 1.0 } else { v as f32 / 127.0 };
            let alpha = fade * vel_a;
            // Colour active notes by channel, matching the per-channel
            // chord chips; the configured colour is a guide adapted to the
            // current theme and velocity.
            let base_col = note_channel_color(n);
            let tint = self.velocity_color(base_col, vel_a);
            let fill_base = if self.dark { 48.0 } else { 28.0 };
            let fill_extra = if self.dark { 96.0 } else { 78.0 };
            let fill_alpha = (fill_base * alpha + fill_extra * fade * vel_a * vel_a) as u8;
            let stroke_alpha = ((130.0 + 110.0 * vel_a) * alpha) as u8;
            let (main_text, dots) = self.active_note_parts(n);
            let n_dots = dots.unsigned_abs() as usize;
            let (font_size, dot_r, dot_gap, dot_pitch) = if n_dots >= 3 {
                (8.2 * s, 0.85 * s, 1.1 * s, 2.9 * s)
            } else if n_dots == 2 {
                (9.3 * s, 1.0 * s, 1.3 * s, 3.4 * s)
            } else {
                (10.5 * s, 1.15 * s, 1.6 * s, 3.9 * s)
            };
            let g = p.layout_no_wrap(
                main_text,
                FontId::monospace(font_size),
                Color32::PLACEHOLDER,
            );
            let w = g.size().x + 14.0 * s;
            if cx + w > mr {
                more += 1;
                continue;
            }
            let r = Rect::from_min_size(Pos2::new(cx, row1_cy - row_h * 0.5), Vec2::new(w, row_h));
            let rc = cr(6.0 * s);
            p.rect_filled(r, rc, rgba(tint, fill_alpha));
            p.rect_stroke(
                r,
                rc,
                Stroke::new(1.0, rgba(tint, stroke_alpha)),
                StrokeKind::Inside,
            );
            let text_col = rgba(base_col, (255.0 * alpha).clamp(110.0, 255.0) as u8);
            let glyph_h = g.size().y;
            let extra = if n_dots > 0 {
                dot_gap + 2.0 * dot_r + (n_dots as f32 - 1.0) * dot_pitch
            } else {
                0.0
            };
            let center_x = r.center().x;
            let ty = if dots > 0 {
                row1_cy + extra * 0.5
            } else if dots < 0 {
                row1_cy - extra * 0.5
            } else {
                row1_cy
            };
            p.galley(
                Pos2::new(center_x - g.size().x * 0.5, ty - g.size().y * 0.5),
                g,
                text_col,
            );
            if dots > 0 {
                for i in 0..n_dots {
                    let y = ty - glyph_h * 0.5 - dot_gap - dot_r - i as f32 * dot_pitch;
                    p.circle_filled(Pos2::new(center_x, y), dot_r, text_col);
                }
            } else if dots < 0 {
                for i in 0..n_dots {
                    let y = ty + glyph_h * 0.5 + dot_gap + dot_r + i as f32 * dot_pitch;
                    p.circle_filled(Pos2::new(center_x, y), dot_r, text_col);
                }
            }
            cx += w + 5.0 * s;
            count += 1;
        }
        if count == 0 {
            p.text(
                Pos2::new(chips_x, row1_cy),
                Align2::LEFT_CENTER,
                "—",
                chip_font.clone(),
                pal.dim,
            );
        } else if more > 0 {
            p.text(
                Pos2::new(cx + 2.0 * s, row1_cy),
                Align2::LEFT_CENTER,
                format!("+{more}"),
                chip_font.clone(),
                pal.dim,
            );
        }

        // Chord: label inline; the value column lines up with the active-note
        // chips. Current chords follow the held/sustain-decay visibility; once
        // a chord stops being formed its chip fades out over active_chord_decay.
        // Display order: total channel (-2) first if present, then channels
        // sorted by their lowest sounding note (bass).
        let chord_label = self.lang.pick("和弦", "CHORD");
        let chord_lg = p.layout_no_wrap(format!("{chord_label} ▾"), label_font.clone(), pal.dim);
        let chord_label_pos = Pos2::new(mx, row2_cy - chord_lg.size().y * 0.5);
        let chord_resp = ui.interact(
            Rect::from_min_size(
                chord_label_pos - Vec2::new(3.0 * s, 3.0 * s),
                chord_lg.size() + Vec2::new(6.0 * s, 6.0 * s),
            ),
            ui.scope_id().with("stage-chord-display-style"),
            Sense::click(),
        );
        let chord_col = if chord_resp.hovered() {
            pal.text
        } else {
            pal.dim
        };
        p.galley_with_override_text_color(chord_label_pos, chord_lg, chord_col);
        let lang = self.lang;
        let cur_degree = self.chord_display_degree;
        let mut pick_degree: Option<bool> = None;
        egui::Popup::menu(&chord_resp)
            .id(egui::Id::unique("kwpiano-stage-chord-menu"))
            .show(|ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                for degree in [false, true] {
                    let text = if degree {
                        lang.pick("级数", "Degrees")
                    } else {
                        lang.pick("和弦名", "Chord names")
                    };
                    let row = (egui::Atom::grow(), text, egui::Atom::grow());
                    if ui.selectable_label(cur_degree == degree, row).clicked() {
                        pick_degree = Some(degree);
                    }
                }
            });
        if let Some(degree) = pick_degree
            && degree != self.chord_display_degree
        {
            self.chord_display_degree = degree;
            crate::config::update(|c| {
                c.chord_display_style = Some(if degree { "degree" } else { "name" }.to_string())
            });
        }
        let active_channels = crate::synth::channel_notes::active_channels();
        let last_channels = crate::synth::channel_notes::last_channels();
        let note_ch =
            |n: u8| -> Option<i8> { active_channels[n as usize].or(last_channels[n as usize]) };
        let visible =
            |n: u8| -> bool { snap.is_held(n) || self.heat[n as usize].clamp(0.0, 1.0) > 0.015 };
        let mut current: [Option<(String, u8)>; 4] = [None, None, None, None];
        let chord_key_sig = self.display_key_fifths();
        let total_chord = chord_symbol_where(visible, chord_key_sig);
        if total_chord != "—" {
            let bass = (NOTE_MIN..=NOTE_MAX)
                .find(|&n| visible(n))
                .unwrap_or(NOTE_MAX);
            current[0] = Some((total_chord, bass));
        }
        for (idx, ch) in [
            crate::synth::channel_notes::MIDI_INPUT_CHANNEL,
            crate::synth::channel_notes::LEFT_HAND_CHANNEL,
            crate::synth::channel_notes::RIGHT_HAND_CHANNEL,
        ]
        .into_iter()
        .enumerate()
        {
            let cc = chord_symbol_where(|n| visible(n) && note_ch(n) == Some(ch), chord_key_sig);
            if cc != "—" {
                let bass = (NOTE_MIN..=NOTE_MAX)
                    .find(|&n| visible(n) && note_ch(n) == Some(ch))
                    .unwrap_or(NOTE_MAX);
                current[idx + 1] = Some((cc, bass));
            }
        }
        let mut fading = false;
        for (slot, cur) in current.iter().enumerate() {
            let st = &mut self.chord_fade[slot];
            if let Some((label, bass)) = cur {
                st.label = label.clone();
                st.bass = *bass;
                st.alpha = 1.0;
            } else if st.alpha > 0.0 {
                fading = true;
                st.alpha = (st.alpha - dt / self.active_chord_decay.max(0.05)).max(0.0);
                if st.alpha <= 0.0 {
                    st.label.clear();
                }
            }
        }
        let mut channel_chords: Vec<(i8, String, u8, f32)> = Vec::new();
        let total_label = if self.chord_fade[0].alpha > 0.0 && !self.chord_fade[0].label.is_empty()
        {
            channel_chords.push((
                crate::synth::channel_notes::ALL_CHANNELS,
                self.chord_fade[0].label.clone(),
                self.chord_fade[0].bass,
                self.chord_fade[0].alpha,
            ));
            Some(self.chord_fade[0].label.clone())
        } else {
            None
        };
        let mut per_channel: Vec<(i8, String, u8, f32)> = Vec::new();
        for (idx, ch) in [
            crate::synth::channel_notes::MIDI_INPUT_CHANNEL,
            crate::synth::channel_notes::LEFT_HAND_CHANNEL,
            crate::synth::channel_notes::RIGHT_HAND_CHANNEL,
        ]
        .into_iter()
        .enumerate()
        {
            let st = &self.chord_fade[idx + 1];
            if st.alpha > 0.0
                && !st.label.is_empty()
                && total_label.as_deref() != Some(st.label.as_str())
            {
                per_channel.push((ch, st.label.clone(), st.bass, st.alpha));
            }
        }
        per_channel.sort_by_key(|(ch, _, bass, _)| (*bass, *ch));
        channel_chords.extend(per_channel);
        if fading {
            ui.ctx().request_repaint();
        }
        if channel_chords.is_empty() {
            p.text(
                Pos2::new(chips_x, row2_cy),
                Align2::LEFT_CENTER,
                "—",
                chip_font.clone(),
                pal.dim,
            );
        } else {
            let mut x = chips_x;
            let mut hidden = 0usize;
            for (ch, cc, _bass, fade) in &channel_chords {
                let fade = fade.clamp(0.0, 1.0);
                let col = self.channel_color(*ch);
                let text = if self.chord_display_degree {
                    chord_degree(cc, self.display_key_sig())
                } else {
                    cc.clone()
                };
                let cg = p.layout_no_wrap(text, FontId::proportional(15.5 * s), col);
                let w = cg.size().x + 14.0 * s;
                if x + w > mr {
                    hidden += 1;
                    continue;
                }
                let rc = cr(6.0 * s);
                let r =
                    Rect::from_min_size(Pos2::new(x, row2_cy - row_h * 0.5), Vec2::new(w, row_h));
                p.rect_filled(
                    r,
                    rc,
                    rgba(col, ((if self.dark { 48.0 } else { 28.0 }) * fade) as u8),
                );
                p.rect_stroke(
                    r,
                    rc,
                    Stroke::new(1.0, rgba(col, (150.0 * fade) as u8)),
                    StrokeKind::Inside,
                );
                p.galley(
                    Pos2::new(x + 7.0 * s, row2_cy - cg.size().y * 0.5),
                    cg,
                    rgba(col, (255.0 * fade) as u8),
                );
                x += w + 5.0 * s;
            }
            if hidden > 0 {
                p.text(
                    Pos2::new(x + 2.0 * s, row2_cy),
                    Align2::LEFT_CENTER,
                    format!("+{hidden}"),
                    chip_font.clone(),
                    pal.dim,
                );
            }
        }

        // ---- middle-bottom: song progress / recording / idle row
        // Vertically distributed with equal gaps under ACTIVE NOTES and CHORD.
        let recording = crate::song::is_recording();
        let prog = if recording {
            None
        } else {
            crate::song::song_progress()
        };
        let rec_ms = if recording {
            let (_, ms, _) = crate::song::recording_stats();
            ms
        } else {
            0.0
        };
        let duration = prog.as_ref().map(|p| p.duration_ms.max(0.0)).unwrap_or(0.0);
        let can_seek = prog.is_some() && duration > 0.0 && !recording;
        let text_top = top + 62.0 * s;
        let bar_cy = top + 80.0 * s;
        let bar_h = (3.8 * s).max(2.5);
        let time_font = FontId::monospace(8.8 * s);
        let time_reserve = p
            .layout_no_wrap("00:00 / 00:00".to_string(), time_font.clone(), pal.dim)
            .size()
            .x;
        let speed_w = 40.0 * s;
        let speed_gap = 6.0 * s;
        let speed_right = mr - time_reserve - speed_gap;
        let speed_left = speed_right - speed_w;
        let track_right = (speed_left - 8.0 * s).max(mx + 30.0 * s);
        let hit = Rect::from_min_max(
            Pos2::new(mx - 3.0 * s, bar_cy - 9.0 * s),
            Pos2::new(track_right + 3.0 * s, bar_cy + 6.0 * s),
        );
        let resp = ui.interact(
            hit,
            egui::Id::unique("kwpiano-stage-progress-seek"),
            if can_seek {
                Sense::click_and_drag()
            } else {
                Sense::hover()
            },
        );
        let drag_id = egui::Id::unique("kwpiano-stage-progress-drag-ms");
        let stored: f64 = ui.data(|d| d.get_temp::<f64>(drag_id).unwrap_or(f64::NAN));
        let mut dragging_ms = if stored.is_finite() {
            Some(stored)
        } else {
            None
        };
        let pointer_ms = |pos: Pos2| -> Option<f64> {
            if duration <= 0.0 || track_right <= mx {
                return None;
            }
            let frac = ((pos.x - mx) / (track_right - mx)).clamp(0.0, 1.0) as f64;
            Some(frac * duration)
        };
        let mut seek_to: Option<f64> = None;
        if can_seek {
            if (resp.dragged() || resp.drag_started())
                && let Some(pos) = resp.interact_pointer_pos().or_else(|| resp.hover_pos())
                && let Some(ms) = pointer_ms(pos)
            {
                dragging_ms = Some(ms);
                ui.data_mut(|d| d.insert_temp(drag_id, ms));
                ui.ctx().request_repaint();
            }
            if resp.clicked()
                && let Some(pos) = resp.interact_pointer_pos().or_else(|| resp.hover_pos())
                && let Some(ms) = pointer_ms(pos)
            {
                seek_to = Some(ms);
            }
            if resp.drag_stopped() {
                if let Some(ms) = dragging_ms {
                    seek_to = Some(ms);
                }
                dragging_ms = None;
                ui.data_mut(|d| d.insert_temp(drag_id, f64::NAN));
            }
            if resp.hovered() || dragging_ms.is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }

        let preview = dragging_ms.filter(|_| can_seek);
        let icon_center = Pos2::new(mx + 5.0 * s, text_top + 5.5 * s);
        let mut title_x = mx;
        let mut pos_ms = 0.0f64;
        let mut time_txt = "--:-- / --:--".to_string();
        let mut title_txt = self.lang.pick("走带", "TRANSPORT").to_string();
        let mut title_col = pal.dim;
        let mut bar_active = false;
        let mut show_knob = false;

        if recording {
            // Recording progress: red dot icon, elapsed time, neutral gray bar.
            draw_progress_icon(&p, icon_center, s, ProgressIcon::Record, pal.red);
            title_x = mx + 14.0 * s;
            title_txt = self.lang.pick("录音中", "Recording").to_string();
            title_col = pal.text;
            pos_ms = rec_ms;
            time_txt = fmt_progress_time(rec_ms);
        } else if let Some(pr) = &prog {
            let playing_or_paused = pr.playing || pr.paused;
            let icon = if pr.playing {
                ProgressIcon::Play
            } else if pr.paused {
                ProgressIcon::Pause
            } else {
                ProgressIcon::Stop
            };
            draw_progress_icon(
                &p,
                icon_center,
                s,
                icon,
                if playing_or_paused { accent } else { pal.dim },
            );
            title_x = mx + 14.0 * s;
            pos_ms = preview.unwrap_or(pr.position_ms);
            title_txt = truncate_chars(&pr.title, 38);
            title_col = if playing_or_paused { pal.text } else { pal.dim };
            time_txt = format!(
                "{} / {}",
                fmt_progress_time(pos_ms),
                fmt_progress_time(duration)
            );
            bar_active = playing_or_paused || preview.is_some();
            show_knob = duration > 0.0;
        }
        let title_font = FontId::proportional(9.5 * s);
        let title_g = p.layout_no_wrap(title_txt.clone(), title_font.clone(), title_col);
        let title_w = title_g.size().x;
        p.galley(Pos2::new(title_x, text_top), title_g.clone(), title_col);
        let mut info_x = title_x + title_w;
        if !recording && let Some(pr) = &prog {
            let eff_key = self.display_key_code();
            let info_font = FontId::proportional(8.0 * s);
            let key_txt = format!("1={}", key_name(eff_key));
            let key_g = p.layout_no_wrap(key_txt, info_font.clone(), pal.dim);
            info_x += 8.0 * s;
            let key_y = text_top + (title_g.size().y - key_g.size().y) * 0.5;
            let key_w = key_g.size().x;
            p.galley(Pos2::new(info_x, key_y), key_g, pal.dim);
            info_x += key_w;
            let summary = if pr.is_fpm {
                let mut s = fpm_meta_summary(&pr.meta);
                if pr.meta_dirty && !s.is_empty() {
                    s.push_str(" *");
                }
                s
            } else {
                midi_info_summary(pr.midi_info.as_ref(), self.lang)
            };
            if !summary.is_empty() {
                let avail = (mr - (info_x + 8.0 * s)).max(0.0);
                if avail > 12.0 * s {
                    let meta_font = FontId::proportional(8.0 * s);
                    let base = format!("·    {summary}");
                    let mut g = p.layout_no_wrap(base.clone(), meta_font.clone(), pal.dim);
                    if g.size().x > avail {
                        let mut chars: Vec<char> = base.chars().collect();
                        while !chars.is_empty() {
                            chars.pop();
                            let mut candidate: String = chars.iter().collect();
                            candidate.push('…');
                            g = p.layout_no_wrap(candidate, meta_font.clone(), pal.dim);
                            if g.size().x <= avail {
                                break;
                            }
                        }
                    }
                    let meta_x = info_x + 8.0 * s;
                    let meta_y = text_top + (title_g.size().y - g.size().y) * 0.5;
                    p.galley(Pos2::new(meta_x, meta_y), g, pal.dim);
                }
            }
            let hit = Rect::from_min_max(
                Pos2::new(title_x, text_top),
                Pos2::new(mr, text_top + 9.0 * s),
            );
            let resp = ui
                .interact(
                    hit,
                    egui::Id::unique("kwpiano-stage-fpm-meta"),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(self.lang.pick(
                    "双击编辑 FPM 文件信息（标题、作者、乐器、备注）；修改后用走带栏的保存按钮写入文件",
                    "Double-click to edit FPM file info (title, author, instrument, comment); use the Save button in the transport bar to write the file",
                ));
            if resp.double_clicked() {
                self.song_meta_editor = Some(SongMetaEditor {
                    title: if pr.meta.title.trim().is_empty() {
                        pr.title.clone()
                    } else {
                        pr.meta.title.clone()
                    },
                    author: pr.meta.author.clone(),
                    comment: pr.meta.comment.clone(),
                    instrument: pr.meta.instrument.clone(),
                });
                self.center_song_meta = true;
                self.song_meta_rev = crate::song::meta_revision();
                crate::log::log("song: opened fpm metadata editor");
            }
        }
        let time_col = if preview.is_some() { accent } else { pal.dim };
        let time_g = p.layout_no_wrap(time_txt.clone(), time_font.clone(), time_col);
        p.galley(
            Pos2::new(mr - time_g.size().x, bar_cy - time_g.size().y * 0.5),
            time_g,
            time_col,
        );
        let track = Rect::from_min_max(
            Pos2::new(mx, bar_cy - bar_h * 0.5),
            Pos2::new(track_right, bar_cy + bar_h * 0.5),
        );
        let br = cr(bar_h * 0.5);
        p.rect_filled(track, br, pal.grid);
        if !recording && prog.is_some() && duration > 0.0 {
            let frac = (pos_ms / duration).clamp(0.0, 1.0) as f32;
            if frac > 0.0 {
                let fw = (track.width() * frac).max(bar_h);
                let fill_col = if bar_active {
                    accent
                } else {
                    rgba(pal.dim, 170)
                };
                p.rect_filled(
                    Rect::from_min_size(track.min, Vec2::new(fw, bar_h)),
                    br,
                    fill_col,
                );
            }
            if show_knob {
                let knob_x = (mx + (track_right - mx) * frac).clamp(mx, track_right);
                let radius = if dragging_ms.is_some() || (can_seek && resp.hovered()) {
                    5.2 * s
                } else {
                    3.8 * s
                };
                let knob_col = if bar_active { accent } else { pal.dim };
                let c = Pos2::new(knob_x, bar_cy);
                p.circle_filled(c, radius + 1.3 * s, pal.panel);
                p.circle_filled(c, radius, knob_col);
            }
        }
        if let Some(ms) = seek_to {
            if let Err(e) = crate::song::seek_playback(ms, &self.shared) {
                crate::log::log(format!("song: seek failed: {e}"));
            }
        }

        // Playback speed selector, right before the time display.
        if !recording {
            let mut speed = crate::song::playback_speed();
            let speed_rect = Rect::from_min_size(
                Pos2::new(speed_left, bar_cy - 8.0 * s),
                Vec2::new(speed_w, 16.0 * s),
            );
            let resp = ui.interact(
                speed_rect,
                egui::Id::unique("stage-playback-speed"),
                Sense::click(),
            );
            let bg = if resp.hovered() {
                mix_color(pal.panel, accent, 0.10)
            } else {
                pal.panel
            };
            let border = if resp.hovered() { accent } else { pal.border };
            let sb = cr(3.5 * s);
            p.rect_filled(speed_rect, sb, bg);
            p.rect_stroke(speed_rect, sb, Stroke::new(1.0, border), StrokeKind::Inside);
            p.text(
                Pos2::new(speed_rect.center().x - 3.0 * s, speed_rect.center().y),
                Align2::CENTER_CENTER,
                fmt_playback_speed(speed),
                FontId::monospace(8.8 * s),
                if resp.hovered() { pal.text } else { pal.dim },
            );
            // Small dropdown chevron tucked at the right edge.
            let cx = speed_rect.right() - 5.5 * s;
            let cy = speed_rect.center().y;
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(cx - 2.0 * s, cy - 1.0 * s),
                    Pos2::new(cx + 2.0 * s, cy - 1.0 * s),
                    Pos2::new(cx, cy + 1.4 * s),
                ],
                pal.dim,
                Stroke::NONE,
            ));
            egui::Popup::menu(&resp)
                .id(egui::Id::unique("stage-playback-speed-popup"))
                .align(egui::emath::RectAlign::BOTTOM)
                .frame(egui::Frame::menu(ui.style()).inner_margin(egui::Margin::same(2)))
                .width((speed_w - 4.0 * s).max(24.0 * s))
                .show(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.5 * s;
                    for (val, label) in PLAYBACK_SPEEDS {
                        let sel = (speed - val).abs() < 0.001;
                        let (row_rect, row_resp) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 14.5 * s),
                            Sense::click(),
                        );
                        let row_resp = row_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        if sel || row_resp.hovered() {
                            let fill = if sel {
                                mix_color(
                                    pal.panel,
                                    accent,
                                    if row_resp.hovered() { 0.34 } else { 0.24 },
                                )
                            } else {
                                mix_color(pal.panel, accent, 0.13)
                            };
                            ui.painter().rect_filled(row_rect, cr(2.5 * s), fill);
                        }
                        ui.painter().text(
                            row_rect.center(),
                            Align2::CENTER_CENTER,
                            label,
                            FontId::monospace(8.8 * s),
                            if sel { pal.accent } else { pal.text },
                        );
                        if row_resp.clicked() {
                            speed = val;
                            egui::Popup::close_all(ui.ctx());
                        }
                    }
                });
            if (speed - crate::song::playback_speed()).abs() > 0.001 {
                crate::song::set_playback_speed(speed);
                crate::config::update(|c| c.playback_speed = Some(speed));
                crate::log::log(format!(
                    "song: playback speed {}",
                    fmt_playback_speed(speed)
                ));
            }
        }

        // ---- right: master volume slider (replaces OUTPUT) + meters / voices / sustain / bend
        let rx = inner.right() - right_w;
        let vol_label = self.lang.pick("音量", "VOL");
        p.text(
            Pos2::new(rx, top),
            Align2::LEFT_TOP,
            vol_label,
            FontId::monospace(8.6 * s),
            pal.dim,
        );
        let track_x0 = rx + 28.0 * s;
        let track_x1 = rx + right_w;
        let vol_cy = top + 5.0 * s;
        let vol_track_h = 4.0 * s;
        let vol_hit = Rect::from_min_max(
            Pos2::new(track_x0 - 4.0 * s, top - 5.0 * s),
            Pos2::new(track_x1 + 4.0 * s, top + 15.0 * s),
        );
        let vol_resp = ui.interact(
            vol_hit,
            ui.scope_id().with("stage-master-volume"),
            Sense::click_and_drag(),
        );
        if vol_resp.dragged() || vol_resp.clicked() {
            if let Some(pos) = vol_resp.interact_pointer_pos() {
                let t = ((pos.x - track_x0) / (track_x1 - track_x0).max(1.0)).clamp(0.0, 1.0);
                self.volume = t;
                self.shared.set_master(t);
            }
        }
        if vol_resp.drag_stopped() || vol_resp.clicked() {
            let v = self.volume;
            crate::config::update(|c| c.volume = Some(v));
        }
        if vol_resp.hovered() || vol_resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let vol_track = Rect::from_min_size(
            Pos2::new(track_x0, vol_cy - vol_track_h * 0.5),
            Vec2::new(track_x1 - track_x0, vol_track_h),
        );
        p.rect_filled(vol_track, cr(vol_track_h * 0.5), pal.grid);
        let vol_frac = self.volume.clamp(0.0, 1.0);
        let vol_knob_x = track_x0 + (track_x1 - track_x0) * vol_frac;
        if vol_knob_x > track_x0 + 1.0 * s {
            p.rect_filled(
                Rect::from_min_max(vol_track.min, Pos2::new(vol_knob_x, vol_track.max.y)),
                cr(vol_track_h * 0.5),
                accent,
            );
        }
        let knob_r = if vol_resp.hovered() || vol_resp.dragged() {
            4.6 * s
        } else {
            3.8 * s
        };
        p.circle_filled(Pos2::new(vol_knob_x, vol_cy), knob_r + 1.3 * s, pal.panel);
        p.circle_filled(Pos2::new(vol_knob_x, vol_cy), knob_r, accent);
        let k_att = (dt * 30.0).min(1.0);
        let k_rel = (dt * 7.0).min(1.0);
        self.peak_l += (snap.peak_l - self.peak_l)
            * if snap.peak_l > self.peak_l {
                k_att
            } else {
                k_rel
            };
        self.peak_r += (snap.peak_r - self.peak_r)
            * if snap.peak_r > self.peak_r {
                k_att
            } else {
                k_rel
            };
        let bar_h = 6.0 * s;
        let bx = rx + 10.0 * s;
        let bar_w = right_w - 10.0 * s;
        for (i, (label, lv)) in [("L", self.peak_l), ("R", self.peak_r)]
            .into_iter()
            .enumerate()
        {
            let y = top + (19.0 + i as f32 * 12.0) * s;
            let track = Rect::from_min_size(Pos2::new(bx, y), Vec2::new(bar_w, bar_h));
            p.rect_filled(track, cr(3.0 * s), pal.grid);
            let frac = lv.clamp(0.0, 1.0).sqrt();
            let fw = bar_w * frac;
            if lv > 0.001 && fw > 0.0 {
                let fill = Rect::from_min_size(Pos2::new(bx, y), Vec2::new(fw.max(2.0 * s), bar_h));
                let c = if lv > 0.92 {
                    pal.red
                } else if lv > 0.75 {
                    pal.accent
                } else {
                    pal.green
                };
                p.rect_filled(fill, cr(3.0 * s), c);
            }
            p.text(
                Pos2::new(rx + 4.0 * s, y + bar_h * 0.5),
                Align2::LEFT_CENTER,
                label,
                FontId::monospace(8.0 * s),
                pal.dim,
            );
        }
        let sy = top + 54.0 * s;
        p.text(
            Pos2::new(rx, sy),
            Align2::LEFT_TOP,
            match self.lang {
                UiLang::Zh => format!("复音 {:02}/{}", snap.voices, snap.voice_cap),
                UiLang::En => format!("voices {:02}/{}", snap.voices, snap.voice_cap),
            },
            FontId::monospace(10.0 * s),
            pal.text,
        );
        p.text(
            Pos2::new(rx + right_w, sy),
            Align2::RIGHT_TOP,
            if snap.sustain {
                self.lang.pick("延音 开", "SUSTAIN ON")
            } else {
                self.lang.pick("延音 关", "SUSTAIN OFF")
            },
            FontId::monospace(9.0 * s),
            if snap.sustain { accent } else { pal.dim },
        );
        let bend_txt = match self.lang {
            UiLang::Zh => {
                if snap.bend.abs() < 0.005 {
                    "弯音 0.00 半音".to_string()
                } else {
                    format!("弯音 {:+.2} 半音", snap.bend)
                }
            }
            UiLang::En => {
                if snap.bend.abs() < 0.005 {
                    "bend 0.00 st".to_string()
                } else {
                    format!("bend {:+.2} st", snap.bend)
                }
            }
        };
        p.text(
            Pos2::new(rx, sy + 16.0 * s),
            Align2::LEFT_TOP,
            bend_txt,
            FontId::monospace(9.0 * s),
            if snap.bend.abs() < 0.005 {
                pal.dim
            } else {
                accent
            },
        );
    }

    // ----- FreePiano-style keyboard layout card -------------------------------
}

#[derive(Clone, Copy)]
enum ProgressIcon {
    Play,
    Pause,
    Stop,
    Record,
}

/// Painted transport icon so the progress row never relies on font glyphs
/// like ▶ / ⏸ / ■ which may render as tofu boxes.
fn draw_progress_icon(p: &egui::Painter, c: Pos2, s: f32, icon: ProgressIcon, col: Color32) {
    match icon {
        ProgressIcon::Play => {
            let pts = vec![
                Pos2::new(c.x - 2.7 * s, c.y - 3.8 * s),
                Pos2::new(c.x + 3.8 * s, c.y),
                Pos2::new(c.x - 2.7 * s, c.y + 3.8 * s),
            ];
            p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
        }
        ProgressIcon::Pause => {
            let bw = 2.2 * s;
            let bh = 7.4 * s;
            for dx in [-1.9 * s, 1.9 * s] {
                p.rect_filled(
                    Rect::from_center_size(Pos2::new(c.x + dx, c.y), Vec2::new(bw, bh)),
                    cr(0.7 * s),
                    col,
                );
            }
        }
        ProgressIcon::Stop => {
            p.rect_filled(
                Rect::from_center_size(c, Vec2::new(6.2 * s, 6.2 * s)),
                cr(1.1 * s),
                col,
            );
        }
        ProgressIcon::Record => {
            p.circle_filled(c, 3.8 * s, col);
        }
    }
}

const PLAYBACK_SPEEDS: [(f32, &str); 6] = [
    (0.5, "0.5"),
    (0.75, "0.75"),
    (1.0, "1"),
    (1.25, "1.25"),
    (1.5, "1.5"),
    (2.0, "2"),
];

fn fmt_playback_speed(speed: f32) -> String {
    for (val, label) in PLAYBACK_SPEEDS {
        if (speed - val).abs() < 0.001 {
            return label.to_string();
        }
    }
    format!("{speed:.2}")
}

fn fmt_progress_time(ms: f64) -> String {
    let secs = (ms.max(0.0) / 1000.0).floor() as u64;
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

fn fpm_meta_summary(meta: &crate::song::SongMeta) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !meta.author.trim().is_empty() {
        parts.push(meta.author.trim().to_string());
    }
    if !meta.instrument.trim().is_empty() {
        parts.push(meta.instrument.trim().to_string());
    }
    if !meta.comment.trim().is_empty() {
        parts.push(meta.comment.trim().to_string());
    }
    parts.join("    ·    ")
}

fn midi_info_summary(info: Option<&crate::song::MidiInfo>, lang: UiLang) -> String {
    let Some(info) = info else {
        return String::new();
    };
    let mut parts: Vec<String> = Vec::new();
    if let Some((num, den)) = info.time_sig {
        parts.push(format!("{num}/{den}"));
    }
    if let Some(bpm) = info.tempo_bpm {
        let rounded = bpm.round();
        if (bpm - rounded).abs() < 0.05 {
            parts.push(format!("{rounded:.0} BPM"));
        } else {
            parts.push(format!("{bpm:.1} BPM"));
        }
    }
    if info.tracks > 0 {
        parts.push(format!("{} {}", info.tracks, lang.pick("轨", "tracks")));
    }
    if let Some(ppqn) = info.ppqn {
        parts.push(format!("{ppqn} PPQN"));
    }
    parts.join("    ·    ")
}

fn key_pc_from_name(name: &str) -> Option<i32> {
    let b = name.as_bytes();
    let base: i32 = match b.first().copied()? {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return None,
    };
    let shift: i32 = match b.get(1).copied() {
        Some(b'#') => 1,
        Some(b'b') => -1,
        _ => 0,
    };
    Some((base + shift).rem_euclid(12))
}
