use super::*;
use crate::synth::SynthMsg;
use std::fs::File;
use std::io::{BufWriter, Write};

fn vlq(mut v: u64, out: &mut Vec<u8>) {
    let mut buf = [0u8; 10];
    let mut n = 0usize;
    buf[n] = (v & 0x7f) as u8;
    n += 1;
    v >>= 7;
    while v > 0 {
        buf[n] = ((v & 0x7f) as u8) | 0x80;
        n += 1;
        v >>= 7;
    }
    for i in (0..n).rev() {
        out.push(buf[i]);
    }
}

pub(super) fn write_midi_export(s: &ExportSettings) -> Result<(), String> {
    let compiled = crate::song::compile_song(&s.source)?;
    let ppqn = s.midi_ppqn.max(24) as u64;
    let ms_to_tick = |ms: f64| -> u64 {
        // Constant 120 BPM tempo (500 ms per quarter note).
        (ms.max(0.0) / 500.0 * ppqn as f64).round() as u64
    };
    let mut evs: Vec<(u64, usize, u8, u8, u8)> = Vec::new();
    let mut snap = s.live_keys.clone();
    let is_midi = compiled.format == crate::song::SongFormat::Midi;
    for (order, e) in compiled.events.iter().enumerate() {
        let tick = ms_to_tick(e.time_ms);
        match &e.action {
            crate::song::PlayAction::Config(cfg) => {
                if e.time_ms > 0.0
                    && let Some(snap) = snap.as_mut()
                {
                    crate::song::apply_fpm_group_config_to_snapshot(snap, cfg);
                }
                continue;
            }
            crate::song::PlayAction::KeyMap(km) => {
                if e.time_ms > 0.0
                    && let Some(snap) = snap.as_mut()
                {
                    crate::song::apply_fpm_group_keymap_to_snapshot(snap, km);
                }
                continue;
            }
            crate::song::PlayAction::FpmKey {
                vk,
                down,
                note,
                vel,
                channel,
            } => {
                if let Some((msg, ch_disp)) =
                    super::resolve_export_fpm_key(snap.as_ref(), *vk, *down, *note, *vel, *channel)
                {
                    let ch: u8 = if ch_disp == 1 { 1 } else { 0 };
                    match msg {
                        SynthMsg::NoteOn { note, vel } => {
                            evs.push((tick, order, 0x90 | ch, note & 0x7f, vel & 0x7f))
                        }
                        SynthMsg::NoteOff { note } => {
                            evs.push((tick, order, 0x80 | ch, note & 0x7f, 0))
                        }
                        _ => {}
                    }
                }
                continue;
            }
            _ => {}
        }
        let crate::song::PlayAction::Midi { msg, channel } = &e.action else {
            continue;
        };
        let ch: u8 = if *channel == 1 { 1 } else { 0 };
        let msg = if is_midi {
            let delta = crate::song::midi_output_transpose(snap.as_ref());
            match crate::song::transpose_midi_export_msg(*msg, delta) {
                Some(m) => m,
                None => continue,
            }
        } else {
            *msg
        };
        match msg {
            SynthMsg::NoteOn { note, vel } => {
                if vel > 0 {
                    evs.push((tick, order, 0x90 | ch, note & 0x7f, vel & 0x7f));
                } else {
                    evs.push((tick, order, 0x80 | ch, note & 0x7f, 0));
                }
            }
            SynthMsg::NoteOff { note } => {
                evs.push((tick, order, 0x80 | ch, note & 0x7f, 0));
            }
            SynthMsg::Sustain(on) => {
                evs.push((tick, order, 0xb0 | ch, 64, if on { 127 } else { 0 }));
            }
            SynthMsg::SustainLevel(level) => {
                evs.push((
                    tick,
                    order,
                    0xb0 | ch,
                    64,
                    (level.clamp(0.0, 1.0) * 127.0).round() as u8,
                ));
            }
            SynthMsg::ControlChange { cc, val } => {
                evs.push((tick, order, 0xb0 | ch, cc & 0x7f, val & 0x7f));
            }
            SynthMsg::ProgramChange(p) => {
                evs.push((tick, order, 0xc0 | ch, p & 0x7f, 0));
            }
            SynthMsg::ChannelAftertouch(p) => {
                evs.push((tick, order, 0xd0 | ch, p & 0x7f, 0));
            }
            SynthMsg::PolyAftertouch { note, pressure } => {
                evs.push((tick, order, 0xa0 | ch, note & 0x7f, pressure & 0x7f));
            }
            SynthMsg::PitchBend(semi) => {
                let raw = (8192.0 + semi / 2.0 * 8192.0).round().clamp(0.0, 16383.0) as i32;
                evs.push((
                    tick,
                    order,
                    0xe0 | ch,
                    (raw & 0x7f) as u8,
                    ((raw >> 7) & 0x7f) as u8,
                ));
            }
            SynthMsg::AllNotesOff => {
                evs.push((tick, order, 0xb0 | ch, 123, 0));
            }
            SynthMsg::AllSoundOff => {
                evs.push((tick, order, 0xb0 | ch, 120, 0));
            }
            SynthMsg::SetPreset(_) => {}
        }
    }
    evs.sort_by_key(|(t, ord, _, _, _)| (*t, *ord));
    let mut track = Vec::new();
    // Tempo = 120 BPM; 4/4 time signature.
    track.extend_from_slice(&[0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20]);
    track.extend_from_slice(&[0x00, 0xFF, 0x58, 0x04, 0x04, 0x02, 0x18, 0x08]);
    let mut last_tick = 0u64;
    let mut last_status = 0u8;
    for (tick, _, status, d1, d2) in evs {
        let delta = tick.saturating_sub(last_tick);
        vlq(delta, &mut track);
        if status != last_status || status >= 0xF0 {
            track.push(status);
            last_status = status;
        }
        track.push(d1);
        let is_one = matches!(status & 0xF0, 0xC0 | 0xD0);
        if !is_one {
            track.push(d2);
        }
        last_tick = tick;
    }
    // End of track.
    track.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);
    let mut file = BufWriter::new(
        File::create(&s.output).map_err(|e| format!("create {}: {e}", s.output.display()))?,
    );
    let mut write = |b: &[u8]| -> Result<(), String> {
        file.write_all(b).map_err(|e| format!("write midi: {e}"))
    };
    write(b"MThd")?;
    write(&6u32.to_be_bytes())?;
    write(&0u16.to_be_bytes())?;
    write(&1u16.to_be_bytes())?;
    write(&(ppqn as u16).to_be_bytes())?;
    write(b"MTrk")?;
    write(&(track.len() as u32).to_be_bytes())?;
    write(&track)?;
    file.flush().map_err(|e| format!("flush midi: {e}"))?;
    Ok(())
}
