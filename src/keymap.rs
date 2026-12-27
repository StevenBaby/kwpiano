//! kwpiano `.map` keymap files (FreePiano-compatible format): parser, bundled maps and user keymap folder.
//!
//! The format (keymap/kwpiano.map) is a plain-text file:
//!
//! ```text
//! FreePiano 2.0
//! Velocity In_0 80          (also: "Velocity 0 80", "Velocity 0 Set 100")
//! Velocity In_1 100
//! key       <keyname> NoteOn <channel> <note>      e.g. key q NoteOn 0 c4
//! keydown   <keyname> Sustain ...                  hold = sustain pedal
//! keydown   <keyname> Octshift <ch> Inc|Dec <n>    octave up / down
//! keydown   <keyname> KeySignature Inc|Dec <n>       key signature (C, Db … B)
//! label     space FreePiano                        ignored
//! ```
//!
//! Bundled maps live in `src/keymap/` (embedded in the exe). On first start they
//! live in `<data dir>\keymap\` (program directory, or APPDATA fallback), which is what the app actually
//! loads from: edit those files or drop in new `.map` files to customise the
//! computer-keyboard mapping.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::keys::*;

/// What a FreePiano function key (F5–F12, Esc, …) does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FuncKind {
    /// Key signature up / down (F3 / F4; 12 keys C, Db, D … B).
    KeyUp,
    KeyDown,
    OctUp,
    OctDown,
    VelUp,
    VelDown,
    /// Hold-to-sustain: pedal down while held, released on key up.
    Sustain,
    /// Toggle the latched sustain switch on each key press (FreePiano
    /// `Sustain In_0 Flip 127`).
    SustainSwitch,
    /// Switch setting group forward (F1, `Group Inc`).
    GroupUp,
    /// Switch setting group backward (F2, `Group Dec`).
    GroupDown,
    /// Jump to a specific setting group (`Group Set N`); `step` is the target
    /// 0-based group index.
    GroupSet,
    /// Transport: play / resume (recorded special key).
    Play,
    /// Transport: pause / resume.
    Pause,
    /// Transport: start / stop recording.
    Record,
    /// Transport: stop playback / recording.
    Stop,
    /// Toggle play / pause (resume from pause, otherwise play last song).
    PlayPause,
    /// Toggle record / stop (start recording, stop & save while recording).
    RecordStop,
}

/// One parsed function key action: which hand (input channel 0 = left /
/// 1 = right) it affects, what it does and the Inc/Dec step from the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyFunc {
    pub kind: FuncKind,
    pub ch: u8,
    pub step: i32,
}

/// One parsed keymap: virtual-key code → (note offset from C4, hand channel)
/// plus virtual-key code → function action. `base_vel` holds the initial
/// per-hand velocities from the map's `Velocity In_0 / In_1` lines.
#[derive(Clone, Debug)]
pub struct KeyMap {
    pub name: String,
    /// True when loaded from the `<data dir>\keymap` folder.
    pub user: bool,
    pub notes: HashMap<u16, (i32, u8)>,
    pub funcs: HashMap<u16, KeyFunc>,
    pub base_vel: [u8; 2],
}

impl Default for KeyMap {
    fn default() -> Self {
        Self {
            name: String::new(),
            user: false,
            notes: HashMap::new(),
            funcs: HashMap::new(),
            base_vel: [100, 100],
        }
    }
}

