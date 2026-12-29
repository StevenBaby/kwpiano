use super::*;

/// Active tab in the Prelude engine-control window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum PreludeTab {
    #[default]
    Tone,
    Decay,
    Envelope,
    Global,
}

/// Active tab in the Nocturne engine-settings window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum NocturneTab {
    #[default]
    Tone,
    Hammer,
    Strings,
    Body,
    Output,
}

/// Active tab in the Terminal window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum LogTab {
    #[default]
    Output,
    MidiIn,
    MidiOut,
    #[cfg(feature = "mcp")]
    Mcp,
    /// Third-party plug-in stdout/stderr (captured from fd 1/2).
    Plugin,
}

/// Active tab in the main settings window (grouped by setting type).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum SettingsTab {
    #[default]
    Audio,
    Midi,
    Sound,
    Engine,
    File,
    Channels,
    Interface,
    Advanced,
    About,
}

#[derive(Clone, Debug)]
pub(super) struct SongMetaEditor {
    pub title: String,
    pub author: String,
    pub comment: String,
    pub instrument: String,
}

#[derive(Clone, Debug)]
pub(super) struct MidiInfoEditor {
    pub title: String,
    pub tempo_bpm: f64,
    pub time_num: u32,
    pub time_den: u32,
    /// File key-signature metadata: fifths (-7..=7) and major/minor flag.
    pub key_fifths: Option<i8>,
    pub key_minor: bool,
    pub tracks: usize,
    pub ppqn: Option<u16>,
}

/// One of the three main dashboard cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CardKind {
    Stage,
    Layout,
    Piano,
    Staff,
}

impl CardKind {
    pub(super) const ALL: [CardKind; 4] = [
        CardKind::Stage,
        CardKind::Layout,
        CardKind::Piano,
        CardKind::Staff,
    ];

    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Stage => "stage",
            Self::Layout => "layout",
            Self::Piano => "piano",
            Self::Staff => "staff",
        }
    }

    pub(super) fn index(self) -> usize {
        match self {
            Self::Stage => 0,
            Self::Layout => 1,
            Self::Piano => 2,
            Self::Staff => 3,
        }
    }
}

/// Persisted geometry/docking state for one main card.
///
/// Positions and sizes are in UI base units (multiplied by the UI scale):
/// `x`/`y` are relative to the main canvas top-left; `w` = None means full
/// content width; `h` = None means the card's default/automatic height.
#[derive(Clone, Copy, Debug)]
pub(super) struct CardState {
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub w: Option<f32>,
    pub h: Option<f32>,
    /// Outer width/height ratio captured when aspect lock is used
    /// (piano uses the real-keybed ratio instead).
    pub aspect: Option<f32>,
    pub aspect_lock: bool,
    pub docked: bool,
}

impl Default for CardState {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            w: None,
            h: None,
            aspect: None,
            aspect_lock: true,
            docked: true,
        }
    }
}

/// Active tab in the VST plug-in manager window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum VstTab {
    #[default]
    Instruments,
    Effects,
    Settings,
}

impl VstTab {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Instruments => "instruments",
            Self::Effects => "effects",
            Self::Settings => "settings",
        }
    }
    pub(super) fn from_key(key: Option<&str>) -> Self {
        match key {
            Some("effects") => Self::Effects,
            Some("settings") => Self::Settings,
            _ => Self::Instruments,
        }
    }
}

impl VstGroup {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::Folder => "folder",
            Self::Vendor => "vendor",
            Self::Type => "type",
            Self::Recent => "recent",
            Self::Favorites => "favorites",
        }
    }
    pub(super) fn from_key(key: Option<&str>) -> Self {
        match key {
            Some("folder") => Self::Folder,
            Some("vendor") => Self::Vendor,
            Some("type") => Self::Type,
            Some("recent") => Self::Recent,
            Some("favorites") => Self::Favorites,
            _ => Self::Flat,
        }
    }
}

impl Default for VstGroup {
    fn default() -> Self {
        Self::Flat
    }
}

/// Grouping mode for the VST instrument list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum VstGroup {
    Flat,
    Folder,
    Vendor,
    Type,
    Recent,
    Favorites,
}

