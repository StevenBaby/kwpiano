//! Computer-keyboard play input.
//!
//! On Windows the physical keyboard is polled on a dedicated 1 ms thread
//! (`GetAsyncKeyState`) — see `os::windows::keys::runtime`; on Linux the
//! keyboard comes from evdev / egui key events — see `os::linux::keys`.
//! Both feed the same `KeyMap` (VK → note offset / function) and `PlayState`
//! (octave / velocity / key signature per hand), and emit the same
//! `KeyAction`s. The keymap has two hands (input channels 0/1): the main
//! block is hand 0 (left / accompaniment), the numpad + arrows are hand 1
//! (right / melody); each hand has its own octave shift (F5/F6 vs F7/F8) and
//! velocity (F9/F10 vs F11/F12), exactly like FreePiano.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use eframe::egui;

use crate::keymap::{KeyFunc, KeyMap};
use crate::synth::SynthShared;

/// Per-hand octave shift limits (channels are clamped further by the 88-key
/// range check on every note).
pub const OCTAVE_MIN: i32 = -3;
pub const OCTAVE_MAX: i32 = 3;

// Virtual-key codes (Win32 numbering; the shared keymap is keyed by them).
pub const VK_BACK: u16 = 0x08;
pub const VK_TAB: u16 = 0x09;
pub const VK_RETURN: u16 = 0x0D;
pub const VK_PAUSE: u16 = 0x13;
pub const VK_CAPITAL: u16 = 0x14;
pub const VK_ESCAPE: u16 = 0x1B;
pub const VK_SPACE: u16 = 0x20;
pub const VK_PRIOR: u16 = 0x21;
pub const VK_NEXT: u16 = 0x22;
pub const VK_END: u16 = 0x23;
pub const VK_HOME: u16 = 0x24;
pub const VK_LEFT: u16 = 0x25;
pub const VK_UP: u16 = 0x26;
pub const VK_RIGHT: u16 = 0x27;
pub const VK_DOWN: u16 = 0x28;
pub const VK_SNAPSHOT: u16 = 0x2C;
pub const VK_INSERT: u16 = 0x2D;
pub const VK_DELETE: u16 = 0x2E;
pub const VK_0: u16 = 0x30;
pub const VK_1: u16 = 0x31;
pub const VK_2: u16 = 0x32;
pub const VK_3: u16 = 0x33;
pub const VK_4: u16 = 0x34;
pub const VK_5: u16 = 0x35;
pub const VK_6: u16 = 0x36;
pub const VK_7: u16 = 0x37;
pub const VK_8: u16 = 0x38;
pub const VK_9: u16 = 0x39;
pub const VK_A: u16 = 0x41;
pub const VK_B: u16 = 0x42;
pub const VK_C: u16 = 0x43;
pub const VK_D: u16 = 0x44;
pub const VK_E: u16 = 0x45;
pub const VK_F: u16 = 0x46;
pub const VK_G: u16 = 0x47;
pub const VK_H: u16 = 0x48;
pub const VK_I: u16 = 0x49;
pub const VK_J: u16 = 0x4A;
pub const VK_K: u16 = 0x4B;
pub const VK_L: u16 = 0x4C;
pub const VK_M: u16 = 0x4D;
pub const VK_N: u16 = 0x4E;
pub const VK_O: u16 = 0x4F;
pub const VK_P: u16 = 0x50;
pub const VK_Q: u16 = 0x51;
pub const VK_R: u16 = 0x52;
pub const VK_S: u16 = 0x53;
pub const VK_T: u16 = 0x54;
pub const VK_U: u16 = 0x55;
pub const VK_V: u16 = 0x56;
pub const VK_W: u16 = 0x57;
pub const VK_X: u16 = 0x58;
pub const VK_Y: u16 = 0x59;
pub const VK_Z: u16 = 0x5A;
pub const VK_LWIN: u16 = 0x5B;
pub const VK_RWIN: u16 = 0x5C;
pub const VK_APPS: u16 = 0x5D;
pub const VK_NUMPAD0: u16 = 0x60;
pub const VK_NUMPAD1: u16 = 0x61;
pub const VK_NUMPAD2: u16 = 0x62;
pub const VK_NUMPAD3: u16 = 0x63;
pub const VK_NUMPAD4: u16 = 0x64;
pub const VK_NUMPAD5: u16 = 0x65;
pub const VK_NUMPAD6: u16 = 0x66;
pub const VK_NUMPAD7: u16 = 0x67;
pub const VK_NUMPAD8: u16 = 0x68;
pub const VK_NUMPAD9: u16 = 0x69;
pub const VK_MULTIPLY: u16 = 0x6A;
pub const VK_ADD: u16 = 0x6B;
pub const VK_SUBTRACT: u16 = 0x6D;
pub const VK_DECIMAL: u16 = 0x6E;
pub const VK_DIVIDE: u16 = 0x6F;
pub const VK_F1: u16 = 0x70;
pub const VK_F2: u16 = 0x71;
pub const VK_F3: u16 = 0x72;
pub const VK_F4: u16 = 0x73;
pub const VK_F5: u16 = 0x74;
pub const VK_F6: u16 = 0x75;
pub const VK_F7: u16 = 0x76;
pub const VK_F8: u16 = 0x77;
pub const VK_F9: u16 = 0x78;
pub const VK_F10: u16 = 0x79;
pub const VK_F11: u16 = 0x7A;
pub const VK_F12: u16 = 0x7B;
pub const VK_NUMLOCK: u16 = 0x90;
pub const VK_SCROLL: u16 = 0x91;
pub const VK_LSHIFT: u16 = 0xA0;
pub const VK_RSHIFT: u16 = 0xA1;
pub const VK_LCONTROL: u16 = 0xA2;
pub const VK_RCONTROL: u16 = 0xA3;
pub const VK_LMENU: u16 = 0xA4;
pub const VK_RMENU: u16 = 0xA5;
pub const VK_OEM_1: u16 = 0xBA; // ; :
pub const VK_OEM_PLUS: u16 = 0xBB; // = +
pub const VK_OEM_COMMA: u16 = 0xBC; // , <
pub const VK_OEM_MINUS: u16 = 0xBD; // - _
pub const VK_OEM_PERIOD: u16 = 0xBE; // . >
pub const VK_OEM_2: u16 = 0xBF; // / ?
pub const VK_OEM_3: u16 = 0xC0; // ` ~
pub const VK_OEM_4: u16 = 0xDB; // [ {
pub const VK_OEM_5: u16 = 0xDC; // \\ |
pub const VK_OEM_6: u16 = 0xDD; // ] }
pub const VK_OEM_7: u16 = 0xDE; // ' "