impl KeyMap {
    pub fn note_info(&self, vk: u16) -> Option<(i32, u8)> {
        self.notes.get(&vk).copied()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn base_offset(&self, vk: u16) -> Option<i32> {
        self.notes.get(&vk).map(|&(off, _)| off)
    }

    pub fn func(&self, vk: u16) -> Option<KeyFunc> {
        self.funcs.get(&vk).copied()
    }

    /// Parse a FreePiano `.map` file. Unknown lines and actions are ignored;
    /// malformed note/key lines are skipped. Fails only if no note key at all
    /// could be parsed.
    pub fn parse(name: &str, text: &str) -> Result<KeyMap, String> {
        let mut map = KeyMap {
            name: name.to_string(),
            user: false,
            notes: HashMap::new(),
            funcs: HashMap::new(),
            base_vel: [100, 100],
        };
        let mut vels = [100u8, 100u8];
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.is_empty() {
                continue;
            }
            match parts[0].to_ascii_lowercase().as_str() {
                "velocity" => {
                    // Velocity In_0 80 | Velocity 0 80 | Velocity 0 Set 100
                    if parts.len() >= 3 {
                        let ch_tok = parts[1];
                        let ch = ch_tok
                            .strip_prefix("In_")
                            .or_else(|| ch_tok.strip_prefix("in_"))
                            .unwrap_or(ch_tok);
                        if let Ok(ch) = ch.parse::<usize>() {
                            if ch < vels.len() {
                                if let Ok(v) = parts[parts.len() - 1].parse::<u8>() {
                                    vels[ch] = v.min(127);
                                }
                            }
                        }
                    }
                }
                "key" => {
                    // key <keyname> NoteOn <channel> <note>
                    if parts.len() >= 5 && parts[2].eq_ignore_ascii_case("NoteOn") {
                        let Some(vk) = vk_from_name(parts[1]) else {
                            continue;
                        };
                        let ch = parts[3]
                            .parse::<usize>()
                            .unwrap_or(0)
                            .min(crate::keys::CHANNELS - 1) as u8;
                        let Some(off) = note_offset(parts[4]) else {
                            continue;
                        };
                        map.notes.insert(vk, (off, ch));
                        map.funcs.remove(&vk);
                    }
                }
                "keydown" => {
                    // keydown <key> Sustain … | keydown <key> Octshift <ch> Inc|Dec <n>
                    // keydown <key> Velocity <ch> Inc|Dec <n> (also FreePiano's
                    // "KeyboardVeolcity" typo in older maps)
                    if parts.len() >= 3 {
                        let Some(vk) = vk_from_name(parts[1]) else {
                            continue;
                        };
                        let action = parts[2].to_ascii_lowercase();
                        if action == "sustain" {
                            let is_flip =
                                parts.iter().skip(3).any(|t| t.eq_ignore_ascii_case("flip"));
                            map.funcs.insert(
                                vk,
                                KeyFunc {
                                    kind: if is_flip {
                                        FuncKind::SustainSwitch
                                    } else {
                                        FuncKind::Sustain
                                    },
                                    ch: 0,
                                    step: 0,
                                },
                            );
                        } else if action == "play" {
                            map.funcs.insert(
                                vk,
                                KeyFunc {
                                    kind: FuncKind::Play,
                                    ch: 0,
                                    step: 0,
                                },
                            );
                        } else if action == "pause" {
                            map.funcs.insert(
                                vk,
                                KeyFunc {
                                    kind: FuncKind::Pause,
                                    ch: 0,
                                    step: 0,
                                },
                            );
                        } else if action == "record" || action == "rec" {
                            map.funcs.insert(
                                vk,
                                KeyFunc {
                                    kind: FuncKind::Record,
                                    ch: 0,
                                    step: 0,
                                },
                            );
                        } else if action == "stop" {
                            map.funcs.insert(
                                vk,
                                KeyFunc {
                                    kind: FuncKind::Stop,
                                    ch: 0,
                                    step: 0,
                                },
                            );
                        } else if action == "playpause" || action == "play_pause" {
                            map.funcs.insert(
                                vk,
                                KeyFunc {
                                    kind: FuncKind::PlayPause,
                                    ch: 0,
                                    step: 0,
                                },
                            );
                        } else if action == "recordstop" || action == "record_stop" {
                            map.funcs.insert(
                                vk,
                                KeyFunc {
                                    kind: FuncKind::RecordStop,
                                    ch: 0,
                                    step: 0,
                                },
                            );
                        } else if action == "group" {
                            // keydown F1 Group Inc 1  /  F2 Group Dec 1  /
                            // keydown F5 Group Set 2
                            let mut is_inc = None;
                            let mut set_target: Option<i32> = None;
                            let mut set_mode = false;
                            let mut step = 1i32;
                            for t in parts.iter().skip(3) {
                                if t.eq_ignore_ascii_case("inc") {
                                    is_inc = Some(true);
                                    set_mode = false;
                                } else if t.eq_ignore_ascii_case("dec") {
                                    is_inc = Some(false);
                                    set_mode = false;
                                } else if t.eq_ignore_ascii_case("set") {
                                    set_mode = true;
                                } else if let Ok(v) = t.parse::<i32>() {
                                    if set_mode {
                                        set_target = Some(v.max(0));
                                    } else {
                                        step = v.abs().max(1);
                                    }
                                }
                            }
                            if let Some(target) = set_target {
                                map.funcs.insert(
                                    vk,
                                    KeyFunc {
                                        kind: FuncKind::GroupSet,
                                        ch: 0,
                                        step: target,
                                    },
                                );
                            } else if let Some(inc) = is_inc {
                                let kind = if inc {
                                    FuncKind::GroupUp
                                } else {
                                    FuncKind::GroupDown
                                };
                                map.funcs.insert(vk, KeyFunc { kind, ch: 0, step });
                            }
                        } else if action == "keysignature" {
                            // keydown F3 KeySignature Inc 1  (no channel token)
                            let mut is_inc = None;
                            let mut step = 1i32;
                            for t in parts.iter().skip(3) {
                                if t.eq_ignore_ascii_case("inc") {
                                    is_inc = Some(true);
                                } else if t.eq_ignore_ascii_case("dec") {
                                    is_inc = Some(false);
                                } else if let Ok(v) = t.parse::<i32>() {
                                    step = v.max(1);
                                }
                            }
                            if let Some(inc) = is_inc {
                                let kind = if inc {
                                    FuncKind::KeyUp
                                } else {
                                    FuncKind::KeyDown
                                };
                                map.funcs.insert(vk, KeyFunc { kind, ch: 0, step });
                            }
                        } else if action == "octshift"
                            || action == "velocity"
                            || action == "keyboardveolcity"
                        {
                            let ch = parts
                                .get(3)
                                .map(|t| parse_channel(t))
                                .unwrap_or(0)
                                .min(crate::keys::CHANNELS as u8 - 1);
                            let mut is_inc = None;
                            let mut step = 1i32;
                            for t in parts.iter().skip(3) {
                                if t.eq_ignore_ascii_case("inc") {
                                    is_inc = Some(true);
                                } else if t.eq_ignore_ascii_case("dec") {
                                    is_inc = Some(false);
                                } else if let Ok(v) = t.parse::<i32>() {
                                    // Last numeric token is the Inc/Dec amount.
                                    step = v.max(1);
                                }
                            }
                            let Some(inc) = is_inc else { continue };
                            let kind = match (action == "octshift", inc) {
                                (true, true) => FuncKind::OctUp,
                                (true, false) => FuncKind::OctDown,
                                (false, true) => FuncKind::VelUp,
                                (false, false) => FuncKind::VelDown,
                            };
                            map.funcs.insert(vk, KeyFunc { kind, ch, step });
                        }
                    }
                }
                _ => {} // "FreePiano 2.0", Sustain, label, ...
            }
        }
        if map.notes.is_empty() {
            return Err(format!("keymap '{name}' has no note keys"));
        }
        map.base_vel = vels;
        Ok(map)
    }
}

