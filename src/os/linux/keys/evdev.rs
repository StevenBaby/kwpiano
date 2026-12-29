//! Linux keyboard input (evdev + egui fallback).
//!
//! On Linux the only portable source of key presses is egui's input events
//! (`egui::Event::Key`), whose `Key` enum merges the numpad digits with the
//! number row. Reading `/dev/input/event*` directly (evdev) gives the real
//! key codes, so numpad keys stay distinct; egui events are the fallback when
//! evdev is unavailable (e.g. inside a sandbox).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};

use crate::keymap::{FuncKind, KeyMap};
use crate::keys::{
    KeyAction, PlayState, PressedKeys, Tables, VK_A, VK_ADD, VK_B, VK_BACK, VK_C, VK_CAPITAL, VK_D,
    VK_DELETE, VK_DOWN, VK_E, VK_END, VK_ESCAPE, VK_F, VK_F1, VK_F2, VK_F3, VK_F4, VK_F5, VK_F6,
    VK_F7, VK_F8, VK_F9, VK_F10, VK_F11, VK_F12, VK_G, VK_H, VK_HOME, VK_I, VK_INSERT, VK_J, VK_K,
    VK_L, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_M, VK_N, VK_NEXT, VK_NUMENTER, VK_NUMLOCK, VK_NUMPAD0,
    VK_NUMPAD1, VK_NUMPAD2, VK_NUMPAD3, VK_NUMPAD4, VK_NUMPAD5, VK_NUMPAD6, VK_NUMPAD7, VK_NUMPAD8,
    VK_NUMPAD9, VK_O, VK_OEM_1, VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7,
    VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_P, VK_PAUSE, VK_PRIOR, VK_Q, VK_R,
    VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_S, VK_SCROLL, VK_SNAPSHOT, VK_SPACE, VK_SUBTRACT,
    VK_T, VK_TAB, VK_U, VK_UP, VK_V, VK_W, VK_X, VK_Y, VK_Z,
};
use crate::synth::{SynthMsg, SynthShared};

/// egui `Key` → Windows virtual-key code (the keymap is keyed by VK).
pub fn egui_key_to_vk(key: eframe::egui::Key) -> Option<u16> {
    use eframe::egui::Key as K;
    Some(match key {
        K::ArrowDown => VK_DOWN,
        K::ArrowLeft => 0x25,  // VK_LEFT
        K::ArrowRight => 0x27, // VK_RIGHT
        K::ArrowUp => VK_UP,
        K::Escape => VK_ESCAPE,
        K::Tab => VK_TAB,
        K::Backspace => VK_BACK,
        K::Enter => VK_RETURN,
        K::Space => VK_SPACE,
        K::Insert => VK_INSERT,
        K::Delete => VK_DELETE,
        K::Home => VK_HOME,
        K::End => VK_END,
        K::PageUp => VK_PRIOR,
        K::PageDown => VK_NEXT,
        K::Comma => VK_OEM_COMMA,
        K::Period => VK_OEM_PERIOD,
        K::Slash => VK_OEM_2,
        K::Semicolon => VK_OEM_1,
        K::Backslash => VK_OEM_5,
        K::OpenBracket => VK_OEM_4,
        K::CloseBracket => VK_OEM_6,
        K::Backtick => VK_OEM_3,
        K::Quote => VK_OEM_7,
        K::Minus => VK_OEM_MINUS,
        K::Equals => VK_OEM_PLUS,
        K::Plus => VK_ADD,
        K::Num0 => 0x30,
        K::Num1 => 0x31,
        K::Num2 => 0x32,
        K::Num3 => 0x33,
        K::Num4 => 0x34,
        K::Num5 => 0x35,
        K::Num6 => 0x36,
        K::Num7 => 0x37,
        K::Num8 => 0x38,
        K::Num9 => 0x39,
        K::A => VK_A,
        K::B => VK_B,
        K::C => VK_C,
        K::D => VK_D,
        K::E => VK_E,
        K::F => VK_F,
        K::G => VK_G,
        K::H => VK_H,
        K::I => VK_I,
        K::J => VK_J,
        K::K => VK_K,
        K::L => VK_L,
        K::M => VK_M,
        K::N => VK_N,
        K::O => VK_O,
        K::P => VK_P,
        K::Q => VK_Q,
        K::R => VK_R,
        K::S => VK_S,
        K::T => VK_T,
        K::U => VK_U,
        K::V => VK_V,
        K::W => VK_W,
        K::X => VK_X,
        K::Y => VK_Y,
        K::Z => VK_Z,
        K::F1 => VK_F1,
        K::F2 => VK_F2,
        K::F3 => VK_F3,
        K::F4 => VK_F4,
        K::F5 => VK_F5,
        K::F6 => VK_F6,
        K::F7 => VK_F7,
        K::F8 => VK_F8,
        K::F9 => VK_F9,
        K::F10 => VK_F10,
        K::F11 => VK_F11,
        K::F12 => VK_F12,
        K::CapsLock => VK_CAPITAL,
        K::NumLock => VK_NUMLOCK,
        K::ScrollLock => 0x91,
        K::PrintScreen => VK_SNAPSHOT,
        K::Pause => VK_PAUSE,
        K::Menu => 0x5D,
        K::ShiftLeft => VK_LSHIFT,
        K::ShiftRight => VK_RSHIFT,
        K::ControlLeft => 0xA2,
        K::ControlRight => 0xA3,
        K::AltLeft => VK_LMENU,
        K::AltRight => VK_RMENU,
        K::SuperLeft => VK_LWIN,
        K::SuperRight => VK_RWIN,
        _ => return None,
    })
}

