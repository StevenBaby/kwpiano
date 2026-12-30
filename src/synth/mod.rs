//! Polyphonic additive piano synth rendered inside the cpal output callback.
//!
//! The audio thread never allocates or blocks: MIDI / UI events arrive through
//! a lock-free queue (`SynthShared::queue`) and the UI reads a lock-free status
//! snapshot (`SynthShared::status`). Every voice is a small bank of decaying
//! sine partials (plus a slightly detuned second "string" for beating), which
//! makes a surprisingly piano-like tone without any samples to load.

use crate::engine::nocturne::params::TemperamentLaw;
use crate::vst::{VstRenderScratch, VstShared};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

use crossbeam_queue::ArrayQueue;

pub const MAX_VOICES: usize = 96;
pub const PARTIALS: usize = 12;
/// Frames per internal render block. The cpal callback hands us whatever size the
/// backend wants; we render in chunks of at most this many frames.
pub const CHUNK_FRAMES: usize = 256;
pub const QUEUE_CAP: usize = 2048;

/// Range drawn on the on-screen keyboard (A0 .. C8, the 88 keys of a piano).
pub const NOTE_MIN: u8 = 21;
pub const NOTE_MAX: u8 = 108;

pub(crate) const VOICE_LEVEL: f32 = 0.38;
pub(crate) const STRING_A: f32 = 0.58;
pub(crate) const STRING_B: f32 = 0.42;

/// Which built-in synthesis engine is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BuiltinEngine {
    /// First-generation additive/modal engine with presets and per-sound patches.
    Prelude,
    /// Second-generation modal string/soundboard engine inspired by physical piano models.
    #[default]
    Nocturne,
}

impl BuiltinEngine {
    pub fn key(self) -> &'static str {
        match self {
            Self::Prelude => "prelude",
            Self::Nocturne => "nocturne",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "prelude" => Some(Self::Prelude),
            "nocturne" => Some(Self::Nocturne),
            _ => None,
        }
    }
}

/// Musical temperaments available to the built-in engines (A4 anchored).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(u32)]
pub enum Temperament {
    #[default]
    Equal = 0,
    Pythagorean = 1,
    Just = 2,
    QuarterMeantone = 3,
    SixthMeantone = 4,
    Werckmeister3 = 5,
    Kirnberger3 = 6,
    Vallotti = 7,
    Young2 = 8,
}

impl Temperament {
    pub const ALL: [Self; 9] = [
        Self::Equal,
        Self::Pythagorean,
        Self::Just,
        Self::QuarterMeantone,
        Self::SixthMeantone,
        Self::Werckmeister3,
        Self::Kirnberger3,
        Self::Vallotti,
        Self::Young2,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Equal => "equal",
            Self::Pythagorean => "pythagorean",
            Self::Just => "just",
            Self::QuarterMeantone => "quarter_meantone",
            Self::SixthMeantone => "sixth_meantone",
            Self::Werckmeister3 => "werckmeister3",
            Self::Kirnberger3 => "kirnberger3",
            Self::Vallotti => "vallotti",
            Self::Young2 => "young2",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|t| t.key().eq_ignore_ascii_case(key))
    }

    pub fn from_index(i: u32) -> Self {
        Self::ALL.get(i as usize).copied().unwrap_or_default()
    }

    /// Cents offset from equal temperament for each pitch class (C..B),
    /// anchored so A (class 9) stays at 0 cents (A4 = the chosen A4 Hz).
    pub fn class_cents(self) -> [f64; 12] {
        self.nocturne_law().class_cents()
    }

    /// Cents offset for a MIDI note (pitch-class based, A = 0).
    pub fn cents(self, note: u8) -> f64 {
        self.class_cents()[(note % 12) as usize]
    }

    /// Frequency (Hz) of a MIDI note with the chosen A4 reference and temperament.
    pub fn freq_hz(self, a4: f32, note: u8) -> f32 {
        let cents = self.cents(note) as f32;
        a4 * 2f32.powf((note as f32 - 69.0 + cents / 100.0) / 12.0)
    }

    /// Nocturne's model-level temperament law (same tables, A anchored).
    pub fn nocturne_law(self) -> TemperamentLaw {
        // 5-limit just intonation on C, as cents from equal temperament.
        const JI_CENTS: [f64; 12] = [
            0.0,
            11.731_285,
            3.910_002,
            15.641_287,
            -13.686_286,
            -1.955_001,
            -9.776_284,
            1.955_001,
            13.686_286,
            -15.641_287,
            17.596_288,
            -11.731_285,
        ];
        let (kind, cents) = match self {
            Self::Equal => (0, [0.0; 12]),
            Self::Werckmeister3 => (1, [0.0; 12]),
            Self::Kirnberger3 => (2, [0.0; 12]),
            Self::Vallotti => (3, [0.0; 12]),
            Self::Young2 => (4, [0.0; 12]),
            Self::QuarterMeantone => (5, [0.0; 12]),
            Self::SixthMeantone => (6, [0.0; 12]),
            Self::Pythagorean => (7, [0.0; 12]),
            Self::Just => (8, JI_CENTS),
        };
        TemperamentLaw {
            kind,
            key: 0,
            cents,
        }
    }
}

/// Global live controls (shared by every Prelude sound).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PreludeParams {
    /// Global tune in cents (-100..=100).
    pub tune_cents: f32,
    /// Stereo width percent (0..=200, 100 = preset default).
    pub width: f32,
    /// Maximum pedal-held note tails kept ringing (4..=32, default 16).
    pub sustain_voices: f32,
}

impl Default for PreludeParams {
    fn default() -> Self {
        Self {
            tune_cents: 0.0,
            width: 100.0,
            sustain_voices: 16.0,
        }
    }
}

impl PreludeParams {
    pub fn clamped(mut self) -> Self {
        self.tune_cents = self.tune_cents.clamp(-100.0, 100.0);
        self.width = self.width.clamp(0.0, 200.0);
        self.sustain_voices = self.sustain_voices.round().clamp(4.0, 32.0);
        self
    }
}

