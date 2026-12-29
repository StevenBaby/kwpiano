//! Song recording / playback module.
//!
//! `song` owns transport state, recording capture, and playback timing. Each
//! concrete file format lives in its own submodule: FreePiano `.fpm`
//! ([`freepiano`]) and Standard MIDI Files ([`midi`]). Formats are
//! dispatched through [`SongFormat`] / [`compile_song`] and [`save_recording`].

pub mod freepiano;
pub mod midi;

mod format;
mod offline;
mod playback;
mod recording;
mod state;
#[cfg(test)]
mod tests;

pub use format::compile_song;
pub use format::{
    CompiledSong, MidiInfo, PlayAction, PlayEvent, RecordedMidi, SongDisplayConfig, SongFormat,
    SongMeta, save_recording,
};
pub use midi::{
    midi_key_fifths_for_pc, midi_key_name, midi_key_root, midi_key_root_key_code, midi_key_root_pc,
    parse_midi_key_name,
};
pub use offline::{
    begin_offline_playback, finish_offline_playback, input_locked, set_offline_position,
};
pub(crate) use playback::{
    apply_fpm_group_config_to_snapshot, apply_fpm_group_keymap_to_snapshot, live_fpm_note,
    transpose_midi_export_msg,
};
pub use playback::{
    close_song, fpm_meta_state, is_paused, last_song, load_playback, loop_enabled, meta_revision,
    midi_info_state, midi_output_transpose, playback_speed, replay_playback, save_song_meta,
    save_song_meta_as, seek_playback, set_loop_enabled, set_playback_speed, set_ui_key_sig_code,
    song_progress, start_playback, stop_playback, toggle_pause, update_midi_info, update_song_meta,
};
pub(crate) use recording::record_message;
pub use recording::{is_playing, is_recording, recording_stats, start_recording, stop_recording};
pub use state::{display_config, display_keymap, group_state_revision, song_key_held};

/// Deterministic visual snapshot of the offline export timeline, if active.
pub fn offline_snapshot() -> Option<crate::synth::StatusSnapshot> {
    offline::snapshot()
}

/// Initial keyboard mapping and setting-group configuration embedded in an FPM
/// file. Used when opening the file to overwrite the live keyboard mapping and
/// settings (reopening resets any edits made during a previous playback).
pub struct FpmInitialKeyboard {
    pub keymap: Option<std::sync::Arc<crate::keymap::KeyMap>>,
    pub config: Option<SongDisplayConfig>,
    pub groups: Vec<crate::keys::PlayGroupState>,
}

/// Footer key code for a MIDI file's key-signature root (if present).
pub fn midi_initial_key_code(path: &std::path::Path) -> Option<i32> {
    let compiled = compile_song(path).ok()?;
    if compiled.format != SongFormat::Midi {
        return None;
    }
    let info = compiled.midi_info?;
    info.key_fifths
        .map(|sf| midi_key_root_key_code(sf, info.key_minor))
}

pub fn fpm_initial_keyboard(path: &std::path::Path) -> Option<FpmInitialKeyboard> {
    if SongFormat::from_path(path)? != SongFormat::FreePiano {
        return None;
    }
    let file = freepiano::load_fpm(path).ok()?;
    let events = freepiano::compile_playback(&file);
    let keymap = events.iter().find_map(|e| match &e.action {
        PlayAction::KeyMap(km) => Some(km.clone()),
        _ => None,
    });
    let config = events.iter().find_map(|e| match &e.action {
        PlayAction::Config(cfg) => Some(*cfg),
        _ => None,
    });
    let mut seen: Vec<Option<SongDisplayConfig>> = vec![None; crate::keys::MAX_GROUPS];
    let mut max_group = 0usize;
    for e in &events {
        if let PlayAction::Config(cfg) = &e.action {
            let gi = cfg.group_index as usize;
            if gi < seen.len() && seen[gi].is_none() {
                seen[gi] = Some(*cfg);
                max_group = max_group.max(gi);
            }
        }
    }
    let mut groups = Vec::new();
    if seen.iter().any(|s| s.is_some()) {
        for slot in seen.into_iter().take(max_group + 1) {
            let cfg = slot.unwrap_or(SongDisplayConfig {
                key_sig: 0,
                octave: [0, 0],
                velocity: [100, 100],
                group_index: groups.len() as u8,
                group_count: 1,
            });
            groups.push(crate::keys::PlayGroupState::from_hands(
                [cfg.octave[0] as i32, cfg.octave[1] as i32],
                [cfg.velocity[0] as i32, cfg.velocity[1] as i32],
                (cfg.key_sig as i32).rem_euclid(12),
            ));
        }
    }
    Some(FpmInitialKeyboard {
        keymap,
        config,
        groups,
    })
}