/// Per-keyboard state living on the UI thread (Linux has no polling thread).
pub struct LinuxKeyboard {
    keymap: KeyMap,
    tables: Tables,
    /// (vk, sounding note, input channel) — same shape as the Windows `held`.
    held: Vec<(u16, u8, i8)>,
    note_refs: [u16; 128],
    sustain_held: bool,
    last_manual_sustain: bool,
    last_sustain_sent: bool,
}

impl LinuxKeyboard {
    pub fn new(keymap: KeyMap, state: &PlayState) -> Self {
        let tables = Tables::build(&keymap);
        Self {
            keymap,
            tables,
            held: Vec::new(),
            note_refs: [0; 128],
            sustain_held: false,
            last_manual_sustain: state.sustain_latched(),
            last_sustain_sent: state.sustain_latched(),
        }
    }

    pub fn set_keymap(&mut self, keymap: KeyMap) {
        self.keymap = keymap;
        self.tables = Tables::build(&self.keymap);
    }

    fn release_all(&mut self, shared: &SynthShared) {
        for (_, n, ch) in self.held.drain(..) {
            crate::synth::channel_notes::note_off(ch, n);
            self.note_refs[n as usize] = self.note_refs[n as usize].saturating_sub(1);
        }
        for (n, count) in self.note_refs.iter_mut().enumerate() {
            if *count > 0 {
                *count = 0;
                shared.send(SynthMsg::NoteOff { note: n as u8 });
            }
        }
    }

