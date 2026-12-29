//! FreePiano `.fpm` playback compilation: setting groups, keymaps, controllers
//! and conversion to the format-neutral playback timeline.

use super::event::*;
use super::keycodes::key_code_to_vk;
use crate::keymap::{FuncKind, KeyFunc, KeyMap};
use crate::song::{PlayAction, PlayEvent, SongDisplayConfig};
use crate::synth::SynthMsg;
use crate::synth::channel_notes::{LEFT_HAND_CHANNEL, MIDI_INPUT_CHANNEL, RIGHT_HAND_CHANNEL};
use std::collections::HashMap;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Playback compilation
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct Bind {
    a: u8,
    b: u8,
    c: u8,
    d: u8,
}

#[derive(Clone, Debug)]
struct Group {
    key_signature: i32,
    octave: [i32; 16],
    transpose: [i32; 16],
    velocity: [u8; 16],
    channel: [u8; 16],
    follow_key: [u8; 16],
    keydown: HashMap<u8, Vec<Bind>>,
    keyup: HashMap<u8, Vec<Bind>>,
    controller: Vec<i32>,
    program: [i32; 16],
    pressure: [i32; 16],
    pitch: [i32; 16],
    /// Embedded keymap snapshot data: VK → (raw note, input channel, raw MIDI).
    display_notes: HashMap<u16, (u8, u8, bool)>,
    /// Embedded keymap function bindings (e.g. sustain key).
    display_funcs: HashMap<u16, KeyFunc>,
}

impl Default for Group {
    fn default() -> Self {
        Self {
            key_signature: 0,
            octave: [0; 16],
            transpose: [0; 16],
            velocity: [127; 16],
            channel: [0; 16],
            follow_key: [1; 16],
            keydown: HashMap::new(),
            keyup: HashMap::new(),
            controller: vec![-1; 16 * 128],
            program: [-1; 16],
            pressure: [0; 16],
            pitch: [0; 16],
            display_notes: HashMap::new(),
            display_funcs: HashMap::new(),
        }
    }
}

impl Group {
    fn out_channel(&self, ch: u8) -> usize {
        if ch <= 15 {
            (self.channel[ch as usize] & 0x0f) as usize
        } else {
            (ch & 0x0f) as usize
        }
    }

    fn translate_note(&self, ch: u8, note: u8) -> u8 {
        let c = (ch & 0x0f) as usize;
        let mut v = note as i32 + self.octave[c] * 12 + self.transpose[c];
        if self.follow_key[c] != 0 {
            v += self.key_signature;
        }
        v.clamp(0, 127) as u8
    }

    fn translate_pressure(&self, ch: u8, pressure: u8) -> u8 {
        let c = (ch & 0x0f) as usize;
        ((pressure as i32 * self.velocity[c] as i32) / 127).clamp(0, 127) as u8
    }
}

fn display_channel(input_ch: u8) -> i8 {
    match input_ch {
        0 => LEFT_HAND_CHANNEL,
        1 => RIGHT_HAND_CHANNEL,
        _ => MIDI_INPUT_CHANNEL,
    }
}

#[derive(Clone, Copy, Debug)]
enum MidiOut {
    NoteOn { note: u8, vel: u8, channel: i8 },
    NoteOff { note: u8, channel: i8 },
    Cc { ch: u8, cc: u8, val: u8 },
    PitchBend(f32),
    Program { ch: u8, program: u8 },
    ChannelPressure(u8),
    PolyPressure { note: u8, pressure: u8 },
}

impl MidiOut {
    fn to_synth(self) -> SynthMsg {
        match self {
            MidiOut::NoteOn { note, vel, .. } => SynthMsg::NoteOn { note, vel },
            MidiOut::NoteOff { note, .. } => SynthMsg::NoteOff { note },
            MidiOut::Cc { cc, val, .. } => match cc {
                64 => SynthMsg::SustainLevel(val as f32 / 127.0),
                120 => SynthMsg::AllSoundOff,
                123 => SynthMsg::AllNotesOff,
                _ => SynthMsg::ControlChange { cc, val },
            },
            MidiOut::PitchBend(semi) => SynthMsg::PitchBend(semi),
            MidiOut::Program { program, .. } => SynthMsg::ProgramChange(program),
            MidiOut::ChannelPressure(p) => SynthMsg::ChannelAftertouch(p),
            MidiOut::PolyPressure { note, pressure } => SynthMsg::PolyAftertouch { note, pressure },
        }
    }