/// Parse a channel token: `0`, `1` or `In_0`, `In_1`.
fn parse_channel(tok: &str) -> u8 {
    let t = tok
        .strip_prefix("In_")
        .or_else(|| tok.strip_prefix("in_"))
        .unwrap_or(tok);
    t.parse::<u8>().unwrap_or(0)
}

/// Windows virtual-key code for a FreePiano key name (case-insensitive).
pub fn vk_from_name(name: &str) -> Option<u16> {
    let n = name.to_ascii_lowercase();
    let vk = match n.as_str() {
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "num0" => VK_NUMPAD0,
        "num1" => VK_NUMPAD1,
        "num2" => VK_NUMPAD2,
        "num3" => VK_NUMPAD3,
        "num4" => VK_NUMPAD4,
        "num5" => VK_NUMPAD5,
        "num6" => VK_NUMPAD6,
        "num7" => VK_NUMPAD7,
        "num8" => VK_NUMPAD8,
        "num9" => VK_NUMPAD9,
        "num." => VK_DECIMAL,
        "numenter" => VK_NUMENTER,
        "num+" => VK_ADD,
        "num-" => VK_SUBTRACT,
        "num*" => VK_MULTIPLY,
        "num/" => VK_DIVIDE,
        "numlock" => VK_NUMLOCK,
        "delete" | "del" => VK_DELETE,
        "end" => VK_END,
        "pgdn" | "pagedown" => VK_NEXT,
        "insert" | "ins" => VK_INSERT,
        "home" => VK_HOME,
        "pgup" | "pageup" => VK_PRIOR,
        "caps" | "capslock" => VK_CAPITAL,
        "tab" => VK_TAB,
        "enter" => VK_RETURN,
        "back" | "backspace" => VK_BACK,
        "space" => VK_SPACE,
        "shift" | "lshift" => VK_LSHIFT,
        "rshift" => VK_RSHIFT,
        "ctrl" | "lctrl" => VK_LCONTROL,
        "rctrl" => VK_RCONTROL,
        "alt" | "lalt" => VK_LMENU,
        "ralt" => VK_RMENU,
        "win" | "lwin" => VK_LWIN,
        "rwin" => VK_RWIN,
        "menu" | "apps" => VK_APPS,
        "escape" | "esc" => VK_ESCAPE,
        "printscreen" | "prtsc" => VK_SNAPSHOT,
        "scrolllock" | "scrlock" => VK_SCROLL,
        "pause" => VK_PAUSE,
        "`" => VK_OEM_3,
        "-" => VK_OEM_MINUS,
        "=" => VK_OEM_PLUS,
        "[" => VK_OEM_4,
        "]" => VK_OEM_6,
        "\\" => VK_OEM_5,
        ";" => VK_OEM_1,
        "'" => VK_OEM_7,
        "," => VK_OEM_COMMA,
        "." => VK_OEM_PERIOD,
        "/" => VK_OEM_2,
        _ => {
            // F1..F12
            if let Some(rest) = n.strip_prefix('f') {
                if let Ok(num) = rest.parse::<u16>() {
                    if (1..=12).contains(&num) {
                        return Some(VK_F1 + num - 1);
                    }
                }
            }
            // Letters a-z and digits 0-9 (single character).
            let mut chars = n.chars();
            let c = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            if c.is_ascii_lowercase() {
                VK_A + (c as u16 - 'a' as u16)
            } else if c.is_ascii_digit() {
                VK_0 + (c as u16 - '0' as u16)
            } else {
                return None;
            }
        }
    };
    Some(vk)
}