    /// Apply one key edge (down/up) for virtual-key code `vk`.
    pub fn on_key(
        &mut self,
        vk: u16,
        down: bool,
        state: &PlayState,
        shared: &SynthShared,
        pressed: &PressedKeys,
        tx: &Sender<KeyAction>,
    ) {
        if down {
            pressed.set(vk, true);
            if let Some(f) = self.tables.func[vk as usize] {
                match f.kind {
                    FuncKind::Sustain => self.sustain_held = true,
                    FuncKind::SustainSwitch => {
                        state.set_sustain_latch(!state.sustain_latched());
                        let _ = tx.send(KeyAction::StateChanged);
                    }
                    FuncKind::KeyUp | FuncKind::KeyDown => {
                        let delta = if f.kind == FuncKind::KeyUp {
                            f.step
                        } else {
                            -f.step
                        };
                        if state.adjust_key(delta) {
                            let _ = tx.send(KeyAction::StateChanged);
                        }
                    }
                    FuncKind::OctUp | FuncKind::OctDown => {
                        let delta = if f.kind == FuncKind::OctUp {
                            f.step
                        } else {
                            -f.step
                        };
                        if state.adjust_octave(f.ch as usize, delta) {
                            let _ = tx.send(KeyAction::StateChanged);
                        }
                    }
                    FuncKind::VelUp | FuncKind::VelDown => {
                        let delta = if f.kind == FuncKind::VelUp {
                            f.step
                        } else {
                            -f.step
                        };
                        if state.adjust_velocity(f.ch as usize, delta) {
                            let _ = tx.send(KeyAction::StateChanged);
                        }
                    }
                    FuncKind::GroupUp | FuncKind::GroupDown => {
                        let delta = if f.kind == FuncKind::GroupUp {
                            f.step
                        } else {
                            -f.step
                        };
                        if state.adjust_group(delta) {
                            let _ = tx.send(KeyAction::StateChanged);
                        }
                    }
                    FuncKind::GroupSet => {
                        if state.set_group(f.step.max(0) as usize) {
                            let _ = tx.send(KeyAction::StateChanged);
                        }
                    }
                    FuncKind::Play => {
                        let _ = tx.send(KeyAction::SongPlay);
                    }
                    FuncKind::Pause => {
                        let _ = tx.send(KeyAction::SongPause);
                    }
                    FuncKind::Record => {
                        let _ = tx.send(KeyAction::SongRecord);
                    }
                    FuncKind::Stop => {
                        let _ = tx.send(KeyAction::SongStop);
                    }
                    FuncKind::PlayPause => {
                        let _ = tx.send(KeyAction::SongPlayPause);
                    }
                    FuncKind::RecordStop => {
                        let _ = tx.send(KeyAction::SongRecordStop);
                    }
                }
            } else if let Some((off, ch)) = self.tables.note[vk as usize] {
                let ch = state.map_channel(ch);
                let ch_id = if ch == 0 {
                    crate::synth::channel_notes::LEFT_HAND_CHANNEL
                } else {
                    crate::synth::channel_notes::RIGHT_HAND_CHANNEL
                };
                let key_code = state.key_sig();
                let key_semi = match key_code.rem_euclid(15) {
                    12 => 1,
                    13 => 11,
                    14 => 6,
                    v if v < 12 => v,
                    _ => 0,
                };
                let n = 60 + state.octave(ch) * 12 + off + key_semi;
                if !(crate::synth::NOTE_MIN as i32..=crate::synth::NOTE_MAX as i32).contains(&n) {
                    return;
                }
                let n = n as u8;
                let vel = state.velocity(ch).clamp(1, 127) as u8;
                crate::synth::channel_notes::note_on(ch_id, n);
                if self.note_refs[n as usize] == 0 {
                    let msg = SynthMsg::NoteOn { note: n, vel };
                    if crate::midi::midi_log_in_enabled() {
                        crate::midi::log_input_msg("PC keyboard", msg, None, None);
                    }
                    shared.send(msg);
                }
                self.note_refs[n as usize] += 1;
                self.held.push((vk, n, ch_id));
            }
        } else {
            pressed.set(vk, false);
            if let Some(f) = self.tables.func[vk as usize] {
                if f.kind == FuncKind::Sustain {
                    self.sustain_held = false;
                }
            } else if let Some(pos) = self.held.iter().position(|&(v, _, _)| v == vk) {
                let (_, n, ch) = self.held.swap_remove(pos);
                crate::synth::channel_notes::note_off(ch, n);
                self.note_refs[n as usize] = self.note_refs[n as usize].saturating_sub(1);
                if self.note_refs[n as usize] == 0 {
                    let msg = SynthMsg::NoteOff { note: n };
                    if crate::midi::midi_log_in_enabled() {
                        crate::midi::log_input_msg("PC keyboard", msg, None, None);
                    }
                    shared.send(msg);
                }
            }
        }
    }