/// Synthetic code for the numpad Enter key (Win32 reports both Enters as
/// `VK_RETURN`; the low-level hook splits them into VK_RETURN / VK_NUMENTER).
pub const VK_NUMENTER: u16 = 0xFE;

/// Non-keyboard actions surfaced to the UI (note events go straight into the
/// synth queue). `StateChanged` = octave / velocity of a hand was adjusted by a
/// function key, so the UI should persist the new play state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    StateChanged,
    /// Special keymap function: play / pause / record / stop transport.
    SongPlay,
    SongPause,
    SongRecord,
    SongStop,
    SongPlayPause,
    SongRecordStop,
}

/// Signed semitone transposition for a key-signature code 0..=14
/// (C, Db, D, Eb, E, F, F#, G, Ab, A, Bb, B, C#, Cb, Gb), matching
/// FreePiano's signed key_signature range -4..=7 so flat keys transpose down
/// rather than up an octave (Bb = -2, Ab = -4, A = -3, B/Cb = -1).
pub fn key_sig_semitone(code: i32) -> i32 {
    match code.rem_euclid(15) {
        12 => 1,  // C#
        13 => -1, // Cb
        14 => 6,  // Gb
        8 => -4,  // Ab
        9 => -3,  // A
        10 => -2, // Bb
        11 => -1, // B
        v if v < 12 => v,
        _ => 0,
    }
}

/// Number of computer-keyboard input channels (0 = left hand, 1 = right hand).
pub const CHANNELS: usize = 2;
/// Default number of live FreePiano-style setting groups on first launch.
pub const DEFAULT_GROUP_COUNT: usize = 3;
/// Maximum number of live setting groups (dynamic add/insert/delete).
pub const MAX_GROUPS: usize = 16;

