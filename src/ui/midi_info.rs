use super::*;

impl kwp {
    /// Open (or raise) the MIDI info dialog for the loaded MIDI song. Also
    /// used by the MCP `ui_open {"window":"midi-info"}` adapter.
    pub(super) fn open_midi_info_window(&mut self) {
        let Some(pr) = crate::song::song_progress() else {
            crate::log::log("song: no song loaded for MIDI info editor");
            return;
        };
        if pr.is_fpm {
            crate::log::log("song: MIDI info editor requires a .mid/.midi song");
            return;
        }
        let info = pr.midi_info.unwrap_or_default();
        self.midi_info_editor = Some(MidiInfoEditor {
            title: if pr.meta.title.trim().is_empty() {
                pr.title.clone()
            } else {
                pr.meta.title.clone()
            },
            tempo_bpm: info.tempo_bpm.unwrap_or(120.0),
            time_num: info.time_sig.map(|(n, _)| n as u32).unwrap_or(4),
            time_den: info.time_sig.map(|(_, d)| d).unwrap_or(4),
            key_fifths: info.key_fifths,
            key_minor: info.key_minor,
            tracks: info.tracks,
            ppqn: info.ppqn,
        });
        self.center_midi_info = true;
        self.midi_info_rev = crate::song::meta_revision();
        crate::log::log("song: opened midi info editor");
    }

    pub(super) fn midi_info_window(&mut self, ctx: &egui::Context) {
        if self.midi_info_editor.is_none() {
            return;
        }
        let rev = crate::song::meta_revision();
        if self.midi_info_rev != rev {
            if let Some((_, meta, info)) = crate::song::midi_info_state()
                && let Some(ed) = self.midi_info_editor.as_mut()
            {
                if !meta.title.trim().is_empty() {
                    ed.title = meta.title.clone();
                }
                ed.tempo_bpm = info.tempo_bpm.unwrap_or(120.0);
                if let Some((num, den)) = info.time_sig {
                    ed.time_num = num as u32;
                    ed.time_den = den;
                }
                ed.key_fifths = info.key_fifths;
                ed.key_minor = info.key_minor;
                ed.tracks = info.tracks;
                ed.ppqn = info.ppqn;
            }
            self.midi_info_rev = rev;
        }
        const MIDI_W: f32 = 420.0;
        const MIDI_H: f32 = 236.0;
        let lang = self.lang;
        let s = self.dialog_scale();
        let midi_w = MIDI_W * s;
        let midi_h = MIDI_H * s;
        let viewport_id = egui::ViewportId::from_hash_of("kwpiano-midi-info");
        let mut builder = egui::ViewportBuilder::default()
            .with_title(lang.pick("MIDI 文件信息", "MIDI info"))
            .with_icon(app_icon())
            .with_transparent(false)
            .with_resizable(false)
            .with_maximize_button(false)
            .with_minimize_button(false)
            .with_inner_size([midi_w, midi_h]);
        if self.center_midi_info {
            self.center_midi_info = false;
            if let Some(pos) = centered_viewport_pos(ctx, midi_w, midi_h) {
                builder = builder.with_position(pos);
            }
        }
        ctx.show_viewport_deferred(viewport_id, builder, |ui, _class| {
            crate::ui::app_ptr::with_app(|app| app.midi_info_window_ui(ui));
        });
        // eframe creates deferred viewports after this main pass; request a
        // follow-up pass even if no pointer/repaint event arrives (MCP/auto open).
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }

