//! Deterministic offline song playback used for fast video export.
//!
//! Instead of running the real-time playback thread, the exporter advances a
//! virtual timeline frame by frame. The UI reads the virtual position and a
//! synthesized [`StatusSnapshot`] from here so piano highlights, active notes,
//! chords, last-note and transport progress all match the rendered audio at
//! the exact frame time.

use super::format::{CompiledSong, PlayAction, PlayEvent};
use super::state::{
    clear_song_display, clear_song_keymap, clear_song_keys, set_song_display, set_song_key,
    set_song_keymap,
};
use crate::synth::{StatusSnapshot, SynthMsg};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

struct OfflineState {
    events: Vec<PlayEvent>,
    idx: usize,
    duration_ms: f64,
    position_ms: f64,
    speed: f32,
    sustain: bool,
    held: [u16; 128],
    sustained: [bool; 128],
    vels: [u8; 128],
    bend: f32,
    last_note: u8,
    last_vel: u8,
    last_seq: u32,
    snap: StatusSnapshot,
    live_keys: Option<crate::keys::LiveKeySnapshot>,
    is_midi_song: bool,
}

impl OfflineState {
    fn new(
        events: Vec<PlayEvent>,
        duration_ms: f64,
        speed: f32,
        live_keys: Option<crate::keys::LiveKeySnapshot>,
        is_midi_song: bool,
    ) -> Self {
        Self {
            events,
            idx: 0,
            duration_ms,
            position_ms: 0.0,
            speed: speed.clamp(0.25, 4.0),
            sustain: false,
            held: [0; 128],
            sustained: [false; 128],
            vels: [0; 128],
            bend: 0.0,
            last_note: 0,
            last_vel: 0,
            last_seq: 0,
            snap: StatusSnapshot::default(),
            live_keys,
            is_midi_song,
        }
    }

    fn clear_notes(&mut self) {
        self.held = [0; 128];
        self.sustained = [false; 128];
        crate::synth::channel_notes::all_notes_off();
    }

    fn set_sustain(&mut self, on: bool) {
        self.sustain = on;
        crate::synth::channel_notes::set_sustain(on);
        if !on {
            self.sustained = [false; 128];
        }
    }

    fn note_on(&mut self, note: u8, vel: u8, channel: i8) {
        let n = note as usize & 127;
        let v = vel.clamp(1, 127);
        self.held[n] = self.held[n].saturating_add(1);
        self.sustained[n] = false;
        self.vels[n] = v;
        self.last_seq = self.last_seq.wrapping_add(1);
        self.last_note = n as u8;
        self.last_vel = v;
        crate::synth::channel_notes::note_on(channel, n as u8);
    }

    fn note_off(&mut self, note: u8, channel: i8) {
        let n = note as usize & 127;
        if self.held[n] > 0 {
            self.held[n] -= 1;
        }
        if self.held[n] == 0 && self.sustain {
            self.sustained[n] = true;
        }
        crate::synth::channel_notes::note_off(channel, n as u8);
    }

    fn rebuild_snapshot(&mut self) {
        let mut masks = [0u32; 4];
        let mut held_masks = [0u32; 4];
        let mut active = 0u32;
        let mut held_any = false;
        let mut max_vel = 0u8;
        for n in 0..128usize {
            let is_held = self.held[n] > 0;
            let is_on = is_held || self.sustained[n];
            if is_held {
                held_masks[n >> 5] |= 1u32 << (n & 31);
                held_any = true;
                max_vel = max_vel.max(self.vels[n]);
            }
            if is_on {
                masks[n >> 5] |= 1u32 << (n & 31);
                active += 1;
            }
        }
        let peak = if held_any {
            0.55 + (max_vel as f32 / 127.0) * 0.25
        } else if active > 0 {
            0.30
        } else {
            0.0
        };
        self.snap = StatusSnapshot {
            masks,
            held_masks,
            vels: self.vels,
            voices: active,
            voice_cap: 96,
            sustain: self.sustain,
            bend: self.bend,
            peak_l: peak,
            peak_r: peak,
            last_seq: self.last_seq,
            last_note: self.last_note,
            last_vel: self.last_vel,
        };
    }

    fn apply_event(&mut self, action: &PlayAction, time_ms: f64) {
        match action {
            PlayAction::Midi { msg, channel } => {
                let msg = if self.is_midi_song {
                    let delta = crate::song::midi_output_transpose(self.live_keys.as_ref());
                    match crate::song::transpose_midi_export_msg(*msg, delta) {
                        Some(m) => m,
                        None => return,
                    }
                } else {
                    *msg
                };
                match msg {
                    SynthMsg::NoteOn { note, vel } => {
                        if vel > 0 {
                            self.note_on(note, vel, *channel);
                        } else {
                            self.note_off(note, *channel);
                        }
                    }
                    SynthMsg::NoteOff { note } => self.note_off(note, *channel),
                    SynthMsg::Sustain(on) => self.set_sustain(on),
                    SynthMsg::SustainLevel(level) => self.set_sustain(level >= 0.5),
                    SynthMsg::ControlChange { cc: 64, val } => self.set_sustain(val >= 64),
                    SynthMsg::PitchBend(semis) => self.bend = semis,
                    SynthMsg::AllNotesOff | SynthMsg::AllSoundOff => self.clear_notes(),
                    _ => {}
                }
            }
            PlayAction::FpmKey {
                vk,
                down,
                note,
                vel,
                channel,
            } => {
                if let Some(snap) = self.live_keys.as_ref() {
                    if let Some((n, v, ch)) = crate::song::live_fpm_note(snap, *vk) {
                        if *down {
                            self.note_on(n, v, ch);
                        } else {
                            self.note_off(n, ch);
                        }
                    }
                } else if *down {
                    self.note_on(*note, (*vel).max(1), *channel);
                } else {
                    self.note_off(*note, *channel);
                }
            }
            PlayAction::Key { vk, down } => set_song_key(*vk, *down),
            PlayAction::Config(cfg) => {
                set_song_display(*cfg);
                if time_ms > 0.0
                    && let Some(snap) = self.live_keys.as_mut()
                {
                    crate::song::apply_fpm_group_config_to_snapshot(snap, cfg);
                }
            }
            PlayAction::KeyMap(km) => {
                set_song_keymap(km.clone());
                if time_ms > 0.0
                    && let Some(snap) = self.live_keys.as_mut()
                {
                    crate::song::apply_fpm_group_keymap_to_snapshot(snap, km);
                }
            }
        }
    }