/// Full editable voicing of one Prelude sound. Every preset owns its own
/// patch, so changing (e.g.) Grand's brightness does not affect Upright.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PreludePatch {
    pub tilt_base: f32,
    pub tilt_vel: f32,
    pub inharm_base: f32,
    pub inharm_pitch: f32,
    pub decay_base: f32,
    pub decay_pitch: f32,
    pub decay_exp: f32,
    pub edge_base: f32,
    pub edge_extra: f32,
    pub edge_exp: f32,
    pub attack_base: f32,
    pub attack_vel: f32,
    pub release_base: f32,
    pub release_pitch: f32,
    pub detune_base: f32,
    pub detune_pitch: f32,
    pub strike: f32,
    pub slow_mix: f32,
    pub slow_rate: f32,
    pub hammer: f32,
    pub hammer_hz: f32,
    pub level_gain: f32,
    pub level_floor: f32,
    pub level_exp: f32,
    pub reverb: f32,
    pub partials: f32,
}

pub const PATCH_FIELDS: usize = 26;

impl Default for PreludePatch {
    fn default() -> Self {
        Self::factory(Preset::Grand)
    }
}

impl PreludePatch {
    pub fn factory(p: Preset) -> Self {
        match p {
            Preset::Grand => Self {
                tilt_base: 1.65,
                tilt_vel: 0.65,
                inharm_base: 0.8e-5,
                inharm_pitch: 2.8e-4,
                decay_base: 0.68,
                decay_pitch: 4.8,
                decay_exp: 2.4,
                edge_base: 0.55,
                edge_extra: 0.11,
                edge_exp: 1.2,
                attack_base: 0.0012,
                attack_vel: 0.0035,
                release_base: 0.05,
                release_pitch: 0.13,
                detune_base: 0.8,
                detune_pitch: 1.2,
                strike: 0.118,
                slow_mix: 0.20,
                slow_rate: 0.24,
                hammer: 0.055,
                hammer_hz: 2200.0,
                level_gain: 1.0,
                level_floor: 0.0,
                level_exp: 1.35,
                reverb: 0.22,
                partials: PARTIALS as f32,
            },
            Preset::Upright => Self {
                tilt_base: 1.35,
                tilt_vel: 0.60,
                inharm_base: 1.44e-5,
                inharm_pitch: 5.04e-4,
                decay_base: 0.95,
                decay_pitch: 6.9,
                decay_exp: 2.4,
                edge_base: 0.65,
                edge_extra: 0.14,
                edge_exp: 1.2,
                attack_base: 0.00102,
                attack_vel: 0.002975,
                release_base: 0.04,
                release_pitch: 0.104,
                detune_base: 1.2,
                detune_pitch: 1.8,
                strike: 0.15,
                slow_mix: 0.14,
                slow_rate: 0.28,
                hammer: 0.075,
                hammer_hz: 2800.0,
                level_gain: 1.0,
                level_floor: 0.0,
                level_exp: 1.3,
                reverb: 0.13,
                partials: PARTIALS as f32,
            },
            Preset::Epiano => Self {
                tilt_base: 2.05,
                tilt_vel: 0.55,
                inharm_base: 0.0,
                inharm_pitch: 0.0,
                decay_base: 0.30,
                decay_pitch: 1.2,
                decay_exp: 1.0,
                edge_base: 0.85,
                edge_extra: 0.62,
                edge_exp: 1.0,
                attack_base: 0.0015,
                attack_vel: 0.002,
                release_base: 0.12,
                release_pitch: 0.24,
                detune_base: 1.8,
                detune_pitch: 0.0,
                strike: 0.0,
                slow_mix: 0.18,
                slow_rate: 0.26,
                hammer: 0.03,
                hammer_hz: 1500.0,
                level_gain: 0.9,
                level_floor: 0.0,
                level_exp: 1.2,
                reverb: 0.18,
                partials: PARTIALS as f32,
            },
            Preset::Marimba => Self {
                tilt_base: 1.3,
                tilt_vel: 0.35,
                inharm_base: 0.0,
                inharm_pitch: 0.0,
                decay_base: 1.1,
                decay_pitch: 1.2,
                decay_exp: 1.0,
                edge_base: 0.9,
                edge_extra: 0.5,
                edge_exp: 0.9,
                attack_base: 0.0012,
                attack_vel: 0.0,
                release_base: 0.08,
                release_pitch: 0.08,
                detune_base: 0.3,
                detune_pitch: 0.0,
                strike: 0.0,
                slow_mix: 0.15,
                slow_rate: 0.20,
                hammer: 0.05,
                hammer_hz: 900.0,
                level_gain: 0.95,
                level_floor: 0.0,
                level_exp: 1.15,
                reverb: 0.20,
                partials: PARTIALS as f32,
            },
            Preset::Organ => Self {
                tilt_base: 1.55,
                tilt_vel: 0.25,
                inharm_base: 0.0,
                inharm_pitch: 0.0,
                decay_base: 0.045,
                decay_pitch: 0.02,
                decay_exp: 1.0,
                edge_base: 0.55,
                edge_extra: 0.12,
                edge_exp: 1.0,
                attack_base: 0.012,
                attack_vel: 0.01,
                release_base: 0.06,
                release_pitch: 0.03,
                detune_base: 0.6,
                detune_pitch: 0.0,
                strike: 0.0,
                slow_mix: 0.0,
                slow_rate: 0.25,
                hammer: 0.0,
                hammer_hz: 1800.0,
                level_gain: 0.8,
                level_floor: 0.5,
                level_exp: 1.1,
                reverb: 0.38,
                partials: PARTIALS as f32,
            },
            Preset::Strings => Self {
                tilt_base: 1.25,
                tilt_vel: 0.3,
                inharm_base: 0.0,
                inharm_pitch: 0.0,
                decay_base: 0.09,
                decay_pitch: 0.05,
                decay_exp: 1.0,
                edge_base: 0.6,
                edge_extra: 0.13,
                edge_exp: 1.1,
                attack_base: 0.11,
                attack_vel: 0.06,
                release_base: 0.28,
                release_pitch: 0.25,
                detune_base: 5.0,
                detune_pitch: 2.0,
                strike: 0.0,
                slow_mix: 0.0,
                slow_rate: 0.25,
                hammer: 0.0,
                hammer_hz: 1800.0,
                level_gain: 0.82,
                level_floor: 0.4,
                level_exp: 1.15,
                reverb: 0.34,
                partials: PARTIALS as f32,
            },
            Preset::Pad => Self {
                tilt_base: 1.9,
                tilt_vel: 0.35,
                inharm_base: 0.0,
                inharm_pitch: 0.0,
                decay_base: 0.12,
                decay_pitch: 0.08,
                decay_exp: 1.0,
                edge_base: 0.25,
                edge_extra: 0.06,
                edge_exp: 1.1,
                attack_base: 0.16,
                attack_vel: 0.08,
                release_base: 0.75,
                release_pitch: 0.30,
                detune_base: 4.0,
                detune_pitch: 2.0,
                strike: 0.0,
                slow_mix: 0.0,
                slow_rate: 0.25,
                hammer: 0.0,
                hammer_hz: 1800.0,
                level_gain: 0.85,
                level_floor: 0.35,
                level_exp: 1.2,
                reverb: 0.38,
                partials: PARTIALS as f32,
            },
            Preset::Lead => Self {
                tilt_base: 1.05,
                tilt_vel: 0.25,
                inharm_base: 0.0,
                inharm_pitch: 0.0,
                decay_base: 0.14,
                decay_pitch: 0.10,
                decay_exp: 1.0,
                edge_base: 0.55,
                edge_extra: 0.10,
                edge_exp: 1.0,
                attack_base: 0.004,
                attack_vel: 0.0,
                release_base: 0.08,
                release_pitch: 0.05,
                detune_base: 1.4,
                detune_pitch: 0.0,
                strike: 0.0,
                slow_mix: 0.0,
                slow_rate: 0.25,
                hammer: 0.0,
                hammer_hz: 1800.0,
                level_gain: 0.78,
                level_floor: 0.0,
                level_exp: 1.1,
                reverb: 0.16,
                partials: PARTIALS as f32,
            },
            Preset::MusicBox => Self {
                tilt_base: 1.25,
                tilt_vel: 0.30,
                inharm_base: 0.0,
                inharm_pitch: 0.0,
                decay_base: 1.8,
                decay_pitch: 2.8,
                decay_exp: 1.0,
                edge_base: 0.8,
                edge_extra: 0.45,
                edge_exp: 0.9,
                attack_base: 0.0008,
                attack_vel: 0.0,
                release_base: 0.25,
                release_pitch: 0.20,
                detune_base: 0.25,
                detune_pitch: 0.0,
                strike: 0.0,
                slow_mix: 0.10,
                slow_rate: 0.25,
                hammer: 0.02,
                hammer_hz: 3500.0,
                level_gain: 0.9,
                level_floor: 0.0,
                level_exp: 1.2,
                reverb: 0.30,
                partials: PARTIALS as f32,
            },
            Preset::Custom => Self::factory(Preset::Grand),
        }
    }

