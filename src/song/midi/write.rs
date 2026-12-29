//! Rewrite SMF metadata/tempo-map while preserving every other MIDI event.
//!
//! Channel events are re-emitted with explicit status bytes (running status
//! expanded), which preserves notes/controllers exactly while letting us
//! change track name, tempo, time signature and key signature meta events.

use super::reader::read_vlq;
use crate::song::MidiInfo;

#[derive(Clone, Debug)]
enum EvKind {
    Meta(u8, Vec<u8>),
    SysEx(u8, Vec<u8>),
    Channel(u8, Vec<u8>),
}

#[derive(Clone, Debug)]
struct Ev {
    delta: u64,
    kind: EvKind,
}

enum Chunk {
    Track(usize),
    Other([u8; 4], Vec<u8>),
}

fn write_vlq(out: &mut Vec<u8>, mut value: u64) {
    let mut bytes = vec![(value & 0x7F) as u8];
    value >>= 7;
    while value > 0 {
        bytes.push(0x80 | (value & 0x7F) as u8);
        value >>= 7;
    }
    bytes.reverse();
    out.extend_from_slice(&bytes);
}

fn parse_track(data: &[u8]) -> Result<Vec<Ev>, String> {
    let mut events = Vec::new();
    let mut pos = 0usize;
    let mut running: Option<u8> = None;
    while pos < data.len() {
        let delta = read_vlq(data, &mut pos)? as u64;
        if pos >= data.len() {
            return Err("truncated MIDI event".to_string());
        }
        let first = data[pos];
        let status = if first >= 0x80 {
            pos += 1;
            if first < 0xF0 {
                running = Some(first);
            } else {
                running = None;
            }
            first
        } else {
            running.ok_or_else(|| "running status without previous status".to_string())?
        };
        match status {
            0xFF => {
                if pos >= data.len() {
                    return Err("truncated meta event".to_string());
                }
                let kind = data[pos];
                pos += 1;
                let len = read_vlq(data, &mut pos)? as usize;
                if pos + len > data.len() {
                    return Err("truncated meta event payload".to_string());
                }
                let payload = data[pos..pos + len].to_vec();
                pos += len;
                if kind == 0x2F {
                    break; // End of Track; re-emitted canonically.
                }
                events.push(Ev {
                    delta,
                    kind: EvKind::Meta(kind, payload),
                });
            }
            0xF0 | 0xF7 => {
                let len = read_vlq(data, &mut pos)? as usize;
                if pos + len > data.len() {
                    return Err("truncated SysEx event".to_string());
                }
                let payload = data[pos..pos + len].to_vec();
                pos += len;
                events.push(Ev {
                    delta,
                    kind: EvKind::SysEx(status, payload),
                });
            }
            0x80..=0xEF => {
                let kind = status & 0xF0;
                let need = if kind == 0xC0 || kind == 0xD0 { 1 } else { 2 };
                if pos + need > data.len() {
                    return Err(format!(
                        "truncated channel message (status {status:02X}, pos {pos}, need {need}, len {})",
                        data.len()
                    ));
                }
                let payload = data[pos..pos + need].to_vec();
                pos += need;
                events.push(Ev {
                    delta,
                    kind: EvKind::Channel(status, payload),
                });
            }
            _ => {
                let extra = match status {
                    0xF1 | 0xF3 => 1,
                    0xF2 => 2,
                    _ => 0,
                };
                pos = (pos + extra).min(data.len());
            }
        }
    }
    Ok(events)
}

fn write_event(out: &mut Vec<u8>, ev: &Ev) {
    write_vlq(out, ev.delta);
    match &ev.kind {
        EvKind::Meta(kind, payload) => {
            out.push(0xFF);
            out.push(*kind);
            write_vlq(out, payload.len() as u64);
            out.extend_from_slice(payload);
        }
        EvKind::SysEx(status, payload) => {
            out.push(*status);
            write_vlq(out, payload.len() as u64);
            out.extend_from_slice(payload);
        }
        EvKind::Channel(status, payload) => {
            out.push(*status);
            out.extend_from_slice(payload);
        }
    }
}

