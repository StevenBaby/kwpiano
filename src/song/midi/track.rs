//! MIDI track event parser (channel messages, meta events, SysEx).

use super::reader::*;
use crate::synth::SynthMsg;

pub(super) struct ParsedEvent {
    pub(super) tick: u64,
    pub(super) order: usize,
    pub(super) msg: SynthMsg,
    /// Raw MIDI channel nibble (0..15) from the status byte.
    pub(super) channel: u8,
    /// 1-based MTrk index this event came from.
    pub(super) track: usize,
}

pub(super) struct TempoEvent {
    pub(super) tick: u64,
    pub(super) order: usize,
    pub(super) tempo_us: u32,
}

pub(super) struct TrackParser {
    pub(super) events: Vec<ParsedEvent>,
    pub(super) tempos: Vec<TempoEvent>,
    pub(super) title: Option<String>,
    pub(super) order: usize,
    pub(super) time_sig: Option<(u8, u32)>,
    pub(super) key_sig: Option<(i8, bool)>,
}
pub(super) fn parse_track(
    data: &[u8],
    track_index: usize,
    base_order: usize,
) -> Result<TrackParser, String> {
    let mut out = TrackParser {
        events: Vec::new(),
        tempos: Vec::new(),
        title: None,
        order: base_order,
        time_sig: None,
        key_sig: None,
    };
    let mut pos = 0usize;
    let mut tick: u64 = 0;
    let mut running: Option<u8> = None;
    while pos < data.len() {
        let delta = read_vlq(data, &mut pos)?;
        tick = tick.saturating_add(delta as u64);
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
                // Meta event: type, length, payload.
                if pos >= data.len() {
                    return Err("truncated meta event".to_string());
                }
                let meta = data[pos];
                pos += 1;
                let len = read_vlq(data, &mut pos)? as usize;
                if pos + len > data.len() {
                    return Err("truncated meta event payload".to_string());
                }
                let payload = &data[pos..pos + len];
                pos += len;
                match meta {
                    0x2F => break, // End of Track
                    0x51 if len == 3 => {
                        let us = ((payload[0] as u32) << 16)
                            | ((payload[1] as u32) << 8)
                            | payload[2] as u32;
                        if us > 0 {
                            out.tempos.push(TempoEvent {
                                tick,
                                order: out.order,
                                tempo_us: us,
                            });
                        }
                    }
                    0x03 if out.title.is_none() => {
                        let s = decode_text(payload).trim().to_string();
                        if !s.is_empty() {
                            out.title = Some(s);
                        }
                    }
                    0x58 if len >= 2 && out.time_sig.is_none() => {
                        let num = payload[0];
                        let den = 1u32.checked_shl((payload[1] as u32).min(6)).unwrap_or(64);
                        if num > 0 {
                            out.time_sig = Some((num, den));
                        }
                    }
                    0x59 if len >= 2 && out.key_sig.is_none() => {
                        out.key_sig = Some((payload[0] as i8, payload[1] != 0));
                    }
                    _ => {}
                }
            }
            0xF0 | 0xF7 => {
                let len = read_vlq(data, &mut pos)? as usize;
                if pos + len > data.len() {
                    return Err("truncated SysEx event".to_string());
                }
                pos += len;
            }
            0x80..=0xEF => {
                let kind = status & 0xF0;
                let need = match kind {
                    0xC0 | 0xD0 => 1,
                    _ => 2,
                };
                if pos + need > data.len() {
                    return Err("truncated channel message".to_string());
                }
                let d1 = data[pos] & 0x7F;
                let d2 = if need == 2 { data[pos + 1] & 0x7F } else { 0 };
                pos += need;
                let msg = match kind {
                    0x80 => SynthMsg::NoteOff { note: d1 },
                    0x90 => {
                        if d2 == 0 {
                            SynthMsg::NoteOff { note: d1 }
                        } else {
                            SynthMsg::NoteOn { note: d1, vel: d2 }
                        }
                    }
                    0xA0 => SynthMsg::PolyAftertouch {
                        note: d1,
                        pressure: d2,
                    },
                    0xB0 => match d1 {
                        64 => SynthMsg::SustainLevel(d2 as f32 / 127.0),
                        120 => SynthMsg::AllSoundOff,
                        123 => SynthMsg::AllNotesOff,
                        cc => SynthMsg::ControlChange { cc, val: d2 },
                    },
                    0xC0 => SynthMsg::ProgramChange(d1),
                    0xD0 => SynthMsg::ChannelAftertouch(d1),
                    0xE0 => {
                        let raw = ((d2 as i32) << 7) | d1 as i32;
                        let semis = (raw - 8192) as f32 / 8192.0 * 2.0;
                        SynthMsg::PitchBend(semis)
                    }
                    _ => continue,
                };
                out.events.push(ParsedEvent {
                    tick,
                    order: out.order,
                    msg,
                    channel: status & 0x0f,
                    track: track_index,
                });
            }
            _ => {
                // System common/realtime events are not expected inside SMF;
                // skip data bytes for 2/3-byte messages defensively.
                let extra = match status {
                    0xF1 | 0xF3 => 1,
                    0xF2 => 2,
                    _ => 0,
                };
                pos = (pos + extra).min(data.len());
            }
        }
        out.order += 1;
    }
    Ok(out)
}