    pub fn clamped(mut self) -> Self {
        self.tilt_base = self.tilt_base.clamp(0.1, 4.0);
        self.tilt_vel = self.tilt_vel.clamp(0.0, 3.0);
        self.inharm_base = self.inharm_base.clamp(0.0, 0.01);
        self.inharm_pitch = self.inharm_pitch.clamp(0.0, 0.01);
        self.decay_base = self.decay_base.clamp(0.001, 20.0);
        self.decay_pitch = self.decay_pitch.clamp(0.0, 30.0);
        self.decay_exp = self.decay_exp.clamp(0.25, 4.0);
        self.edge_base = self.edge_base.clamp(0.0, 3.0);
        self.edge_extra = self.edge_extra.clamp(0.0, 3.0);
        self.edge_exp = self.edge_exp.clamp(0.25, 3.0);
        self.attack_base = self.attack_base.clamp(0.0001, 2.0);
        self.attack_vel = self.attack_vel.clamp(0.0, 2.0);
        self.release_base = self.release_base.clamp(0.001, 5.0);
        self.release_pitch = self.release_pitch.clamp(0.0, 5.0);
        self.detune_base = self.detune_base.clamp(0.0, 50.0);
        self.detune_pitch = self.detune_pitch.clamp(0.0, 20.0);
        self.strike = self.strike.clamp(0.0, 0.45);
        self.slow_mix = self.slow_mix.clamp(0.0, 0.92);
        self.slow_rate = self.slow_rate.clamp(0.01, 1.0);
        self.hammer = self.hammer.clamp(0.0, 1.0);
        self.hammer_hz = self.hammer_hz.clamp(200.0, 12000.0);
        self.level_gain = self.level_gain.clamp(0.0, 2.0);
        self.level_floor = self.level_floor.clamp(0.0, 1.0);
        self.level_exp = self.level_exp.clamp(0.25, 3.0);
        self.reverb = self.reverb.clamp(0.0, 1.0);
        self.partials = self.partials.round().clamp(1.0, PARTIALS as f32);
        self
    }

    pub fn values(&self) -> [f32; PATCH_FIELDS] {
        [
            self.tilt_base,
            self.tilt_vel,
            self.inharm_base,
            self.inharm_pitch,
            self.decay_base,
            self.decay_pitch,
            self.decay_exp,
            self.edge_base,
            self.edge_extra,
            self.edge_exp,
            self.attack_base,
            self.attack_vel,
            self.release_base,
            self.release_pitch,
            self.detune_base,
            self.detune_pitch,
            self.strike,
            self.slow_mix,
            self.slow_rate,
            self.hammer,
            self.hammer_hz,
            self.level_gain,
            self.level_floor,
            self.level_exp,
            self.reverb,
            self.partials,
        ]
    }

    pub fn from_values(v: &[f32; PATCH_FIELDS]) -> Self {
        Self {
            tilt_base: v[0],
            tilt_vel: v[1],
            inharm_base: v[2],
            inharm_pitch: v[3],
            decay_base: v[4],
            decay_pitch: v[5],
            decay_exp: v[6],
            edge_base: v[7],
            edge_extra: v[8],
            edge_exp: v[9],
            attack_base: v[10],
            attack_vel: v[11],
            release_base: v[12],
            release_pitch: v[13],
            detune_base: v[14],
            detune_pitch: v[15],
            strike: v[16],
            slow_mix: v[17],
            slow_rate: v[18],
            hammer: v[19],
            hammer_hz: v[20],
            level_gain: v[21],
            level_floor: v[22],
            level_exp: v[23],
            reverb: v[24],
            partials: v[25],
        }
    }
}

/// Selectable factory/user sounds for the Nocturne engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum NocturnePreset {
    #[default]
    Concert,
    Studio,
    Warm,
    Custom,
}

