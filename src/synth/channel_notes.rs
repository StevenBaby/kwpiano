//! Per-channel active-note tracking for the MIDI/computer-keyboard chord display.
//!
//! Three logical input channels are tracked (signed ids):
//!   -1 = MIDI keyboard, 0 = computer-keyboard left hand, 1 = right hand.
//! The synth itself is channel-agnostic (`SynthMsg` carries only pitches), so
//! input fronts report note/channel edges here. Sustain follows the effective
//! synth pedal.

use std::sync::{Mutex, OnceLock};

/// Logical channel representing the merge of all input channels (total chord).
pub const ALL_CHANNELS: i8 = -2;
pub const MIDI_INPUT_CHANNEL: i8 = -1;
pub const LEFT_HAND_CHANNEL: i8 = 0;
pub const RIGHT_HAND_CHANNEL: i8 = 1;
pub const CHANNEL_SLOTS: usize = 3;

/// Slot (0..3) for a signed logical input channel id.
pub fn slot_of(channel: i8) -> usize {
    if channel < 0 {
        0
    } else if channel == 0 {
        1
    } else {
        2
    }
}

struct Inner {
    held: [[u16; 128]; CHANNEL_SLOTS],
    sustained: [[bool; 128]; CHANNEL_SLOTS],
    /// Trigger serial per slot/pitch; picks the newest active channel colour
    /// when the same pitch is active on multiple input channels at once.
    seq: [[u64; 128]; CHANNEL_SLOTS],
    counter: u64,
    /// Last channel slot that triggered each pitch (for fade-out colour).
    last: [u8; 128],
    sustain: bool,
}

impl Default for Inner {
    fn default() -> Self {
        Self {
            held: [[0u16; 128]; CHANNEL_SLOTS],
            sustained: [[false; 128]; CHANNEL_SLOTS],
            seq: [[0u64; 128]; CHANNEL_SLOTS],
            counter: 0,
            last: [255; 128],
            sustain: false,
        }
    }
}

impl Inner {
    fn note_on(&mut self, slot: usize, note: u8) {
        let n = note as usize;
        self.counter = self.counter.wrapping_add(1);
        self.seq[slot][n] = self.counter;
        self.last[n] = slot as u8;
        self.sustained[slot][n] = false;
        let c = &mut self.held[slot][n];
        *c = c.saturating_add(1);
    }

    fn note_off(&mut self, slot: usize, note: u8) {
        let n = note as usize;
        if self.held[slot][n] == 0 {
            return;
        }
        self.held[slot][n] -= 1;
        if self.held[slot][n] == 0 {
            if self.sustain {
                self.sustained[slot][n] = true;
            } else {
                self.seq[slot][n] = 0;
            }
        }
    }

    fn set_sustain(&mut self, on: bool) {
        self.sustain = on;
        if !on {
            for slot in 0..CHANNEL_SLOTS {
                for n in 0..128usize {
                    if self.sustained[slot][n] {
                        self.sustained[slot][n] = false;
                        if self.held[slot][n] == 0 {
                            self.seq[slot][n] = 0;
                        }
                    }
                }
            }
        }
    }

    fn clear_notes(&mut self) {
        for row in self.held.iter_mut() {
            row.fill(0);
        }
        for row in self.sustained.iter_mut() {
            row.fill(false);
        }
        for row in self.seq.iter_mut() {
            row.fill(0);
        }
    }

    fn active_channel_for_note(&self, n: usize) -> Option<usize> {
        let mut best: Option<(usize, u64)> = None;
        for slot in 0..CHANNEL_SLOTS {
            if self.held[slot][n] > 0 || self.sustained[slot][n] {
                let s = self.seq[slot][n];
                if best.is_none_or(|(_, bs)| s > bs) {
                    best = Some((slot, s));
                }
            }
        }
        best.map(|(slot, _)| slot)
    }

    #[cfg(test)]
    fn masks(&self) -> [[u32; 4]; CHANNEL_SLOTS] {
        let mut out = [[0u32; 4]; CHANNEL_SLOTS];
        for slot in 0..CHANNEL_SLOTS {
            for n in 0..128usize {
                if self.held[slot][n] > 0 || self.sustained[slot][n] {
                    out[slot][n >> 5] |= 1u32 << (n & 31);
                }
            }
        }
        out
    }
}

static TRACKER: OnceLock<Mutex<Inner>> = OnceLock::new();

