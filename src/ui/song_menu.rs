use super::*;
use std::path::{Path, PathBuf};

/// Start directory for song dialogs: the last used folder, or `<exe dir>/song`
/// on first use. The folder is created if possible so the dialog opens there.
fn song_dialog_dir() -> PathBuf {
    if let Some(last) = crate::config::load().last_song_dir {
        let p = PathBuf::from(last);
        if p.is_dir() {
            return p;
        }
    }
    let dir = crate::paths::song_dir();
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn remember_song_dir(path: &Path) {
    let Some(parent) = path.parent() else {
        return;
    };
    let dir = parent.to_string_lossy().to_string();
    crate::config::update(|c| c.last_song_dir = Some(dir));
}

impl kwp {
    pub(super) fn sync_live_key_snapshot(&self) {
        crate::song::set_ui_key_sig_code(self.kbd.key_sig());
        let snapshot = crate::keys::LiveKeySnapshot::build(
            &self.keymap,
            self.kbd.key_sig(),
            [self.kbd.octave(0), self.kbd.octave(1)],
            [self.kbd.velocity(0), self.kbd.velocity(1)],
            self.kbd.hand_channels(),
        );
        self.shared.set_live_keys(snapshot);
    }

    /// Apply an FPM file's embedded keymap and initial setting group to the
    /// live keyboard state. Called whenever a song is opened/started so
    /// reopening the file overwrites any live edits made during playback.
    pub(super) fn apply_song_initial_keyboard(&mut self, path: &Path) {
        if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("mid") || e.eq_ignore_ascii_case("midi"))
        {
            if let Some(code) = crate::song::midi_initial_key_code(path)
                && self.kbd.set_key_sig(code)
            {
                crate::log::log(format!(
                    "song: applied MIDI key signature root (key {})",
                    key_name(code)
                ));
            }
            self.sync_live_key_snapshot();
            return;
        }
        let Some(init) = crate::song::fpm_initial_keyboard(path) else {
            return;
        };
        if let Some(km) = init.keymap {
            let map = (*km).clone();
            crate::log::log(format!(
                "song: applied embedded keymap ({} notes)",
                map.notes.len()
            ));
            self.keymap = map.clone();
            self.kbd.set_keymap(map);
        }
        if !init.groups.is_empty() {
            let n = init.groups.len();
            self.kbd.set_groups(&init.groups);
            crate::log::log(format!("song: loaded {n} embedded setting groups"));
        }
        if let Some(cfg) = init.config {
            let key_code = key_code_from_semitone(cfg.key_sig as i32);
            self.kbd.set_key_sig(key_code);
            self.kbd.set_octave(0, cfg.octave[0] as i32);
            self.kbd.set_octave(1, cfg.octave[1] as i32);
            self.kbd.set_velocity(0, cfg.velocity[0] as i32);
            self.kbd.set_velocity(1, cfg.velocity[1] as i32);
            crate::log::log(format!(
                "song: applied embedded keyboard settings (key {} · octaves L/R {}/{} · velocities {}/{})",
                key_name(key_code),
                cfg.octave[0],
                cfg.octave[1],
                cfg.velocity[0],
                cfg.velocity[1]
            ));
        }
        self.sync_live_key_snapshot();
    }

    /// Apply FPM setting-group changes (Config / embedded KeyMap snapshots)
    /// published by the playback thread at group-switch points to the live
    /// keyboard state. Manual edits remain active until the next group switch.
    pub(super) fn apply_pending_song_group(&mut self) {
        let rev = crate::song::group_state_revision();
        if rev == self.song_group_rev {
            return;
        }
        self.song_group_rev = rev;
        if let Some(km) = crate::song::display_keymap() {
            let map = (*km).clone();
            self.keymap = map.clone();
            self.kbd.set_keymap(map);
        }
        if let Some(cfg) = crate::song::display_config() {
            let gi = cfg.group_index as usize;
            if gi < self.kbd.group_count() {
                let _ = self.kbd.set_group(gi);
            }
            let key_code = key_code_from_semitone(cfg.key_sig as i32);
            self.kbd.set_key_sig(key_code);
            self.kbd.set_octave(0, cfg.octave[0] as i32);
            self.kbd.set_octave(1, cfg.octave[1] as i32);
            self.kbd.set_velocity(0, cfg.velocity[0] as i32);
            self.kbd.set_velocity(1, cfg.velocity[1] as i32);
        }
    }

    /// Replay an already-opened song from the start without resetting the
    /// live keyboard layout/settings (replay is not an "open").
    pub(super) fn song_play(&mut self, path: &Path) {
        if let Err(e) = crate::song::replay_playback(path, self.shared.clone()) {
            crate::log::log(format!("song: play failed: {e}"));
        }
    }

    /// Open a song file for playback and apply its embedded keymap/settings.
    pub(super) fn song_open_play(&mut self, path: &Path) {
        self.apply_song_initial_keyboard(path);
        if let Err(e) = crate::song::start_playback(path, self.shared.clone()) {
            crate::log::log(format!("song: play failed: {e}"));
        }
    }

    /// Open a song path from File → Open or a dropped file. Remembers the
    /// dialog directory and follows the Auto-play setting.
    pub(super) fn song_open_path(&mut self, path: &Path) {
        if crate::song::is_recording() {
            crate::log::log(format!(
                "song: ignored open while recording: {}",
                path.display()
            ));
            return;
        }
        remember_song_dir(path);
        if self.auto_play_on_open {
            self.song_open_play(path);
        } else {
            self.apply_song_initial_keyboard(path);
            if let Err(e) = crate::song::load_playback(path, self.shared.clone()) {
                crate::log::log(format!("song: load failed: {e}"));
            }
        }
    }

    pub(super) fn song_pick_and_play(&mut self) {
        let mut dlg = rfd::FileDialog::new()
            .add_filter("Songs", &["fpm", "mid", "midi"])
            .add_filter("FreePiano Song", &["fpm"])
            .add_filter("MIDI Song", &["mid", "midi"]);
        dlg = dlg.set_directory(song_dialog_dir());
        if let Some(path) = dlg.pick_file() {
            self.song_open_path(&path);
        }
    }

    pub(super) fn song_stop_recording_and_save(&mut self) {
        let events = crate::song::stop_recording();
        let count = events.len();
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let default_name = format!("kwpiano-{secs}.fpm");
        let mut dlg = rfd::FileDialog::new()
            .add_filter("FreePiano Song", &["fpm"])
            .set_file_name(&default_name);
        dlg = dlg.set_directory(song_dialog_dir());
        let Some(mut path) = dlg.save_file() else {
            crate::log::log(format!(
                "song: recording discarded ({count} events, save cancelled)"
            ));
            return;
        };
        remember_song_dir(&path);
        if path.extension().is_none() {
            path.set_extension("fpm");
        }
        let title = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Recording")
            .to_string();
        match crate::song::save_recording(&path, &title, &events) {
            Ok(()) => crate::log::log(format!(
                "song: saved recording ({} events) to {}",
                events.len() + 3,
                path.display()
            )),
            Err(e) => crate::log::log(format!("song: save failed: {e}")),
        }
    }

    pub(super) fn song_save_meta_as(&mut self) {
        let Some((old_path, _, _)) = crate::song::last_song() else {
            crate::log::log("song: save as failed: no song loaded");
            return;
        };
        let is_midi = old_path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("mid") || e.eq_ignore_ascii_case("midi"));
        let (filter_name, ext) = if is_midi {
            ("MIDI Song", "mid")
        } else {
            ("FreePiano Song", "fpm")
        };
        let mut dlg = rfd::FileDialog::new()
            .add_filter(filter_name, &[ext])
            .set_file_name(
                old_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(if is_midi { "song.mid" } else { "song.fpm" }),
            );
        if let Some(parent) = old_path.parent() {
            dlg = dlg.set_directory(parent);
        }
        let Some(mut path) = dlg.save_file() else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension(ext);
        }
        if let Err(e) = crate::song::save_song_meta_as(&path) {
            crate::log::log(format!("song: save as failed: {e}"));
        }
    }

    /// Right-click "File" submenu: recording, playback, add/play `.fpm` files.
    pub(super) fn song_file_menu(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let recording = crate::song::is_recording();
        let playing = crate::song::is_playing();
        let last = crate::song::last_song();
        let pal = self.pal;

        ui.menu_button(lang.pick("文件", "File"), |ui| {
            if let Some((path, title, duration_ms)) = last.clone() {
                let short: String = if title.chars().count() > 26 {
                    let mut s: String = title.chars().take(25).collect();
                    s.push('…');
                    s
                } else {
                    title.clone()
                };
                let replay = format!("{} · {}", lang.pick("播放上次", "Replay last"), short);
                if ui
                    .add_enabled(!recording, egui::Button::new(replay))
                    .on_hover_text(path.display().to_string())
                    .clicked()
                {
                    self.song_play(&path);
                    egui::Popup::close_all(ui.ctx());
                    return;
                }
                let _ = duration_ms;
            }

            if ui
                .add_enabled(
                    !recording,
                    egui::Button::new(lang.pick("打开文件…", "Open file…")),
                )
                .on_hover_text(lang.pick(
                    "选择 .fpm 或 MIDI 文件（按「文件设置」决定是否自动播放）",
                    "Choose a .fpm or MIDI file (auto-play follows File Settings)",
                ))
                .clicked()
            {
                self.song_pick_and_play();
                egui::Popup::close_all(ui.ctx());
                return;
            }

            let has_fpm = crate::song::fpm_meta_state().is_some();
            if ui
                .add_enabled(
                    !recording && has_fpm,
                    egui::Button::new(lang.pick("保存", "Save")),
                )
                .on_hover_text(lang.pick(
                    "将 FPM 文件信息保存到当前 .fpm 文件",
                    "Save the FPM metadata back to the current .fpm file",
                ))
                .clicked()
            {
                if let Err(e) = crate::song::save_song_meta() {
                    crate::log::log(format!("song: save fpm metadata failed: {e}"));
                }
                egui::Popup::close_all(ui.ctx());
                return;
            }
            if ui
                .add_enabled(
                    !recording && has_fpm,
                    egui::Button::new(lang.pick("另存为…", "Save As…")),
                )
                .on_hover_text(lang.pick(
                    "将当前 .fpm 另存为新文件",
                    "Save the current .fpm as a new file",
                ))
                .clicked()
            {
                self.song_save_meta_as();
                egui::Popup::close_all(ui.ctx());
                return;
            }

            let has_song = last.is_some() || crate::song::is_playing() || crate::song::is_paused();
            if ui
                .add_enabled(
                    !recording && has_song,
                    egui::Button::new(lang.pick("导出…", "Export…")),
                )
                .on_hover_text(lang.pick(
                    "将当前歌曲导出为 MP3 / WAV / MP4 / MIDI",
                    "Export the current song as MP3 / WAV / MP4 / MIDI",
                ))
                .clicked()
            {
                self.open_export_dialog();
                egui::Popup::close_all(ui.ctx());
                return;
            }
            if ui
                .add_enabled(
                    !recording && has_song,
                    egui::Button::new(lang.pick("关闭文件", "Close file")),
                )
                .on_hover_text(lang.pick(
                    "停止播放并关闭当前录音文件",
                    "Stop playback and unload the current recording",
                ))
                .clicked()
            {
                crate::song::close_song(&self.shared);
                egui::Popup::close_all(ui.ctx());
                return;
            }

            ui.separator();
            if playing && ui.button(lang.pick("停止播放", "Stop playback")).clicked() {
                crate::song::stop_playback(&self.shared);
                egui::Popup::close_all(ui.ctx());
                return;
            }
            let rec_label = if recording {
                lang.pick("停止录音并保存…", "Stop recording & save…")
            } else {
                lang.pick("开始录音", "Start recording")
            };
            if ui.button(rec_label).clicked() {
                if recording {
                    self.song_stop_recording_and_save();
                } else {
                    if crate::song::is_playing() {
                        crate::song::stop_playback(&self.shared);
                    }
                    crate::song::start_recording();
                    crate::log::log("song: recording started");
                }
                egui::Popup::close_all(ui.ctx());
            }

            if recording {
                let (_, ms, count) = crate::song::recording_stats();
                ui.label(
                    egui::RichText::new(format!("● REC {:.1}s · {} events", ms / 1000.0, count))
                        .size(10.5 * self.dialog_scale())
                        .color(pal.accent),
                );
            }
        });
    }
}

