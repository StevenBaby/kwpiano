use super::*;

impl kwp {
    /// Header transport cluster: independent Open button followed by Record /
    /// Play / Pause / Stop (left to right), placed next to the volume control.
    pub(super) fn song_transport(&mut self, ui: &mut egui::Ui, s: f32) {
        let lang = self.lang;
        let pal = self.pal;
        let recording = crate::song::is_recording();
        let active = crate::song::is_playing();
        let paused = crate::song::is_paused();
        let playing = active && !paused;
        let last = crate::song::last_song();
        let mut click_open = false;
        let mut click_record = false;
        let mut click_play = false;
        let mut click_stop = false;
        let mut click_loop = false;
        let mut click_save = false;
        let mut click_save_as = false;
        let loop_on = crate::song::loop_enabled();
        let last_ext = last
            .as_ref()
            .and_then(|(p, _, _)| p.extension())
            .and_then(|e| e.to_str())
            .unwrap_or("");
        let last_is_fpm = last_ext.eq_ignore_ascii_case("fpm");
        let last_is_midi =
            last_ext.eq_ignore_ascii_case("mid") || last_ext.eq_ignore_ascii_case("midi");
        let save_enabled = !recording && (last_is_fpm || last_is_midi);

        let old_spacing = ui.spacing().item_spacing.x;
        ui.spacing_mut().item_spacing.x = 3.0 * s;

        // Parent layout is right-to-left: add loop first so the visual order is
        // [open] [record] [play/pause] [stop] [loop] from left to right.
        let loop_tip = if loop_on {
            lang.pick("循环播放：开", "Loop playback: on")
        } else {
            lang.pick("循环播放：关", "Loop playback: off")
        };
        if transport_button(ui, s, TransportIcon::Loop, loop_on, true, loop_tip, &pal).clicked() {
            click_loop = true;
        }
        let stop_enabled = active || recording;
        let stop_tip = lang.pick("停止", "Stop");
        if transport_button(
            ui,
            s,
            TransportIcon::Stop,
            false,
            stop_enabled,
            stop_tip,
            &pal,
        )
        .clicked()
        {
            click_stop = true;
        }
        let play_tip = if playing {
            lang.pick("暂停", "Pause")
        } else if paused {
            lang.pick("继续播放", "Resume playback")
        } else if last.is_some() {
            lang.pick("播放上次录音", "Play last recording")
        } else {
            lang.pick("播放文件…", "Play file…")
        };
        let play_icon = if playing {
            TransportIcon::Pause
        } else {
            TransportIcon::Play
        };
        if transport_button(
            ui,
            s,
            play_icon,
            playing || paused,
            !recording,
            play_tip,
            &pal,
        )
        .clicked()
        {
            click_play = true;
        }
        let rec_tip = if recording {
            lang.pick("停止录音并保存…", "Stop recording & save…")
        } else {
            lang.pick("开始录音", "Start recording")
        };
        if transport_button(ui, s, TransportIcon::Record, recording, true, rec_tip, &pal).clicked()
        {
            click_record = true;
        }

        // Independent open + save buttons, slightly separated from the
        // transport keys: visual order [open] [save] [record] [play] [stop] [loop].
        ui.add_space(4.0 * s);
        let save_tip = if save_enabled {
            if last_is_midi {
                lang.pick("保存 MIDI 文件信息", "Save MIDI metadata")
            } else {
                lang.pick("保存 FPM 文件信息", "Save FPM metadata")
            }
        } else {
            lang.pick(
                "保存文件信息（需要先打开 .fpm 或 MIDI 文件）",
                "Save song metadata (open an .fpm or MIDI file first)",
            )
        };
        let save_as_tip = if save_enabled {
            if last_is_midi {
                lang.pick("另存为 MIDI 文件…", "Save MIDI as…")
            } else {
                lang.pick("另存为 FPM 文件…", "Save FPM as…")
            }
        } else {
            lang.pick(
                "另存为文件…（需要先打开 .fpm 或 MIDI 文件）",
                "Save song as… (open an .fpm or MIDI file first)",
            )
        };
        if self.show_save_as_button
            && transport_button(
                ui,
                s,
                TransportIcon::SaveAs,
                false,
                save_enabled,
                &save_as_tip,
                &pal,
            )
            .clicked()
        {
            click_save_as = true;
        }
        if self.show_save_button
            && transport_button(
                ui,
                s,
                TransportIcon::Save,
                false,
                save_enabled,
                &save_tip,
                &pal,
            )
            .clicked()
        {
            click_save = true;
        }
        let open_tip = lang.pick("打开录音文件…", "Open recording…");
        if transport_button(
            ui,
            s,
            TransportIcon::Open,
            false,
            !recording,
            open_tip,
            &pal,
        )
        .clicked()
        {
            click_open = true;
        }

        ui.spacing_mut().item_spacing.x = old_spacing;

        if click_open {
            self.song_pick_and_play();
        } else if click_save {
            match crate::song::save_song_meta() {
                Ok(()) => {}
                Err(e) => crate::log::log(format!("song: save fpm metadata failed: {e}")),
            }
        } else if click_save_as {
            self.song_save_meta_as();
        } else if click_record {
            if recording {
                self.song_stop_recording_and_save();
            } else {
                if crate::song::is_playing() {
                    crate::song::stop_playback(&self.shared);
                }
                crate::song::start_recording();
                crate::log::log("song: recording started (transport)");
            }
        } else if click_play {
            if active {
                crate::song::toggle_pause(&self.shared);
            } else if let Some((path, _, _)) = last {
                self.song_play(&path);
            } else {
                self.song_pick_and_play();
            }
        } else if click_stop {
            if recording {
                self.song_stop_recording_and_save();
            } else if active {
                crate::song::stop_playback(&self.shared);
            }
        }
        if click_loop {
            let on = !crate::song::loop_enabled();
            crate::song::set_loop_enabled(on);
            crate::config::update(|c| c.loop_playback = Some(on));
            crate::log::log(format!("song: loop playback {on}"));
        }
    }
}