fn tracker() -> &'static Mutex<Inner> {
    TRACKER.get_or_init(|| Mutex::new(Inner::default()))
}

pub fn note_on(channel: i8, note: u8) {
    let slot = slot_of(channel);
    if let Ok(mut t) = tracker().lock() {
        t.note_on(slot, note);
    }
}

pub fn note_off(channel: i8, note: u8) {
    let slot = slot_of(channel);
    if let Ok(mut t) = tracker().lock() {
        t.note_off(slot, note);
    }
}

pub fn set_sustain(on: bool) {
    if let Ok(mut t) = tracker().lock() {
        t.set_sustain(on);
    }
}

pub fn all_notes_off() {
    if let Ok(mut t) = tracker().lock() {
        t.clear_notes();
        t.set_sustain(false);
    }
}

pub fn all_sound_off() {
    all_notes_off();
}

fn slot_channel(slot: usize) -> i8 {
    match slot {
        0 => MIDI_INPUT_CHANNEL,
        1 => LEFT_HAND_CHANNEL,
        _ => RIGHT_HAND_CHANNEL,
    }
}

/// Active pitch -> newest triggering channel (when pitches overlap across channels).
pub fn active_channels() -> [Option<i8>; 128] {
    let active: [u8; 128] = tracker()
        .lock()
        .map(|t| {
            std::array::from_fn(|n| match t.active_channel_for_note(n) {
                Some(slot) => slot as u8,
                None => 255,
            })
        })
        .unwrap_or([255u8; 128]);
    std::array::from_fn(|n| match active[n] {
        0..=2 => Some(slot_channel(active[n] as usize)),
        _ => None,
    })
}

/// Last channel that triggered each pitch (for key fade-out colours).
pub fn last_channels() -> [Option<i8>; 128] {
    let last = tracker().lock().map(|t| t.last).unwrap_or([255u8; 128]);
    std::array::from_fn(|n| match last[n] {
        0..=2 => Some(slot_channel(last[n] as usize)),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracker_handles_channels_and_sustain() {
        let mut t = Inner::default();
        let left = slot_of(LEFT_HAND_CHANNEL);
        let right = slot_of(RIGHT_HAND_CHANNEL);
        let midi = slot_of(MIDI_INPUT_CHANNEL);
        assert_eq!((midi, left, right), (0, 1, 2));
        t.note_on(left, 60);
        t.note_on(right, 64);
        let m = t.masks();
        assert_eq!(m[left][60 >> 5] & (1 << (60 & 31)), 1 << (60 & 31));
        assert_eq!(m[right][64 >> 5] & (1 << (64 & 31)), 1 << (64 & 31));

        // Release while sustain is down keeps the note active in its channel.
        t.set_sustain(true);
        t.note_off(left, 60);
        assert_eq!(t.masks()[left][60 >> 5] & (1 << (60 & 31)), 1 << (60 & 31));
        t.set_sustain(false);
        assert_eq!(t.masks()[left][60 >> 5] & (1 << (60 & 31)), 0);
        assert_eq!(t.masks()[right][64 >> 5] & (1 << (64 & 31)), 1 << (64 & 31));

        // Releasing another channel's note while sustain is down keeps it
        // active; lifting sustain clears it too.
        t.set_sustain(true);
        t.note_off(right, 64);
        assert_eq!(t.masks()[right][64 >> 5] & (1 << (64 & 31)), 1 << (64 & 31));
        t.set_sustain(false);
        assert_eq!(t.masks()[right][64 >> 5] & (1 << (64 & 31)), 0);
    }

    #[test]
    fn overlapping_channels_pick_newest_active() {
        let mut t = Inner::default();
        let midi = slot_of(MIDI_INPUT_CHANNEL);
        let left = slot_of(LEFT_HAND_CHANNEL);
        let right = slot_of(RIGHT_HAND_CHANNEL);
        t.note_on(right, 60);
        t.note_on(left, 60);
        assert_eq!(t.active_channel_for_note(60), Some(left));
        t.note_on(midi, 60);
        assert_eq!(t.active_channel_for_note(60), Some(midi));
        t.note_off(midi, 60);
        assert_eq!(t.active_channel_for_note(60), Some(left));
        t.note_off(left, 60);
        assert_eq!(t.active_channel_for_note(60), Some(right));
        t.note_off(right, 60);
        assert_eq!(t.active_channel_for_note(60), None);
    }
}
