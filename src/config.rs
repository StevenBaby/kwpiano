//! Persistent settings in JSON: `<exe dir>\config.json` (falls back to
//! `%APPDATA%\kwpiano\config.json` when the program directory is not writable).
//! e.g. `{ "midi_input": "loopMIDI Port1", "preset": "grand", "volume": 0.82 }`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// One entry of the top-level `channels` display config.
/// `channel`: -2 = all channels merged (total chord), -1 = MIDI keyboard,
/// 0 = computer-keyboard left hand, 1 = right hand.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChannelColorEntry {
    pub channel: i8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
}

/// One persisted input channel's live settings.
#[derive(Clone, Serialize, Deserialize)]
pub struct PlayChannelConfig {
    #[serde(default)]
    pub octave: i32,
    #[serde(default = "default_channel_velocity")]
    pub velocity: i32,
}

fn default_channel_velocity() -> i32 {
    127
}

impl Default for PlayChannelConfig {
    fn default() -> Self {
        Self {
            octave: 0,
            velocity: 127,
        }
    }
}

/// One persisted FreePiano-style live setting group.
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct PlayGroupConfig {
    #[serde(default)]
    pub octave_left: i32,
    #[serde(default)]
    pub octave_right: i32,
    #[serde(default)]
    pub velocity_left: i32,
    #[serde(default)]
    pub velocity_right: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_signature: Option<String>,
    /// All input-channel settings (0..7); older configs only have the two
    /// hand fields above.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channels: Vec<PlayChannelConfig>,
}

/// One persisted favourite VST state entry. Legacy configs stored plain paths;
/// both forms deserialize transparently via `#[serde(untagged)]`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum VstFavoriteConfig {
    Legacy(String),
    Entry {
        id: String,
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
}