impl kwp {
    pub(super) fn song_meta_window(&mut self, ctx: &egui::Context) {
        if self.song_meta_editor.is_none() {
            return;
        }
        let rev = crate::song::meta_revision();
        if self.song_meta_rev != rev {
            if let Some((_, meta)) = crate::song::fpm_meta_state()
                && let Some(ed) = self.song_meta_editor.as_mut()
            {
                if !meta.title.trim().is_empty() {
                    ed.title = meta.title.clone();
                }
                ed.author = meta.author.clone();
                ed.instrument = meta.instrument.clone();
                ed.comment = meta.comment.clone();
            }
            self.song_meta_rev = rev;
        }
        const META_W: f32 = 420.0;
        const META_H: f32 = 288.0;
        let lang = self.lang;
        let s = self.dialog_scale();
        let meta_w = META_W * s;
        let meta_h = META_H * s;
        let viewport_id = egui::ViewportId::from_hash_of("kwpiano-song-meta");
        let mut builder = egui::ViewportBuilder::default()
            .with_title(lang.pick("FPM 文件信息", "FPM file info"))
            .with_icon(app_icon())
            .with_transparent(false)
            .with_inner_size([meta_w, meta_h])
            .with_min_inner_size([360.0 * s, 280.0 * s]);
        if self.center_song_meta {
            self.center_song_meta = false;
            if let Some(pos) = centered_viewport_pos(ctx, meta_w, meta_h) {
                builder = builder.with_position(pos);
            }
        }
        ctx.show_viewport_deferred(viewport_id, builder, |ui, _class| {
            crate::ui::app_ptr::with_app(|app| app.song_meta_window_ui(ui));
        });
    }