    fn channel(self) -> i8 {
        match self {
            MidiOut::NoteOn { channel, .. } | MidiOut::NoteOff { channel, .. } => channel,
            _ => MIDI_INPUT_CHANNEL,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct OutEvent {
    time_ms: f64,
    ev: MidiOut,
}

/// A playable event after decoding FreePiano's keymap/setting-group layer.
fn translate_value(op: u8, value: i32, delta: i32, change_u: i32) -> i32 {
    match op & 0x0f {
        SM_VALUE_SET => change_u,
        SM_VALUE_INC => value + delta,
        SM_VALUE_DEC => value - delta,
        SM_VALUE_FLIP => change_u - value,
        SM_VALUE_PRESS => change_u,
        SM_VALUE_SET10 => (change_u / 10) * 10 + value % 10,
        SM_VALUE_SET1 => (value / 10) * 10 + change_u % 10,
        _ => value,
    }
}

fn wrap_value(v: i32, lo: i32, hi: i32) -> i32 {
    let n = hi - lo + 1;
    lo + (v - lo).rem_euclid(n)
}

fn emit_out(g: &mut Group, out: &mut Vec<OutEvent>, time_ms: f64, ev: MidiOut) {
    match ev {
        MidiOut::Cc { ch, cc, val } => {
            g.controller[ch as usize * 128 + cc as usize] = val as i32;
        }
        MidiOut::Program { ch, program } => {
            g.program[ch as usize] = program as i32;
        }
        _ => {}
    }
    out.push(OutEvent { time_ms, ev });
}

fn output_controller(
    g: &mut Group,
    out: &mut Vec<OutEvent>,
    time_ms: f64,
    ch: u8,
    op: u8,
    change: u8,
    id: u8,
) {
    let oc = g.out_channel(ch) as u8;
    let idx = oc as usize * 128 + id as usize;
    let old = if g.controller[idx] < 0 {
        0
    } else {
        g.controller[idx]
    };
    let delta = (change as i8) as i32;
    let val = translate_value(op, old, delta, delta).clamp(0, 127) as u8;
    emit_out(
        g,
        out,
        time_ms,
        MidiOut::Cc {
            ch: oc,
            cc: id,
            val,
        },
    );
}

fn is_note_on_bind(bind: Bind) -> bool {
    bind.a == SM_NOTE_ON || (bind.a & 0xf0) == 0x90
}

/// Translate one keymap binding / MIDI event. Returns nothing; emitted events
/// are appended to `out`.
fn translate_bind(g: &mut Group, out: &mut Vec<OutEvent>, time_ms: f64, bind: Bind, is_up: bool) {
    let (a, b, c, d) = (bind.a, bind.b, bind.c, bind.d);
    let delta = (d as i8) as i32;

    if a >= 0x80 {
        // Raw MIDI status bytes (a, b, c, d) as stored in .fpm.
        let status = a & 0xf0;
        let ch = a & 0x0f;
        let dch = display_channel(ch);
        match status {
            0x90 => {
                let note = b & 0x7f;
                if is_up || c < 5 {
                    emit_out(g, out, time_ms, MidiOut::NoteOff { note, channel: dch });
                } else {
                    emit_out(
                        g,
                        out,
                        time_ms,
                        MidiOut::NoteOn {
                            note,
                            vel: c.max(1) & 0x7f,
                            channel: dch,
                        },
                    );
                }
            }
            0x80 => emit_out(
                g,
                out,
                time_ms,
                MidiOut::NoteOff {
                    note: b & 0x7f,
                    channel: dch,
                },
            ),
            0xb0 => {
                let cc = b & 0x7f;
                let val = c & 0x7f;
                emit_out(g, out, time_ms, MidiOut::Cc { ch, cc, val });
            }
            0xc0 => {
                let p = b & 0x7f;
                emit_out(g, out, time_ms, MidiOut::Program { ch, program: p });
            }
            0xd0 => emit_out(g, out, time_ms, MidiOut::ChannelPressure(b & 0x7f)),
            0xa0 => emit_out(
                g,
                out,
                time_ms,
                MidiOut::PolyPressure {
                    note: b & 0x7f,
                    pressure: c & 0x7f,
                },
            ),
            0xe0 => {
                let raw = ((c as i32) << 7) | b as i32;
                let semis = (raw - 8192) as f32 / 8192.0 * 2.0;
                emit_out(g, out, time_ms, MidiOut::PitchBend(semis));
            }
            _ => {}
        }
        return;
    }

    match a {
        SM_NOTE_ON => {
            let note = g.translate_note(b, c);
            let channel = display_channel(b);
            if is_up {
                emit_out(g, out, time_ms, MidiOut::NoteOff { note, channel });
            } else {
                let vel = g.translate_pressure(b, d).max(1);
                emit_out(g, out, time_ms, MidiOut::NoteOn { note, vel, channel });
            }
        }
        SM_NOTE_OFF => {
            let note = g.translate_note(b, c);
            emit_out(
                g,
                out,
                time_ms,
                MidiOut::NoteOff {
                    note,
                    channel: display_channel(b),
                },
            );
        }
        SM_NOTE_PRESSURE => {
            let note = g.translate_note(b, c);
            emit_out(g, out, time_ms, MidiOut::PolyPressure { note, pressure: d });
        }
        SM_SUSTAIN => output_controller(g, out, time_ms, b, c, d, 64),
        SM_MODULATION => output_controller(g, out, time_ms, b, c, d, 1),
        SM_BANK_MSB => output_controller(g, out, time_ms, b, c, d, 0),
        SM_BANK_LSB => output_controller(g, out, time_ms, b, c, d, 32),
        SM_PITCH => {
            let idx = (b & 0x0f) as usize;
            let val = translate_value(c, g.pitch[idx], delta, delta).clamp(-64, 63);
            g.pitch[idx] = val;
            emit_out(g, out, time_ms, MidiOut::PitchBend(val as f32 / 64.0 * 2.0));
        }
        SM_PROGRAM => {
            let oc = g.out_channel(b);
            let old = if g.program[oc] < 0 { 0 } else { g.program[oc] };
            let val = translate_value(c, old, delta, delta).clamp(0, 127) as u8;
            emit_out(
                g,
                out,
                time_ms,
                MidiOut::Program {
                    ch: oc as u8,
                    program: val,
                },
            );
        }
        SM_PRESSURE => {
            let idx = (b & 0x0f) as usize;
            let val = translate_value(c, g.pressure[idx], delta, delta).clamp(0, 127);
            g.pressure[idx] = val;
            emit_out(g, out, time_ms, MidiOut::ChannelPressure(val as u8));
        }
        SM_KEY_SIGNATURE => {
            let val = translate_value(b, g.key_signature, (c as i8) as i32, (c as i8) as i32);
            g.key_signature = wrap_value(val, -4, 7);
        }
        SM_OCTAVE => {
            if b < 16 {
                let old = g.octave[b as usize];
                let val = translate_value(c, old, delta, delta);
                g.octave[b as usize] = wrap_value(val, -1, 1);
            }
        }
        SM_TRANSPOSE => {
            if b < 16 {
                let old = g.transpose[b as usize];
                let val = translate_value(c, old, delta, delta).clamp(-64, 64);
                g.transpose[b as usize] = val;
            }
        }
        SM_VELOCITY => {
            if b < 16 {
                let old = g.velocity[b as usize] as i32;
                let val = translate_value(c, old, delta, delta).clamp(0, 127);
                g.velocity[b as usize] = val as u8;
            }
        }
        SM_CHANNEL => {
            if b < 16 {
                let old = g.channel[b as usize] as i32;
                let val = translate_value(c, old, delta, delta).clamp(0, 15);
                g.channel[b as usize] = val as u8;
            }
        }
        SM_FOLLOW_KEY => {
            if b < 16 {
                let old = g.follow_key[b as usize] as i32;
                let val = translate_value(c, old, delta, delta).clamp(0, 1);
                g.follow_key[b as usize] = val as u8;
            }
        }
        _ => {}
    }
}

fn build_display_keymap(g: &Group, name: &str) -> KeyMap {
    let mut km = KeyMap {
        name: name.to_string(),
        user: false,
        notes: HashMap::new(),
        funcs: g.display_funcs.clone(),
        base_vel: [g.velocity[0], g.velocity[1]],
    };
    for (&vk, &(note, ch, raw_midi)) in &g.display_notes {
        let ch = ch.min(1) as usize;
        let offset = if raw_midi {
            // Raw MIDI bindings ignore the FreePiano octave/key-signature
            // translation, so cancel the display transforms exactly.
            note as i32 - 60 - g.octave[ch] * 12 - g.key_signature
        } else {
            let follow = if g.follow_key[ch] != 0 {
                g.key_signature
            } else {
                0
            };
            // Layout adds 60 + octave*12 + offset + key_sig; make that equal
            // to FreePiano's translate_note(note + octave*12 + transpose +
            // follow*key_sig).
            note as i32 + g.transpose[ch] + follow - 60 - g.key_signature
        };
        km.notes.insert(vk, (offset, ch as u8));
    }
    km
}

fn push_keymap(events: &mut Vec<(f64, Arc<KeyMap>)>, time_ms: f64, g: &Group, name: &str) {
    if g.display_notes.is_empty() && g.display_funcs.is_empty() {
        return;
    }
    let km = Arc::new(build_display_keymap(g, name));
    if let Some((last_t, last_km)) = events.last_mut() {
        if *last_t == time_ms {
            *last_km = km;
            return;
        }
        if last_km.notes == km.notes && last_km.funcs == km.funcs && last_km.base_vel == km.base_vel
        {
            return;
        }
    }
    events.push((time_ms, km));
}

fn display_config(g: &Group, group_index: usize, group_count: usize) -> SongDisplayConfig {
    SongDisplayConfig {
        key_sig: g.key_signature as i8,
        octave: [
            g.octave[0].clamp(-3, 3) as i8,
            g.octave[1].clamp(-3, 3) as i8,
        ],
        velocity: [g.velocity[0], g.velocity[1]],
        group_index: group_index.min(255) as u8,
        group_count: group_count.clamp(1, 255) as u8,
    }
}

/// Append a display-config snapshot when the active group changed. Multiple
/// changes at the same timestamp collapse to the final value for that time.
fn push_display_config(
    events: &mut Vec<(f64, SongDisplayConfig)>,
    time_ms: f64,
    g: &Group,
    group_index: usize,
    group_count: usize,
) {
    let cfg = display_config(g, group_index, group_count);
    if let Some((last_t, last_cfg)) = events.last_mut() {
        if *last_t == time_ms {
            *last_cfg = cfg;
            return;
        }
        if *last_cfg == cfg {
            return;
        }
    }
    events.push((time_ms, cfg));
}

/// FreePiano announces the target setting group's live controllers/program
/// whenever the active group changes.
fn emit_group_controllers(g: &Group, out: &mut Vec<OutEvent>, time_ms: f64) {
    for ch in 0..16u8 {
        let base = ch as usize * 128;
        for cc in 0..128u8 {
            let v = g.controller[base + cc as usize];
            if (0..128).contains(&v) {
                out.push(OutEvent {
                    time_ms,
                    ev: MidiOut::Cc {
                        ch,
                        cc,
                        val: v as u8,
                    },
                });
            }
        }
        if (0..128).contains(&g.program[ch as usize]) {
            out.push(OutEvent {
                time_ms,
                ev: MidiOut::Program {
                    ch,
                    program: g.program[ch as usize] as u8,
                },
            });
        }
    }
}

/// FreePiano 2.2.1+ stores notes in a 21-step-per-octave, letter-based
/// encoding (three slots per diatonic letter: natural / flat / sharp) instead
/// of MIDI note numbers. Decode back to a MIDI note for playback.
pub(super) fn decode_v22_note(v: u8) -> u8 {
    const NATURAL: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    let octave = (v as i32) / 21;
    let rem = (v as i32) % 21;
    let letter = (rem / 3) as usize;
    let accidental = match rem % 3 {
        1 => -1,
        2 => 1,
        _ => 0,
    };
    (octave * 12 + NATURAL[letter.min(6)] + accidental).clamp(0, 127) as u8
}

fn decode_bind_note(ev: &mut FpmEvent) {
    match ev.a {
        SM_NOTE_ON | SM_NOTE_OFF | SM_NOTE_PRESSURE => {
            ev.c = decode_v22_note(ev.c);
        }
        a if a >= 0x80 && matches!(a & 0xf0, 0x80 | 0x90 | 0xa0) => {
            ev.b = decode_v22_note(ev.b);
        }
        _ => {}
    }
}

/// Convert all note fields in a 2.2.1+ event stream from the 21-step
/// letter-based encoding to MIDI note numbers. This includes embedded keymap
/// bind events (e.g. `Demo - A Comme Amour.fpm`) and direct note events.
fn normalize_v22_notes(events: &[FpmEvent]) -> Vec<FpmEvent> {
    let mut out = events.to_vec();
    let mut i = 0usize;
    while i < out.len() {
        let a = out[i].a;
        let b = out[i].b;
        if a == SM_SYSTEM {
            match b {
                SMS_KEY_MAP => {
                    if i + 1 < out.len() {
                        decode_bind_note(&mut out[i + 1]);
                    }
                    i += 2;
                    continue;
                }
                SMS_KEY_LABEL => {
                    let payload = (out[i].d as usize + 3) / 4;
                    i = (i + 1 + payload).min(out.len());
                    continue;
                }
                SMS_KEY_COLOR => {
                    i = (i + 2).min(out.len());
                    continue;
                }
                _ => {}
            }
        } else {
            match a {
                SM_NOTE_ON | SM_NOTE_OFF | SM_NOTE_PRESSURE => {
                    out[i].c = decode_v22_note(out[i].c);
                }
                _ if a >= 0x80 && matches!(a & 0xf0, 0x80 | 0x90 | 0xa0) => {
                    out[i].b = decode_v22_note(out[i].b);
                }
                _ => {}
            }
        }
        i += 1;
    }
    out
}

/// Convert `.fpm` events into flat MIDI messages with absolute times.
pub fn compile_playback(file: &FpmFile) -> Vec<PlayEvent> {
    // FreePiano upgrades pre-1.8 songs (<= 0x01070000) by converting old raw
    // MIDI-style events (including recorded keymap bindings) into the SM_*
    // event set. Without this, old songs ignore group octave / key signature /
    // velocity and play in the wrong pitch/octave (e.g. luv letter.fpm).
    let compat = file.version <= 0x0107_0000;
    let mut compat_events: Vec<FpmEvent> = if compat {
        file.events.clone()
    } else {
        Vec::new()
    };
    let _ = &compat_events;
    if compat {
        let mut skip = 0usize;
        for ev in compat_events.iter_mut() {
            if skip > 0 {
                skip -= 1;
                continue;
            }
            let (a, b, c, _d) = (ev.a, ev.b, ev.c, ev.d);
            if a == SM_SYSTEM {
                if b == SMS_KEY_LABEL {
                    skip = (ev.d as usize + 3) / 4;
                } else if b == SMS_KEY_COLOR {
                    skip = 1;
                }
                continue;
            }
            match a & 0xf0 {
                0x90 => {
                    ev.a = SM_NOTE_ON;
                    ev.b = a & 0x0f;
                    ev.c = b;
                    ev.d = c;
                }
                0x80 => {
                    ev.a = SM_NOTE_OFF;
                    ev.b = a & 0x0f;
                    ev.c = b;
                    ev.d = 0;
                }
                0xc0 => {
                    ev.a = SM_PROGRAM;
                    ev.b = a & 0x0f;
                    ev.c = c;
                    ev.d = b;
                }
                0xb0 if b == 64 => {
                    ev.a = SM_SUSTAIN;
                    ev.b = a & 0x0f;
                    ev.c = ev.d;
                    ev.d = if ev.c == 0x03 { 127 } else { c };
                }
                _ => {}
            }
        }
    }
    // FreePiano 2.2.1+ (0x02020100) switched to a 21-step letter-based note
    // encoding; decode those note fields back to MIDI notes before playback.
    let modern_notes = file.version > 0x0202_0000;
    let modern_events: Vec<FpmEvent> = if modern_notes {
        normalize_v22_notes(&file.events)
    } else {
        Vec::new()
    };
    let events: &[FpmEvent] = if compat {
        &compat_events
    } else if modern_notes {
        &modern_events
    } else {
        &file.events
    };
    let version = file.version;
    let mut groups: Vec<Group> = vec![Group::default()];
    let mut key_events: Vec<PlayEvent> = Vec::new();
    let mut current: usize = 0;
    let mut out: Vec<OutEvent> = Vec::new();
    let mut active: HashMap<u8, Vec<MidiOut>> = HashMap::new();
    let mut dynamic_held: HashMap<u8, (u8, u8, i8)> = HashMap::new();
    let mut cfg_events: Vec<(f64, SongDisplayConfig)> = Vec::new();
    let mut keymap_events: Vec<(f64, Arc<KeyMap>)> = Vec::new();
    push_display_config(&mut cfg_events, 0.0, &groups[0], 0, groups.len());

    let mut i = 0usize;
    while i < events.len() {
        let ev = events[i];
        i += 1;
        let t = ev.time_ms;
        let (a, b, c, d) = (ev.a, ev.b, ev.c, ev.d);

        if a == SM_SYSTEM {
            match b {
                SMS_KEY_MAP => {
                    if let Some(bind_ev) = events.get(i) {
                        i += 1;
                        let bind = Bind {
                            a: bind_ev.a,
                            b: bind_ev.b,
                            c: bind_ev.c,
                            d: bind_ev.d,
                        };
                        let g = &mut groups[current];
                        if d == 0 {
                            g.keydown.entry(c).or_default().push(bind);
                            if let Some(vk) = key_code_to_vk(version, c) {
                                if bind.a == SM_NOTE_ON && bind.c > 0 {
                                    g.display_notes.insert(vk, (bind.c, bind.b.min(1), false));
                                } else if (bind.a & 0xf0) == 0x90 && bind.c >= 5 {
                                    g.display_notes.insert(vk, (bind.b & 0x7f, 0, true));
                                } else if bind.a == SM_SUSTAIN {
                                    g.display_funcs.insert(
                                        vk,
                                        KeyFunc {
                                            kind: FuncKind::Sustain,
                                            ch: 0,
                                            step: 0,
                                        },
                                    );
                                } else if bind.a == SM_SETTING_GROUP {
                                    let (kind, step) = match bind.b & 0x0f {
                                        SM_VALUE_DEC => (FuncKind::GroupDown, bind.c as i32),
                                        SM_VALUE_SET | SM_VALUE_PRESS => {
                                            (FuncKind::GroupSet, bind.c as i32)
                                        }
                                        SM_VALUE_FLIP => (FuncKind::GroupUp, bind.c as i32),
                                        _ => (FuncKind::GroupUp, bind.c as i32),
                                    };
                                    g.display_funcs.insert(
                                        vk,
                                        KeyFunc {
                                            kind,
                                            ch: 0,
                                            step: step.max(1),
                                        },
                                    );
                                }
                            }
                            push_keymap(&mut keymap_events, t, g, "FreePiano");
                        } else {
                            g.keyup.entry(c).or_default().push(bind);
                        }
                    }
                }
                SMS_KEY_LABEL => {
                    i = (i + (d as usize + 3) / 4).min(events.len());
                }
                SMS_KEY_COLOR => {
                    i = (i + 1).min(events.len());
                }
                SMS_KEY_EVENT => {
                    let key_vk = key_code_to_vk(version, c);
                    if let Some(vk) = key_vk {
                        key_events.push(PlayEvent {
                            time_ms: t,
                            action: PlayAction::Key { vk, down: d != 0 },
                        });
                    }
                    if d != 0 {
                        let binds = groups[current].keydown.get(&c).cloned().unwrap_or_default();
                        let mut dyn_fb: Option<(u8, u8, i8)> = None;
                        for bind in binds {
                            if bind.a == SM_SETTING_GROUP {
                                let old = current as i32;
                                let delta = (bind.c as i8) as i32;
                                let val = translate_value(bind.b, old, delta, delta);
                                current = wrap_value(val, 0, groups.len() as i32 - 1) as usize;
                                emit_group_controllers(&groups[current], &mut out, t);
                                continue;
                            }
                            if bind.a == SM_NOTE_ON {
                                if dyn_fb.is_none() {
                                    let g = &groups[current];
                                    let note = g.translate_note(bind.b, bind.c);
                                    let vel = g.translate_pressure(bind.b, bind.d).max(1);
                                    let channel = display_channel(bind.b);
                                    dyn_fb = Some((note, vel, channel));
                                }
                                // Keymap note-ons are translated through the live
                                // keyboard map/settings at playback time instead.
                                continue;
                            }
                            let g = &mut groups[current];
                            let note_on = is_note_on_bind(bind);
                            translate_bind(g, &mut out, t, bind, false);
                            if note_on
                                && let Some(last) = out.last()
                                && let MidiOut::NoteOn { note, channel, .. } = last.ev
                            {
                                active
                                    .entry(c)
                                    .or_default()
                                    .push(MidiOut::NoteOff { note, channel });
                            }
                        }
                        if let (Some((note, vel, channel)), Some(vk)) = (dyn_fb, key_vk) {
                            dynamic_held.insert(c, (note, vel, channel));
                            key_events.push(PlayEvent {
                                time_ms: t,
                                action: PlayAction::FpmKey {
                                    vk,
                                    down: true,
                                    note,
                                    vel,
                                    channel,
                                },
                            });
                        }
                    } else {
                        let dyn_fb = dynamic_held.remove(&c);
                        let had_active = if let Some(offs) = active.remove(&c) {
                            let g = &mut groups[current];
                            for ev in offs {
                                emit_out(g, &mut out, t, ev);
                            }
                            true
                        } else {
                            false
                        };
                        if let Some((note, vel, channel)) = dyn_fb
                            && let Some(vk) = key_vk
                        {
                            key_events.push(PlayEvent {
                                time_ms: t,
                                action: PlayAction::FpmKey {
                                    vk,
                                    down: false,
                                    note,
                                    vel,
                                    channel,
                                },
                            });
                        }
                        if dyn_fb.is_some() || had_active {
                            let g = &mut groups[current];
                            let ups = g.keyup.get(&c).cloned().unwrap_or_default();
                            for bind in ups {
                                if dyn_fb.is_some()
                                    && (bind.a == SM_NOTE_OFF || (bind.a & 0xf0) == 0x80)
                                {
                                    continue;
                                }
                                translate_bind(g, &mut out, t, bind, true);
                            }
                        }
                    }
                }
                _ => {}
            }
            if b == SMS_KEY_EVENT {
                push_display_config(&mut cfg_events, t, &groups[current], current, groups.len());
                push_keymap(&mut keymap_events, t, &groups[current], "FreePiano");
            }
            continue;
        }

        match a {
            SM_SETTING_GROUP_COUNT => {
                let n = (b as usize).clamp(1, 255);
                while groups.len() < n {
                    groups.push(Group::default());
                }
                groups.truncate(n);
                if current >= n {
                    current = n - 1;
                }
            }
            SM_SETTING_GROUP => {
                let old = current as i32;
                let delta = (c as i8) as i32;
                let val = translate_value(b, old, delta, delta);
                current = wrap_value(val, 0, groups.len() as i32 - 1) as usize;
                emit_group_controllers(&groups[current], &mut out, t);
            }
            SM_PLAY | SM_RECORD | SM_STOP | SM_VOLUME => {}
            _ => {
                let g = &mut groups[current];
                translate_bind(g, &mut out, t, Bind { a, b, c, d }, false);
            }
        }
        push_display_config(&mut cfg_events, t, &groups[current], current, groups.len());
        push_keymap(&mut keymap_events, t, &groups[current], "FreePiano");
    }

    let mut result: Vec<PlayEvent> = out
        .into_iter()
        .map(|e| PlayEvent {
            time_ms: e.time_ms,
            action: PlayAction::Midi {
                msg: e.ev.to_synth(),
                channel: e.ev.channel(),
            },
        })
        .collect();
    result.extend(key_events);
    result.extend(cfg_events.into_iter().map(|(time_ms, cfg)| PlayEvent {
        time_ms,
        action: PlayAction::Config(cfg),
    }));
    result.extend(keymap_events.into_iter().map(|(time_ms, km)| PlayEvent {
        time_ms,
        action: PlayAction::KeyMap(km),
    }));
    let rank = |action: &PlayAction| match action {
        PlayAction::Config(_) => 0,
        PlayAction::KeyMap(_) => 1,
        PlayAction::Key { .. } => 2,
        PlayAction::Midi { .. } => 3,
        PlayAction::FpmKey { .. } => 4,
    };
    result.sort_by(|a, b| {
        a.time_ms
            .partial_cmp(&b.time_ms)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| rank(&a.action).cmp(&rank(&b.action)))
    });
    result
}