#[derive(Clone, Copy)]
enum TransportIcon {
    Open,
    Save,
    SaveAs,
    Record,
    Play,
    Pause,
    Stop,
    Loop,
}

fn transport_button(
    ui: &mut egui::Ui,
    s: f32,
    icon: TransportIcon,
    active: bool,
    enabled: bool,
    tooltip: &str,
    pal: &Palette,
) -> egui::Response {
    let size = Vec2::new(24.0 * s, 22.0 * s);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let resp = resp.on_hover_text(tooltip);
    let p = ui.painter_at(rect);
    let r = cr(6.0 * s);
    let hovered = enabled && resp.hovered();

    let accent = match icon {
        TransportIcon::Open => pal.text,
        TransportIcon::Save => pal.text,
        TransportIcon::SaveAs => pal.text,
        TransportIcon::Record => pal.red,
        TransportIcon::Play => pal.green,
        TransportIcon::Pause => pal.accent,
        TransportIcon::Stop => pal.text,
        TransportIcon::Loop => pal.accent,
    };
    let bg = if active && enabled {
        rgba(accent, 42)
    } else if hovered {
        rgba(pal.text, 20)
    } else {
        rgba(pal.text, 8)
    };
    let border = if active && enabled {
        rgba(accent, 175)
    } else if hovered {
        rgba(pal.text, 70)
    } else {
        rgba(pal.text, 26)
    };
    p.rect_filled(rect, r, bg);
    p.rect_stroke(rect, r, Stroke::new(1.0 * s, border), StrokeKind::Inside);

    let col = if !enabled {
        rgba(accent, 80)
    } else if active {
        accent
    } else if hovered {
        pal.text
    } else {
        rgba(accent, 190)
    };
    let c = rect.center();
    match icon {
        TransportIcon::Open => {
            // Small folder outline.
            let tab = Rect::from_min_size(
                Pos2::new(c.x - 5.6 * s, c.y - 4.4 * s),
                Vec2::new(5.2 * s, 2.4 * s),
            );
            p.rect_filled(tab, cr(0.9 * s), col);
            let body =
                Rect::from_center_size(Pos2::new(c.x, c.y + 0.6 * s), Vec2::new(11.2 * s, 8.0 * s));
            p.rect_filled(body, cr(1.5 * s), col);
            // Inner cut-out gives a lightweight open-folder look.
            let slot =
                Rect::from_center_size(Pos2::new(c.x, c.y + 1.6 * s), Vec2::new(7.6 * s, 1.4 * s));
            p.rect_filled(slot, cr(0.7 * s), bg);
        }
        TransportIcon::Save | TransportIcon::SaveAs => {
            let save_as = matches!(icon, TransportIcon::SaveAs);
            let cx = if save_as { c.x - 1.8 * s } else { c.x };
            // Small floppy-disk glyph.
            let body = Rect::from_center_size(Pos2::new(cx, c.y), Vec2::new(9.6 * s, 9.6 * s));
            p.rect_filled(body, cr(1.2 * s), col);
            let label = Rect::from_min_size(
                Pos2::new(cx - 3.4 * s, c.y - 4.8 * s),
                Vec2::new(6.8 * s, 3.0 * s),
            );
            p.rect_filled(label, cr(0.5 * s), bg);
            let shutter = Rect::from_center_size(
                Pos2::new(cx + 2.9 * s, c.y - 3.0 * s),
                Vec2::new(1.8 * s, 3.6 * s),
            );
            p.rect_filled(shutter, cr(0.3 * s), col);
            let slot =
                Rect::from_center_size(Pos2::new(cx, c.y + 2.4 * s), Vec2::new(5.4 * s, 3.4 * s));
            p.rect_filled(slot, cr(0.4 * s), bg);
            if save_as {
                // Small right-pointing arrow marks "Save As".
                let ax = c.x + 2.4 * s;
                p.add(egui::Shape::line(
                    vec![Pos2::new(ax - 0.2 * s, c.y), Pos2::new(ax + 3.7 * s, c.y)],
                    Stroke::new(1.4 * s, col),
                ));
                p.add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(ax + 2.2 * s, c.y - 2.0 * s),
                        Pos2::new(ax + 4.8 * s, c.y),
                        Pos2::new(ax + 2.2 * s, c.y + 2.0 * s),
                    ],
                    col,
                    Stroke::NONE,
                ));
            }
        }
        TransportIcon::Record => {
            p.circle_filled(c, 4.0 * s, col);
        }
        TransportIcon::Play => {
            let pts = vec![
                Pos2::new(c.x - 3.2 * s, c.y - 4.6 * s),
                Pos2::new(c.x + 4.6 * s, c.y),
                Pos2::new(c.x - 3.2 * s, c.y + 4.6 * s),
            ];
            p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
        }
        TransportIcon::Pause => {
            let bar_w = 2.6 * s;
            let bar_h = 9.0 * s;
            let gap = 2.5 * s;
            for dx in [-gap * 0.5 - bar_w * 0.5, gap * 0.5 + bar_w * 0.5] {
                let r = Rect::from_center_size(Pos2::new(c.x + dx, c.y), Vec2::new(bar_w, bar_h));
                p.rect_filled(r, cr(0.8 * s), col);
            }
        }
        TransportIcon::Stop => {
            let sq = Rect::from_center_size(c, Vec2::new(6.6 * s, 6.6 * s));
            p.rect_filled(sq, cr(1.2 * s), col);
        }
        TransportIcon::Loop => {
            // Two circular arrows rotating clockwise.
            let r = 4.0 * s;
            let sw = 1.4 * s;
            let arrow_len = 1.9 * s;
            let arrow_half = 1.35 * s;
            let arcs = [(-2.80f32, -0.34f32), (0.34f32, 2.80f32)];
            for (a0, a1) in arcs {
                let mut pts = Vec::with_capacity(11);
                let steps = 10;
                for i in 0..=steps {
                    let a = a0 + (a1 - a0) * i as f32 / steps as f32;
                    pts.push(Pos2::new(c.x + a.cos() * r, c.y + a.sin() * r));
                }
                p.add(egui::Shape::line(pts, Stroke::new(sw, col)));
                // Arrowhead tangent to the end of the arc (clockwise).
                let dir = egui::vec2(a1.cos(), a1.sin());
                let tangent = egui::vec2(-a1.sin(), a1.cos());
                let normal = dir;
                let end = c + dir * r;
                let tip = end + tangent * arrow_len;
                p.add(egui::Shape::convex_polygon(
                    vec![tip, end + normal * arrow_half, end - normal * arrow_half],
                    col,
                    Stroke::NONE,
                ));
            }
        }
    }
    resp
}