/// One live setting group: independent octave / velocity / key signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayGroupState {
    pub octaves: [i32; CHANNELS],
    pub velocities: [i32; CHANNELS],
    pub key_sig: i32,
}

impl Default for PlayGroupState {
    fn default() -> Self {
        Self {
            octaves: [0; CHANNELS],
            velocities: [100; CHANNELS],
            key_sig: 0,
        }
    }
}

impl PlayGroupState {
    /// Build a group from the two hands shown in the footer; extra channels
    /// start at octave 0 / velocity 127 (FreePiano cleared defaults).
    pub fn from_hands(octaves: [i32; 2], velocities: [i32; 2], key_sig: i32) -> Self {
        let mut g = Self::cleared();
        g.octaves[0] = octaves[0];
        g.octaves[1] = octaves[1];
        g.velocities[0] = velocities[0];
        g.velocities[1] = velocities[1];
        g.key_sig = key_sig;
        g.clamped()
    }

    /// FreePiano's cleared group defaults: octave 0, key signature C, velocity
    /// 127 on all channels.
    pub fn cleared() -> Self {
        Self {
            octaves: [0; CHANNELS],
            velocities: [127; CHANNELS],
            key_sig: 0,
        }
    }

    pub fn clamped(mut self) -> Self {
        for ch in 0..CHANNELS {
            self.octaves[ch] = self.octaves[ch].clamp(OCTAVE_MIN, OCTAVE_MAX);
            self.velocities[ch] = self.velocities[ch].clamp(0, 127);
        }
        self.key_sig = self.key_sig.rem_euclid(15);
        self
    }
}

/// Live play state shared between the UI and the polling thread: per-hand
/// octave shift (input channel 0 = left, 1 = right) and velocity, in
/// FreePiano-style setting groups (F1/F2 switch between them; the Keygroup
/// menu can add/insert/delete/copy/paste/clear groups).
pub struct PlayState {
    oct: [[AtomicI32; CHANNELS]; MAX_GROUPS],
    vel: [[AtomicI32; CHANNELS]; MAX_GROUPS],
    /// Key signature index 0..=11 = C, Db, D, Eb, E, F, F#, G, Ab, A, Bb, B.
    key_sig: [AtomicI32; MAX_GROUPS],
    /// Active group count (1..=MAX_GROUPS).
    count: AtomicUsize,
    group: AtomicUsize,
    /// For each computer-keyboard hand (0 left / 1 right), which input channel
    /// its keymap notes use (default 0 / 1).
    hand_ch: [AtomicU8; 2],
    /// Latched sustain pedal (footer Sustain switch: stays down until toggled off).
    sustain_latch: AtomicBool,
    /// Sustain pedal held with the mouse on the on-screen Esc keycap.
    mouse_sustain: AtomicBool,
}

impl PlayState {
    fn from_groups(groups: &[PlayGroupState], current: usize) -> Self {
        let cleared = PlayGroupState::cleared();
        let mut gs = [cleared; MAX_GROUPS];
        let n = groups.len().clamp(1, MAX_GROUPS);
        for (i, slot) in gs.iter_mut().enumerate().take(n) {
            if let Some(g) = groups.get(i) {
                *slot = g.clamped();
            }
        }
        let oct =
            std::array::from_fn(|gi| std::array::from_fn(|ch| AtomicI32::new(gs[gi].octaves[ch])));
        let vel = std::array::from_fn(|gi| {
            std::array::from_fn(|ch| AtomicI32::new(gs[gi].velocities[ch]))
        });
        let key_sig = std::array::from_fn(|gi| AtomicI32::new(gs[gi].key_sig));
        Self {
            oct,
            vel,
            key_sig,
            count: AtomicUsize::new(n),
            group: AtomicUsize::new(current.min(n - 1)),
            hand_ch: [AtomicU8::new(0), AtomicU8::new(1)],
            sustain_latch: AtomicBool::new(false),
            mouse_sustain: AtomicBool::new(false),
        }
    }

