//! Audio-thread host adapter for the Nocturne piano engine.
//!
//! Wraps the vendored Nocturne [`Engine`](super::engine::Engine): translates
//! kwpiano synth messages into timed engine events, renders stereo blocks,
//! and publishes keyboard/pedal/voice state back to the shared UI status.

use crate::engine::nocturne::params::PianoModel;
use crate::engine::nocturne::{Engine, EngineConfig, Event, Quality, TimedEvent};
use crate::synth::*;
use std::sync::atomic::Ordering;

const MAX_BLOCK: usize = CHUNK_FRAMES;
const MAX_EVENTS: usize = 256;
const UN_SR_MIN: u32 = 8_000;

pub struct NocturneHost {
    engine: Engine,
    pending: [TimedEvent; MAX_EVENTS],
    n_pending: usize,
    held: [bool; 128],
    active_notes: [bool; 128],
    sustain_level: f32,
}

impl NocturneHost {
    pub fn new(sample_rate: u32, model: PianoModel) -> Self {
        let sr = sample_rate.max(UN_SR_MIN);
        let cfg = EngineConfig {
            sample_rate: sr as f64,
            max_block: MAX_BLOCK,
            polyphony: crate::synth::MAX_VOICES,
            model,
            threads: 1,
            worker_init: None,
            quality: Quality::Full,
            channels: 2,
        };
        let engine = Engine::new(cfg);
        Self {
            engine,
            pending: [TimedEvent {
                frame: 0,
                event: Event::AllNotesOff,
            }; MAX_EVENTS],
            n_pending: 0,
            held: [false; 128],
            active_notes: [false; 128],
            sustain_level: 0.0,
        }
    }

    fn push(&mut self, event: Event) {
        if self.n_pending < MAX_EVENTS {
            self.pending[self.n_pending] = TimedEvent { frame: 0, event };
            self.n_pending += 1;
        }
    }

    pub fn reset(&mut self) {
        self.held = [false; 128];
        self.active_notes = [false; 128];
        self.sustain_level = 0.0;
        self.n_pending = 0;
        // Release the old engine state and lift every pedal on next render.
        self.push(Event::Control { cc: 64, value: 0 });
        self.push(Event::Control { cc: 66, value: 0 });
        self.push(Event::Control { cc: 67, value: 0 });
        self.push(Event::AllNotesOff);
    }

    fn set_sustain_level(&mut self, level: f32) {
        let level = level.clamp(0.0, 1.0);
        self.sustain_level = level;
        let v = (level * 127.0).round() as u8;
        self.push(Event::Control { cc: 64, value: v });
        if level < 0.5 {
            for n in 0..128 {
                if !self.held[n] {
                    self.active_notes[n] = false;
                }
            }
        }
    }

    fn note_off(&mut self, note: u8) {
        let n = (note as usize) & 127;
        self.held[n] = false;
        if self.sustain_level < 0.5 {
            self.active_notes[n] = false;
        }
        self.push(Event::NoteOff {
            note: note & 127,
            velocity: 0,
        });
    }

    pub fn handle_msg(&mut self, msg: SynthMsg, shared: &SynthShared) {
        match msg {
            SynthMsg::NoteOn { note, vel } => {
                if vel == 0 {
                    self.note_off(note);
                } else {
                    let n = (note as usize) & 127;
                    self.held[n] = true;
                    self.active_notes[n] = true;
                    self.push(Event::NoteOn {
                        note: note & 127,
                        velocity: vel.min(127),
                    });
                    let st = &shared.status;
                    st.note_vel[n].store(vel.min(127), Ordering::Relaxed);
                }
                let st = &shared.status;
                st.last_note.store(note as u32, Ordering::Relaxed);
                st.last_vel.store(vel as u32, Ordering::Relaxed);
                st.last_note_seq.fetch_add(1, Ordering::Release);
            }
            SynthMsg::NoteOff { note } => self.note_off(note),
            SynthMsg::Sustain(on) => self.set_sustain_level(if on { 1.0 } else { 0.0 }),
            SynthMsg::SustainLevel(level) => self.set_sustain_level(level),
            SynthMsg::ControlChange { cc, val } => {
                if cc == 64 {
                    self.set_sustain_level(val as f32 / 127.0);
                } else {
                    self.push(Event::Control { cc, value: val });
                }
            }
            // The engine has no pitch-bend event; ignore it here.
            SynthMsg::PitchBend(_) => {}
            SynthMsg::AllNotesOff => {
                for n in 0..128 {
                    self.held[n] = false;
                    if self.sustain_level < 0.5 {
                        self.active_notes[n] = false;
                    }
                }
                self.push(Event::AllNotesOff);
            }
            SynthMsg::AllSoundOff => {
                self.held = [false; 128];
                self.active_notes = [false; 128];
                self.push(Event::Control { cc: 64, value: 0 });
                self.push(Event::Control { cc: 66, value: 0 });
                self.push(Event::Control { cc: 67, value: 0 });
                self.push(Event::AllNotesOff);
            }
            SynthMsg::ProgramChange(_)
            | SynthMsg::ChannelAftertouch(_)
            | SynthMsg::PolyAftertouch { .. }
            | SynthMsg::SetPreset(_) => {}
        }
    }

    pub fn render(&mut self, out: &mut [f32], shared: &SynthShared) {
        let frames_total = out.len() / 2;
        if frames_total == 0 {
            return;
        }
        let n_pending = self.n_pending;
        let pending = &self.pending[..n_pending];
        self.n_pending = 0;
        let mut pos = 0usize;
        while pos < frames_total {
            let frames = (frames_total - pos).min(MAX_BLOCK);
            let mut left = [0.0f32; MAX_BLOCK];
            let mut right = [0.0f32; MAX_BLOCK];
            let events: &[TimedEvent] = if pos == 0 { pending } else { &[] };
            self.engine
                .process_stereo(events, &mut left[..frames], &mut right[..frames]);
            for i in 0..frames {
                out[(pos + i) * 2] = left[i];
                out[(pos + i) * 2 + 1] = right[i];
            }
            pos += frames;
        }

        // Publish keyboard/pedal state for the UI's on-screen keyboard.
        let st = &shared.status;
        let mut masks = [0u32; 4];
        let mut held = [0u32; 4];
        for n in 0..128 {
            if self.active_notes[n] {
                masks[n >> 5] |= 1 << (n & 31);
            }
            if self.held[n] {
                held[n >> 5] |= 1 << (n & 31);
            }
        }
        for (i, m) in masks.iter().enumerate() {
            st.note_mask[i].store(*m, Ordering::Relaxed);
        }
        for (i, m) in held.iter().enumerate() {
            st.held_mask[i].store(*m, Ordering::Relaxed);
        }
        st.sustain
            .store((self.sustain_level >= 0.5) as u32, Ordering::Relaxed);
        st.bend.store(0.0f32.to_bits(), Ordering::Relaxed);
        // Exclude sympathetic "listening" strings from the UI voice count:
        // with the pedal down the engine keeps one listener per key (up to 88)
        // even when no key is sounding.
        st.voices
            .store(self.engine.sounding_voices() as u32, Ordering::Relaxed);
        st.voice_cap
            .store(self.engine.voice_capacity() as u32, Ordering::Relaxed);
    }
}
