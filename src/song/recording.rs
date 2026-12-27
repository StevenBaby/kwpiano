//! MIDI recording capture from outgoing synthesizer messages.

use super::format::RecordedMidi;
use crate::synth::SynthMsg;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

#[derive(Default)]
struct RecorderState {
    active: bool,
    start: Option<Instant>,
    events: Vec<RecordedMidi>,
}

static RECORDER: OnceLock<Mutex<RecorderState>> = OnceLock::new();
static RECORDING: AtomicBool = AtomicBool::new(false);
pub(super) static PLAYING: AtomicBool = AtomicBool::new(false);

fn recorder_lock() -> &'static Mutex<RecorderState> {
    RECORDER.get_or_init(|| Mutex::new(RecorderState::default()))
}

pub fn is_recording() -> bool {
    RECORDING.load(Ordering::Relaxed)
}

pub fn is_playing() -> bool {
    PLAYING.load(Ordering::Relaxed)
}

/// Used by the offline virtual playback driver.
pub(super) fn set_playing(on: bool) {
    PLAYING.store(on, Ordering::SeqCst);
}

pub fn start_recording() {
    if let Ok(mut r) = recorder_lock().lock() {
        r.active = true;
        r.start = Some(Instant::now());
        r.events.clear();
    }
    RECORDING.store(true, Ordering::SeqCst);
}

/// Stop recording and return the captured format-neutral MIDI events.
pub fn stop_recording() -> Vec<RecordedMidi> {
    RECORDING.store(false, Ordering::SeqCst);
    if let Ok(mut r) = recorder_lock().lock() {
        r.active = false;
        r.start = None;
        std::mem::take(&mut r.events)
    } else {
        Vec::new()
    }
}

pub fn recording_stats() -> (bool, f64, usize) {
    let Ok(r) = recorder_lock().lock() else {
        return (false, 0.0, 0);
    };
    let elapsed = r
        .start
        .map(|s| s.elapsed().as_secs_f64() * 1000.0)
        .unwrap_or(0.0);
    (r.active, elapsed, r.events.len())
}

fn synth_msg_to_recorded(time_ms: f64, msg: SynthMsg) -> Option<RecordedMidi> {
    let ev = |status: u8, data1: u8, data2: u8| {
        Some(RecordedMidi {
            time_ms,
            status,
            data1,
            data2,
        })
    };
    match msg {
        SynthMsg::NoteOn { note, vel } => ev(0x90, note & 0x7f, vel.clamp(1, 127) & 0x7f),
        SynthMsg::NoteOff { note } => ev(0x80, note & 0x7f, 0),
        SynthMsg::Sustain(on) => ev(0xb0, 64, if on { 127 } else { 0 }),
        SynthMsg::SustainLevel(level) => {
            let v = (level.clamp(0.0, 1.0) * 127.0).round() as u8;
            ev(0xb0, 64, v)
        }
        SynthMsg::PitchBend(semis) => {
            let v = (8192.0 + (semis.clamp(-2.0, 2.0) / 2.0) * 8191.0)
                .round()
                .clamp(0.0, 16383.0) as u16;
            ev(0xe0, (v & 0x7f) as u8, (v >> 7) as u8)
        }
        SynthMsg::ControlChange { cc, val } => ev(0xb0, cc & 0x7f, val & 0x7f),
        SynthMsg::ProgramChange(p) => ev(0xc0, p & 0x7f, 0),
        SynthMsg::ChannelAftertouch(p) => ev(0xd0, p & 0x7f, 0),
        SynthMsg::PolyAftertouch { note, pressure } => ev(0xa0, note & 0x7f, pressure & 0x7f),
        SynthMsg::AllSoundOff => ev(0xb0, 120, 0),
        SynthMsg::AllNotesOff => ev(0xb0, 123, 0),
        SynthMsg::SetPreset(_) => None,
    }
}

/// Called from `SynthShared::send_raw`; records effective outgoing events
/// while a recording is active (playback is suppressed by `PLAYING`).
pub(crate) fn record_message(msg: &SynthMsg) {
    if !RECORDING.load(Ordering::Relaxed) || PLAYING.load(Ordering::Relaxed) {
        return;
    }
    let Ok(mut r) = recorder_lock().lock() else {
        return;
    };
    if !r.active {
        return;
    }
    let time_ms = r
        .start
        .map(|s| s.elapsed().as_secs_f64() * 1000.0)
        .unwrap_or(0.0);
    if let Some(ev) = synth_msg_to_recorded(time_ms, *msg) {
        r.events.push(ev);
    }
}