    pub(crate) fn new(oct: [i32; 2], vel: [i32; 2], key_sig: i32) -> Self {
        let base = PlayGroupState::from_hands(oct, vel, key_sig);
        let arr = [base; DEFAULT_GROUP_COUNT];
        Self::from_groups(&arr, 0)
    }

    pub fn group_count(&self) -> usize {
        self.count.load(Ordering::Relaxed).clamp(1, MAX_GROUPS)
    }

    pub fn group_index(&self) -> usize {
        let n = self.group_count();
        self.group.load(Ordering::Relaxed).min(n - 1)
    }

    fn read_slot(&self, gi: usize) -> PlayGroupState {
        PlayGroupState {
            octaves: std::array::from_fn(|ch| self.oct[gi][ch].load(Ordering::Relaxed)),
            velocities: std::array::from_fn(|ch| self.vel[gi][ch].load(Ordering::Relaxed)),
            key_sig: self.key_sig[gi].load(Ordering::Relaxed),
        }
    }

    fn write_slot(&self, gi: usize, g: PlayGroupState) {
        let g = g.clamped();
        for ch in 0..CHANNELS {
            self.oct[gi][ch].store(g.octaves[ch], Ordering::Relaxed);
            self.vel[gi][ch].store(g.velocities[ch], Ordering::Relaxed);
        }
        self.key_sig[gi].store(g.key_sig, Ordering::Relaxed);
    }

    pub fn groups(&self) -> Vec<PlayGroupState> {
        (0..self.group_count())
            .map(|gi| self.read_slot(gi))
            .collect()
    }

    pub fn hand_channels(&self) -> [u8; 2] {
        [
            self.hand_ch[0]
                .load(Ordering::Relaxed)
                .min(CHANNELS as u8 - 1),
            self.hand_ch[1]
                .load(Ordering::Relaxed)
                .min(CHANNELS as u8 - 1),
        ]
    }

    pub fn set_hand_channel(&self, hand: usize, ch: u8) -> bool {
        let hand = hand.min(1);
        let next = ch.min(CHANNELS as u8 - 1);
        if self.hand_ch[hand].swap(next, Ordering::Relaxed) == next {
            return false;
        }
        true
    }

    /// Resolve a keymap note channel (0 = left hand, 1 = right hand) to the
    /// actual input channel selected for that hand.
    pub fn map_channel(&self, ch: u8) -> usize {
        if ch < 2 {
            self.hand_ch[ch as usize]
                .load(Ordering::Relaxed)
                .min(CHANNELS as u8 - 1) as usize
        } else {
            (ch as usize).min(CHANNELS - 1)
        }
    }

    pub fn current_group_state(&self) -> PlayGroupState {
        self.read_slot(self.group_index())
    }

    pub fn set_group_state(&self, idx: usize, g: PlayGroupState) -> bool {
        if idx >= self.group_count() {
            return false;
        }
        if self.read_slot(idx) == g.clamped() {
            return false;
        }
        self.write_slot(idx, g);
        true
    }

    pub fn set_current_group_state(&self, g: PlayGroupState) -> bool {
        self.set_group_state(self.group_index(), g)
    }

    /// Replace the live setting groups (e.g. with an FPM file's embedded
    /// setting groups on open) and select group 0.
    pub fn set_groups(&self, groups: &[PlayGroupState]) -> bool {
        let n = groups.len().clamp(1, MAX_GROUPS);
        for gi in 0..MAX_GROUPS {
            let g = groups
                .get(gi)
                .copied()
                .unwrap_or_else(PlayGroupState::cleared);
            self.write_slot(gi, g);
        }
        self.count.store(n, Ordering::Relaxed);
        self.group.store(0, Ordering::Relaxed);
        true
    }

    pub fn set_group(&self, idx: usize) -> bool {
        if idx >= self.group_count() {
            return false;
        }
        let cur = self.group_index();
        if idx == cur {
            return false;
        }
        self.group.store(idx, Ordering::Relaxed);
        true
    }

    pub fn adjust_group(&self, delta: i32) -> bool {
        let n = self.group_count() as i32;
        let cur = self.group_index();
        let next = (cur as i32 + delta).rem_euclid(n) as usize;
        if next == cur {
            return false;
        }
        self.group.store(next, Ordering::Relaxed);
        true
    }