    /// Send the sustain pedal state when it changed (physical Esc / footer latch).
    pub fn flush_sustain(&mut self, state: &PlayState, shared: &SynthShared) {
        let manual = self.sustain_held || state.mouse_sustain();
        if self.last_manual_sustain && !manual && state.sustain_latched() {
            shared.pulse_sustain_off();
            crate::midi::log_input_msg(
                "PC keyboard",
                SynthMsg::Sustain(false),
                None,
                Some("off (locked)"),
            );
        }
        self.last_manual_sustain = manual;
        let eff = manual || state.sustain_latched();
        if eff != self.last_sustain_sent {
            self.last_sustain_sent = eff;
            crate::midi::log_input_msg("PC keyboard", SynthMsg::Sustain(eff), None, None);
            shared.send(SynthMsg::Sustain(eff));
        }
    }

    pub fn release(&mut self, shared: &SynthShared) {
        self.release_all(shared);
        self.sustain_held = false;
    }

    pub fn keymap(&self) -> &KeyMap {
        &self.keymap
    }
}

/// evdev key code → Windows virtual-key code.
pub fn evdev_key_to_vk(code: u16) -> Option<u16> {
    Some(match code {
        1 => VK_ESCAPE,
        2 => 0x31,
        3 => 0x32,
        4 => 0x33,
        5 => 0x34,
        6 => 0x35,
        7 => 0x36,
        8 => 0x37,
        9 => 0x38,
        10 => 0x39,
        11 => 0x30,
        12 => VK_OEM_MINUS,
        13 => VK_OEM_PLUS,
        14 => VK_BACK,
        15 => VK_TAB,
        16 => VK_Q,
        17 => VK_W,
        18 => VK_E,
        19 => VK_R,
        20 => VK_T,
        21 => VK_Y,
        22 => VK_U,
        23 => VK_I,
        24 => VK_O,
        25 => VK_P,
        26 => VK_OEM_4,
        27 => VK_OEM_6,
        28 => VK_RETURN,
        29 => 0xA2,
        30 => VK_A,
        31 => VK_S,
        32 => VK_D,
        33 => VK_F,
        34 => VK_G,
        35 => VK_H,
        36 => VK_J,
        37 => VK_K,
        38 => VK_L,
        39 => VK_OEM_1,
        40 => VK_OEM_7,
        41 => VK_OEM_3,
        42 => VK_LSHIFT,
        43 => VK_OEM_5,
        44 => VK_Z,
        45 => VK_X,
        46 => VK_C,
        47 => VK_V,
        48 => VK_B,
        49 => VK_N,
        50 => VK_M,
        51 => VK_OEM_COMMA,
        52 => VK_OEM_PERIOD,
        53 => VK_OEM_2,
        54 => VK_RSHIFT,
        55 => 0x6A,
        56 => VK_LMENU,
        57 => VK_SPACE,
        58 => VK_CAPITAL,
        59 => VK_F1,
        60 => VK_F2,
        61 => VK_F3,
        62 => VK_F4,
        63 => VK_F5,
        64 => VK_F6,
        65 => VK_F7,
        66 => VK_F8,
        67 => VK_F9,
        68 => VK_F10,
        87 => VK_F11,
        88 => VK_F12,
        71 => VK_NUMPAD7,
        72 => VK_NUMPAD8,
        73 => VK_NUMPAD9,
        69 => VK_NUMLOCK,
        70 => VK_SCROLL,
        74 => VK_SUBTRACT,
        75 => VK_NUMPAD4,
        76 => VK_NUMPAD5,
        77 => VK_NUMPAD6,
        78 => VK_ADD,
        79 => VK_NUMPAD1,
        80 => VK_NUMPAD2,
        81 => VK_NUMPAD3,
        82 => VK_NUMPAD0,
        83 => 0x6E, // VK_DECIMAL
        96 => VK_NUMENTER,
        97 => 0xA3, // VK_RCONTROL
        98 => 0x6F, // VK_DIVIDE
        99 => VK_SNAPSHOT,
        100 => VK_RMENU,
        102 => VK_HOME,
        103 => VK_UP,
        104 => VK_PRIOR,
        105 => 0x25, // VK_LEFT
        106 => 0x27, // VK_RIGHT
        107 => VK_END,
        108 => VK_DOWN,
        109 => VK_NEXT,
        110 => VK_INSERT,
        111 => VK_DELETE,
        119 => VK_PAUSE,
        125 => VK_LWIN,
        126 => VK_RWIN,
        127 => 0x5D, // VK_APPS
        _ => return None,
    })
}