fn write_track(events: &[Ev]) -> Vec<u8> {
    let mut body = Vec::new();
    for ev in events {
        write_event(&mut body, ev);
    }
    body.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);
    let mut out = b"MTrk".to_vec();
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(&body);
    out
}

fn meta_payload<'a>(ev: &'a Ev, kind: u8) -> Option<&'a [u8]> {
    match &ev.kind {
        EvKind::Meta(k, payload) if *k == kind => Some(payload),
        _ => None,
    }
}

fn is_meta(ev: &Ev, kind: u8) -> bool {
    meta_payload(ev, kind).is_some()
}

/// Number of bits needed to express a valid power-of-two MIDI denominator.
fn denominator_exponent(den: u32) -> Option<u8> {
    if den == 0 || !den.is_power_of_two() || den > 64 {
        return None;
    }
    Some(den.trailing_zeros() as u8)
}

pub(super) fn rewrite_midi_meta(
    data: &[u8],
    title: &str,
    info: &MidiInfo,
    transpose: i32,
) -> Result<Vec<u8>, String> {
    if data.len() < 14 || &data[0..4] != b"MThd" {
        return Err("not a Standard MIDI File (missing MThd)".to_string());
    }
    let header_len = u32::from_be_bytes([data[4], data[5], data[6], data[7]]) as usize;
    if header_len < 6 || 8 + header_len > data.len() {
        return Err("invalid MIDI header length".to_string());
    }
    let header_payload = data[8..8 + header_len].to_vec();
    let mut pos = 8 + header_len;
    let mut chunks = Vec::new();
    let mut tracks: Vec<Vec<Ev>> = Vec::new();
    while pos + 8 <= data.len() {
        let id = [data[pos], data[pos + 1], data[pos + 2], data[pos + 3]];
        pos += 4;
        let len =
            u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        pos += 4;
        let Some(end) = pos.checked_add(len).filter(|e| *e <= data.len()) else {
            return Err("truncated MIDI chunk".to_string());
        };
        let payload = &data[pos..end];
        pos = end;
        if &id == b"MTrk" {
            let idx = tracks.len();
            tracks.push(parse_track(payload)?);
            chunks.push(Chunk::Track(idx));
        } else {
            chunks.push(Chunk::Other(id, payload.to_vec()));
        }
    }
    if tracks.is_empty() {
        return Err("MIDI file has no tracks".to_string());
    }

    // Locate existing meta events and the original initial tempo.
    let mut has_title = false;
    let mut has_time_sig = false;
    let mut has_key_sig = false;
    let mut first_tempo_us: Option<u32> = None;
    for track in &tracks {
        for ev in track {
            if is_meta(ev, 0x03) {
                has_title = true;
            }
            if is_meta(ev, 0x58) {
                has_time_sig = true;
            }
            if is_meta(ev, 0x59) {
                has_key_sig = true;
            }
            if first_tempo_us.is_none()
                && let Some(p) = meta_payload(ev, 0x51)
                && p.len() == 3
            {
                first_tempo_us = Some(((p[0] as u32) << 16) | ((p[1] as u32) << 8) | p[2] as u32);
            }
        }
    }

    let new_bpm = info.tempo_bpm.filter(|b| b.is_finite() && *b > 0.0);
    let tempo_scale = if let (Some(old_us), Some(bpm)) = (first_tempo_us, new_bpm) {
        let old_bpm = 60_000_000.0 / old_us.max(1) as f64;
        Some(old_bpm / bpm)
    } else {
        None
    };
    let new_time_sig = match info.time_sig {
        Some((num, den)) if num > 0 && denominator_exponent(den).is_some() => {
            Some((num, denominator_exponent(den).unwrap()))
        }
        _ => None,
    };
    let new_key_sig = info
        .key_fifths
        .map(|sf| [sf.clamp(-7, 7) as u8, if info.key_minor { 1 } else { 0 }]);

    let mut title_done = false;
    let mut time_sig_done = false;
    let mut key_sig_done = false;

    for track in &mut tracks {
        let mut kept = Vec::with_capacity(track.len());
        for mut ev in std::mem::take(track) {
            if transpose != 0
                && let EvKind::Channel(status, ref mut payload) = ev.kind
            {
                let kind = status & 0xF0;
                if matches!(kind, 0x80 | 0x90 | 0xA0) && !payload.is_empty() {
                    let shifted = payload[0] as i32 + transpose;
                    if (0..=127).contains(&shifted) {
                        payload[0] = shifted as u8;
                    } else {
                        // Drop notes shifted out of the MIDI range.
                        continue;
                    }
                }
            }
            if let EvKind::Meta(kind, ref mut payload) = ev.kind {
                match kind {
                    0x03 if !title_done => {
                        title_done = true;
                        *payload = title.as_bytes().to_vec();
                        kept.push(ev);
                        continue;
                    }
                    0x51 if payload.len() == 3 => {
                        if let Some(scale) = tempo_scale {
                            let old_us = ((payload[0] as u32) << 16)
                                | ((payload[1] as u32) << 8)
                                | payload[2] as u32;
                            let us =
                                ((old_us as f64 * scale).round() as i64).clamp(1, 0xFFFFFF) as u32;
                            payload[0] = ((us >> 16) & 0xFF) as u8;
                            payload[1] = ((us >> 8) & 0xFF) as u8;
                            payload[2] = (us & 0xFF) as u8;
                        }
                        kept.push(ev);
                        continue;
                    }
                    0x58 => {
                        if let Some((num, exp)) = new_time_sig {
                            if !time_sig_done {
                                time_sig_done = true;
                                let mut p = if payload.len() >= 4 {
                                    payload.clone()
                                } else {
                                    vec![num, exp, 24, 8]
                                };
                                p[0] = num;
                                p[1] = exp;
                                *payload = p;
                            }
                            kept.push(ev);
                        }
                        continue;
                    }
                    0x59 => {
                        if let Some(sig) = new_key_sig {
                            if !key_sig_done {
                                key_sig_done = true;
                                *payload = sig.to_vec();
                            }
                            kept.push(ev);
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            kept.push(ev);
        }
        *track = kept;
    }

    // Insert metadata that was missing in the file at the start of track 0.
    let mut head: Vec<Ev> = Vec::new();
    if !has_time_sig && let Some((num, exp)) = new_time_sig {
        head.push(Ev {
            delta: 0,
            kind: EvKind::Meta(0x58, vec![num, exp, 24, 8]),
        });
    }
    if first_tempo_us.is_none()
        && let Some(bpm) = new_bpm
        && (bpm - 120.0).abs() > 0.01
    {
        let us = (60_000_000.0 / bpm).round().clamp(1.0, 0xFFFFFF as f64) as u32;
        head.push(Ev {
            delta: 0,
            kind: EvKind::Meta(0x51, vec![(us >> 16) as u8, (us >> 8) as u8, us as u8]),
        });
    }
    if !has_key_sig && let Some(sig) = new_key_sig {
        head.push(Ev {
            delta: 0,
            kind: EvKind::Meta(0x59, sig.to_vec()),
        });
    }
    if !has_title && !title.trim().is_empty() {
        head.push(Ev {
            delta: 0,
            kind: EvKind::Meta(0x03, title.as_bytes().to_vec()),
        });
    }
    if !head.is_empty() {
        head.append(&mut tracks[0]);
        tracks[0] = head;
    }

    let mut out = b"MThd".to_vec();
    out.extend_from_slice(&(header_len as u32).to_be_bytes());
    out.extend_from_slice(&header_payload);
    for chunk in chunks {
        match chunk {
            Chunk::Track(i) => out.extend_from_slice(&write_track(&tracks[i])),
            Chunk::Other(id, payload) => {
                out.extend_from_slice(&id);
                out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
                out.extend_from_slice(&payload);
            }
        }
    }
    Ok(out)
}