impl NocturnePreset {
    pub const ALL: [NocturnePreset; 4] = [
        NocturnePreset::Concert,
        NocturnePreset::Studio,
        NocturnePreset::Warm,
        NocturnePreset::Custom,
    ];
    /// Factory presets shown in menus; Custom appears only after user edits.
    pub const FACTORY: [NocturnePreset; 3] = [
        NocturnePreset::Concert,
        NocturnePreset::Studio,
        NocturnePreset::Warm,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Concert => "concert",
            Self::Studio => "studio",
            Self::Warm => "warm",
            Self::Custom => "custom",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.key() == key)
    }
}

const SIN_BITS: usize = 12;
pub(crate) const SIN_SIZE: usize = 1 << SIN_BITS;

/// Sine table with one extra guard sample for linear interpolation.
pub(crate) fn sin_table() -> &'static [f32; SIN_SIZE + 1] {
    static TAB: OnceLock<[f32; SIN_SIZE + 1]> = OnceLock::new();
    TAB.get_or_init(|| {
        let mut v = [0.0f32; SIN_SIZE + 1];
        for (i, x) in v.iter_mut().enumerate() {
            *x = (std::f32::consts::TAU * i as f32 / SIN_SIZE as f32).sin();
        }
        v
    })
}

#[inline(always)]
pub(crate) fn sin_lut(tab: &[f32; SIN_SIZE + 1], turns: f32) -> f32 {
    let x = turns * SIN_SIZE as f32;
    // Turns are always in [0, 1), so masking gives the same index as `x as
    // usize` while letting the compiler prove both lookups are in bounds.
    let i = (x as usize) & (SIN_SIZE - 1);
    let f = x - i as f32;
    let a = tab[i];
    a + (tab[i + 1] - a) * f
}

/// Small xorshift PRNG returning [0, 1). Used for per-partial phase dispersion
/// and the hammer-noise burst.
#[inline]
pub(crate) fn rand01(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    (x >> 8) as f32 / 16_777_216.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Grand,
    Upright,
    Epiano,
    Marimba,
    MusicBox,
    Organ,
    Strings,
    Pad,
    Lead,
    /// User-editable sound (factory default is a copy of Grand Piano).
    Custom,
}

impl Preset {
    pub const ALL: [Preset; 10] = [
        Preset::Grand,
        Preset::Upright,
        Preset::Epiano,
        Preset::Marimba,
        Preset::MusicBox,
        Preset::Organ,
        Preset::Strings,
        Preset::Pad,
        Preset::Lead,
        Preset::Custom,
    ];
    /// Factory sounds shown in menus; Custom appears only after user edits.
    pub const FACTORY: [Preset; 9] = [
        Preset::Grand,
        Preset::Upright,
        Preset::Epiano,
        Preset::Marimba,
        Preset::MusicBox,
        Preset::Organ,
        Preset::Strings,
        Preset::Pad,
        Preset::Lead,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Preset::Grand => "grand",
            Preset::Upright => "upright",
            Preset::Epiano => "epiano",
            Preset::Marimba => "marimba",
            Preset::MusicBox => "musicbox",
            Preset::Organ => "organ",
            Preset::Strings => "strings",
            Preset::Pad => "pad",
            Preset::Lead => "lead",
            Preset::Custom => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Preset::Grand => "三角钢琴",
            Preset::Upright => "立式钢琴",
            Preset::Epiano => "电钢琴",
            Preset::Marimba => "马林巴",
            Preset::MusicBox => "八音盒",
            Preset::Organ => "管风琴",
            Preset::Strings => "弦乐",
            Preset::Pad => "铺底",
            Preset::Lead => "主音",
            Preset::Custom => "自定义",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.key() == key)
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&p| p == self).unwrap_or(0)
    }
}

/// Number of factory built-in sounds (matches `Preset::ALL`).
pub const PRESET_COUNT: usize = 10;

/// Per-preset reverb wet amount (0 = dry). Feeds the shared Freeverb-style
/// stereo reverb at the end of the voice mix.
pub(crate) fn preset_reverb(p: Preset) -> f32 {
    match p {
        Preset::Grand => 0.22,
        Preset::Upright => 0.13,
        Preset::Epiano => 0.18,
        Preset::Marimba => 0.20,
        Preset::MusicBox => 0.30,
        Preset::Organ => 0.38,
        Preset::Strings => 0.34,
        Preset::Pad => 0.38,
        Preset::Lead => 0.16,
        Preset::Custom => 0.22,
    }
}

pub mod channel_notes;
pub mod gs;
pub(crate) mod reverb;
#[cfg(test)]
mod tests;

use reverb::Reverb;

/// Events pushed by the MIDI thread, the on-screen keyboard and the settings UI.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SynthMsg {
    NoteOn {
        note: u8,
        vel: u8,
    },
    NoteOff {
        note: u8,
    },
    Sustain(bool),
    /// Continuous damper pedal position (0.0 = up, 1.0 = fully down; MIDI CC64).
    SustainLevel(f32),
    /// Pitch bend in semitones (already scaled from the MIDI 14-bit value).
    PitchBend(f32),
    /// Raw Control Change (e.g. CC1 Modulation Wheel), forwarded to VST/GS/MIDI out.
    ControlChange {
        cc: u8,
        val: u8,
    },
    /// MIDI Program Change, forwarded to VST/GS/MIDI out.
    ProgramChange(u8),
    /// Channel aftertouch pressure (0..=127).
    ChannelAftertouch(u8),
    /// Polyphonic aftertouch for one note.
    PolyAftertouch {
        note: u8,
        pressure: u8,
    },
    /// Stop all notes (release with a short damper time).
    AllNotesOff,
    /// Kill every voice immediately (MIDI panic).
    AllSoundOff,
    SetPreset(Preset),
}

pub(crate) fn store_f32(a: &AtomicU32, v: f32) {
    a.store(v.to_bits(), Ordering::Relaxed);
}

pub(crate) fn load_f32(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Ordering::Relaxed))
}

