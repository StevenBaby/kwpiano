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

/// The 12 key signatures in FreePiano order (KeySignature 0..=11, semitone offsets).
pub(super) const KEY_NAMES: [&str; 12] = [
    "C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

pub(super) fn key_name(idx: i32) -> &'static str {
    KEY_NAMES[idx.rem_euclid(12) as usize]
}