/// Global evdev keyboard reader thread (reads `/dev/input/event*` via libc).
pub fn evdev_thread(
    stop: Arc<AtomicBool>,
    enabled: Arc<AtomicBool>,
    shared: Arc<SynthShared>,
    state: Arc<PlayState>,
    pressed: Arc<PressedKeys>,
    tx: Sender<KeyAction>,
    keymap_rx: Receiver<KeyMap>,
    active_flag: Arc<AtomicBool>,
    initial_keymap: KeyMap,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let Some((fd, name)) = open_keyboard() else {
            crate::log::log("linux keyboard: evdev unavailable; using egui key events");
            return;
        };
        crate::log::log(format!("evdev: reading keyboard {name}"));
        active_flag.store(true, Ordering::Relaxed);
        let mut kb = LinuxKeyboard::new(initial_keymap, &state);
        let mut mask = [0u64; 4];
        let mut poll_fds = [libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        }];
        while !stop.load(Ordering::Relaxed) {
            if let Ok(new_map) = keymap_rx.try_recv() {
                kb.release(&shared);
                mask = [0u64; 4];
                pressed.replace(mask);
                kb.set_keymap(new_map);
            }
            let n = unsafe { libc::poll(poll_fds.as_mut_ptr(), 1, 20) };
            if n <= 0 {
                continue;
            }
            let mut ev = InputEvent {
                _tv_sec: 0,
                _tv_usec: 0,
                kind: 0,
                code: 0,
                value: 0,
            };
            let size = std::mem::size_of::<InputEvent>() as isize;
            let got = unsafe {
                libc::read(
                    fd,
                    &mut ev as *mut InputEvent as *mut libc::c_void,
                    size as usize,
                )
            };
            if got != size {
                continue;
            }
            if ev.kind != EV_KEY {
                continue;
            }
            // value: 0 = release, 1 = press, 2 = auto-repeat (ignored).
            let down = match ev.value {
                0 => false,
                1 => true,
                _ => continue,
            };
            let Some(vk) = evdev_key_to_vk(ev.code) else {
                continue;
            };
            let active = enabled.load(Ordering::Relaxed) && !crate::song::input_locked();
            if down && active {
                mask[(vk >> 6) as usize & 3] |= 1u64 << (vk & 63);
            } else if !down {
                mask[(vk >> 6) as usize & 3] &= !(1u64 << (vk & 63));
            }
            pressed.replace(mask);
            if active {
                kb.on_key(vk, down, &state, &shared, &pressed, &tx);
                kb.flush_sustain(&state, &shared);
            }
        }
        kb.release(&shared);
        unsafe {
            libc::close(fd);
        }
    })
}

/// Open the first readable `/dev/input/event*` device that is a keyboard.
fn open_keyboard() -> Option<(i32, String)> {
    use std::os::fd::AsRawFd;
    let dir = std::fs::read_dir("/dev/input").ok()?;
    let mut paths: Vec<_> = dir
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("event"))
        })
        .collect();
    paths.sort();
    for path in paths {
        let Ok(f) = std::fs::OpenOptions::new().read(true).open(&path) else {
            continue;
        };
        let fd = f.as_raw_fd();
        let mut bits = [0u8; (KEY_MAX + 7) / 8];
        let rc = unsafe { libc::ioctl(fd, eviocgbit(EV_KEY, bits.len()) as _, bits.as_mut_ptr()) };
        if rc < 0 {
            continue;
        }
        let has_key = |code: usize| -> bool { bits[code / 8] & (1 << (code % 8)) != 0 };
        // A = 30, Space = 57, Enter = 28, Q = 16 → a real keyboard, not a mouse.
        if has_key(30) && has_key(57) && has_key(28) && has_key(16) {
            let raw = unsafe { libc::dup(fd) };
            if raw < 0 {
                continue;
            }
            // Non-blocking so the thread can also poll `stop`.
            let flags = unsafe { libc::fcntl(raw, libc::F_GETFL) };
            unsafe { libc::fcntl(raw, libc::F_SETFL, flags | libc::O_NONBLOCK) };
            return Some((raw, path.display().to_string()));
        }
    }
    None
}