/// Lock-free state shared between the audio callback and the UI.
pub struct SynthStatus {
    pub note_mask: [AtomicU32; 4],
    /// Notes whose key is still physically down (excludes pedal-only notes).
    pub held_mask: [AtomicU32; 4],
    /// Velocity (1..=127) of the last NoteOn for each pitch (for ACTIVE NOTES alpha).
    pub note_vel: [AtomicU8; 128],
    pub voices: AtomicU32,
    /// Voice capacity reported by the active engine (64 Prelude, 96 Nocturne).
    pub voice_cap: AtomicU32,
    pub sustain: AtomicU32,
    pub bend: AtomicU32,
    pub peak_l: AtomicU32,
    pub peak_r: AtomicU32,
    pub last_note: AtomicU32,
    pub last_vel: AtomicU32,
    pub last_note_seq: AtomicU32,
}

impl Default for SynthStatus {
    fn default() -> Self {
        Self {
            note_mask: std::array::from_fn(|_| AtomicU32::new(0)),
            held_mask: std::array::from_fn(|_| AtomicU32::new(0)),
            note_vel: std::array::from_fn(|_| AtomicU8::new(0)),
            voices: AtomicU32::new(0),
            voice_cap: AtomicU32::new(MAX_VOICES as u32),
            sustain: AtomicU32::new(0),
            bend: AtomicU32::new(0),
            peak_l: AtomicU32::new(0),
            peak_r: AtomicU32::new(0),
            last_note: AtomicU32::new(0),
            last_vel: AtomicU32::new(0),
            last_note_seq: AtomicU32::new(0),
        }
    }
}

/// A consistent-enough copy of the status for one UI frame.
#[derive(Clone, Copy)]
pub struct StatusSnapshot {
    pub masks: [u32; 4],
    /// Subset of masks whose keys are physically held (not just pedalled).
    pub held_masks: [u32; 4],
    /// Per-note last NoteOn velocity (0 = unknown).
    pub vels: [u8; 128],
    pub voices: u32,
    pub voice_cap: u32,
    pub sustain: bool,
    pub bend: f32,
    pub peak_l: f32,
    pub peak_r: f32,
    pub last_seq: u32,
    pub last_note: u8,
    pub last_vel: u8,
}

impl Default for StatusSnapshot {
    fn default() -> Self {
        Self {
            masks: [0; 4],
            held_masks: [0; 4],
            vels: [0; 128],
            voices: 0,
            voice_cap: MAX_VOICES as u32,
            sustain: false,
            bend: 0.0,
            peak_l: 0.0,
            peak_r: 0.0,
            last_seq: 0,
            last_note: 0,
            last_vel: 0,
        }
    }
}

impl StatusSnapshot {
    pub fn is_on(&self, note: u8) -> bool {
        (self.masks[(note >> 5) as usize] >> (note & 31)) & 1 != 0
    }

    /// True while the key itself is still held down (not merely sustained).
    pub fn is_held(&self, note: u8) -> bool {
        (self.held_masks[(note >> 5) as usize] >> (note & 31)) & 1 != 0
    }
}

static LIVE_SHARED: OnceLock<Arc<SynthShared>> = OnceLock::new();

/// Register the process-wide live SynthShared for read-only queries (MCP level
/// monitoring etc.).
pub fn set_live_shared(shared: &Arc<SynthShared>) {
    let _ = LIVE_SHARED.set(shared.clone());
}

/// Lock-free snapshot of the live synth/audio status (None before startup).
pub fn live_status_snapshot() -> Option<StatusSnapshot> {
    LIVE_SHARED.get().map(|s| s.status.snapshot())
}

impl SynthStatus {
    pub fn snapshot(&self) -> StatusSnapshot {
        StatusSnapshot {
            masks: std::array::from_fn(|i| self.note_mask[i].load(Ordering::Relaxed)),
            held_masks: std::array::from_fn(|i| self.held_mask[i].load(Ordering::Relaxed)),
            vels: std::array::from_fn(|i| self.note_vel[i].load(Ordering::Relaxed)),
            voices: self.voices.load(Ordering::Relaxed),
            voice_cap: self.voice_cap.load(Ordering::Relaxed),
            sustain: self.sustain.load(Ordering::Relaxed) != 0,
            bend: load_f32(&self.bend),
            peak_l: load_f32(&self.peak_l),
            peak_r: load_f32(&self.peak_r),
            last_seq: self.last_note_seq.load(Ordering::Acquire),
            last_note: self.last_note.load(Ordering::Relaxed) as u8,
            last_vel: self.last_vel.load(Ordering::Relaxed) as u8,
        }
    }
}

/// Everything shared between the UI thread, the MIDI callback and the audio callback.
pub struct SynthShared {
    pub queue: ArrayQueue<SynthMsg>,
    pub status: SynthStatus,
    /// Mirror of note events for the Microsoft GS Wavetable Synth worker.
    pub gs_queue: ArrayQueue<SynthMsg>,
    gs_on: AtomicBool,
    /// Mirror of note events for the optional external MIDI output device.
    pub midi_out_queue: ArrayQueue<SynthMsg>,
    midi_out_on: AtomicBool,
    /// Footer Sustain master latch: forces sustain on before every NoteOn and
    /// ignores Sustain-off signals while active.
    sustain_lock: AtomicBool,
    /// Last sustain state (on/off) that was actually forwarded to the sinks.
    sustain_active: AtomicBool,
    /// Last effective sustain level (f32 bits, 0..=1) for pedal resync when
    /// switching sound sources / rebuilding the engine.
    sustain_level: AtomicU32,
    /// Incremented whenever a Sustain-off attempt is ignored by the master latch.
    sustain_off_seq: AtomicU32,
    /// Loaded VST3 instrument + its MIDI queue.
    pub vst: Arc<VstShared>,
    vst_on: AtomicBool,
    master: AtomicU32,
    /// Global reverb wet multiplier (0 = dry, 1 = preset default).
    reverb_scale: AtomicU32,
    /// Active built-in engine (0 = Prelude, 1 = Nocturne).
    builtin_engine: AtomicU32,
    /// Pending Nocturne model to build/rebuild on the audio thread's
    /// background builder thread.
    nocturne_model: std::sync::Mutex<Option<crate::engine::nocturne::params::PianoModel>>,
    /// Global Prelude live control values (tune cents, stereo width percent).
    prelude: [AtomicU32; 3],
    /// Global built-in-engine tuning: A4 reference (Hz bits) + Temperament index.
    tuning_a4: AtomicU32,
    tuning_temperament: AtomicU32,
    /// Per-preset Prelude patches, flattened: preset index * PATCH_FIELDS + field.
    prelude_patches: [AtomicU32; PRESET_COUNT * PATCH_FIELDS],
    /// Live computer-keyboard mapping/settings for dynamic FPM key playback.
    live_keys: std::sync::Mutex<Option<crate::keys::LiveKeySnapshot>>,
}