/// Parse a FreePiano note name (`c4`, `c#2`, `A#5`, …) to semitones from C4.
pub fn note_offset(name: &str) -> Option<i32> {
    let mut it = name.chars();
    let letter = it.next()?.to_ascii_lowercase();
    let base = match letter {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None,
    };
    let rest: String = it.collect();
    let (sharp, num) = match rest.strip_prefix('#') {
        Some(r) => (1, r),
        None => (0, rest.as_str()),
    };
    let octave: i32 = num.parse().ok()?;
    // Scientific pitch: C4 = MIDI 60.
    let midi = 12 * (octave + 1) + base + sharp;
    Some(midi - 60)
}

/// The bundled maps (copied from `src/keymap/`, FreePiano 2.0 format).
pub const BUNDLED_MAPS: &[(&str, &str)] = &[
    ("kwpiano", include_str!("keymap/kwpiano.map")),
    ("freepiano", include_str!("keymap/freepiano.map")),
    ("flashpiano", include_str!("keymap/flashpiano.map")),
    ("idreampiano", include_str!("keymap/idreampiano.map")),
];

/// `<data dir>\keymap` (program directory, or APPDATA fallback).
pub fn user_keymap_dir() -> Option<PathBuf> {
    Some(crate::paths::keymap_dir())
}