/// One `struct input_event` from `/dev/input/event*` (64-bit Linux layout).
#[repr(C)]
#[derive(Clone, Copy)]
struct InputEvent {
    _tv_sec: libc::c_long,
    _tv_usec: libc::c_long,
    kind: u16,
    code: u16,
    value: i32,
}

/// `EVIOCGBIT(ev, len)` from <linux/input.h>: _IOC(_IOC_READ, 'E', 0x20+ev, len).
fn eviocgbit(ev: u16, len: usize) -> libc::c_ulong {
    const IOC_READ: u32 = 2;
    ((IOC_READ << 30) | ((len as u32) << 16) | ((b'E' as u32) << 8) | (0x20 + ev as u32))
        as libc::c_ulong
}

const EV_KEY: u16 = 1;
/// `KEY_MAX` from input-event-codes.h.
const KEY_MAX: usize = 0x2ff;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn egui_keys_map_to_the_same_vks_as_the_default_keymap() {
        // The bundled kwpiano.map is keyed by Windows VKs.
        let map = crate::keymap::kwpiano_map();
        let a = egui_key_to_vk(eframe::egui::Key::A).unwrap();
        assert!(map.notes.contains_key(&a), "A should map to a note");
        let z = egui_key_to_vk(eframe::egui::Key::Z).unwrap();
        assert!(map.notes.contains_key(&z));
        let arrow = egui_key_to_vk(eframe::egui::Key::ArrowLeft).unwrap();
        assert!(map.notes.contains_key(&arrow));
        let f1 = egui_key_to_vk(eframe::egui::Key::F1).unwrap();
        assert!(map.funcs.contains_key(&f1) || map.notes.contains_key(&f1));
    }

    #[test]
    fn evdev_numpad_keys_map_to_distinct_vks() {
        use crate::keys::{VK_NUMLOCK, VK_SCROLL, VK_SUBTRACT};
        assert_eq!(evdev_key_to_vk(69), Some(VK_NUMLOCK));
        assert_eq!(evdev_key_to_vk(70), Some(VK_SCROLL));
        assert_eq!(evdev_key_to_vk(74), Some(VK_SUBTRACT));
        assert_eq!(evdev_key_to_vk(96), Some(VK_NUMENTER));
        assert_eq!(evdev_key_to_vk(82), Some(VK_NUMPAD0));
        // numpad 1..9 map to VK_NUMPAD1..9 (79,80,81 = 1,2,3 … 71,72,73 = 7,8,9)
        assert_eq!(evdev_key_to_vk(79), Some(VK_NUMPAD1));
        assert_eq!(evdev_key_to_vk(73), Some(VK_NUMPAD9));
    }

    #[test]
    fn on_key_sets_and_clears_the_pressed_keycap_bit() {
        use crate::keys::{PlayState, PressedKeys, VK_A};
        let map = crate::keymap::kwpiano_map();
        let state = PlayState::new([0, 0], [100, 100], 0);
        let shared = crate::synth::SynthShared::new();
        let pressed = PressedKeys::new();
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut kb = LinuxKeyboard::new(map, &state);
        kb.on_key(VK_A, true, &state, &shared, &pressed, &tx);
        assert!(
            pressed.is_down(VK_A),
            "key down must light the on-screen keycap"
        );
        kb.on_key(VK_A, false, &state, &shared, &pressed, &tx);
        assert!(!pressed.is_down(VK_A));
    }

    #[test]
    fn input_event_layout_matches_linux_64bit() {
        assert_eq!(std::mem::size_of::<InputEvent>(), 24);
        let raw: [u8; 24] = [
            0, 0, 0, 0, 0, 0, 0, 0, // tv_sec
            0, 0, 0, 0, 0, 0, 0, 0, // tv_usec
            1, 0, // type = EV_KEY
            30, 0, // code = KEY_A
            1, 0, 0, 0, // value = 1 (press)
        ];
        let ev: InputEvent = unsafe { std::ptr::read(raw.as_ptr() as *const InputEvent) };
        assert_eq!(ev.kind, 1);
        assert_eq!(ev.code, 30);
        assert_eq!(ev.value, 1);
    }
}