/// One entry in the VST manager's Recent list.
#[derive(Clone, Debug)]
pub(super) struct VstRecentEntry {
    pub path: PathBuf,
    /// Favourite state slot id if this recent item was loaded from a favourite.
    pub favorite_id: Option<String>,
}

/// One favourited VST state slot (multiple slots may share one plug-in path).
#[derive(Clone, Debug)]
pub(super) struct VstFavoriteEntry {
    pub id: String,
    pub path: PathBuf,
    pub name: Option<String>,
}

/// Deterministic id for migrating a legacy path-only favourite.
pub(super) fn vst_legacy_favorite_id(path: &Path) -> String {
    let key = crate::vst::path_key(path);
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("m{h:016x}")
}

/// Renderer / GPU preference (restart required to take effect).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(super) enum RenderGpu {
    /// System-default OpenGL GPU (fastest startup).
    #[default]
    Auto,
    /// Explicit wgpu adapter picked by name.
    Adapter(String),
    /// Legacy config value.
    Discrete,
    /// Legacy config value.
    Wgpu,
}

impl RenderGpu {
    pub(super) fn from_key(key: Option<&str>) -> Self {
        match key {
            Some("discrete") => Self::Discrete,
            Some("wgpu") => Self::Wgpu,
            Some(s) if s.starts_with("adapter:") => {
                Self::Adapter(s["adapter:".len()..].to_string())
            }
            _ => Self::Auto,
        }
    }

    pub(super) fn key(&self) -> String {
        match self {
            Self::Auto => "auto".to_string(),
            Self::Discrete => "discrete".to_string(),
            Self::Wgpu => "wgpu".to_string(),
            Self::Adapter(n) => format!("adapter:{n}"),
        }
    }
}

/// Which footer control's popup is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FooterMenu {
    LabelStyle,
    Key,
    Velocity,
    Octave,
    Group,
    Channel,
}

/// Startup staging: draw the first frame before doing any slow IO; then load
/// user keymaps + open MIDI (fast) on frame 2, and start audio on frame 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum IoStage {
    WaitFirstFrame,
    Audio,
    Vst,
    Done,
}

/// Active sound source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SoundSource {
    Synth,
    Gs,
    Vst,
}

/// Window geometry remembered between runs (physical pixels, outer pos + inner size).
#[derive(Clone, Copy, Debug)]
pub(super) struct SavedWindow {
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) w: u32,
    pub(super) h: u32,
    pub(super) maximized: bool,
}

/// A saved window state is usable only if its top strip is visible on at least
/// one currently connected monitor (monitor layout may have changed since exit).
pub(super) fn saved_window_visible(win: &winit::window::Window, saved: &SavedWindow) -> bool {
    if saved.w < 300 || saved.h < 80 {
        return false;
    }
    let scale = win.scale_factor() as f32;
    let strip_h = (46.0 * scale) as i32;
    let need_w = (140.0 * scale) as i32;
    let need_h = (18.0 * scale) as i32;
    for m in win.available_monitors() {
        let mp = m.position();
        let ms = m.size();
        let (mx, my) = (mp.x, mp.y);
        let (mw, mh) = (ms.width as i32, ms.height as i32);
        let x1 = saved.x.max(mx);
        let x2 = (saved.x + saved.w as i32).min(mx + mw);
        if x2 - x1 < need_w {
            continue;
        }
        let y1 = saved.y.max(my);
        let y2 = (saved.y + strip_h).min(my + mh);
        if y2 - y1 >= need_h {
            return true;
        }
    }
    false
}

/// On-screen computer keyboard layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum KeyboardLayout {
    /// Standard full-size 104-key ANSI keyboard (default).
    #[default]
    Full104,
    /// Compact 60 % ANSI keyboard (61 keycaps).
    Compact61,
}

impl KeyboardLayout {
    pub(super) const ALL: [KeyboardLayout; 2] =
        [KeyboardLayout::Full104, KeyboardLayout::Compact61];