    /// FreePiano "Add group": append a cleared group and switch to it.
    pub fn add_group(&self) -> usize {
        let n = self.group_count();
        if n >= MAX_GROUPS {
            return self.group_index();
        }
        self.write_slot(n, PlayGroupState::cleared());
        self.count.store(n + 1, Ordering::Relaxed);
        self.group.store(n, Ordering::Relaxed);
        n
    }

    /// FreePiano "Insert group": insert a cleared group at the current index
    /// (following groups shift right) and stay on the new group.
    pub fn insert_group(&self) -> usize {
        let n = self.group_count();
        let cur = self.group_index();
        if n >= MAX_GROUPS {
            return cur;
        }
        for i in (cur..n).rev() {
            let g = self.read_slot(i);
            self.write_slot(i + 1, g);
        }
        self.write_slot(cur, PlayGroupState::cleared());
        self.count.store(n + 1, Ordering::Relaxed);
        cur
    }

    /// FreePiano "Delete group": remove the current group, shifting later
    /// groups left; the active index is clamped to the remaining range.
    pub fn delete_group(&self) -> bool {
        let n = self.group_count();
        if n <= 1 {
            return false;
        }
        let cur = self.group_index();
        for i in cur..n - 1 {
            let g = self.read_slot(i + 1);
            self.write_slot(i, g);
        }
        self.write_slot(n - 1, PlayGroupState::cleared());
        let n2 = n - 1;
        self.count.store(n2, Ordering::Relaxed);
        self.group.store(cur.min(n2 - 1), Ordering::Relaxed);
        true
    }

    pub fn octave(&self, ch: usize) -> i32 {
        let gi = self.group_index();
        let slot = self.read_slot(gi);
        slot.octaves[ch.min(CHANNELS - 1)]
    }

    pub fn velocity(&self, ch: usize) -> i32 {
        let gi = self.group_index();
        let slot = self.read_slot(gi);
        slot.velocities[ch.min(CHANNELS - 1)]
    }

    pub fn adjust_octave(&self, ch: usize, delta: i32) -> bool {
        let cur = self.octave(ch);
        self.set_octave_value(ch, cur + delta)
    }

    pub fn set_octave_value(&self, ch: usize, v: i32) -> bool {
        let gi = self.group_index();
        let slot = &self.oct[gi][ch.min(CHANNELS - 1)];
        let next = v.clamp(OCTAVE_MIN, OCTAVE_MAX);
        if slot.load(Ordering::Relaxed) == next {
            return false;
        }
        slot.store(next, Ordering::Relaxed);
        true
    }

    pub fn adjust_velocity(&self, ch: usize, delta: i32) -> bool {
        let slot = &self.vel[self.group_index()][ch.min(CHANNELS - 1)];
        let cur = slot.load(Ordering::Relaxed);
        let next = (cur + delta).clamp(0, 127);
        if next == cur {
            return false;
        }
        slot.store(next, Ordering::Relaxed);
        true
    }

    pub fn set_velocity(&self, ch: usize, v: i32) -> bool {
        let slot = &self.vel[self.group_index()][ch.min(CHANNELS - 1)];
        let next = v.clamp(0, 127);
        if slot.load(Ordering::Relaxed) == next {
            return false;
        }
        slot.store(next, Ordering::Relaxed);
        true
    }

    /// Reset the current group's velocities to a newly selected keymap's
    /// base velocities.
    pub(crate) fn set_velocities(&self, vels: [u8; 2]) {
        let gi = self.group_index();
        for (i, &v) in vels.iter().enumerate() {
            self.vel[gi][i].store(v.min(127) as i32, Ordering::Relaxed);
        }
    }

    pub fn key_sig(&self) -> i32 {
        self.key_sig[self.group_index()].load(Ordering::Relaxed)
    }

    pub fn adjust_key(&self, delta: i32) -> bool {
        let slot = &self.key_sig[self.group_index()];
        let cur = slot.load(Ordering::Relaxed);
        let cur_semi = key_sig_semitone(cur);
        let next = (cur_semi + delta).rem_euclid(12);
        if next == cur {
            return false;
        }
        slot.store(next, Ordering::Relaxed);
        true
    }