/// Create the user keymap folder if needed. Built-in maps live inside the app
/// and are never copied here — this folder is only for user keymaps.
pub fn ensure_user_keymap_dir() -> Option<PathBuf> {
    let dir = user_keymap_dir()?;
    let _ = std::fs::create_dir_all(&dir);
    Some(dir)
}

/// True when `name` is one of the built-in map names (kwpiano / freepiano /
/// flashpiano / idreampiano). Older versions seeded copies of these into the
/// user folder; they are not custom keymaps and are removed so only custom
/// maps live there.
fn is_bundled_name(name: &str) -> bool {
    BUNDLED_MAPS
        .iter()
        .any(|(n, _)| n.eq_ignore_ascii_case(name))
}

/// Parse only the bundled maps (no filesystem IO) — used for the very first
/// frame so the window can appear before disk IO runs.
pub fn bundled_maps() -> Vec<KeyMap> {
    let mut maps = Vec::with_capacity(BUNDLED_MAPS.len());
    for (name, text) in BUNDLED_MAPS {
        match KeyMap::parse(name, text) {
            Ok(m) => maps.push(m),
            Err(e) => crate::log::log(format!("bundled keymap {name} invalid: {e}")),
        }
    }
    maps
}

/// All available maps: the built-in ones, plus custom `.map` files found in the
/// user keymap folder (sorted by name). Files using a built-in map name left
/// there by older versions are deleted so only custom maps remain.
pub fn available_maps() -> Vec<KeyMap> {
    let mut maps: Vec<KeyMap> = bundled_maps();
    let Some(dir) = user_keymap_dir().filter(|d| d.is_dir()) else {
        return maps;
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|it| {
            it.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("map")))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    for path in files {
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("custom")
            .to_string();
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if is_bundled_name(&name) {
            // Stale auto-seeded copy of a built-in map: remove it from the
            // user folder so only custom keymaps live there.
            let _ = std::fs::remove_file(&path);
            crate::log::log(format!(
                "keymap: removed built-in copy {name}.map from user dir"
            ));
            continue;
        }
        match KeyMap::parse(&name, &text) {
            Ok(mut m) => {
                m.user = true;
                if let Some(pos) = maps
                    .iter()
                    .position(|x| x.name.eq_ignore_ascii_case(&m.name))
                {
                    maps[pos] = m;
                } else {
                    maps.push(m);
                }
            }
            Err(e) => crate::log::log(format!("keymap {name}.map skipped: {e}")),
        }
    }
    maps
}

/// Pick the map called `name` (case-insensitive) from `maps`, else the first
/// map (preferring kwpiano, else whatever exists).
pub fn pick_map<'a>(maps: &'a [KeyMap], name: Option<&str>) -> Option<&'a KeyMap> {
    if let Some(n) = name {
        if let Some(m) = maps.iter().find(|m| m.name.eq_ignore_ascii_case(n)) {
            return Some(m);
        }
    }
    maps.iter()
        .find(|m| m.name.eq_ignore_ascii_case("kwpiano"))
        .or_else(|| maps.first())
}

/// The bundled kwpiano default map (used by tests / fallback).
pub fn kwpiano_map() -> KeyMap {
    KeyMap::parse("kwpiano", BUNDLED_MAPS[0].1).expect("bundled kwpiano.map parses")
}