    pub(super) fn key(self) -> &'static str {
        match self {
            KeyboardLayout::Full104 => "full104",
            KeyboardLayout::Compact61 => "compact61",
        }
    }

    pub(super) fn from_key(s: &str) -> Option<Self> {
        match s {
            "full104" => Some(KeyboardLayout::Full104),
            "compact61" => Some(KeyboardLayout::Compact61),
            _ => None,
        }
    }

    pub(super) fn label(self, lang: UiLang) -> &'static str {
        match self {
            KeyboardLayout::Full104 => lang.pick("104 键（标准）", "104-key (full)"),
            KeyboardLayout::Compact61 => lang.pick("61 键（紧凑）", "61-key (compact)"),
        }
    }

    pub(super) fn short(self, lang: UiLang) -> &'static str {
        match self {
            KeyboardLayout::Full104 => lang.pick("104 键", "104-key"),
            KeyboardLayout::Compact61 => lang.pick("61 键", "61-key"),
        }
    }
}

/// 88-key piano rendering style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum PianoView {
    /// Flat 2D keyboard (default).
    #[default]
    Flat,
    /// Projected 3D top-down keyboard (egui mesh faces, works with glow + wgpu).
    Perspective,
}

impl PianoView {
    pub(super) const ALL: [PianoView; 2] = [PianoView::Flat, PianoView::Perspective];

    pub(super) fn key(self) -> &'static str {
        match self {
            PianoView::Flat => "flat",
            PianoView::Perspective => "3d",
        }
    }

    pub(super) fn from_key(s: Option<&str>) -> Self {
        match s {
            Some("3d") => PianoView::Perspective,
            _ => PianoView::Flat,
        }
    }

    pub(super) fn label(self, lang: UiLang) -> &'static str {
        match self {
            PianoView::Flat => lang.pick("2D 平面", "2D Flat"),
            PianoView::Perspective => lang.pick("3D 俯视", "3D Top-down"),
        }
    }
}

/// UI rendering quality: controls glow layers, 3D key detail/shadows and the
/// animated repaint rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum GraphicsQuality {
    #[default]
    High,
    Medium,
    Low,
}

impl GraphicsQuality {
    pub(super) const ALL: [Self; 3] = [Self::High, Self::Medium, Self::Low];

    pub(super) fn key(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
        }
    }

    pub(super) fn from_key(s: Option<&str>) -> Self {
        match s {
            Some("medium") => Self::Medium,
            Some("low") => Self::Low,
            _ => Self::High,
        }
    }

    pub(super) fn label(self, lang: UiLang) -> &'static str {
        match self {
            Self::High => lang.pick("高", "High"),
            Self::Medium => lang.pick("中", "Medium"),
            Self::Low => lang.pick("低", "Low"),
        }
    }

    pub(super) fn frame_interval_ms(self) -> u64 {
        match self {
            Self::High => 16,
            Self::Medium => 22,
            Self::Low => 33,
        }
    }
}

/// How the computer-keyboard keycaps print their notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum KeyLabelStyle {
    /// Absolute note names: C4, C#4, D4 …
    #[default]
    Name,
    /// 数字: movable numbered degrees relative to the selected key (1 = tonic).
    Number,
    /// 固定数字: fixed numbered degrees anchored at C (C = 1, D = 2 …).
    FixedNumber,
    /// 唱名: movable-do syllables (Do Re Mi …) relative to the selected key.
    Syllable,
    /// 固定唱名: fixed-do syllables anchored at C (C = Do, D = Re …).
    FixedSyllable,
}

impl KeyLabelStyle {
    pub(super) const ALL: [KeyLabelStyle; 5] = [
        KeyLabelStyle::Number,
        KeyLabelStyle::FixedNumber,
        KeyLabelStyle::Name,
        KeyLabelStyle::Syllable,
        KeyLabelStyle::FixedSyllable,
    ];

