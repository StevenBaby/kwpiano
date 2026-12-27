//! Standard MIDI File (`.mid` / `.midi`) playback backend.
//!
//! Supports SMF format 0 / 1 (and 2 treated as a merged timeline), PPQN and
//! SMPTE divisions, running status, tempo maps across tracks, and the channel
//! messages the piano engine understands (notes, sustain/CC, program,
//! pitch-bend and aftertouch).

mod reader;
mod tempo;
#[cfg(test)]
mod tests;
mod track;

use super::{CompiledSong, MidiInfo, PlayAction, PlayEvent, SongFormat, SongMeta};
use crate::synth::SynthMsg;
use crate::synth::channel_notes::{LEFT_HAND_CHANNEL, MIDI_INPUT_CHANNEL, RIGHT_HAND_CHANNEL};
use reader::{be_u16, be_u32};
use std::collections::BTreeSet;
use std::path::Path;
use tempo::{build_tempo_map, tick_to_ms};
use track::{ParsedEvent, TempoEvent, parse_track};

fn parse_midi_bytes(data: &[u8], fallback_title: &str) -> Result<CompiledSong, String> {
    if data.len() < 14 || &data[0..4] != b"MThd" {
        return Err("not a Standard MIDI File (missing MThd)".to_string());
    }
    let mut pos = 4usize;
    let header_len = be_u32(data, &mut pos)? as usize;
    if header_len < 6 || pos + header_len > data.len() {
        return Err("invalid MIDI header length".to_string());
    }
    let format = be_u16(data, &mut pos)?;
    let _ntrks = be_u16(data, &mut pos)?;
    let division = be_u16(data, &mut pos)?;
    pos = pos.saturating_add(header_len.saturating_sub(6));

    let smpte_tps = if division & 0x8000 != 0 {
        let fps_code = -((division >> 8) as i8) as f64;
        let fps = if (fps_code - 29.0).abs() < 0.1 {
            29.97
        } else {
            fps_code
        };
        let ticks_per_frame = (division & 0xFF) as f64;
        if fps <= 0.0 || ticks_per_frame <= 0.0 {
            return Err("invalid SMPTE division".to_string());
        }
        Some(fps * ticks_per_frame)
    } else {
        if division == 0 {
            return Err("invalid MIDI division (0 PPQN)".to_string());
        }
        None
    };

    let mut all_events: Vec<ParsedEvent> = Vec::new();
    let mut all_tempos: Vec<TempoEvent> = Vec::new();
    let mut title: Option<String> = None;
    let mut time_sig: Option<(u8, u32)> = None;
    let mut key_sig: Option<(i8, bool)> = None;
    let mut order_base = 0usize;
    let mut track_count = 0usize;
    while pos + 8 <= data.len() {
        let id = [data[pos], data[pos + 1], data[pos + 2], data[pos + 3]];
        pos += 4;
        let len = be_u32(data, &mut pos)? as usize;
        let start = pos;
        let Some(end) = start.checked_add(len).filter(|e| *e <= data.len()) else {
            return Err("truncated MIDI chunk".to_string());
        };
        pos = end;
        if &id != b"MTrk" {
            continue;
        }
        track_count += 1;
        let mut track = parse_track(&data[start..end], track_count, order_base)?;
        order_base = track.order;
        if title.is_none() {
            title = track.title.take();
        }
        if time_sig.is_none() {
            time_sig = track.time_sig;
        }
        if key_sig.is_none() {
            key_sig = track.key_sig;
        }
        all_events.append(&mut track.events);
        all_tempos.append(&mut track.tempos);
    }
    let _ = format;
    if track_count == 0 {
        return Err("MIDI file has no tracks".to_string());
    }

    all_tempos.sort_by_key(|t| (t.tick, t.order));
    let tempo_points: Vec<(u64, u32)> = all_tempos.iter().map(|t| (t.tick, t.tempo_us)).collect();
    let map = build_tempo_map(&tempo_points, division as f64);

    all_events.sort_by_key(|e| {
        let prio = match e.msg {
            SynthMsg::NoteOff { .. } | SynthMsg::AllNotesOff | SynthMsg::AllSoundOff => 0u8,
            SynthMsg::NoteOn { .. } => 2,
            _ => 1,
        };
        (e.tick, prio, e.order)
    });

    // Two-track MIDI files: treat the two note-bearing tracks as the left
    // hand (channel 0) and right hand (channel 1) regardless of the MIDI
    // channel nibble stored inside them. Meta-only tracks are ignored.
    let mut note_tracks: BTreeSet<usize> = BTreeSet::new();
    for e in &all_events {
        if matches!(e.msg, SynthMsg::NoteOn { vel, .. } if vel > 0)
            || matches!(e.msg, SynthMsg::NoteOff { .. })
        {
            note_tracks.insert(e.track);
        }
    }
    let two_track_hands: Option<(usize, usize)> = if note_tracks.len() == 2 {
        let mut it = note_tracks.iter().copied();
        Some((it.next().unwrap(), it.next().unwrap()))
    } else {
        None
    };
    let events: Vec<PlayEvent> = all_events
        .into_iter()
        .map(|e| {
            let channel = if let Some((first, second)) = two_track_hands {
                if e.track == first {
                    LEFT_HAND_CHANNEL
                } else if e.track == second {
                    RIGHT_HAND_CHANNEL
                } else {
                    MIDI_INPUT_CHANNEL
                }
            } else {
                match e.channel {
                    0 => LEFT_HAND_CHANNEL,
                    1 => RIGHT_HAND_CHANNEL,
                    _ => MIDI_INPUT_CHANNEL,
                }
            };
            PlayEvent {
                time_ms: tick_to_ms(e.tick, division, &map, smpte_tps),
                action: PlayAction::Midi {
                    msg: e.msg,
                    channel,
                },
            }
        })
        .collect();
    let duration_ms = events.iter().map(|e| e.time_ms).fold(0.0, f64::max);
    let tempo_bpm = tempo_points
        .first()
        .map(|(_, us)| 60_000_000.0 / (*us).max(1) as f64)
        .or(Some(120.0));
    let key_sig_name = key_sig.map(|(sf, minor)| midi_key_name(sf, minor));
    let ppqn = if division & 0x8000 == 0 {
        Some(division)
    } else {
        None
    };
    let midi_info = Some(MidiInfo {
        time_sig,
        tempo_bpm,
        key_sig: key_sig_name,
        tracks: track_count,
        ppqn,
    });
    let title = title
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| fallback_title.to_string());
    let meta = SongMeta {
        title: title.clone(),
        ..SongMeta::default()
    };
    Ok(CompiledSong {
        format: SongFormat::Midi,
        title,
        meta,
        duration_ms,
        events,
        midi_info,
    })
}

fn midi_key_name(sf: i8, minor: bool) -> String {
    // sf is the number of sharps (+) / flats (-) in the key signature.
    const MAJOR: [&str; 15] = [
        "Cb", "Gb", "Db", "Ab", "Eb", "Bb", "F", "C", "G", "D", "A", "E", "B", "F#", "C#",
    ];
    const MINOR: [&str; 15] = [
        "Ab", "Eb", "Bb", "F", "C", "G", "D", "A", "E", "B", "F#", "C#", "G#", "D#", "A#",
    ];
    let idx = ((sf as i32) + 7).clamp(0, 14) as usize;
    let name = if minor { MINOR[idx] } else { MAJOR[idx] };
    format!("{name} {}", if minor { "minor" } else { "major" })
}

/// Decode and compile a Standard MIDI File for playback.
pub fn compile_midi(path: &Path) -> Result<CompiledSong, String> {
    let data = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let fallback = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("MIDI song");
    parse_midi_bytes(&data, fallback).map_err(|e| format!("{}: {e}", path.display()))
}
