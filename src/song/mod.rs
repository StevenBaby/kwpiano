//! Song recording / playback module.
//!
//! `song` owns transport state, recording capture, and playback timing. Each
//! concrete file format lives in its own submodule: FreePiano `.fpm`
//! ([`freepiano`]) and Standard MIDI Files ([`midi`]). Formats are
//! dispatched through [`SongFormat`] / [`compile_song`] and [`save_recording`].

pub mod freepiano;
pub mod midi;

mod format;
mod playback;
mod recording;
mod state;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub use format::compile_song;
pub use format::{
    CompiledSong, PlayAction, PlayEvent, RecordedMidi, SongDisplayConfig, SongFormat,
    save_recording,
};
pub use playback::{
    close_song, is_paused, last_song, loop_enabled, seek_playback, set_loop_enabled, song_progress,
    start_playback, stop_playback, toggle_pause,
};
pub(crate) use recording::record_message;
pub use recording::{is_playing, is_recording, recording_stats, start_recording, stop_recording};
pub use state::{display_config, display_keymap, song_key_held};