/// Canonical FreePiano `.map` key name for a Windows virtual-key code.
pub fn key_name_from_vk(vk: u16) -> Option<&'static str> {
    use crate::keys::*;
    Some(match vk {
        VK_ESCAPE => "escape",
        VK_F1 => "f1",
        VK_F2 => "f2",
        VK_F3 => "f3",
        VK_F4 => "f4",
        VK_F5 => "f5",
        VK_F6 => "f6",
        VK_F7 => "f7",
        VK_F8 => "f8",
        VK_F9 => "f9",
        VK_F10 => "f10",
        VK_F11 => "f11",
        VK_F12 => "f12",
        VK_OEM_3 => "`",
        VK_1 => "1",
        VK_2 => "2",
        VK_3 => "3",
        VK_4 => "4",
        VK_5 => "5",
        VK_6 => "6",
        VK_7 => "7",
        VK_8 => "8",
        VK_9 => "9",
        VK_0 => "0",
        VK_OEM_MINUS => "-",
        VK_OEM_PLUS => "=",
        VK_BACK => "back",
        VK_TAB => "tab",
        VK_Q => "q",
        VK_W => "w",
        VK_E => "e",
        VK_R => "r",
        VK_T => "t",
        VK_Y => "y",
        VK_U => "u",
        VK_I => "i",
        VK_O => "o",
        VK_P => "p",
        VK_OEM_4 => "[",
        VK_OEM_6 => "]",
        VK_OEM_5 => "\\",
        VK_CAPITAL => "caps",
        VK_A => "a",
        VK_S => "s",
        VK_D => "d",
        VK_F => "f",
        VK_G => "g",
        VK_H => "h",
        VK_J => "j",
        VK_K => "k",
        VK_L => "l",
        VK_OEM_1 => ";",
        VK_OEM_7 => "'",
        VK_RETURN => "enter",
        VK_LSHIFT => "shift",
        VK_Z => "z",
        VK_X => "x",
        VK_C => "c",
        VK_V => "v",
        VK_B => "b",
        VK_N => "n",
        VK_M => "m",
        VK_OEM_COMMA => ",",
        VK_OEM_PERIOD => ".",
        VK_OEM_2 => "/",
        VK_RSHIFT => "rshift",
        VK_LCONTROL => "ctrl",
        VK_LWIN => "win",
        VK_LMENU => "alt",
        VK_SPACE => "space",
        VK_RMENU => "ralt",
        VK_APPS => "menu",
        VK_RWIN => "rwin",
        VK_RCONTROL => "rctrl",
        VK_SNAPSHOT => "printscreen",
        VK_SCROLL => "scrolllock",
        VK_PAUSE => "pause",
        VK_INSERT => "insert",
        VK_HOME => "home",
        VK_PRIOR => "pgup",
        VK_DELETE => "delete",
        VK_END => "end",
        VK_NEXT => "pgdn",
        VK_LEFT => "left",
        VK_UP => "up",
        VK_DOWN => "down",
        VK_RIGHT => "right",
        VK_NUMLOCK => "numlock",
        VK_DIVIDE => "num/",
        VK_MULTIPLY => "num*",
        VK_SUBTRACT => "num-",
        VK_NUMPAD7 => "num7",
        VK_NUMPAD8 => "num8",
        VK_NUMPAD9 => "num9",
        VK_ADD => "num+",
        VK_NUMPAD4 => "num4",
        VK_NUMPAD5 => "num5",
        VK_NUMPAD6 => "num6",
        VK_NUMPAD1 => "num1",
        VK_NUMPAD2 => "num2",
        VK_NUMPAD3 => "num3",
        VK_NUMENTER => "numenter",
        VK_NUMPAD0 => "num0",
        VK_DECIMAL => "num.",
        _ => return None,
    })
}

fn map_note_name(offset: i32) -> String {
    const NAMES: [&str; 12] = [
        "c", "c#", "d", "d#", "e", "f", "f#", "g", "g#", "a", "a#", "b",
    ];
    let midi = 60 + offset;
    let octave = midi.div_euclid(12) - 1;
    let pitch = midi.rem_euclid(12) as usize;
    format!("{}{}", NAMES[pitch], octave)
}

impl KeyMap {
    /// Serialize this keymap as a FreePiano 2.0 `.map` text file. Notes and
    /// function keys are written sorted by key name for stable diffs.
    pub fn to_map_text(&self) -> String {
        let mut out = String::new();
        out.push_str("FreePiano 2.0\n\n");
        out.push_str(&format!("Velocity In_0 {}\n", self.base_vel[0]));
        out.push_str(&format!("Velocity In_1 {}\n", self.base_vel[1]));
        out.push_str("Sustain In_0 127\n\n");

        let mut notes: Vec<(String, u16, i32, u8)> = self
            .notes
            .iter()
            .filter_map(|(&vk, &(off, ch))| {
                key_name_from_vk(vk).map(|n| (n.to_string(), vk, off, ch))
            })
            .collect();
        notes.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, _, off, ch) in notes {
            out.push_str(&format!(
                "key\t{}\tNoteOn\t{}\t{}\n",
                name,
                ch.min(crate::keys::CHANNELS as u8 - 1),
                map_note_name(off)
            ));
        }

