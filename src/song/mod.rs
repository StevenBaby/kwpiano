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
pub use offline::{
    begin_offline_playback, finish_offline_playback, input_locked, set_offline_position,
};
pub use playback::{
    close_song, fpm_meta_state, is_paused, last_song, load_playback, loop_enabled, meta_revision,
    playback_speed, save_song_meta, save_song_meta_as, seek_playback, set_loop_enabled,
    set_playback_speed, song_progress, start_playback, stop_playback, toggle_pause,
    update_song_meta,
};
pub(crate) use recording::record_message;
pub use recording::{is_playing, is_recording, recording_stats, start_recording, stop_recording};
pub use state::{display_config, display_keymap, song_key_held};

/// Deterministic visual snapshot of the offline export timeline, if active.
pub fn offline_snapshot() -> Option<crate::synth::StatusSnapshot> {
    offline::snapshot()
}