    /// Body of the MIDI info window (deferred viewport: own pass).
    fn midi_info_window_ui(&mut self, ui: &mut egui::Ui) {
        crate::probe::window_tick("midi-info");
        let s = self.dialog_scale();
        let lang = self.lang;
        let mut ed = match self.midi_info_editor.clone() {
            Some(e) => e,
            None => return,
        };
        let mut close_requested = false;
        let mut accept = false;
        let mut cancel = false;
        {
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                close_requested = true;
            }
            if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
                close_requested = true;
            }
            let bg = self.pal.bg;
            let screen = ui.max_rect();
            ui.painter()
                .rect_filled(screen, egui::CornerRadius::ZERO, bg);
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::NONE
                        .fill(bg)
                        .inner_margin(egui::Margin::same((16.0 * s).round() as i8)),
                )
                .show(ui, |ui| {
                    let row_h = 22.0 * s;
                    let gap = 8.0 * s;
                    ui.spacing_mut().item_spacing = egui::Vec2::new(gap, gap);
                    let title_label = lang.pick("标题", "Title");
                    let key_label = lang.pick("调号", "Key signature");
                    let tempo_label = lang.pick("速度", "Tempo");
                    let time_label = lang.pick("拍号", "Time signature");
                    let tracks_label = lang.pick("轨道", "Tracks");
                    let body_font = egui::TextStyle::Body.resolve(ui.style());
                    let label_w = [
                        title_label,
                        key_label,
                        tempo_label,
                        time_label,
                        tracks_label,
                    ]
                    .iter()
                    .map(|text| {
                        ui.painter()
                            .layout_no_wrap(
                                (*text).to_string(),
                                body_font.clone(),
                                egui::Color32::WHITE,
                            )
                            .size()
                            .x
                    })
                    .fold(0.0, f32::max)
                        + 4.0 * s;
                    let row_label = |ui: &mut egui::Ui, text: &str| {
                        ui.add_sized(
                            [label_w, row_h],
                            egui::Label::new(egui::RichText::new(text).strong()),
                        );
                    };

                    ui.horizontal(|ui| {
                        row_label(ui, title_label);
                        let w = ui.available_width();
                        ui.add_sized([w, row_h], egui::TextEdit::singleline(&mut ed.title));
                    });

                    ui.horizontal(|ui| {
                        row_label(ui, key_label);
                        let mut key_sel = ed.key_fifths;
                        let old_mode_minor = ed.key_minor;
                        let mut mode_minor = old_mode_minor;
                        let root_text = match key_sel {
                            Some(sf) => crate::song::midi_key_root(sf, mode_minor).to_string(),
                            None => lang.pick("未指定", "Not set").to_string(),
                        };
                        egui::ComboBox::from_id_salt("midi-info-key-root")
                            .selected_text(root_text)
                            .width(84.0 * s)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut key_sel,
                                    None,
                                    lang.pick("未指定", "Not set"),
                                );
                                // Same fifth-based order as the footer key selector:
                                // sharps left → C center → flats right.
                                for sf in (-7i8..=7).rev() {
                                    let name = crate::song::midi_key_root(sf, mode_minor);
                                    ui.selectable_value(&mut key_sel, Some(sf), name);
                                }
                            });
                        let mode_text = if mode_minor {
                            lang.pick("小调", "Minor")
                        } else {
                            lang.pick("大调", "Major")
                        };
                        egui::ComboBox::from_id_salt("midi-info-key-mode")
                            .selected_text(mode_text)
                            .width(84.0 * s)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut mode_minor,
                                    false,
                                    lang.pick("大调", "Major"),
                                );
                                ui.selectable_value(
                                    &mut mode_minor,
                                    true,
                                    lang.pick("小调", "Minor"),
                                );
                            });
                        ed.key_fifths = key_sel;
                        // Toggling major/minor keeps the same tonic pitch;
                        // only the key-signature mode metadata changes.
                        if mode_minor != old_mode_minor
                            && let Some(sf) = key_sel
                        {
                            let old = crate::song::midi_key_root_pc(sf, old_mode_minor);
                            if let Some(nsf) =
                                crate::song::midi_key_fifths_for_pc(old, mode_minor, Some(sf))
                            {
                                ed.key_fifths = Some(nsf);
                            }
                        }
                        ed.key_minor = mode_minor;
                    });

                    ui.horizontal(|ui| {
                        row_label(ui, tempo_label);
                        ui.add_sized(
                            [84.0 * s, row_h],
                            egui::DragValue::new(&mut ed.tempo_bpm)
                                .speed(0.5)
                                .range(10.0..=999.0)
                                .max_decimals(2),
                        );
                        ui.label(egui::RichText::new("BPM").color(self.pal.dim));
                    });

                    ui.horizontal(|ui| {
                        row_label(ui, time_label);
                        ui.add_sized(
                            [80.0 * s, row_h],
                            egui::DragValue::new(&mut ed.time_num)
                                .speed(1)
                                .range(1..=32),
                        );
                        ui.label(egui::RichText::new("/").color(self.pal.dim));
                        egui::ComboBox::from_id_salt("midi-info-time-den")
                            .selected_text(format!("{}", ed.time_den))
                            .width(80.0 * s)
                            .show_ui(ui, |ui| {
                                for den in [1u32, 2, 4, 8, 16, 32] {
                                    ui.selectable_value(&mut ed.time_den, den, format!("{den}"));
                                }
                            });
                    });

                    let tracks_txt = match ed.ppqn {
                        Some(ppqn) => format!(
                            "{} {} · {} PPQN",
                            ed.tracks,
                            lang.pick("轨", "tracks"),
                            ppqn
                        ),
                        None => format!("{} {}", ed.tracks, lang.pick("轨", "tracks")),
                    };
                    ui.horizontal(|ui| {
                        row_label(ui, tracks_label);
                        ui.label(
                            egui::RichText::new(tracks_txt)
                                .size(11.0 * s)
                                .color(self.pal.dim),
                        );
                    });

                    ui.add_space(8.0 * s);
                    let btn_w = 68.0 * s;
                    let btn_h = 24.0 * s;
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), btn_h),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            if ui
                                .add_sized(
                                    [btn_w, btn_h],
                                    egui::Button::new(lang.pick("确定", "OK")),
                                )
                                .clicked()
                            {
                                accept = true;
                            }
                            if ui
                                .add_sized(
                                    [btn_w, btn_h],
                                    egui::Button::new(lang.pick("取消", "Cancel")),
                                )
                                .clicked()
                            {
                                cancel = true;
                            }
                        },
                    );
                });
        }
        if accept {
            let fifths = ed.key_fifths.map(|sf| sf.clamp(-7, 7));
            let minor = fifths.is_some() && ed.key_minor;
            let den = [1u32, 2, 4, 8, 16, 32]
                .into_iter()
                .find(|d| *d == ed.time_den)
                .unwrap_or(4);
            let info = crate::song::MidiInfo {
                time_sig: Some((ed.time_num.clamp(1, 32) as u8, den)),
                tempo_bpm: Some(ed.tempo_bpm.clamp(10.0, 999.0)),
                key_sig: fifths.map(|sf| crate::song::midi_key_name(sf, minor)),
                key_fifths: fifths,
                key_minor: minor,
                tracks: ed.tracks,
                ppqn: ed.ppqn,
            };
            let meta = crate::song::SongMeta {
                title: ed.title.trim().to_string(),
                ..Default::default()
            };
            let meta_changed = match crate::song::midi_info_state() {
                Some((_, cur_meta, cur_info)) => {
                    cur_meta.title != meta.title
                        || cur_info.tempo_bpm.unwrap_or(120.0) != info.tempo_bpm.unwrap_or(120.0)
                        || cur_info.time_sig != info.time_sig
                        || cur_info.key_fifths != info.key_fifths
                        || cur_info.key_minor != info.key_minor
                }
                None => true,
            };
            if meta_changed {
                match crate::song::update_midi_info(meta, info) {
                    Ok(()) => crate::log::log("song: midi info updated in memory"),
                    Err(e) => crate::log::log(format!("song: midi info edit failed: {e}")),
                }
            }
            if let Some(sf) = fifths {
                let code = crate::song::midi_key_root_key_code(sf, minor);
                if self.kbd.set_key_sig(code) {
                    self.save_play_state();
                    self.sync_live_key_snapshot();
                    crate::log::log(format!(
                        "song: MIDI key root synced with keyboard footer (key {})",
                        key_name(code)
                    ));
                }
            }
            self.midi_info_editor = None;
        } else if cancel || close_requested {
            self.midi_info_editor = None;
        } else {
            self.midi_info_editor = Some(ed);
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
    }
}