    pub(super) fn key(self) -> &'static str {
        match self {
            KeyLabelStyle::Name => "name",
            KeyLabelStyle::Number => "number",
            KeyLabelStyle::FixedNumber => "fixed_number",
            KeyLabelStyle::Syllable => "syllable",
            KeyLabelStyle::FixedSyllable => "fixed_syllable",
        }
    }

    pub(super) fn from_key(s: &str) -> Option<Self> {
        match s {
            "name" | "absolute" => Some(KeyLabelStyle::Name),
            // Legacy "solfege" was the movable numbered mode before the
            // syllable modes were introduced; legacy "fixed" was fixed numbers.
            "number" | "solfege" => Some(KeyLabelStyle::Number),
            "fixed_number" | "fixed" | "fixedsolfege" => Some(KeyLabelStyle::FixedNumber),
            "syllable" => Some(KeyLabelStyle::Syllable),
            "fixed_syllable" => Some(KeyLabelStyle::FixedSyllable),
            _ => None,
        }
    }

    /// Tonic pitch used by the numbered and solfège modes.
    pub(super) fn label_tonic(self, key_sig: i32) -> i32 {
        match self {
            KeyLabelStyle::Number | KeyLabelStyle::Syllable => 60 + key_semitones(key_sig),
            KeyLabelStyle::FixedNumber | KeyLabelStyle::FixedSyllable | KeyLabelStyle::Name => 60,
        }
    }

    pub(super) fn label(self, lang: UiLang) -> &'static str {
        match self {
            KeyLabelStyle::Name => lang.pick("音名", "Note names"),
            KeyLabelStyle::Number => lang.pick("数字", "Numbers"),
            KeyLabelStyle::FixedNumber => lang.pick("固定数字", "Fixed numbers"),
            KeyLabelStyle::Syllable => lang.pick("唱名", "Movable-do"),
            KeyLabelStyle::FixedSyllable => lang.pick("固定唱名", "Fixed-do"),
        }
    }

    /// Footer caption padded to equal width (zh: 4 CJK glyphs, en: 13
    /// monospace cells) so switching never changes the footer line width.
    pub(super) fn footer_label(self, lang: UiLang) -> &'static str {
        match (self, lang) {
            (KeyLabelStyle::Name, UiLang::Zh) => "音名　　",
            (KeyLabelStyle::Number, UiLang::Zh) => "数字　　",
            (KeyLabelStyle::FixedNumber, UiLang::Zh) => "固定数字",
            (KeyLabelStyle::Syllable, UiLang::Zh) => "唱名　　",
            (KeyLabelStyle::FixedSyllable, UiLang::Zh) => "固定唱名",
            (KeyLabelStyle::Name, UiLang::En) => "Note names   ",
            (KeyLabelStyle::Number, UiLang::En) => "Numbers      ",
            (KeyLabelStyle::FixedNumber, UiLang::En) => "Fixed numbers",
            (KeyLabelStyle::Syllable, UiLang::En) => "Movable-do   ",
            (KeyLabelStyle::FixedSyllable, UiLang::En) => "Fixed-do     ",
        }
    }
}

/// One keycap of the on-screen computer-keyboard layout.
#[derive(Clone, Copy, Debug)]
pub(super) struct LayoutKey {
    /// Sounding note (C4 = 60) when this key is mapped; None for decoration / function keys.
    pub(super) note: Option<u8>,
    /// Logical input channel (-1 MIDI, 0 left, 1 right) for mapped keys.
    pub(super) channel: Option<i8>,
    /// Function action (octave / velocity for hand 0 or 1, sustain pedal) or None.
    pub(super) func: Option<KeyFunc>,
    pub(super) rect: Rect,
    pub(super) label: &'static str,
    /// Windows virtual-key code (drives the kwpiano keymap lookup + tests).
    #[allow(dead_code)]
    pub(super) vk: u16,
}

/// Export dialog state (separate viewport window).
#[derive(Clone)]
pub(super) struct ExportDialogState {
    pub(super) source: PathBuf,
    pub(super) title: String,
    pub(super) format: crate::export::ExportFormat,
    pub(super) output: String,
    pub(super) sample_rate: u32,
    pub(super) wav_bits: u8,
    pub(super) mp3_kbps: u32,
    pub(super) mp4_res_idx: usize,
    pub(super) mp4_fps_num: u32,
    pub(super) mp4_fps_den: u32,
    pub(super) mp4_video_mbps: u32,
    pub(super) mp4_audio_kbps: u32,
    pub(super) mp4_export_audio: bool,
    pub(super) playback_speed: f32,
    pub(super) overwrite_existing: bool,
    pub(super) encoder: crate::export::ExportEncoder,
    pub(super) export_render_gpu: crate::export::ExportRenderGpu,
    pub(super) gpu: crate::export::ExportGpu,
    pub(super) midi_ppqn: u16,
    pub(super) progress: f32,
    pub(super) status: String,
    pub(super) running: bool,
    pub(super) error: Option<String>,
    pub(super) done: Option<String>,
    pub(super) started_at: Option<std::time::Instant>,
    pub(super) center: bool,
    /// Last measured content height for auto-fitting the export viewport.
    pub(super) auto_h: f32,
}