    pub fn set_key(&self, idx: i32) -> bool {
        let slot = &self.key_sig[self.group_index()];
        let next = idx.rem_euclid(15);
        if next == slot.load(Ordering::Relaxed) {
            return false;
        }
        slot.store(next, Ordering::Relaxed);
        true
    }

    pub fn sustain_latched(&self) -> bool {
        self.sustain_latch.load(Ordering::Relaxed)
    }

    pub fn set_sustain_latch(&self, on: bool) -> bool {
        self.sustain_latch.swap(on, Ordering::Relaxed) != on
    }

    pub fn mouse_sustain(&self) -> bool {
        self.mouse_sustain.load(Ordering::Relaxed)
    }

    pub fn set_mouse_sustain(&self, on: bool) {
        self.mouse_sustain.store(on, Ordering::Relaxed);
    }
}

/// Bit set of physical keys currently held down (for per-keycap highlights).
pub(crate) struct PressedKeys {
    bits: [AtomicU64; 4],
}

impl PressedKeys {
    pub(crate) fn new() -> Self {
        Self {
            bits: std::array::from_fn(|_| AtomicU64::new(0)),
        }
    }

    pub(crate) fn clear(&self) {
        for x in &self.bits {
            x.store(0, Ordering::Relaxed);
        }
    }

    pub(crate) fn mask(&self) -> [u64; 4] {
        std::array::from_fn(|i| self.bits[i].load(Ordering::Relaxed))
    }

    pub(crate) fn replace(&self, mask: [u64; 4]) {
        for (x, v) in self.bits.iter().zip(mask) {
            x.store(v, Ordering::Relaxed);
        }
    }

    pub fn is_down(&self, vk: u16) -> bool {
        let i = (vk >> 6) as usize & 3;
        let b = 1u64 << (vk & 63);
        self.bits[i].load(Ordering::Relaxed) & b != 0
    }

    /// Set or clear one key's bit (Linux egui/evdev keyboard keycap highlight).
    #[allow(dead_code)]
    pub(crate) fn set(&self, vk: u16, down: bool) {
        let i = (vk >> 6) as usize & 3;
        let b = 1u64 << (vk & 63);
        let cur = self.bits[i].load(Ordering::Relaxed);
        let next = if down { cur | b } else { cur & !b };
        if next != cur {
            self.bits[i].store(next, Ordering::Relaxed);
        }
    }
}

/// Snapshot of the live computer-keyboard mapping and settings, consumed by
/// FPM playback to translate the song's original key events at runtime.
#[derive(Clone)]
pub struct LiveKeySnapshot {
    pub notes: [Option<(i32, u8)>; 256],
    pub key_sig: i32,
    pub octaves: [i32; 2],
    pub velocities: [i32; 2],
    pub hand_channels: [u8; 2],
}

impl LiveKeySnapshot {
    pub fn build(
        keymap: &KeyMap,
        key_sig: i32,
        octaves: [i32; 2],
        velocities: [i32; 2],
        hand_channels: [u8; 2],
    ) -> Self {
        let mut notes = [None; 256];
        for (&vk, &info) in &keymap.notes {
            if (vk as usize) < notes.len() {
                notes[vk as usize] = Some(info);
            }
        }
        Self {
            notes,
            key_sig,
            octaves,
            velocities,
            hand_channels,
        }
    }
}

/// Keyboard backend thread handle + the active keymap.
pub struct KeyboardEngine {
    state: Arc<PlayState>,
    enabled: Arc<AtomicBool>,
    background_play: Arc<AtomicBool>,
    block_system_hotkeys: Arc<AtomicBool>,
    actions: Receiver<KeyAction>,
    maps: Sender<KeyMap>,
    stop: Arc<AtomicBool>,
    pressed: Arc<PressedKeys>,
    join: Option<JoinHandle<()>>,
    platform: crate::os::keys::Platform,
}

