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
    pub(super) fn song_play(&mut self, path: &Path) {
        if let Err(e) = crate::song::start_playback(path, self.shared.clone()) {
            crate::log::log(format!("song: play failed: {e}"));
        }
    }

    pub(super) fn song_pick_and_play(&mut self) {
        let mut dlg = rfd::FileDialog::new()
            .add_filter("Songs", &["fpm", "mid", "midi"])
            .add_filter("FreePiano Song", &["fpm"])
            .add_filter("MIDI Song", &["mid", "midi"]);
        dlg = dlg.set_directory(song_dialog_dir());
        if let Some(path) = dlg.pick_file() {
            remember_song_dir(&path);
            self.song_play(&path);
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
                    "选择 .fpm 或 MIDI 文件并播放",
                    "Choose a .fpm or MIDI file and play it",
                ))
                .clicked()
            {
                self.song_pick_and_play();
                egui::Popup::close_all(ui.ctx());
                return;
            }

            let has_song = last.is_some() || crate::song::is_playing() || crate::song::is_paused();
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
                        .size(10.5)
                        .color(pal.accent),
                );
            }
        });
    }
}