/// One persisted Recent VST entry; optional `favorite_id` links it to an
/// independent favourite state slot. Legacy configs stored plain paths.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum VstRecentConfig {
    Legacy(String),
    Entry {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        favorite_id: Option<String>,
    },
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Config {
    /// kwpiano version that last wrote this config file (for upgrades / diagnostics).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_version: Option<String>,
    /// Config format version (currently 1). Bump only for incompatible changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_version: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_input: Option<String>,
    /// Selected MIDI output device name (None = disabled / None option).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_output: Option<String>,
    /// MIDI input channel filter: 1..=16, or None/0 = all channels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_input_channel: Option<u8>,
    /// MIDI output channel (0-based wire channel 0..=15).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_output_channel: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<f32>,
    /// "dark" (default) or "light"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qwerty: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub octave: Option<i32>,
    /// Show the performance info card (default true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_stage: Option<bool>,
    /// Show the FreePiano-style computer-keyboard layout panel (on by default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_layout: Option<bool>,
    /// Show the 88-key piano keyboard card at the bottom (default true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_piano: Option<bool>,
    /// Show the staff-notation card (default true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_staff: Option<bool>,
    /// Manual main-card sizes in UI base units (multiplied by UI scale).
    /// Width None = full content width; height None = default/automatic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_card_w: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_card_h: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_card_x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_card_y: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_card_aspect: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_aspect_lock: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_docked: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_card_w: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_card_h: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_card_x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_card_y: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_card_aspect: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_aspect_lock: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_docked: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piano_card_w: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piano_card_h: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piano_card_x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piano_card_y: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piano_card_aspect: Option<f32>,
    /// Keep the piano keybed at a real acoustic-piano aspect ratio
    /// (52 white keys × 23.5 mm wide / 150 mm long); default true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piano_aspect_lock: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piano_docked: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub staff_card_w: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub staff_card_h: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub staff_card_x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub staff_card_y: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub staff_card_aspect: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub staff_aspect_lock: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub staff_docked: Option<bool>,
    /// Show the native splash pre-window at startup (default true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_splash: Option<bool>,
    /// Hiding the main window to the system tray when closing (default true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub close_to_tray: Option<bool>,
    /// Show the system tray icon (default false).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_tray_icon: Option<bool>,
    /// Block Windows/system hotkeys while kwpiano is in the foreground.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_system_hotkeys: Option<bool>,
    /// Keep computer-keyboard playing while kwpiano is in the background.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_play: Option<bool>,
    /// Allow more than one kwpiano process (default false = single instance).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_multiple_instances: Option<bool>,
    /// Output API: "WASAPI" or "ASIO" (default WASAPI).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_host: Option<String>,
    /// Output device id, e.g. "asio:KoordASIO" (default: system default device).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_device: Option<String>,
    /// WASAPI sub-mode when `audio_host` is "WASAPI": "shared" (default) or "exclusive".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wasapi_mode: Option<String>,
    /// On-screen computer keyboard layout: "full104" (default) or "compact61".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyboard_layout: Option<String>,
    /// Active computer-keyboard keymap name (file stem in `<data dir>\keymap`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keymap: Option<String>,
    /// Sound source: "synth" (default), "gs" (Microsoft GS Wavetable Synth) or "vst".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_source: Option<String>,
    /// Selected VST3 plug-in bundle/file path (used when `sound_source` is "vst").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vst_plugin: Option<String>,

    /// Local MCP (JSON-RPC over HTTP) server port on 127.0.0.1. None/0 =
    /// disabled by default; enable in Settings → Advanced → MCP (default port 47650).
    #[cfg(feature = "mcp")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_port: Option<u16>,
    /// Local MCP listen host (default "127.0.0.1"; "0.0.0.0" allows LAN remote debugging).
    #[cfg(feature = "mcp")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_host: Option<String>,
    /// Token required by the MCP dashboard and HTTP /api/* endpoints. Generated
    /// automatically and persisted on first MCP start.
    #[cfg(feature = "mcp")]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_token: Option<String>,
    /// Last active tab in the VST manager window: "instruments" / "effects" / "settings".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vst_tab: Option<String>,
    /// Last grouping tab in the VST manager list: "flat" / "folder" / "vendor" / "type" / "recent" / "favorites".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vst_group: Option<String>,
    /// Extra folders scanned for VST3/VST2 plug-ins in addition to the standard folders.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vst_scan_paths: Option<Vec<String>>,
    /// Standard scan folders the user removed (hidden from scanning/listing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vst_scan_excluded: Option<Vec<String>>,
    /// Saved VST editor window outer sizes in logical pixels, keyed by path_key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vst_editor_sizes: Option<std::collections::BTreeMap<String, [f32; 2]>>,
    /// Recently loaded VST entries, most recent first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vst_recent: Option<Vec<VstRecentConfig>>,
    /// Favourited VST state entries (a plug-in may have several independent states).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vst_favorites: Option<Vec<VstFavoriteConfig>>,
    /// Legacy custom state names keyed by path_key (migrated into `vst_favorites`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vst_favorite_names: Option<std::collections::BTreeMap<String, String>>,
    /// Favourite state slot id of the currently loaded plug-in (for save routing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vst_active_favorite: Option<String>,
    /// OpenGL GPU preference: "auto" (default, fast startup) or "discrete"
    /// (force the high-performance GPU; fixes Intel iGPU OpenGL flicker).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_gpu: Option<String>,
    /// UI graphics quality: "high" (default), "medium" or "low".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphics_quality: Option<String>,
    /// 88-key piano view: "flat" (2D, default) or "3d" (projected top-down).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piano_view: Option<String>,
    /// Computer-keyboard keycap note labels: "number" (1 2 3 4 5 6 7, default) or "absolute" (C4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_label_style: Option<String>,
    /// Display style for ACTIVE NOTES chips ("name", "number", ... same keys as key_label_style).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_note_style: Option<String>,
    /// CHORD display style: "name" (default) or "degree" (Roman numerals).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chord_display_style: Option<String>,
    /// Per-hand octave shifts (hand 0 = left / main block, hand 1 = right / numpad).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub octave_left: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub octave_right: Option<i32>,
    /// Per-hand velocities (0..=127).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub velocity_left: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub velocity_right: Option<i32>,
    /// Latched Sustain switch in the computer-keyboard status footer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sustain_latch: Option<bool>,
    /// Blink the footer Sustain button while its master latch is active.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sustain_blink: Option<bool>,
    /// Seconds for active-note chips and piano key glow to fade while a
    /// released note is kept alive by sustain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_note_decay: Option<f32>,
    /// Seconds for a chord chip to fade out after that chord is no longer
    /// formed by the visible/decaying notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_chord_decay: Option<f32>,
    /// Record incoming MIDI/computer-keyboard signals for the Terminal MIDI IN tab (debug).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_midi_in: Option<bool>,
    /// Record outgoing MIDI signals for the Terminal MIDI OUT tab (debug).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_midi_out: Option<bool>,
    /// Show the Terminal item in the main window right-click menu.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_menu_terminal: Option<bool>,
    /// Linux: load the VST on a worker thread (async). false = load on the
    /// UI/main thread (blocks the UI but is the fallback if a plug-in
    /// misbehaves off-main). Default true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vst_async_load: Option<bool>,
    /// Key signature name: "C" (default), "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_signature: Option<String>,
    /// Saved FreePiano-style setting groups (F1/F2 switch the live group).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play_groups: Option<Vec<PlayGroupConfig>>,
    /// Active live setting group index (0-based).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play_group: Option<usize>,
    /// Deprecated: previously selected single input channel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<usize>,
    /// Input channel assigned to each computer-keyboard hand (left, right).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hand_channels: Option<Vec<u8>>,
    /// Last directory used by song open/save dialogs (defaults to `<exe dir>\song`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_song_dir: Option<String>,
    /// Loop song playback when the end is reached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_playback: Option<bool>,
    /// Song playback speed multiplier (default 1.0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playback_speed: Option<f32>,
    /// Show the Save button in the transport bar (default false).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_save_button: Option<bool>,
    /// Show the Save As button in the transport bar (default false).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_save_as_button: Option<bool>,
    /// Start song playback right after opening a file (default true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_play_on_open: Option<bool>,
    /// Legacy RGB colours for input channels -1 (MIDI), 0 (left), 1 (right).
    /// Migrated into `channels` on load; no longer written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_colors: Option<Vec<[u8; 3]>>,
    /// Legacy merged / total-channel chord colour. Migrated into `channels`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_chord_color: Option<[u8; 3]>,
    /// Per-channel display config; channel -2 is the merged/all-channel chord.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<Vec<ChannelColorEntry>>,
    /// Reverb amount multiplier: 0.0 = off, 1.0 = each preset's default wet level (0..=2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverb: Option<f32>,
    /// Prelude (kwp-core1) built-in synthesizer UI controls (None = neutral defaults).
    #[serde(default, alias = "kwp_core1", skip_serializing_if = "Option::is_none")]
    pub prelude: Option<crate::synth::PreludeParams>,
    /// Global built-in-engine A4 reference frequency in Hz (default 440.0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine_a4: Option<f32>,
    /// Global built-in-engine temperament key (default "equal").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine_temperament: Option<String>,
    /// Active built-in engine key ("prelude" or "nocturne").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builtin_engine: Option<String>,
    /// Per-sound Prelude overwrites (only sounds differing from factory are stored).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prelude_patches: Option<std::collections::BTreeMap<String, crate::synth::PreludePatch>>,
    /// Active Nocturne preset key ("concert", "studio", "warm", "custom").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nocturne_preset: Option<String>,
    /// Saved Nocturne Custom model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nocturne_custom_model: Option<crate::engine::nocturne::params::PianoModel>,
    /// Selected user Nocturne engine model (file stem in `<data dir>\engine`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nocturne_user_model: Option<String>,
    /// Selected user Prelude engine model (file stem in `<data dir>\engine\prelude`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prelude_user_model: Option<String>,
    /// Manual UI scale factor; `None` = auto (follow window width).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_scale: Option<f32>,
    /// UI language: "system" (default, follow Windows UI language, fallback English),
    /// "zh" (中文) or "en" (English).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Last window state at exit: outer position + inner size in physical pixels
    /// and whether the window was maximized (geometry is the last non-maximized one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_x: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_y: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_w: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_h: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_maximized: Option<bool>,
    /// Unknown keys written by a newer kwpiano version; preserved on rewrite so
    /// updating/downgrading never drops settings it does not understand.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

pub fn config_path() -> Option<PathBuf> {
    Some(crate::paths::config_file())
}

pub const CURRENT_CONFIG_VERSION: u32 = 1;

pub fn current_app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn load() -> Config {
    let Some(path) = config_path() else {
        return Config::default();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Config::default();
    };
    match serde_json::from_str::<Config>(&text) {
        Ok(cfg) => cfg,
        Err(e) => {
            // Keep a copy of an unreadable config so an update / bad edit does
            // not silently destroy user settings.
            let bad = path.with_extension("json.bad");
            let _ = std::fs::copy(&path, &bad);
            crate::log::log(format!(
                "config: failed to parse {}: {e}; using defaults (copy saved to {})",
                path.display(),
                bad.display()
            ));
            Config::default()
        }
    }
}

pub fn save(cfg: &Config) {
    let Some(path) = config_path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Always stamp the current version so future updates can see which
    // version wrote the file; keep unknown fields from newer versions.
    let mut stamped = cfg.clone();
    stamped.app_version = Some(current_app_version().to_string());
    stamped.config_version = Some(CURRENT_CONFIG_VERSION);
    if let Ok(json) = serde_json::to_string_pretty(&stamped) {
        let tmp = path.with_extension("json.tmp");
        let body = format!("{json}\n");
        if std::fs::write(&tmp, &body).is_ok() {
            if std::fs::rename(&tmp, &path).is_err() {
                let _ = std::fs::remove_file(&path);
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}

/// Stamp the current app/config version into config.json on startup, backing
/// up the previous file when the version changed (useful across updates).
/// Returns the previous app_version label when something changed.
pub fn sync_app_version() -> Option<String> {
    let cfg = load();
    let prev_ver = cfg.app_version.clone();
    let version_changed = prev_ver.as_deref() != Some(current_app_version());
    let schema_changed = cfg.config_version != Some(CURRENT_CONFIG_VERSION);
    if !version_changed && !schema_changed {
        return None;
    }
    if let Some(path) = config_path()
        && path.exists()
    {
        let bak = path.with_extension("json.bak");
        let _ = std::fs::copy(&path, &bak);
    }
    save(&cfg);
    Some(prev_ver.unwrap_or_else(|| "none".to_string()))
}

/// Serialize read-modify-write updates across UI/background threads.
static UPDATE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Read-modify-write one field without losing the others.
pub fn update<F: FnOnce(&mut Config)>(f: F) {
    let _guard = UPDATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut cfg = load();
    f(&mut cfg);
    save(&cfg);
}
