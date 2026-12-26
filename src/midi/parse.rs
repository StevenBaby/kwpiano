use super::*;

/// Decode one complete MIDI 1.0 channel message. Returns `None` for messages the
/// synth does not care about (aftertouch, program change, unknown CC, ...).
pub fn parse_midi(bytes: &[u8]) -> Option<SynthMsg> {
    let status = *bytes.first()?;
    if status < 0x80 {
        return None; // running status / stray data byte
    }
    let kind = status & 0xF0;
    match kind {
        0x90 if bytes.len() >= 3 => {
            let note = bytes[1] & 0x7F;
            let vel = bytes[2] & 0x7F;
            if vel == 0 {
                Some(SynthMsg::NoteOff { note })
            } else {
                Some(SynthMsg::NoteOn { note, vel })
            }
        }
        0x80 if bytes.len() >= 3 => Some(SynthMsg::NoteOff {
            note: bytes[1] & 0x7F,
        }),
        0xB0 if bytes.len() >= 3 => {
            let cc = bytes[1] & 0x7F;
            let val = bytes[2] & 0x7F;
            match cc {
                64 => Some(SynthMsg::SustainLevel(val as f32 / 127.0)),
                120 => Some(SynthMsg::AllSoundOff),
                123 => Some(SynthMsg::AllNotesOff),
                // Every other controller (modulation, volume, pan, expression,
                // bank select, sound controls, reset-all-controllers, ...) is
                // forwarded verbatim to the active sound source.
                _ => Some(SynthMsg::ControlChange { cc, val }),
            }
        }
        0xA0 if bytes.len() >= 3 => Some(SynthMsg::PolyAftertouch {
            note: bytes[1] & 0x7F,
            pressure: bytes[2] & 0x7F,
        }),
        0xC0 if bytes.len() >= 2 => Some(SynthMsg::ProgramChange(bytes[1] & 0x7F)),
        0xD0 if bytes.len() >= 2 => Some(SynthMsg::ChannelAftertouch(bytes[1] & 0x7F)),
        0xE0 if bytes.len() >= 3 => {
            let raw = ((bytes[2] as i32 & 0x7F) << 7) | (bytes[1] as i32 & 0x7F);
            // 14-bit value 0..16383 with 8192 in the centre -> ±2 semitones.
            let semis = (raw - 8192) as f32 / 8192.0 * 2.0;
            Some(SynthMsg::PitchBend(semis))
        }
        _ => None,
    }
}