impl KeyboardEngine {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        shared: Arc<SynthShared>,
        ctx: egui::Context,
        enabled: bool,
        keymap: KeyMap,
        octaves: [i32; 2],
        velocities: Option<[u8; 2]>,
        key_sig: i32,
        groups: Option<&[PlayGroupState]>,
        current_group: usize,
    ) -> Self {
        let vels = velocities.unwrap_or(keymap.base_vel);
        let state = Arc::new(match groups {
            Some(gs) => PlayState::from_groups(gs, current_group),
            None => PlayState::new(octaves, [vels[0] as i32, vels[1] as i32], key_sig),
        });
        let enabled = Arc::new(AtomicBool::new(enabled));
        let background_play = Arc::new(AtomicBool::new(false));
        let block_system_hotkeys = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let pressed = Arc::new(PressedKeys::new());
        let (tx, rx) = channel();
        let (map_tx, map_rx) = channel();
        let platform = crate::os::keys::Platform::new(&keymap, &state);
        let join = platform.start(
            shared,
            ctx,
            state.clone(),
            enabled.clone(),
            background_play.clone(),
            block_system_hotkeys.clone(),
            stop.clone(),
            pressed.clone(),
            tx,
            keymap.clone(),
            map_rx,
        );

        Self {
            state,
            enabled,
            background_play,
            block_system_hotkeys,
            actions: rx,
            maps: map_tx,
            stop,
            pressed,
            join: Some(join),
            platform,
        }
    }

    /// True while the physical computer key `vk` is held down (for the
    /// on-screen keycap highlight: only the actually pressed key lights up).
    pub fn is_pressed(&self, vk: u16) -> bool {
        self.pressed.is_down(vk)
    }

    /// Current octave shift for a hand (0 = left / main block, 1 = right / numpad).
    pub fn octave(&self, ch: usize) -> i32 {
        self.state.octave(ch)
    }

    /// Input channels assigned to the left / right computer-keyboard hands.
    pub fn hand_channels(&self) -> [u8; 2] {
        self.state.hand_channels()
    }

    pub fn set_hand_channel(&self, hand: usize, ch: u8) -> bool {
        self.state.set_hand_channel(hand, ch)
    }

    /// Current velocity for a hand.
    pub fn velocity(&self, ch: usize) -> i32 {
        self.state.velocity(ch)
    }

    /// Adjust a hand's octave shift (e.g. from an on-screen function keycap).
    pub fn adjust_octave(&self, ch: usize, delta: i32) -> bool {
        self.state.adjust_octave(ch, delta)
    }

    /// Set a channel's octave shift directly (-3..=3).
    pub fn set_octave(&self, ch: usize, v: i32) -> bool {
        self.state.set_octave_value(ch, v)
    }

    /// Adjust a hand's velocity.
    pub fn adjust_velocity(&self, ch: usize, delta: i32) -> bool {
        self.state.adjust_velocity(ch, delta)
    }

    /// Set a hand's velocity directly (0..=127).
    pub fn set_velocity(&self, ch: usize, v: i32) -> bool {
        self.state.set_velocity(ch, v)
    }

    /// Current key signature index 0..=11 (C, Db, D … B).
    pub fn key_sig(&self) -> i32 {
        self.state.key_sig()
    }

    /// Shift the key signature by `delta` semitones (wraps around 12).
    pub fn adjust_key_sig(&self, delta: i32) -> bool {
        self.state.adjust_key(delta)
    }

    /// Pick an absolute key signature index 0..=11.
    pub fn set_key_sig(&self, idx: i32) -> bool {
        self.state.set_key(idx)
    }

    /// Whether the latched sustain pedal (footer Sustain switch) is on.
    pub fn sustain_latched(&self) -> bool {
        self.state.sustain_latched()
    }

    /// Turn the latched sustain pedal on/off; returns true when it changed.
    pub fn set_sustain_latch(&self, on: bool) -> bool {
        self.state.set_sustain_latch(on)
    }

    /// Mouse-held sustain on the on-screen Esc keycap.
    pub fn set_mouse_sustain(&self, on: bool) {
        self.state.set_mouse_sustain(on);
    }

    /// Current setting-group index (0-based).
    pub fn group(&self) -> usize {
        self.state.group_index()
    }

    pub fn group_count(&self) -> usize {
        self.state.group_count()
    }

    /// Snapshot of all live setting groups.
    pub fn groups(&self) -> Vec<PlayGroupState> {
        self.state.groups()
    }

    /// Current group settings.
    pub fn current_group(&self) -> PlayGroupState {
        self.state.current_group_state()
    }

    /// Replace the current group's settings.
    pub fn set_current_group(&self, g: PlayGroupState) -> bool {
        self.state.set_current_group_state(g)
    }

    /// Switch to a specific group (0-based, ignored when out of range).
    pub fn set_group(&self, idx: usize) -> bool {
        self.state.set_group(idx)
    }

    /// Replace a specific group's octave / velocity / key-signature state.
    pub fn set_group_state(&self, idx: usize, g: PlayGroupState) -> bool {
        self.state.set_group_state(idx, g)
    }

    /// FreePiano keygroup operations.
    pub fn add_group(&self) -> usize {
        self.state.add_group()
    }

    pub fn set_groups(&self, groups: &[PlayGroupState]) -> bool {
        self.state.set_groups(groups)
    }

    pub fn insert_group(&self) -> usize {
        self.state.insert_group()
    }

    pub fn delete_group(&self) -> bool {
        self.state.delete_group()
    }

    /// Switch setting group by +/-N (wraps). Returns true when it changed.
    pub fn adjust_group(&self, delta: i32) -> bool {
        self.state.adjust_group(delta)
    }

    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
    }

    /// Keep computer-keyboard playing while kwpiano is not foreground.
    pub fn set_background_play(&self, on: bool) {
        self.background_play.store(on, Ordering::Relaxed);
    }

    /// Block Windows/system hotkeys while kwpiano is foreground.
    pub fn set_block_system_hotkeys(&self, on: bool) {
        self.block_system_hotkeys.store(on, Ordering::Relaxed);
    }

    /// Swap in a new keymap at runtime (held notes are released first; the
    /// hands' velocities reset to the new map's base velocities).
    pub fn set_keymap(&self, map: KeyMap) {
        self.platform.set_keymap(map.clone());
        let _ = self.maps.send(map);
    }

    pub fn poll(&self) -> Option<KeyAction> {
        self.actions.try_recv().ok()
    }

    /// Per-frame keyboard housekeeping (egui key-event fallback on Linux; a
    /// no-op on Windows where the polling thread handles it).
    pub fn poll_linux(&self, ctx: &egui::Context, shared: &SynthShared) {
        self.platform
            .poll(ctx, &self.enabled, &self.state, shared, &self.pressed);
    }
}