    fn seek(&mut self, ms: f64) {
        let target = (ms * self.speed as f64).clamp(0.0, self.duration_ms);
        if target < self.position_ms {
            // Timeline is monotonic during export; a backwards seek resets.
            self.idx = 0;
            self.clear_notes();
            self.last_seq = 0;
            self.last_note = 0;
            self.last_vel = 0;
            self.bend = 0.0;
            self.set_sustain(false);
        }
        self.position_ms = target;
        while self.idx < self.events.len() && self.events[self.idx].time_ms <= target {
            let action = self.events[self.idx].action.clone();
            let time_ms = self.events[self.idx].time_ms;
            self.apply_event(&action, time_ms);
            self.idx += 1;
        }
        self.rebuild_snapshot();
    }
}

static INPUT_LOCKED: AtomicBool = AtomicBool::new(false);

/// True while video export is rendering; all live performance input is ignored.
pub fn input_locked() -> bool {
    INPUT_LOCKED.load(Ordering::Relaxed)
}

static OFFLINE: OnceLock<Mutex<Option<OfflineState>>> = OnceLock::new();

fn offline_lock() -> &'static Mutex<Option<OfflineState>> {
    OFFLINE.get_or_init(|| Mutex::new(None))
}

pub(super) fn position_ms() -> Option<f64> {
    let g = offline_lock().lock().ok()?;
    g.as_ref().map(|s| s.position_ms)
}

pub(super) fn snapshot() -> Option<StatusSnapshot> {
    let g = offline_lock().lock().ok()?;
    g.as_ref().map(|s| s.snap)
}

fn install_initial_display(compiled: &CompiledSong) {
    let initial_config = compiled.events.iter().find_map(|e| match &e.action {
        PlayAction::Config(cfg) => Some(*cfg),
        _ => None,
    });
    let initial_keymap = compiled.events.iter().find_map(|e| match &e.action {
        PlayAction::KeyMap(km) => Some(km.clone()),
        _ => None,
    });
    clear_song_keys();
    if let Some(cfg) = initial_config {
        set_song_display(cfg);
    } else {
        clear_song_display();
    }
    if let Some(km) = initial_keymap {
        set_song_keymap(km);
    } else {
        clear_song_keymap();
    }
}

/// Start deterministic offline playback for `path`. Stops any real playback
/// first, installs a virtual transport session and returns the song duration.
pub fn begin_offline_playback(
    path: &Path,
    shared: &std::sync::Arc<crate::synth::SynthShared>,
    playback_speed: f32,
    live_keys: Option<crate::keys::LiveKeySnapshot>,
) -> Result<f64, String> {
    INPUT_LOCKED.store(true, Ordering::SeqCst);
    if super::is_playing() {
        super::playback::stop_playback(shared);
    }
    let compiled = super::format::compile_song(path)?;
    if compiled.events.is_empty() {
        return Err(format!("{}: no playable events", path.display()));
    }
    let duration_ms = compiled.duration_ms.max(0.0);
    super::playback::install_offline_session(path, &compiled)?;
    install_initial_display(&compiled);
    crate::synth::channel_notes::all_notes_off();
    shared.send_playback(SynthMsg::SustainLevel(0.0));
    shared.send_playback(SynthMsg::AllNotesOff);
    let is_midi_song = compiled.format == crate::song::SongFormat::Midi;
    let state = OfflineState::new(
        compiled.events,
        duration_ms,
        playback_speed,
        live_keys,
        is_midi_song,
    );
    if let Ok(mut g) = offline_lock().lock() {
        *g = Some(state);
    }
    if let Ok(mut g) = offline_lock().lock()
        && let Some(s) = g.as_mut()
    {
        s.seek(0.0);
    }
    crate::log::log(format!(
        "offline: virtual playback started for {} ({:.1}s)",
        path.display(),
        duration_ms / 1000.0
    ));
    Ok(duration_ms)
}

/// Advance the virtual playback timeline to `ms`.
pub fn set_offline_position(ms: f64) {
    if let Ok(mut g) = offline_lock().lock()
        && let Some(s) = g.as_mut()
    {
        s.seek(ms);
    }
}

/// Finish virtual playback and return the transport to the finished state.
pub fn finish_offline_playback(shared: &std::sync::Arc<crate::synth::SynthShared>) {
    INPUT_LOCKED.store(false, Ordering::SeqCst);
    let duration = offline_lock()
        .lock()
        .ok()
        .and_then(|mut g| g.take().map(|s| s.duration_ms));
    clear_song_keys();
    clear_song_display();
    clear_song_keymap();
    crate::synth::channel_notes::all_notes_off();
    super::playback::finish_offline_session(shared, duration);
    crate::log::log("offline: virtual playback finished");
}