/// Active offline frame renderer for MP4 export (virtual clock driven by the UI).
pub(super) struct OfflineVideoRender {
    pub(super) fps_num: u32,
    pub(super) fps_den: u32,
    pub(super) total_frames: u64,
    pub(super) next_frame: u64,
    pub(super) tx: std::sync::mpsc::SyncSender<crate::export::VideoFrame>,
    pub(super) aborted: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(super) virtual_dt: f32,
    pub(super) started: std::time::Instant,
    pub(super) capture_w: u32,
    pub(super) capture_h: u32,
    pub(super) window_logical: (f32, f32),
    pub(super) voice_timeline: std::sync::Arc<std::sync::Mutex<crate::export::VoiceTimeline>>,
    pub(super) render_device: Option<crate::export::ExportRenderDevice>,
    /// Wait for the main window viewport to settle before rendering frame 0.
    pub(super) wait_frames: u8,
    pub(super) last_viewport: Option<(f32, f32)>,
}

/// Fade-out state of one chord chip slot (-2 all merged, -1 MIDI, 0 left, 1 right).
#[derive(Clone, Default)]
pub(super) struct ChordFade {
    pub(super) label: String,
    pub(super) bass: u8,
    pub(super) alpha: f32,
}

/// One key of the 88-key piano at the bottom.
#[derive(Clone, Copy, Debug)]
pub(super) struct PianoKey {
    pub(super) note: u8,
    pub(super) rect: Rect,
    pub(super) black: bool,
}

/// Mode of the key-binding editor dialog (tabs like the Settings window).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyEditorMode {
    Note,
    Preset,
}

/// One preset entry modeled after FreePiano's controllers preset menu
/// (`controllers_ch.txt`): a category, a label and the key action it binds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct KeyPreset {
    pub kind: FuncKind,
    pub ch: u8,
    pub step: i32,
    pub group_zh: &'static str,
    pub group_en: &'static str,
    pub zh: &'static str,
    pub en: &'static str,
}

/// Preset categories in FreePiano controllers order.
pub(super) const KEY_PRESET_GROUPS: &[(&str, &str)] = &[
    ("播放控制", "Playback"),
    ("曲调", "Key"),
    ("分组", "Group"),
    ("右手延音", "Sustain"),
    ("八度", "Octave"),
    ("力度", "Velocity"),
];