impl Drop for KeyboardEngine {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

/// Lookup tables built from a KeyMap for the keyboard backends.
pub(crate) struct Tables {
    /// vk → (semitone offset from C4, hand channel 0/1)
    pub(crate) note: [Option<(i32, u8)>; 256],
    pub(crate) func: [Option<KeyFunc>; 256],
    pub(crate) watch: Vec<u16>,
}

impl Tables {
    pub(crate) fn build(map: &KeyMap) -> Self {
        let mut note = [None; 256];
        let mut func = [None; 256];
        let mut watch: Vec<u16> = Vec::with_capacity(map.notes.len() + map.funcs.len());
        for (&vk, &info) in &map.notes {
            if (vk as usize) < 256 {
                note[vk as usize] = Some(info);
                if !watch.contains(&vk) {
                    watch.push(vk);
                }
            }
        }
        for (&vk, &f) in &map.funcs {
            if (vk as usize) < 256 {
                func[vk as usize] = Some(f);
                if !watch.contains(&vk) {
                    watch.push(vk);
                }
            }
        }
        watch.sort_unstable();
        Self { note, func, watch }
    }
}

#[cfg(test)]
mod tests {
    use crate::keymap::FuncKind;
    use crate::synth::{NOTE_MAX, NOTE_MIN};
    include!("tests.rs");
}

/// Install the global low-level keyboard hook on the UI thread (winit pumps
/// its messages, so callbacks fire reliably and can block system hotkeys).
pub fn install_keyboard_hook() -> bool {
    crate::os::keys::install()
}

/// Unregister process-wide keyboard raw input so the low-level hook works
/// while kwpiano is the foreground window.
pub fn unregister_raw_keyboard_input() {
    crate::os::keys::unregister_raw_keyboard();
}
