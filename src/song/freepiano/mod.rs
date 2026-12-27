//! FreePiano `.fpm` song format backend.
//!
//! Files store a 14-byte magic header, version, four length-prefixed strings,
//! and a zlib-compressed array of 16-byte event records (`f64` time in
//! milliseconds + four bytes). Performance input is stored as keyboard key
//! events plus a recorded keymap; `compile_playback` translates those back to
//! MIDI notes/controllers and on-screen computer-keyboard highlights using the
//! same setting-group rules as FreePiano. Raw MIDI messages are also handled.

mod event;
mod keycodes;
mod playback;
mod recording;
#[cfg(test)]
mod tests;

pub use event::{load_fpm, save_fpm};
pub use playback::compile_playback;
pub(crate) use recording::write_recording;
