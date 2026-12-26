use super::*;

impl kwp {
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

        // ---- left: last note
        p.text(
            Pos2::new(lx, top),
            Align2::LEFT_TOP,
            self.lang.pick("最新音符", "LAST NOTE"),
            FontId::monospace(9.0 * s),
            pal.dim,
        );
        if snap.last_seq > 0 {
            let note = snap.last_note;
            let name = note_name(note);
            let font = FontId::new(36.0 * s, egui::FontFamily::Proportional);
            let g = p.layout_no_wrap(name, font, pal.text);
            let gw = g.size().x;
            p.galley(Pos2::new(lx, top + 13.0 * s), g, pal.text);
            p.text(
                Pos2::new(lx + gw + 10.0 * s, top + 44.0 * s),
                Align2::LEFT_BOTTOM,
                format!("{:.2} Hz", note_freq(note)),
                FontId::monospace(11.5 * s),
                pal.dim,
            );
            p.text(
                Pos2::new(lx, top + 64.0 * s),
                Align2::LEFT_TOP,
                match self.lang {
                    UiLang::Zh => format!("力度 {:>3}", snap.last_vel),
                    UiLang::En => format!("vel {:>3}", snap.last_vel),
                },
                FontId::monospace(10.0 * s),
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

        // ---- middle: active notes + chord (label inline with boxed chips)
        let mx = inner.left() + 210.0 * s;
        let right_w = 186.0 * s;
        let mr = inner.right() - right_w - 14.0 * s;
        let row_h = 22.0 * s;
        let row1_cy = top + 15.0 * s;
        let row2_cy = top + 42.5 * s;
        let label_font = FontId::monospace(9.0 * s);

        // Active notes: label and chips share one row.
        let active_label = self.lang.pick("活动音符", "ACTIVE NOTES");
        let active_g = p.layout_no_wrap(active_label.to_string(), label_font.clone(), pal.dim);
        let active_label_w = active_g.size().x;
        p.galley(
            Pos2::new(mx, row1_cy - active_g.size().y * 0.5),
            active_g,
            pal.dim,
        );
        let chips_x = mx + active_label_w + 8.0 * s;
        let mut cx = chips_x;
        let chip_font = FontId::monospace(10.5 * s);
        let mut count = 0usize;
        let mut more = 0usize;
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
            // High velocity shifts the chip to a clearly deeper shade and
            // thickens the fill so maximum force is visibly heavier.
            let deep = Color32::from_rgb(
                (accent.r() as f32 * 0.45) as u8,
                (accent.g() as f32 * 0.45) as u8,
                (accent.b() as f32 * 0.65) as u8,
            );
            let tint = mix_color(accent, deep, vel_a);
            let fill_base = if self.dark { 48.0 } else { 28.0 };
            let fill_extra = if self.dark { 96.0 } else { 78.0 };
            let fill_alpha = (fill_base * alpha + fill_extra * fade * vel_a * vel_a) as u8;
            let stroke_alpha = ((130.0 + 110.0 * vel_a) * alpha) as u8;
            let text = note_name(n);
            let g = p.layout_no_wrap(text, chip_font.clone(), pal.text);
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
            p.galley(
                Pos2::new(cx + 7.0 * s, row1_cy - g.size().y * 0.5),
                g,
                rgba(pal.text, (255.0 * alpha) as u8),
            );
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
        // chips (same left edge / text inset). No box when there is no chord.
        let chord = chord_symbol_where(|n| {
            snap.is_held(n) || self.heat[n as usize].clamp(0.0, 1.0) > 0.015
        });
        let chord_label = self.lang.pick("和弦", "CHORD");
        let chord_lg = p.layout_no_wrap(chord_label.to_string(), label_font.clone(), pal.dim);
        p.galley(
            Pos2::new(mx, row2_cy - chord_lg.size().y * 0.5),
            chord_lg,
            pal.dim,
        );
        if chord == "—" {
            p.text(
                Pos2::new(chips_x, row2_cy),
                Align2::LEFT_CENTER,
                "—",
                chip_font.clone(),
                pal.dim,
            );
        } else {
            let cg = p.layout_no_wrap(chord.clone(), FontId::proportional(15.5 * s), accent);
            let chord_rect = Rect::from_min_size(
                Pos2::new(chips_x, row2_cy - row_h * 0.5),
                Vec2::new(cg.size().x + 14.0 * s, row_h),
            );
            let chord_rc = cr(6.0 * s);
            p.rect_filled(
                chord_rect,
                chord_rc,
                rgba(accent, if self.dark { 48 } else { 28 }),
            );
            p.rect_stroke(
                chord_rect,
                chord_rc,
                Stroke::new(1.0, rgba(accent, 150)),
                StrokeKind::Inside,
            );
            p.galley(
                Pos2::new(chips_x + 7.0 * s, row2_cy - cg.size().y * 0.5),
                cg,
                accent,
            );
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
        let track_right = (mr - time_reserve - 8.0 * s).max(mx + 30.0 * s);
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
        p.text(
            Pos2::new(title_x, text_top),
            Align2::LEFT_TOP,
            title_txt,
            FontId::proportional(9.5 * s),
            title_col,
        );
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

        // ---- right: output meter + voices / sustain / bend
        let rx = inner.right() - right_w;
        p.text(
            Pos2::new(rx, top),
            Align2::LEFT_TOP,
            self.lang.pick("输出", "OUTPUT"),
            FontId::monospace(9.0 * s),
            pal.dim,
        );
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

fn fmt_progress_time(ms: f64) -> String {
    let secs = (ms.max(0.0) / 1000.0).floor() as u64;
    format!("{:02}:{:02}", secs / 60, secs % 60)
}
