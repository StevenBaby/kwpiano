use super::*;

/// Localized display name for a built-in sound preset.
pub(super) fn preset_name(p: Preset, lang: UiLang) -> &'static str {
    match lang {
        UiLang::Zh => p.label(),
        UiLang::En => match p {
            Preset::Grand => "Grand Piano",
            Preset::Upright => "Upright Piano",
            Preset::Epiano => "E-Piano",
            Preset::Marimba => "Marimba",
            Preset::MusicBox => "Music Box",
            Preset::Organ => "Organ",
            Preset::Strings => "Strings",
            Preset::Pad => "Pad",
            Preset::Lead => "Lead",
            Preset::Custom => "Custom",
        },
    }
}

pub(super) fn nocturne_preset_name(p: NocturnePreset, lang: UiLang) -> &'static str {
    match lang {
        UiLang::Zh => match p {
            NocturnePreset::Concert => "音乐会三角钢琴",
            NocturnePreset::Studio => "录音室三角钢琴",
            NocturnePreset::Warm => "温暖三角钢琴",
            NocturnePreset::Custom => "自定义",
        },
        UiLang::En => match p {
            NocturnePreset::Concert => "Concert Grand",
            NocturnePreset::Studio => "Studio Grand",
            NocturnePreset::Warm => "Warm Grand",
            NocturnePreset::Custom => "Custom",
        },
    }
}

pub(super) fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

/// UI language actually in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum UiLang {
    Zh,
    En,
}

/// Language preference stored in config ("system" / "zh" / "en").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum LangPref {
    #[default]
    System,
    Zh,
    En,
}

impl LangPref {
    pub(super) const ALL: [LangPref; 3] = [LangPref::System, LangPref::Zh, LangPref::En];

    pub(super) fn key(self) -> &'static str {
        match self {
            LangPref::System => "system",
            LangPref::Zh => "zh",
            LangPref::En => "en",
        }
    }

    pub(super) fn from_key(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "system" => Some(LangPref::System),
            "zh" => Some(LangPref::Zh),
            "en" => Some(LangPref::En),
            _ => None,
        }
    }

    /// Label shown in the language dropdown (always native: System / 中文 / English).
    pub(super) fn menu_label(self) -> &'static str {
        match self {
            LangPref::System => "System",
            LangPref::Zh => "中文",
            LangPref::En => "English",
        }
    }
}

/// Windows UI language: Chinese → Zh, anything else (or unsupported) → En.
pub(super) fn detect_system_lang() -> UiLang {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetUserDefaultUILanguage() -> u16;
        }
        let id = unsafe { GetUserDefaultUILanguage() };
        // Primary language id 0x04 = Chinese (zh-CN / zh-TW / zh-HK …).
        if id & 0x03FF == 0x04 {
            UiLang::Zh
        } else {
            UiLang::En
        }
    }
    #[cfg(not(windows))]
    {
        UiLang::En
    }
}

impl LangPref {
    pub(super) fn resolve(self) -> UiLang {
        match self {
            LangPref::System => detect_system_lang(),
            LangPref::Zh => UiLang::Zh,
            LangPref::En => UiLang::En,
        }
    }
}

impl UiLang {
    pub(super) fn pick(self, zh: &'static str, en: &'static str) -> &'static str {
        match self {
            UiLang::Zh => zh,
            UiLang::En => en,
        }
    }
}

/// Key choices by stable code: 0..=11 keep the original FreePiano order/names,
/// 12 = C#, 13 = Cb, 14 = Gb.
pub(super) const KEY_NAMES: [&str; 15] = [
    "C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B", "C#", "Cb", "Gb",
];

/// Display order in Key selectors (C centered, sharps left, flats right):
/// C# F# B E A D G C F Bb Eb Ab Db Gb Cb.
pub(super) const KEY_CHOICES: [i32; 15] = [12, 6, 11, 4, 9, 2, 7, 0, 5, 10, 3, 8, 1, 14, 13];

pub(super) fn key_name(idx: i32) -> &'static str {
    KEY_NAMES[idx.rem_euclid(15) as usize]
}

/// Semitone transposition offset for a key code.
pub(super) const KEY_SEMITONES: [i32; 15] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 1, 11, 6];

pub(super) fn key_semitones(code: i32) -> i32 {
    KEY_SEMITONES[code.rem_euclid(15) as usize]
}

/// Key-signature fifths (-7..=+7) for each key code.
pub(super) const KEY_FIFTHS: [i32; 15] = [0, -5, 2, -3, 4, -1, 6, 1, -4, 3, -2, 5, 7, -7, -6];

pub(super) fn key_index_to_fifths(code: i32) -> i32 {
    KEY_FIFTHS[code.rem_euclid(15) as usize]
}

/// Convert a FreePiano semitone key-signature offset (-4..=7) into one of the
/// 0..=11 live key codes sharing the same pitch class.
pub(super) fn key_code_from_semitone(semi: i32) -> i32 {
    semi.rem_euclid(12)
}

/// Map a MIDI key signature name (e.g. "C# major", "Ab minor") to one of the
/// 15 selectable key codes (14 original + C#/Cb/Gb).
#[allow(dead_code)]
pub(super) fn midi_key_code(tonic: &str, minor: bool) -> Option<i32> {
    const MAJOR: [(&str, i32); 15] = [
        ("Cb", 13),
        ("Gb", 6),
        ("Db", 1),
        ("Ab", 8),
        ("Eb", 3),
        ("Bb", 10),
        ("F", 5),
        ("C", 0),
        ("G", 7),
        ("D", 2),
        ("A", 9),
        ("E", 4),
        ("B", 11),
        ("F#", 6),
        ("C#", 12),
    ];
    const MINOR: [(&str, i32); 15] = [
        ("Ab", 13),
        ("Eb", 6),
        ("Bb", 1),
        ("F", 8),
        ("C", 3),
        ("G", 10),
        ("D", 5),
        ("A", 0),
        ("E", 7),
        ("B", 2),
        ("F#", 9),
        ("C#", 4),
        ("G#", 11),
        ("D#", 6),
        ("A#", 12),
    ];
    let table = if minor { &MINOR } else { &MAJOR };
    table
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(tonic))
        .map(|(_, c)| *c)
}

/// Effective UI language key ("zh" or "en") for a stored preference.
pub(crate) fn effective_language_key(pref: Option<&str>) -> &'static str {
    let lp = pref.and_then(LangPref::from_key).unwrap_or_default();
    match lp.resolve() {
        UiLang::Zh => "zh",
        UiLang::En => "en",
    }
}