/// FreePiano-style preset list (supported actions only: playback, key,
/// group, sustain, octave, velocity).
pub(super) const KEY_PRESETS: &[KeyPreset] = &[
    KeyPreset {
        kind: FuncKind::Play,
        ch: 0,
        step: 0,
        group_zh: "播放控制",
        group_en: "Playback",
        zh: "播放",
        en: "Play",
    },
    KeyPreset {
        kind: FuncKind::Pause,
        ch: 0,
        step: 0,
        group_zh: "播放控制",
        group_en: "Playback",
        zh: "暂停",
        en: "Pause",
    },
    KeyPreset {
        kind: FuncKind::Record,
        ch: 0,
        step: 0,
        group_zh: "播放控制",
        group_en: "Playback",
        zh: "录制",
        en: "Record",
    },
    KeyPreset {
        kind: FuncKind::Stop,
        ch: 0,
        step: 0,
        group_zh: "播放控制",
        group_en: "Playback",
        zh: "停止",
        en: "Stop",
    },
    KeyPreset {
        kind: FuncKind::PlayPause,
        ch: 0,
        step: 0,
        group_zh: "播放控制",
        group_en: "Playback",
        zh: "播放/暂停",
        en: "Play/Pause",
    },
    KeyPreset {
        kind: FuncKind::RecordStop,
        ch: 0,
        step: 0,
        group_zh: "播放控制",
        group_en: "Playback",
        zh: "录音/停止",
        en: "Record/Stop",
    },
    KeyPreset {
        kind: FuncKind::KeyUp,
        ch: 0,
        step: 1,
        group_zh: "曲调",
        group_en: "Key",
        zh: "曲调+",
        en: "Key +",
    },
    KeyPreset {
        kind: FuncKind::KeyDown,
        ch: 0,
        step: 1,
        group_zh: "曲调",
        group_en: "Key",
        zh: "曲调−",
        en: "Key −",
    },
    KeyPreset {
        kind: FuncKind::GroupUp,
        ch: 0,
        step: 1,
        group_zh: "分组",
        group_en: "Group",
        zh: "分组+",
        en: "Group +",
    },
    KeyPreset {
        kind: FuncKind::GroupDown,
        ch: 0,
        step: 1,
        group_zh: "分组",
        group_en: "Group",
        zh: "分组−",
        en: "Group −",
    },
    KeyPreset {
        kind: FuncKind::GroupSet,
        ch: 0,
        step: 0,
        group_zh: "分组",
        group_en: "Group",
        zh: "分组0",
        en: "Group 0",
    },
    KeyPreset {
        kind: FuncKind::GroupSet,
        ch: 0,
        step: 1,
        group_zh: "分组",
        group_en: "Group",
        zh: "分组1",
        en: "Group 1",
    },
    KeyPreset {
        kind: FuncKind::GroupSet,
        ch: 0,
        step: 2,
        group_zh: "分组",
        group_en: "Group",
        zh: "分组2",
        en: "Group 2",
    },
    KeyPreset {
        kind: FuncKind::GroupSet,
        ch: 0,
        step: 3,
        group_zh: "分组",
        group_en: "Group",
        zh: "分组3",
        en: "Group 3",
    },
    KeyPreset {
        kind: FuncKind::GroupSet,
        ch: 0,
        step: 4,
        group_zh: "分组",
        group_en: "Group",
        zh: "分组4",
        en: "Group 4",
    },
    KeyPreset {
        kind: FuncKind::GroupSet,
        ch: 0,
        step: 5,
        group_zh: "分组",
        group_en: "Group",
        zh: "分组5",
        en: "Group 5",
    },
    KeyPreset {
        kind: FuncKind::GroupSet,
        ch: 0,
        step: 6,
        group_zh: "分组",
        group_en: "Group",
        zh: "分组6",
        en: "Group 6",
    },
    KeyPreset {
        kind: FuncKind::Sustain,
        ch: 0,
        step: 0,
        group_zh: "右手延音",
        group_en: "Sustain",
        zh: "Sustain（按住）",
        en: "Sustain (hold)",
    },
    KeyPreset {
        kind: FuncKind::SustainSwitch,
        ch: 0,
        step: 0,
        group_zh: "右手延音",
        group_en: "Sustain",
        zh: "Sustain switch",
        en: "Sustain switch",
    },
    KeyPreset {
        kind: FuncKind::OctUp,
        ch: 0,
        step: 1,
        group_zh: "八度",
        group_en: "Octave",
        zh: "左手八度+",
        en: "Left octave +",
    },
    KeyPreset {
        kind: FuncKind::OctDown,
        ch: 0,
        step: 1,
        group_zh: "八度",
        group_en: "Octave",
        zh: "左手八度−",
        en: "Left octave −",
    },
    KeyPreset {
        kind: FuncKind::OctUp,
        ch: 1,
        step: 1,
        group_zh: "八度",
        group_en: "Octave",
        zh: "右手八度+",
        en: "Right octave +",
    },
    KeyPreset {
        kind: FuncKind::OctDown,
        ch: 1,
        step: 1,
        group_zh: "八度",
        group_en: "Octave",
        zh: "右手八度−",
        en: "Right octave −",
    },
    KeyPreset {
        kind: FuncKind::VelUp,
        ch: 0,
        step: 1,
        group_zh: "力度",
        group_en: "Velocity",
        zh: "左手力度+1",
        en: "Left velocity +1",
    },
    KeyPreset {
        kind: FuncKind::VelDown,
        ch: 0,
        step: 1,
        group_zh: "力度",
        group_en: "Velocity",
        zh: "左手力度−1",
        en: "Left velocity −1",
    },
    KeyPreset {
        kind: FuncKind::VelUp,
        ch: 1,
        step: 1,
        group_zh: "力度",
        group_en: "Velocity",
        zh: "右手力度+1",
        en: "Right velocity +1",
    },
    KeyPreset {
        kind: FuncKind::VelDown,
        ch: 1,
        step: 1,
        group_zh: "力度",
        group_en: "Velocity",
        zh: "右手力度−1",
        en: "Right velocity −1",
    },
    KeyPreset {
        kind: FuncKind::VelUp,
        ch: 0,
        step: 10,
        group_zh: "力度",
        group_en: "Velocity",
        zh: "左手力度+10",
        en: "Left velocity +10",
    },
    KeyPreset {
        kind: FuncKind::VelDown,
        ch: 0,
        step: 10,
        group_zh: "力度",
        group_en: "Velocity",
        zh: "左手力度−10",
        en: "Left velocity −10",
    },
    KeyPreset {
        kind: FuncKind::VelUp,
        ch: 1,
        step: 10,
        group_zh: "力度",
        group_en: "Velocity",
        zh: "右手力度+10",
        en: "Right velocity +10",
    },
    KeyPreset {
        kind: FuncKind::VelDown,
        ch: 1,
        step: 10,
        group_zh: "力度",
        group_en: "Velocity",
        zh: "右手力度−10",
        en: "Right velocity −10",
    },
];