    /// Body of the FPM file info window (deferred viewport: own pass).
    fn song_meta_window_ui(&mut self, ui: &mut egui::Ui) {
        crate::probe::window_tick("song-meta");
        let s = self.dialog_scale();
        let lang = self.lang;
        let mut ed = match self.song_meta_editor.clone() {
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
                    ui.spacing_mut().item_spacing.y = 8.0;
                    let row = |ui: &mut egui::Ui, label: &str, value: &mut String| {
                        ui.label(egui::RichText::new(label).strong());
                        ui.add(egui::TextEdit::singleline(value).desired_width(f32::INFINITY));
                    };
                    row(ui, lang.pick("标题", "Title"), &mut ed.title);
                    row(ui, lang.pick("作者", "Author"), &mut ed.author);
                    row(ui, lang.pick("乐器", "Instrument"), &mut ed.instrument);
                    row(ui, lang.pick("备注", "Comment"), &mut ed.comment);
                    ui.add_space(6.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(lang.pick("确定", "OK")).clicked() {
                            accept = true;
                        }
                        if ui.button(lang.pick("取消", "Cancel")).clicked() {
                            cancel = true;
                        }
                    });
                });
        }
        if accept {
            let meta = crate::song::SongMeta {
                title: ed.title.trim().to_string(),
                author: ed.author.trim().to_string(),
                comment: ed.comment.trim().to_string(),
                instrument: ed.instrument.trim().to_string(),
            };
            match crate::song::update_song_meta(meta) {
                Ok(()) => crate::log::log("song: fpm metadata updated in memory"),
                Err(e) => crate::log::log(format!("song: fpm metadata edit failed: {e}")),
            }
            self.song_meta_editor = None;
        } else if cancel || close_requested {
            self.song_meta_editor = None;
        } else {
            self.song_meta_editor = Some(ed);
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
    }
}