        let mut funcs: Vec<(String, u16, KeyFunc)> = self
            .funcs
            .iter()
            .filter_map(|(&vk, &f)| key_name_from_vk(vk).map(|n| (n.to_string(), vk, f)))
            .collect();
        funcs.sort_by(|a, b| a.0.cmp(&b.0));
        if !funcs.is_empty() {
            out.push('\n');
        }
        for (name, _, f) in funcs {
            match f.kind {
                FuncKind::Sustain => {
                    out.push_str(&format!("keydown\t{}\tSustain\tIn_0\tRelease\t0\n", name))
                }
                FuncKind::SustainSwitch => {
                    out.push_str(&format!("keydown\t{}\tSustain\tIn_0\tFlip\t127\n", name))
                }
                FuncKind::KeyUp => out.push_str(&format!(
                    "keydown\t{}\tKeySignature\tInc\t{}\n",
                    name, f.step
                )),
                FuncKind::KeyDown => out.push_str(&format!(
                    "keydown\t{}\tKeySignature\tDec\t{}\n",
                    name, f.step
                )),
                FuncKind::OctUp => out.push_str(&format!(
                    "keydown\t{}\tOctshift\t{}\tInc\t{}\n",
                    name,
                    f.ch.min(crate::keys::CHANNELS as u8 - 1),
                    f.step
                )),
                FuncKind::OctDown => out.push_str(&format!(
                    "keydown\t{}\tOctshift\t{}\tDec\t{}\n",
                    name,
                    f.ch.min(crate::keys::CHANNELS as u8 - 1),
                    f.step
                )),
                FuncKind::VelUp => out.push_str(&format!(
                    "keydown\t{}\tVelocity\tIn_{}\tInc\t{}\n",
                    name,
                    f.ch.min(crate::keys::CHANNELS as u8 - 1),
                    f.step
                )),
                FuncKind::VelDown => out.push_str(&format!(
                    "keydown\t{}\tVelocity\tIn_{}\tDec\t{}\n",
                    name,
                    f.ch.min(crate::keys::CHANNELS as u8 - 1),
                    f.step
                )),
                FuncKind::GroupUp => {
                    out.push_str(&format!("keydown\t{}\tGroup\tInc\t{}\n", name, f.step))
                }
                FuncKind::GroupDown => {
                    out.push_str(&format!("keydown\t{}\tGroup\tDec\t{}\n", name, f.step))
                }
                FuncKind::GroupSet => {
                    out.push_str(&format!("keydown\t{}\tGroup\tSet\t{}\n", name, f.step))
                }
                FuncKind::Play => out.push_str(&format!("keydown\t{}\tPlay\n", name)),
                FuncKind::Pause => out.push_str(&format!("keydown\t{}\tPause\n", name)),
                FuncKind::Record => out.push_str(&format!("keydown\t{}\tRecord\n", name)),
                FuncKind::Stop => out.push_str(&format!("keydown\t{}\tStop\n", name)),
                FuncKind::PlayPause => out.push_str(&format!("keydown\t{}\tPlayPause\n", name)),
                FuncKind::RecordStop => out.push_str(&format!("keydown\t{}\tRecordStop\n", name)),
            }
        }
        out
    }

    pub fn save_to_file(&self, path: &std::path::Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(path, self.to_map_text())
            .map_err(|e| format!("write {}: {e}", path.display()))
    }

    pub fn load_from_file(path: &std::path::Path) -> Result<KeyMap, String> {
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("custom")
            .to_string();
        let text =
            std::fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let mut m = KeyMap::parse(&name, &text)?;
        m.user = true;
        Ok(m)
    }
}

#[cfg(test)]
mod tests;
