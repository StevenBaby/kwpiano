//! Format-neutral song types and extension-based dispatch to backends.

use super::{freepiano, midi};
use crate::keymap::KeyMap;
use crate::synth::SynthMsg;
use std::path::Path;
use std::sync::Arc;

/// Format-neutral recorded MIDI event (milliseconds from recording start).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecordedMidi {
    pub time_ms: f64,
    pub status: u8,
    pub data1: u8,
    pub data2: u8,
}

/// Display-only keyboard configuration carried by a song's setting groups.
/// Synchronises the computer-keyboard footer with the playing `.fpm`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SongDisplayConfig {
    /// Key signature semitone offset (-4..7, same as FreePiano int8).
    pub key_sig: i8,
    /// Per-hand octave shift (input channels 0 / 1).
    pub octave: [i8; 2],
    /// Per-hand velocity (input channels 0 / 1).
    pub velocity: [u8; 2],
    /// Active setting-group index (0-based) and total group count.
    pub group_index: u8,
    pub group_count: u8,
}

/// What one compiled song timeline entry does.
#[derive(Clone, Debug)]
pub enum PlayAction {
    /// Send an event to the active sound source with its display channel
    /// (-2 all merged, -1 MIDI, 0 left hand, 1 right hand).
    Midi { msg: SynthMsg, channel: i8 },
    /// Light / unlight a key on the on-screen computer keyboard.
    Key { vk: u16, down: bool },
    /// Apply the song's current keyboard display configuration.
    Config(SongDisplayConfig),
    /// Apply the song's embedded keyboard mapping (`.fpm` keymap).
    KeyMap(Arc<KeyMap>),
    /// FPM key event re-mapped through the live computer-keyboard keymap and
    /// setting group at playback time. `note`/`vel`/`channel` are the original
    /// FPM rendering, used as a fallback when no live snapshot exists (offline
    /// export/video timeline) or for seek reconstruction.
    FpmKey {
        vk: u16,
        down: bool,
        note: u8,
        vel: u8,
        channel: i8,
    },
}

/// One event on a compiled, format-independent playback timeline.
#[derive(Clone, Debug)]
pub struct PlayEvent {
    pub time_ms: f64,
    pub action: PlayAction,
}

/// Supported song file formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SongFormat {
    FreePiano,
    Midi,
}

impl SongFormat {
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?;
        if ext.eq_ignore_ascii_case("fpm") {
            Some(Self::FreePiano)
        } else if ext.eq_ignore_ascii_case("mid") || ext.eq_ignore_ascii_case("midi") {
            Some(Self::Midi)
        } else {
            None
        }
    }
}

/// Extra metadata parsed from a Standard MIDI File.
#[derive(Clone, Debug, Default)]
pub struct MidiInfo {
    /// First time-signature meta event: (numerator, denominator).
    pub time_sig: Option<(u8, u32)>,
    /// Initial tempo in BPM.
    pub tempo_bpm: Option<f64>,
    /// Key signature meta event (e.g. "G major" / "E minor"), if present.
    pub key_sig: Option<String>,
    /// Raw MIDI key-signature fifths (-7..=7) and major/minor flag.
    pub key_fifths: Option<i8>,
    pub key_minor: bool,
    /// Number of MTrk chunks.
    pub tracks: usize,
    /// PPQN division (None for SMPTE division).
    pub ppqn: Option<u16>,
}

/// File metadata stored in a FreePiano `.fpm` header.
#[derive(Clone, Debug, Default)]
pub struct SongMeta {
    pub title: String,
    pub author: String,
    pub comment: String,
    pub instrument: String,
}

/// A song file decoded and compiled by one of the format backends.
pub struct CompiledSong {
    #[allow(dead_code)]
    pub format: SongFormat,
    pub title: String,
    pub meta: SongMeta,
    pub duration_ms: f64,
    pub events: Vec<PlayEvent>,
    /// MIDI-only metadata (time signature, tempo, key signature, tracks, PPQN).
    pub midi_info: Option<MidiInfo>,
}

/// Decode a song file by extension; `freepiano` is one of the format backends.
pub fn compile_song(path: &Path) -> Result<CompiledSong, String> {
    match SongFormat::from_path(path) {
        Some(SongFormat::FreePiano) => {
            let file = freepiano::load_fpm(path)?;
            let events = freepiano::compile_playback(&file);
            let duration_ms = events.iter().map(|e| e.time_ms).fold(0.0, f64::max);
            let title = if file.title.trim().is_empty() {
                path.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("FreePiano song")
                    .to_string()
            } else {
                file.title.clone()
            };
            let meta = SongMeta {
                title: file.title.clone(),
                author: file.author.clone(),
                comment: file.comment.clone(),
                instrument: file.instrument.clone(),
            };
            Ok(CompiledSong {
                format: SongFormat::FreePiano,
                title,
                meta,
                duration_ms,
                events,
                midi_info: None,
            })
        }
        Some(SongFormat::Midi) => midi::compile_midi(path),
        None => Err(format!(
            "{}: unsupported song format (expected .fpm, .mid or .midi)",
            path.display()
        )),
    }
}

/// Save a new recording, choosing the encoder from the file extension.
pub fn save_recording(path: &Path, title: &str, events: &[RecordedMidi]) -> Result<(), String> {
    match path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("fpm") => freepiano::write_recording(path, title, events),
        _ => Err(format!(
            "{}: unsupported recording format (expected .fpm)",
            path.display()
        )),
    }
}