impl SynthShared {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            queue: ArrayQueue::new(QUEUE_CAP),
            status: SynthStatus::default(),
            gs_queue: ArrayQueue::new(QUEUE_CAP),
            gs_on: AtomicBool::new(false),
            midi_out_queue: ArrayQueue::new(QUEUE_CAP),
            midi_out_on: AtomicBool::new(false),
            sustain_lock: AtomicBool::new(false),
            sustain_active: AtomicBool::new(false),
            sustain_level: AtomicU32::new(0),
            sustain_off_seq: AtomicU32::new(0),
            vst: VstShared::new(),
            vst_on: AtomicBool::new(false),
            master: AtomicU32::new(0.82f32.to_bits()),
            reverb_scale: AtomicU32::new(1.0f32.to_bits()),
            builtin_engine: AtomicU32::new(0),
            nocturne_model: std::sync::Mutex::new(None),
            prelude: [
                AtomicU32::new(PreludeParams::default().tune_cents.to_bits()),
                AtomicU32::new(PreludeParams::default().width.to_bits()),
                AtomicU32::new(PreludeParams::default().sustain_voices.to_bits()),
            ],
            tuning_a4: AtomicU32::new(440.0f32.to_bits()),
            tuning_temperament: AtomicU32::new(Temperament::Equal as u32),
            prelude_patches: std::array::from_fn(|i| {
                let preset = Preset::ALL[i / PATCH_FIELDS];
                let vals = PreludePatch::factory(preset).values();
                AtomicU32::new(vals[i % PATCH_FIELDS].to_bits())
            }),
            live_keys: std::sync::Mutex::new(None),
        })
    }

    pub fn set_live_keys(&self, snap: crate::keys::LiveKeySnapshot) {
        if let Ok(mut g) = self.live_keys.lock() {
            *g = Some(snap);
        }
    }

    pub fn live_keys(&self) -> Option<crate::keys::LiveKeySnapshot> {
        self.live_keys.lock().ok().and_then(|g| g.clone())
    }

    pub fn set_builtin_engine(&self, engine: BuiltinEngine) {
        self.builtin_engine.store(
            match engine {
                BuiltinEngine::Prelude => 0,
                BuiltinEngine::Nocturne => 1,
            },
            Ordering::Release,
        );
    }

    pub fn builtin_engine(&self) -> BuiltinEngine {
        match self.builtin_engine.load(Ordering::Acquire) {
            1 => BuiltinEngine::Nocturne,
            2 => BuiltinEngine::Nocturne, // legacy stored value
            _ => BuiltinEngine::Prelude,
        }
    }

    pub fn set_nocturne_model(&self, model: crate::engine::nocturne::params::PianoModel) {
        if let Ok(mut slot) = self.nocturne_model.lock() {
            *slot = Some(model);
        }
    }

    pub fn take_nocturne_model(&self) -> Option<crate::engine::nocturne::params::PianoModel> {
        self.nocturne_model
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
    }

    /// Store the global Prelude controls (tune + stereo width).
    pub fn set_prelude_params(&self, p: &PreludeParams) {
        let p = p.clamped();
        store_f32(&self.prelude[0], p.tune_cents);
        store_f32(&self.prelude[1], p.width);
        store_f32(&self.prelude[2], p.sustain_voices);
    }

    /// Store the global engine A4 reference (Hz) and temperament.
    pub fn set_tuning(&self, a4_hz: f32, temperament: Temperament) {
        store_f32(&self.tuning_a4, a4_hz.clamp(415.0, 466.0));
        self.tuning_temperament
            .store(temperament as u32, Ordering::Relaxed);
    }

    /// Snapshot of the global engine tuning.
    pub fn tuning(&self) -> (f32, Temperament) {
        (
            load_f32(&self.tuning_a4),
            Temperament::from_index(self.tuning_temperament.load(Ordering::Relaxed)),
        )
    }

    /// Frequency of a MIDI note under the current global A4 + temperament.
    pub fn note_freq(&self, note: u8) -> f32 {
        let (a4, temperament) = self.tuning();
        temperament.freq_hz(a4, note)
    }

    /// Snapshot of the global Prelude controls (audio thread reads per block).
    pub fn prelude_params(&self) -> PreludeParams {
        PreludeParams {
            tune_cents: load_f32(&self.prelude[0]),
            width: load_f32(&self.prelude[1]),
            sustain_voices: load_f32(&self.prelude[2]),
        }
    }

    /// Store the complete voicing patch for one built-in sound.
    pub fn set_prelude_patch(&self, preset: Preset, patch: &PreludePatch) {
        let vals = patch.clamped().values();
        let base = preset.index() * PATCH_FIELDS;
        for (i, v) in vals.iter().enumerate() {
            store_f32(&self.prelude_patches[base + i], *v);
        }
    }

    /// Snapshot of a built-in sound's complete voicing patch.
    pub fn prelude_patch(&self, preset: Preset) -> PreludePatch {
        let base = preset.index() * PATCH_FIELDS;
        let mut vals = [0.0f32; PATCH_FIELDS];
        for (i, slot) in self.prelude_patches[base..base + PATCH_FIELDS]
            .iter()
            .enumerate()
        {
            vals[i] = load_f32(slot);
        }
        PreludePatch::from_values(&vals)
    }

    /// Enqueue an event. Returns false only if the queue is completely full
    /// (which needs thousands of unprocessed events; the audio thread drains it
    /// every few milliseconds). While the GS Wavetable source is active the
    /// event is also mirrored into `gs_queue` for the MIDI-out worker.
    pub fn send(&self, msg: SynthMsg) -> bool {
        let locked = self.sustain_lock.load(Ordering::Relaxed);
        match msg {
            SynthMsg::Sustain(on) => {
                if locked {
                    // Master latch ignores Sustain-off from every source and
                    // makes sure Sustain-on has been forwarded at least once.
                    if !on {
                        self.sustain_off_seq.fetch_add(1, Ordering::Release);
                        return true;
                    }
                    if !self.sustain_active.swap(true, Ordering::AcqRel) {
                        store_f32(&self.sustain_level, 1.0);
                        return self.send_raw(SynthMsg::Sustain(true));
                    }
                    return true;
                }
                // Track the effective sustain signal: duplicate on/off values
                // are not sent again.
                store_f32(&self.sustain_level, if on { 1.0 } else { 0.0 });
                if self.sustain_active.swap(on, Ordering::AcqRel) == on {
                    return true;
                }
                self.send_raw(SynthMsg::Sustain(on))
            }
            SynthMsg::SustainLevel(level) => {
                let level = level.clamp(0.0, 1.0);
                if locked {
                    if level < 0.5 {
                        self.sustain_off_seq.fetch_add(1, Ordering::Release);
                        return true;
                    }
                    if !self.sustain_active.swap(true, Ordering::AcqRel) {
                        store_f32(&self.sustain_level, 1.0);
                        return self.send_raw(SynthMsg::Sustain(true));
                    }
                    return true;
                }
                store_f32(&self.sustain_level, level);
                self.sustain_active.store(level >= 0.5, Ordering::Release);
                self.send_raw(SynthMsg::SustainLevel(level))
            }
            SynthMsg::NoteOn { vel, .. } if vel > 0 && locked => {
                // Guarantee Sustain-on is established before any note; skip the
                // extra message when it is already active.
                if !self.sustain_active.swap(true, Ordering::AcqRel) {
                    store_f32(&self.sustain_level, 1.0);
                    self.send_raw(SynthMsg::Sustain(true));
                }
                self.send_raw(msg)
            }
            _ => self.send_raw(msg),
        }
    }

    /// Send a message originating from song playback. It bypasses the
    /// user-facing sustain latch logic and is not captured by the recorder.
    pub(crate) fn send_playback(&self, msg: SynthMsg) -> bool {
        match msg {
            SynthMsg::Sustain(on) => {
                store_f32(&self.sustain_level, if on { 1.0 } else { 0.0 });
            }
            SynthMsg::SustainLevel(level) => store_f32(&self.sustain_level, level.clamp(0.0, 1.0)),
            SynthMsg::ControlChange { cc: 64, val } => {
                store_f32(&self.sustain_level, val as f32 / 127.0);
            }
            SynthMsg::AllSoundOff | SynthMsg::AllNotesOff => {
                store_f32(&self.sustain_level, 0.0);
            }
            _ => {}
        }
        self.send_raw(msg)
    }

    fn send_raw(&self, msg: SynthMsg) -> bool {
        match msg {
            SynthMsg::Sustain(on) => channel_notes::set_sustain(on),
            SynthMsg::SustainLevel(level) => channel_notes::set_sustain(level >= 0.5),
            SynthMsg::ControlChange { cc: 64, val } => {
                channel_notes::set_sustain(val >= 64);
            }
            SynthMsg::AllNotesOff => channel_notes::all_notes_off(),
            SynthMsg::AllSoundOff => channel_notes::all_sound_off(),
            _ => {}
        }
        crate::song::record_message(&msg);
        if self.gs_on.load(Ordering::Relaxed) {
            let _ = self.gs_queue.push(msg);
        }
        if self.midi_out_on.load(Ordering::Relaxed) {
            let _ = self.midi_out_queue.push(msg);
        }
        if self.vst_on.load(Ordering::Relaxed) {
            self.vst.push_msg(msg);
        }
        self.queue.push(msg).is_ok()
    }

    pub fn pulse_sustain_off(&self) {
        self.sustain_off_seq.fetch_add(1, Ordering::Release);
    }

    pub fn sustain_off_seq(&self) -> u32 {
        self.sustain_off_seq.load(Ordering::Acquire)
    }

    pub fn set_sustain_lock(&self, on: bool) {
        self.sustain_lock.store(on, Ordering::Relaxed);
        if on && !self.sustain_active.swap(true, Ordering::AcqRel) {
            // Locking the footer Sustain on immediately establishes the pedal
            // signal once, before any subsequent NoteOn.
            store_f32(&self.sustain_level, 1.0);
            self.send_raw(SynthMsg::Sustain(true));
        }
    }

    /// Effective sustain level right now (master latch forces full pedal).
    pub(crate) fn current_sustain_level(&self) -> f32 {
        if self.sustain_lock.load(Ordering::Relaxed) {
            1.0
        } else {
            load_f32(&self.sustain_level).clamp(0.0, 1.0)
        }
    }

    /// Re-send the active sustain state to the current sinks so switching
    /// sound sources, engines or plug-ins cannot leave the pedal stuck off.
    pub fn resync_sustain(&self) {
        let level = self.current_sustain_level();
        if level <= 0.0 {
            return;
        }
        self.sustain_active.store(level >= 0.5, Ordering::Release);
        let msg = if level >= 0.999 {
            SynthMsg::Sustain(true)
        } else {
            SynthMsg::SustainLevel(level)
        };
        self.send_raw(msg);
    }

    /// Enable/disable mirroring events to the GS Wavetable Synth (also mutes
    /// the built-in synth's audio output while active).
    pub fn set_gs(&self, on: bool) {
        self.gs_on.store(on, Ordering::Relaxed);
        if on {
            self.resync_sustain();
        }
    }

    pub fn gs_active(&self) -> bool {
        self.gs_on.load(Ordering::Relaxed)
    }

    /// Enable/disable mirroring played events to the selected MIDI output.
    pub fn set_midi_out(&self, on: bool) {
        self.midi_out_on.store(on, Ordering::Relaxed);
        if on {
            let active = self.sustain_lock.load(Ordering::Relaxed)
                || self.sustain_active.load(Ordering::Relaxed);
            let _ = self.midi_out_queue.push(SynthMsg::Sustain(active));
        } else {
            while self.midi_out_queue.pop().is_some() {}
        }
    }

    /// Enable/disable routing note events to the loaded VST3 instrument and
    /// using its audio instead of the built-in synth's output.
    pub fn set_vst(&self, on: bool) {
        self.vst_on.store(on, Ordering::Relaxed);
        self.vst.set_active(on);
        if on {
            self.resync_sustain();
        }
    }

    pub fn vst_active(&self) -> bool {
        self.vst_on.load(Ordering::Relaxed)
    }

    pub fn set_master(&self, v: f32) {
        store_f32(&self.master, v.clamp(0.0, 1.0));
    }

    pub fn master(&self) -> f32 {
        load_f32(&self.master)
    }

    /// Global reverb wet multiplier (0 = off, 1 = each preset's default).
    pub fn set_reverb_scale(&self, v: f32) {
        store_f32(&self.reverb_scale, v.clamp(0.0, 2.0));
    }

    pub fn reverb_scale(&self) -> f32 {
        load_f32(&self.reverb_scale)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Voice {
    pub(crate) active: bool,
    pub(crate) note: u8,
    pub(crate) vel: u8,
    pub(crate) key_down: bool,
    pub(crate) sustained: bool,
    pub(crate) releasing: bool,
    pub(crate) age: u64,
    pub(crate) env: f32,
    pub(crate) att_coef: f32,
    pub(crate) rel: f32,
    pub(crate) rel_mul: f32,
    pub(crate) rel_tau: f32,
    pub(crate) base_freq: f32,
    /// Base stereo pan (-0.32..=0.32); live width scales this in render.
    pub(crate) pan: f32,
    pub(crate) n: u8,
    pub(crate) det_a: f32,
    pub(crate) det_b: f32,
    pub(crate) ratios: [f32; PARTIALS],
    pub(crate) amps: [f32; PARTIALS],
    /// Slow "aftersound" component per partial (two-stage piano decay).
    pub(crate) amps2: [f32; PARTIALS],
    pub(crate) dec: [f32; PARTIALS],
    pub(crate) dec2: [f32; PARTIALS],
    pub(crate) pa: [f32; PARTIALS],
    pub(crate) pb: [f32; PARTIALS],
    /// Hammer/key impact noise burst (one-pole low-passed noise).
    pub(crate) noise_env: f32,
    pub(crate) noise_dec: f32,
    pub(crate) noise_lp: f32,
    pub(crate) noise_coef: f32,
    pub(crate) rng: u32,
}

impl Voice {
    pub(crate) const fn inactive() -> Self {
        Self {
            active: false,
            note: 0,
            vel: 0,
            key_down: false,
            sustained: false,
            releasing: false,
            age: 0,
            env: 0.0,
            att_coef: 0.0,
            rel: 1.0,
            rel_mul: 1.0,
            rel_tau: 0.1,
            base_freq: 440.0,
            pan: 0.0,
            n: 0,
            det_a: 1.0,
            det_b: 1.0,
            ratios: [0.0; PARTIALS],
            amps: [0.0; PARTIALS],
            amps2: [0.0; PARTIALS],
            dec: [1.0; PARTIALS],
            dec2: [1.0; PARTIALS],
            pa: [0.0; PARTIALS],
            pb: [0.0; PARTIALS],
            noise_env: 0.0,
            noise_dec: 1.0,
            noise_lp: 0.0,
            noise_coef: 0.0,
            rng: 1,
        }
    }
}

#[inline]
pub(crate) fn start_release(v: &mut Voice, tau_s: f32, sr: f32) {
    v.releasing = true;
    v.sustained = false;
    let tau = tau_s.max(0.004);
    v.rel_mul = (-1.0 / (tau * sr)).exp();
}

/// Pick a voice: a free slot, else the quietest releasing one, else the quietest
/// held one. With 96 voices the last two cases are practically unreachable.
pub(crate) fn alloc_voice(voices: &mut [Voice; MAX_VOICES]) -> usize {
    if let Some(i) = voices.iter().position(|v| !v.active) {
        return i;
    }
    let mut best_rel: Option<(usize, f32)> = None;
    let mut quiet = (0usize, f32::MAX);
    for (i, v) in voices.iter().enumerate() {
        if v.releasing {
            if best_rel.map_or(true, |(_, r)| v.rel < r) {
                best_rel = Some((i, v.rel));
            }
        } else {
            let lvl = v.amps[0] * v.env;
            if lvl < quiet.1 {
                quiet = (i, lvl);
            }
        }
    }
    best_rel.map(|(i, _)| i).unwrap_or(quiet.0)
}

/// Advance a voice's envelopes/decays without synthesizing audio. Used while
/// the built-in synth is muted (VST / GS source) so the UI still gets live
/// note/voice status at a fraction of the CPU cost.
#[inline]
pub(crate) fn advance_voice_silent(v: &mut Voice, frames: usize) {
    let np = (v.n as usize).min(PARTIALS);
    let att = v.att_coef;
    let releasing = v.releasing;
    let rel_mul = v.rel_mul;
    let mut env = v.env;
    let mut rel = v.rel;
    for _ in 0..frames {
        for k in 0..np {
            v.amps[k] *= v.dec[k];
            v.amps2[k] *= v.dec2[k];
        }
        if v.noise_env > 1.0e-5 {
            v.noise_env *= v.noise_dec;
        }
        env += (1.0 - env) * att;
        if releasing {
            rel *= rel_mul;
        }
    }
    v.env = env;
    v.rel = rel;
    if (releasing && rel < 1.0e-4)
        || (!releasing && v.amps[0] < 1.0e-5 && v.amps2[0] < 1.0e-5 && v.noise_env < 1.0e-5)
    {
        v.active = false;
    }
}

pub struct Synth {
    pub(crate) sr: f32,
    pub(crate) inv_sr: f32,
    pub(crate) voices: [Voice; MAX_VOICES],
    pub(crate) shared: Arc<SynthShared>,
    pub(crate) preset: Preset,
    pub(crate) sustain: bool,
    pub(crate) bend_target: f32,
    pub(crate) bend_cur: f32,
    pub(crate) clock: u64,
    pub(crate) table: &'static [f32; SIN_SIZE + 1],
    pub(crate) reverb: Reverb,
    /// Reusable scratch state for the active VST plug-in (audio thread).
    pub(crate) vst_scratch: VstRenderScratch,
    /// Whether the built-in synth audio was muted in the previous block
    /// (VST / GS source active) so reverb tails can be flushed on transitions.
    pub(crate) builtin_muted: bool,
    /// Which built-in engine handled the previous block.
    pub(crate) active_builtin: BuiltinEngine,
    /// Lazily built Nocturne host adapter around the vendored Nocturne engine.
    pub(crate) nocturne_host: Option<Box<crate::engine::nocturne::NocturneHost>>,
    /// Background builder for the Nocturne engine (it takes a few seconds
    /// to build the instrument; the audio thread polls this channel).
    pub(crate) nocturne_rx:
        Option<std::sync::mpsc::Receiver<Box<crate::engine::nocturne::NocturneHost>>>,
}