/// Top-level tabs of the key binding dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyEditorTab {
    Note,
    Preset,
    Settings,
}

/// Live state of the key-binding editor dialog (right-click a keycap while
/// editing the keyboard layout).
#[derive(Clone, Debug)]
pub(super) struct KeyEditorState {
    pub vk: u16,
    pub key_label: String,
    pub tab: KeyEditorTab,
    pub mode: KeyEditorMode,
    /// Note letter index 0..6 = C D E F G A B.
    pub letter: usize,
    /// -1 = ♭, 0 = natural, +1 = ♯.
    pub accidental: i8,
    /// Scientific octave (C4 = middle C).
    pub octave: i32,
    /// Input channel 0..7 (FreePiano key setting channel buttons).
    pub channel: u8,
    /// Index into `KEY_PRESETS` for the Preset tab.
    pub preset_idx: usize,
}

impl KeyEditorState {
    pub fn note_offset(&self) -> i32 {
        const BASE: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
        let base = BASE[self.letter.min(6)];
        let midi = 12 * (self.octave + 1) + base + self.accidental as i32;
        midi - 60
    }

    /// Numbered note label (1..7 = C D E F G A B) with accidental prefix.
    pub fn note_number_label(&self) -> String {
        const NUM: [&str; 7] = ["1", "2", "3", "4", "5", "6", "7"];
        let acc = match self.accidental {
            -1 => "b",
            1 => "#",
            _ => "",
        };
        format!("{}{}", acc, NUM[self.letter.min(6)])
    }

    pub fn preset(&self) -> &'static KeyPreset {
        &KEY_PRESETS[self.preset_idx.min(KEY_PRESETS.len() - 1)]
    }

    pub fn set_from_midi(&mut self, note: u8) {
        let midi = note as i32;
        self.octave = midi.div_euclid(12) - 1;
        let pitch = midi.rem_euclid(12) as usize;
        let (letter, accidental) = match pitch {
            0 => (0, 0),
            1 => (0, 1),
            2 => (1, 0),
            3 => (1, 1),
            4 => (2, 0),
            5 => (3, 0),
            6 => (3, 1),
            7 => (4, 0),
            8 => (4, 1),
            9 => (5, 0),
            10 => (5, 1),
            _ => (6, 0),
        };
        self.letter = letter;
        self.accidental = accidental;
        self.mode = KeyEditorMode::Note;
    }

    pub fn set_from_offset(&mut self, offset: i32) {
        let midi = (60 + offset).clamp(0, 127) as u8;
        self.set_from_midi(midi);
    }
}
