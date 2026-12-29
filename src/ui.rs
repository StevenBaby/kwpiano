//! kwpiano UI: a fast egui/glow dashboard with a full 88-key stage piano.
//!
//! Layout (top 鈫?bottom): header, the "now playing" info card, the FreePiano-style
//! computer-keyboard layout and the 88-key piano keyboard.

mod app;
mod app_ptr;
mod card_dock;
mod card_resize;
mod drag_drop;
mod export_ui;
mod footer;
mod header;
mod keyboard;
mod keymap_editor;
mod keyspec;
mod lang;
mod layout;
mod log_ui;
mod midi_info;
mod model;
mod nocturne;
mod offscreen;
mod piano;
mod piano3d;
mod piano_model_ui;
mod prelude;
mod settings;
mod song_menu;
mod staff_card;
mod stage;
mod state;
#[cfg(test)]
mod tests;
mod theme;
mod transport;
mod vst_host;
mod vst_ui;
mod widgets;

pub(crate) use crate::os::ui::{tray, win_beep};

use keyboard::*;
use keyspec::*;
use lang::*;
use model::*;
use piano3d::*;
use theme::*;
use widgets::*;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

pub(crate) use lang::effective_language_key;
#[cfg(feature = "mcp")]
pub(crate) use settings::keyboard_snapshot;
#[cfg(feature = "mcp")]
pub(crate) use settings::runtime_snapshot;
pub(crate) use settings::{gpu_adapters, gpu_probe_active};

use crate::audio::AudioEngine;
use crate::engine::nocturne::params::PianoModel;
use crate::keymap::{self, FuncKind, KeyFunc, KeyMap};
use crate::keys::*;
use crate::midi::MidiEngine;
use crate::synth::gs::GsEngine;
use crate::synth::{
    BuiltinEngine, NOTE_MAX, NOTE_MIN, NocturnePreset, PRESET_COUNT, PreludeParams, PreludePatch,
    Preset, StatusSnapshot, SynthMsg, SynthShared, Temperament,
};
use crate::vst::{VstEntry, VstHandle, VstKind};

/// Display name for the GS Wavetable sound source. "Microsoft GS Wavetable
/// Synth" is the Windows MIDI port name; elsewhere use the generic form.
pub(crate) fn gs_display_name() -> &'static str {
    crate::os::about::gs_display_name()
}

const BASE_W: f32 = 1240.0;
#[allow(dead_code)]
const BASE_H: f32 = 560.0;
const STAGE_H: f32 = 108.0;
const STAGE_MIN_H: f32 = 100.0;
const STAGE_MAX_H: f32 = 420.0;
const STAGE_MIN_W: f32 = 620.0;
/// Fixed base height of the 88-key piano card at the bottom.
const PIANO_H: f32 = 200.0;
const PIANO_MIN_H: f32 = 120.0;
const PIANO_MAX_H: f32 = 520.0;
const PIANO_MIN_W: f32 = 560.0;
/// Status footer under the keyboards: Key = C 路 Velocity = L / R 路 Octave = L / R.
const FOOTER_H: f32 = 22.0;

/// Canonical height the FreePiano layout card gets when the window auto-fits.
const LAYOUT_FIT_H: f32 = 394.0;
const LAYOUT_MIN_H: f32 = 180.0;
const LAYOUT_MAX_H: f32 = 900.0;
const LAYOUT_MIN_W: f32 = 560.0;

/// Background VST plug-in load job (started from the UI thread, polled each
/// frame so the window and spinner stay responsive while a large plug-in loads).
struct VstLoadJob {
    path: PathBuf,
    started: Instant,
    switch_source: bool,
    restore_state: bool,
    favorite_id: Option<String>,
    rx: std::sync::mpsc::Receiver<Result<Arc<VstHandle>, String>>,
}

struct VstStateApplyJob {
    path: PathBuf,
    started: Instant,
    bytes: usize,
    switch_source: bool,
    favorite_id: Option<String>,
    rx: std::sync::mpsc::Receiver<Result<(), String>>,
}

#[allow(non_camel_case_types)]
pub struct kwp {
    shared: Arc<SynthShared>,
    audio: AudioEngine,
    midi: MidiEngine,
    preset: Preset,
    volume: f32,
    /// Reverb wet multiplier (0..=2, 1.0 = each preset's default).
    reverb: f32,
    /// Current UI language and the configurable preference.
    lang: UiLang,
    lang_pref: LangPref,
    qwerty_enabled: bool,
    dark: bool,
    theme_t: f32,
    pal: Palette,
    show_log: bool,
    fullscreen: bool,
    /// Export dialog window state and background export progress receiver.
    export_dialog: Option<ExportDialogState>,
    export_rx: Option<std::sync::mpsc::Receiver<crate::export::ExportMsg>>,
    export_video_tx: Option<std::sync::mpsc::SyncSender<crate::export::VideoFrame>>,
    export_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    export_ffmpeg_pid: std::sync::Arc<std::sync::atomic::AtomicU32>,
    offline_video: Option<OfflineVideoRender>,
    offscreen_renderer: Option<offscreen::OffscreenRenderer>,
    wgpu_offscreen: Option<offscreen::WgpuOffscreenRenderer>,
    export_preview_tex: Option<egui::TextureHandle>,
    /// Prelude (kwp-core1) built-in synth control window.
    show_prelude: bool,
    center_prelude: bool,
    builtin_engine: BuiltinEngine,
    /// Global built-in-engine tuning (Engine settings tab).
    engine_a4: f32,
    engine_temperament: Temperament,
    engine_tuning_dirty: bool,
    prelude_params: PreludeParams,
    prelude_patches: [PreludePatch; PRESET_COUNT],
    /// Active user Prelude engine model (when Some, `preset` is Custom and
    /// `prelude_params` / the Custom patch hold its values).
    prelude_user_active: Option<String>,
    /// User Prelude engine models found in `<data dir>\engine\prelude`.
    prelude_user_models: Vec<(String, crate::engine::prelude_user::PreludeUserEngine)>,
    prelude_tab: PreludeTab,
    prelude_dirty: bool,
    /// Nocturne = physical-modelling backend with the Nocturne preset set.
    nocturne_preset: NocturnePreset,
    nocturne_custom_model: PianoModel,
    /// Active user engine model loaded from `<data dir>\engine` (when Some,
    /// `nocturne_preset` is Custom and `nocturne_custom_model` holds its model).
    nocturne_user_active: Option<String>,
    /// User engine models discovered in `<data dir>\engine`.
    nocturne_user_models: Vec<(String, PianoModel)>,
    show_nocturne: bool,
    center_nocturne: bool,
    nocturne_tab: NocturneTab,
    nocturne_dirty: bool,
    /// Preserved terminal text selection (survives right-click opening the menu).
    log_selection: Option<String>,
    log_selection_range: Option<egui::text_selection::CCursorRange>,
    log_tab: LogTab,
    show_settings: bool,
    settings_tab: SettingsTab,
    about_icon: Option<egui::TextureHandle>,
    center_log: bool,
    center_settings: bool,
    /// Performance info card (on by default).
    show_stage: bool,
    /// FreePiano-style computer-keyboard layout panel (on by default).
    show_layout: bool,
    /// 88-key piano keyboard card at the bottom (on by default).
    show_piano: bool,
    /// Staff-notation card (on by default, floating card in the free canvas).
    show_staff: bool,
    /// User-resizable main card geometry/docking state.
    stage_card: CardState,
    layout_card: CardState,
    piano_card: CardState,
    staff_card: CardState,
    /// Z-order of the main cards (last = topmost).
    card_order: [CardKind; 4],
    /// Screen-space rects of cards currently docked in the main canvas.
    card_rects: [Rect; 4],
    /// Last main-canvas size in points (origin below the header).
    last_canvas_size: Vec2,
    /// Whether each undocked card's OS viewport has been opened/centered.
    card_window_open: [bool; 4],
    /// Last snapshot for painting undocked card viewports.
    card_window_snap: crate::synth::StatusSnapshot,
    /// Debounced config save after native card-window resizes.
    card_window_dirty: bool,
    card_window_save_at: Option<Instant>,
    /// Which card was right-clicked in the main canvas (for the per-card menu).
    card_menu_target: Option<CardKind>,
    /// Currently active ("current") card used by the main menu's Cards submenu.
    current_card: CardKind,
    /// Show the native splash pre-window at startup (next launch).
    show_splash: bool,
    /// Flat 2D or projected 3D top-down piano view.
    piano_view: PianoView,
    piano_3d_keys: Vec<Piano3dKey>,
    piano_3d_cache: Option<(Rect, f32)>,
    /// WASAPI sub-mode: false = shared (default), true = exclusive.
    wasapi_exclusive: bool,
    /// On-screen computer keyboard layout (default: standard 104-key).
    layout_kind: KeyboardLayout,
    render_gpu: RenderGpu,
    /// Render GPU setting active in the running process (before restart).
    render_gpu_active: RenderGpu,
    /// Cached DXGI adapter list: (name, is_discrete).
    gpu_cache: Option<Vec<(String, bool)>>,
    /// Background GPU enumeration receiver (filled on first Interface tab open).
    gpu_probe_rx: Option<std::sync::mpsc::Receiver<Vec<(String, bool)>>>,
    graphics_quality: GraphicsQuality,
    pending_fit: bool,
    /// Deferred startup IO stage (see [`IoStage`]).
    io_stage: IoStage,
    saved_audio_host: Option<String>,
    saved_audio_device: Option<String>,
    saved_keymap_name: Option<String>,
    /// Saved window state from the last run, applied on the first frame if visible.
    window_pending_restore: Option<SavedWindow>,
    /// Last non-maximized outer position + inner size (physical pixels).
    window_last_normal: Option<(i32, i32, u32, u32)>,
    window_maximized: bool,
    window_dirty: bool,
    window_last_change: Instant,
    /// Ignore geometry reads for a moment right after restoring.
    window_track_after: Option<Instant>,
    heat: [f32; 128],
    keys: Vec<LayoutKey>,
    piano_keys: Vec<PianoKey>,
    mouse_note: Option<u8>,
    mouse_note_channel: Option<i8>,
    piano_note: Option<u8>,
    mouse_func: bool,
    mouse_sustain: bool,
    /// Notes currently triggered through probe keyboard actions (vk -> note/channel).
    probe_key_notes: std::collections::HashMap<u16, (u8, i8)>,
    /// Keycap clicked / dragged with the mouse (vk) 鈥?highlighted per key.
    mouse_layout_vk: Option<u16>,
    /// Per-vk glow for the on-screen computer keyboard (only pressed keys).
    key_heat: [f32; 256],
    /// Keycap note label style (absolute C4 vs numbered 1234567).
    label_style: KeyLabelStyle,
    /// Open footer popup (Key / Velocity / Octave), if any.
    footer_menu: Option<FooterMenu>,
    /// Velocity slider is being dragged 鈫?save once the pointer is released.
    footer_dirty: bool,
    kbd: KeyboardEngine,
    keymaps: Vec<KeyMap>,
    keymap: KeyMap,
    /// Keyboard-layout (keymap) editing mode + right-click binding dialog.
    keymap_edit: bool,
    /// Last seen song setting-group revision (for applying FPM group changes).
    song_group_rev: u64,
    keymap_edit_vk: Option<u16>,
    keymap_dialog: Option<KeyEditorState>,
    /// True on the frame a right-click on a keycap opened the editor dialog,
    /// so the main context menu stays closed.
    keymap_edit_context_opened: bool,
    /// Preset categories expanded in the key binding dialog (empty = all
    /// collapsed by default, reset on each dialog open).
    keymap_preset_expanded: std::collections::HashSet<String>,
    /// Key dialog "Auto Apply" option (checked by default) and pending
    /// changes made outside the dialog (piano note picking).
    keymap_auto_apply: bool,
    keymap_edit_dirty: bool,
    /// Window position target for the next key dialog frame (moved near the
    /// right-clicked keycap).
    keymap_dialog_move_to: Option<Pos2>,
    /// Inline editor for the current `.fpm` metadata header.
    song_meta_editor: Option<SongMetaEditor>,
    center_song_meta: bool,
    song_meta_rev: u64,
    /// Inline editor for the current MIDI file's info (title/tempo/time/key).
    midi_info_editor: Option<MidiInfoEditor>,
    center_midi_info: bool,
    midi_info_rev: u64,
    /// Show Save / Save As buttons in the transport bar (default off).
    show_save_button: bool,
    show_save_as_button: bool,
    auto_play_on_open: bool,
    /// Channel colours in slot order: -2 (all merged), -1 (MIDI), 0 (left), 1 (right).
    channel_colors: [Color32; 4],
    /// Keygroup Copy settings clipboard (in-app).
    keygroup_clipboard: Option<PlayGroupState>,
    /// MIDI input channel filter (0 = all, 1..=16) and output channel (0..=15).
    midi_in_channel: u8,
    midi_out_channel: u8,
    gs: GsEngine,
    source_gs: bool,
    source_vst: bool,
    /// VST3 plug-in host state: configured path, scanned list, manager window.
    vst_path: Option<PathBuf>,
    vst_plugins: Vec<VstEntry>,
    vst_scan_rx: Option<std::sync::mpsc::Receiver<Vec<VstEntry>>>,
    vst_load: Option<VstLoadJob>,
    vst_state_apply: Option<VstStateApplyJob>,
    vst_scanning: bool,
    vst_scanned: bool,
    vst_error: Option<String>,
    vst_search: String,
    vst_tab: VstTab,
    vst_group: VstGroup,
    vst_expanded: std::collections::HashSet<String>,
    vst_recent: Vec<VstRecentEntry>,
    vst_favorites: Vec<VstFavoriteEntry>,
    vst_active_favorite: Option<String>,
    vst_fav_drag: Option<String>,
    vst_rename_target: Option<String>,
    vst_rename_input: String,
    vst_scan_paths: Vec<PathBuf>,
    vst_scan_excluded: Vec<PathBuf>,
    vst_editor_was_open: bool,
    vst_reset_in_progress: bool,
    vst_confirm_reset: bool,
    vst_last_autosave: Instant,
    show_vst: bool,
    center_vst: bool,
    vst_dirty: bool,
    vst_dirty_since: Instant,
    /// A fresh-loaded plug-in whose saved state already existed on disk:
    /// never autosave/exit-save over that state so Recent/Favorites keep it.
    vst_fresh_protected: bool,
    peak_l: f32,
    peak_r: f32,
    last_tick: Instant,
    last_input: Instant,
    ui_scale: f32,
    /// User-selected UI scale (`None` = auto from window width).
    ui_scale_pref: Option<f32>,
    /// The dialog/global-style scale last applied (via `os::ui::dialog_scale`).
    dialog_scale_applied: f32,
    /// Wayland: a window cannot be raised, so a click on an already-open
    /// window closes it and this asks the next frame to re-open it (a fresh
    /// surface is activated by the compositor).
    reopen_window: Option<&'static str>,
    ui_last_win: Option<(f32, f32)>,
    started: Instant,
    first_frame: bool,
    first_paint_logged: bool,
    splash_closed: bool,
    shutting_down: bool,
    exit_cleanup_started: bool,
    beep_filter_installed: bool,
    close_to_tray: bool,
    show_tray_icon: bool,
    block_system_hotkeys: bool,
    background_play: bool,
    allow_multiple_instances: bool,
    sustain_blink: bool,
    /// Seconds for sustained active-note/piano-key glow to disappear.
    active_note_decay: f32,
    active_chord_decay: f32,
    active_note_style: KeyLabelStyle,
    chord_display_degree: bool,
    /// Fading chord chips in slot order -2, -1, 0, 1.
    chord_fade: [ChordFade; 4],
    log_midi_in: bool,
    log_midi_out: bool,
    context_menu_terminal: bool,
    /// Linux: load VST on a worker thread (default true).
    vst_async_load: bool,
    sustain_off_seq_seen: u32,
    sustain_flash_until: Option<Instant>,
    tray_ready: bool,
    hidden_to_tray: bool,
    force_exit: bool,
    perf_log: bool,
    perf_frames: u32,
    perf_acc: [f64; 6],
    cjk_font_rx: Option<std::sync::mpsc::Receiver<egui::FontDefinitions>>,
    cjk_font_pending: bool,
    message: Option<String>,
}

/// Enumerate wgpu adapters (DX12 on Windows, Vulkan/GL on Linux):
/// (name, is_discrete).
pub(crate) fn enumerate_gpu_adapters() -> Vec<(String, bool)> {
    let setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    let mut desc = setup.instance_descriptor;
    desc.backends = crate::WGPU_BACKENDS;
    let instance = eframe::wgpu::Instance::new(desc);
    let adapters = pollster::block_on(instance.enumerate_adapters(crate::WGPU_BACKENDS));
    let mut out: Vec<(String, bool)> = Vec::new();
    for a in adapters {
        let info = a.get_info();
        if info.device_type == eframe::wgpu::DeviceType::Cpu {
            continue;
        }
        let discrete = info.device_type == eframe::wgpu::DeviceType::DiscreteGpu;
        if !out.iter().any(|(n, _)| n == &info.name) {
            out.push((info.name, discrete));
        }
    }
    out
}

impl kwp {
    /// Scale for dialogs / secondary windows for the current UI scale mode.
    pub(super) fn dialog_scale(&self) -> f32 {
        crate::os::ui::dialog_scale(self.ui_scale, self.ui_scale_pref.is_some())
    }

    pub fn new(
        cc: &eframe::CreationContext<'_>,
        started: Instant,
        early_vst: Option<crate::vst::VstPreload>,
        shared: Arc<SynthShared>,
        audio: AudioEngine,
        midi: MidiEngine,
    ) -> Self {
        midi.attach_ctx(cc.egui_ctx.clone());
        // Optional probe/observer extensions (MCP registers itself here when
        // the `mcp` Cargo feature is enabled; otherwise this is a no-op).
        crate::probe::register_observers(&cc.egui_ctx);
        crate::keys::unregister_raw_keyboard_input();
        if crate::keys::install_keyboard_hook() {
            crate::log::log(
                "startup: keyboard raw input unregistered; keyboard hook installed on UI thread",
            );
        } else {
            crate::log::log(
                "startup: keyboard hook unavailable (numpad Enter + system shortcut blocking disabled)",
            );
        }

        crate::log::log("ui: kwp::new begin (reading config)");
        let cfg = crate::config::load();
        let mut channel_colors = [
            Color32::from_rgb(0xb0, 0x6c, 0xff), // -2: all channels merged
            Color32::from_rgb(0x2b, 0x7f, 0xff), // -1: MIDI keyboard
            Color32::from_rgb(0x21, 0xba, 0x45), // 0: left hand
            Color32::from_rgb(0xf5, 0x9e, 0x0b), // 1: right hand
        ];
        let color_slot = |ch: i8| -> Option<usize> {
            match ch {
                -2 => Some(0),
                -1 => Some(1),
                0 => Some(2),
                1 => Some(3),
                _ => None,
            }
        };
        if let Some(entries) = cfg.channels.as_ref() {
            for e in entries {
                if let Some(slot) = color_slot(e.channel)
                    && let Some([r, g, b]) = e.color
                {
                    channel_colors[slot] = Color32::from_rgb(r, g, b);
                }
            }
        } else {
            // Migrate legacy separate colour fields.
            if let Some(saved) = cfg.channel_colors.as_ref() {
                for (i, slot) in channel_colors.iter_mut().enumerate().skip(1) {
                    if let Some([r, g, b]) = saved.get(i - 1) {
                        *slot = Color32::from_rgb(*r, *g, *b);
                    }
                }
            }
            if let Some([r, g, b]) = cfg.total_chord_color {
                channel_colors[0] = Color32::from_rgb(r, g, b);
            }
        }
        if cfg.channels.is_none() || cfg.channel_colors.is_some() || cfg.total_chord_color.is_some()
        {
            let entries: Vec<crate::config::ChannelColorEntry> = [-2i8, -1, 0, 1]
                .into_iter()
                .map(|ch| {
                    let col = channel_colors[color_slot(ch).unwrap_or(0)];
                    crate::config::ChannelColorEntry {
                        channel: ch,
                        color: Some([col.r(), col.g(), col.b()]),
                    }
                })
                .collect();
            crate::config::update(|c| {
                c.channels = Some(entries);
                c.channel_colors = None;
                c.total_chord_color = None;
            });
        }
        let engine_a4 = cfg.engine_a4.unwrap_or(440.0).clamp(415.0, 466.0);
        let engine_temperament = cfg
            .engine_temperament
            .as_deref()
            .and_then(Temperament::from_key)
            .unwrap_or_default();
        shared.set_tuning(engine_a4, engine_temperament);
        // Dark is the default theme; only an explicit "light" uses light mode.
        let dark = cfg.theme.as_deref() != Some("light");

        let volume = cfg.volume.unwrap_or(0.82).clamp(0.0, 1.0);
        let lang_pref = cfg
            .language
            .as_deref()
            .and_then(LangPref::from_key)
            .unwrap_or(LangPref::System);
        let ui_scale_pref = cfg
            .ui_scale
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| v.clamp(0.72, 2.6));
        let lang = lang_pref.resolve();
        let t_fonts = Instant::now();
        install_fonts_for_lang(&cc.egui_ctx, lang);
        crate::log::log(format!(
            "ui: fonts prepared in {:.1} ms (lang={}, cjk_included={})",
            t_fonts.elapsed().as_secs_f64() * 1000.0,
            match lang {
                UiLang::Zh => "zh",
                UiLang::En => "en",
            },
            lang == UiLang::Zh
        ));
        let t_style = Instant::now();
        install_style(&cc.egui_ctx);
        crate::log::log(format!(
            "ui: style installed in {:.1} ms",
            t_style.elapsed().as_secs_f64() * 1000.0
        ));
        cc.egui_ctx.set_theme(if dark {
            egui::ThemePreference::Dark
        } else {
            egui::ThemePreference::Light
        });
        let mut preset = cfg
            .preset
            .as_deref()
            .and_then(Preset::from_key)
            .unwrap_or(Preset::Grand);
        shared.set_master(volume);
        let reverb = cfg.reverb.unwrap_or(1.0).clamp(0.0, 2.0);
        let render_gpu = RenderGpu::from_key(cfg.render_gpu.as_deref());
        shared.set_reverb_scale(reverb);
        crate::song::set_loop_enabled(cfg.loop_playback.unwrap_or(false));
        crate::song::set_playback_speed(cfg.playback_speed.unwrap_or(1.0));
        let builtin_engine = cfg
            .builtin_engine
            .as_deref()
            .and_then(BuiltinEngine::from_key)
            .unwrap_or_default();
        shared.set_builtin_engine(builtin_engine);
        let nocturne_user_models = crate::engine::nocturne::user::load_all();
        let nocturne_user_active = cfg.nocturne_user_model.as_deref().and_then(|name| {
            nocturne_user_models
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(n, _)| n.clone())
        });
        let mut nocturne_preset = cfg
            .nocturne_preset
            .as_deref()
            .and_then(NocturnePreset::from_key)
            .unwrap_or_default();
        let mut nocturne_custom_model = cfg
            .nocturne_custom_model
            .unwrap_or_else(|| crate::engine::nocturne::presets::factory(NocturnePreset::Custom));
        if let Some(name) = nocturne_user_active.as_deref() {
            if let Some((_, model)) = nocturne_user_models
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
            {
                nocturne_preset = NocturnePreset::Custom;
                nocturne_custom_model = *model;
            }
        }
        let mut start_model = if nocturne_preset == NocturnePreset::Custom {
            nocturne_custom_model
        } else {
            crate::engine::nocturne::presets::factory(nocturne_preset)
        };
        start_model.a4 = engine_a4 as f64;
        start_model.temperament = engine_temperament.nocturne_law();
        shared.set_nocturne_model(start_model);
        let prelude_user_models = crate::engine::prelude_user::load_all();
        let prelude_user_active = cfg.prelude_user_model.as_deref().and_then(|name| {
            prelude_user_models
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(n, _)| n.clone())
        });
        let mut prelude_params = cfg.prelude.unwrap_or_default().clamped();
        let mut prelude_patches = [PreludePatch::factory(Preset::Grand); PRESET_COUNT];
        for p in Preset::ALL {
            prelude_patches[p.index()] = PreludePatch::factory(p);
        }
        if let Some(saved) = cfg.prelude_patches.as_ref()
            && let Some(patch) = saved.get("custom")
        {
            prelude_patches[Preset::Custom.index()] = patch.clamped();
        }
        if let Some(name) = prelude_user_active.as_deref() {
            if let Some((_, model)) = prelude_user_models
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
            {
                prelude_params = model.params.clamped();
                prelude_patches[Preset::Custom.index()] = model.patch.clamped();
                preset = Preset::Custom;
            }
        }
        shared.set_prelude_params(&prelude_params);
        for p in Preset::ALL {
            shared.set_prelude_patch(p, &prelude_patches[p.index()]);
        }

        // Config stores the top-level API ("WASAPI" / "ASIO") plus the WASAPI
        // sub-mode; old configs stored exclusive as its own host "WASAPI-EX".
        let mut saved_host = cfg.audio_host.clone();
        let mut wasapi_exclusive = cfg.wasapi_mode.as_deref() == Some("exclusive");
        if saved_host
            .as_deref()
            .is_some_and(|h| h.eq_ignore_ascii_case("WASAPI-EX"))
        {
            saved_host = Some("WASAPI".to_string());
            wasapi_exclusive = true;
        }
        let engine_host = match saved_host.as_deref() {
            Some(h) if h.eq_ignore_ascii_case("WASAPI") => Some(if wasapi_exclusive {
                crate::audio::API_WASAPI_EX
            } else {
                crate::audio::API_WASAPI
            }),
            other => other,
        };
        // Deferred IO: construct audio/MIDI/keymaps without touching devices or
        // the user keymap folder so the first frame can appear immediately.
        let saved_audio_host = engine_host.map(str::to_string);
        let saved_audio_device = cfg.audio_device.clone();
        let qwerty0 = cfg.qwerty.unwrap_or(true);
        let keymaps = keymap::bundled_maps();
        let keymap = keymap::pick_map(&keymaps, cfg.keymap.as_deref())
            .cloned()
            .unwrap_or_else(keymap::kwpiano_map);
        crate::log::log(format!(
            "ui: bundled keymaps={} 路 selected={} ({} keys)",
            keymaps.len(),
            keymap.name,
            keymap.notes.len()
        ));
        let saved_keymap_name = cfg.keymap.clone();
        // Per-hand play state: octave shifts & velocities (defaults 0/0 and the
        // map's base velocities, e.g. 80/100 for kwpiano.map).
        let octaves0 = [
            cfg.octave_left.unwrap_or(0).clamp(OCTAVE_MIN, OCTAVE_MAX),
            cfg.octave_right.unwrap_or(0).clamp(OCTAVE_MIN, OCTAVE_MAX),
        ];
        let vels0 = match (cfg.velocity_left, cfg.velocity_right) {
            (Some(l), Some(r)) => Some([l.clamp(0, 127) as u8, r.clamp(0, 127) as u8]),
            _ => None,
        };
        let key_sig0 = cfg
            .key_signature
            .as_deref()
            .and_then(|k| KEY_NAMES.iter().position(|&n| n.eq_ignore_ascii_case(k)))
            .unwrap_or(0) as i32;
        let base_vel = vels0
            .map(|v| [v[0] as i32, v[1] as i32])
            .unwrap_or([keymap.base_vel[0] as i32, keymap.base_vel[1] as i32]);
        let legacy_group = PlayGroupState::from_hands(octaves0, base_vel, key_sig0);
        let mut groups0 = vec![legacy_group; DEFAULT_GROUP_COUNT];
        if let Some(saved) = cfg.play_groups.as_deref()
            && !saved.is_empty()
        {
            groups0 = saved
                .iter()
                .take(MAX_GROUPS)
                .map(|g| {
                    let ks = g
                        .key_signature
                        .as_deref()
                        .and_then(|k| KEY_NAMES.iter().position(|&n| n.eq_ignore_ascii_case(k)))
                        .unwrap_or(0) as i32;
                    let mut pg = PlayGroupState::from_hands(
                        [g.octave_left, g.octave_right],
                        [g.velocity_left, g.velocity_right],
                        ks,
                    );
                    for ch in 0..CHANNELS {
                        if let Some(c) = g.channels.get(ch) {
                            pg.octaves[ch] = c.octave;
                            pg.velocities[ch] = c.velocity;
                        }
                    }
                    pg.clamped()
                })
                .collect();
        }
        let current_group0 = cfg
            .play_group
            .unwrap_or(0)
            .min(groups0.len().saturating_sub(1));
        let midi_in_channel0 = cfg.midi_input_channel.unwrap_or(0).min(16);
        let midi_out_channel0 = cfg.midi_output_channel.unwrap_or(0).min(15);
        let saved_window = match (cfg.window_x, cfg.window_y, cfg.window_w, cfg.window_h) {
            (Some(x), Some(y), Some(w), Some(h)) if w > 0 && h > 0 => Some(SavedWindow {
                x,
                y,
                w,
                h,
                maximized: cfg.window_maximized.unwrap_or(false),
            }),
            _ => None,
        };
        let source_gs = cfg.sound_source.as_deref() == Some("gs");
        let source_vst = cfg.sound_source.as_deref() == Some("vst");
        let vst_path = cfg.vst_plugin.as_ref().map(PathBuf::from);
        let vst_scan_paths: Vec<PathBuf> = cfg
            .vst_scan_paths
            .clone()
            .unwrap_or_default()
            .into_iter()
            .filter(|p| !p.trim().is_empty())
            .map(PathBuf::from)
            .collect();
        let vst_scan_excluded: Vec<PathBuf> = cfg
            .vst_scan_excluded
            .clone()
            .unwrap_or_default()
            .into_iter()
            .filter(|p| !p.trim().is_empty())
            .map(PathBuf::from)
            .collect();
        let vst_pending_autoload = source_vst && vst_path.is_some();
        if source_vst {
            shared.set_vst(true);
        }
        let gs = GsEngine::new(shared.clone(), source_gs);
        let kbd = KeyboardEngine::new(
            shared.clone(),
            cc.egui_ctx.clone(),
            qwerty0,
            keymap.clone(),
            octaves0,
            vels0,
            key_sig0,
            Some(&groups0),
            current_group0,
        );
        if let Some(h) = cfg.hand_channels.as_deref()
            && h.len() >= 2
        {
            kbd.set_hand_channel(0, h[0]);
            kbd.set_hand_channel(1, h[1]);
        }
        kbd.set_background_play(cfg.background_play.unwrap_or(false));
        kbd.set_block_system_hotkeys(cfg.block_system_hotkeys.unwrap_or(false));
        let sustain0 = cfg.sustain_latch.unwrap_or(false);
        if sustain0 {
            kbd.set_sustain_latch(true);
        }
        shared.set_sustain_lock(sustain0);
        crate::log::log(format!(
            "ui: engines ready (preset={} 路 volume={:.2} 路 reverb={:.2} 路 a4={:.1}Hz 路 temperament={} 路 theme={} 路 lang={} 路 qwerty={} 路 gs={} 路 vst_autoload={})",
            preset_name(preset, UiLang::En),
            volume,
            reverb,
            engine_a4,
            engine_temperament.key(),
            if dark { "dark" } else { "light" },
            lang.pick("zh", "en"),
            qwerty0,
            source_gs,
            vst_pending_autoload
        ));
        let mut vst_favorites: Vec<VstFavoriteEntry> = Vec::new();
        if let Some(list) = cfg.vst_favorites.as_ref() {
            for item in list {
                match item {
                    crate::config::VstFavoriteConfig::Legacy(p) => {
                        let path = PathBuf::from(p);
                        let key = crate::vst::path_key(&path);
                        let name = cfg
                            .vst_favorite_names
                            .as_ref()
                            .and_then(|m| m.get(&key))
                            .cloned();
                        vst_favorites.push(VstFavoriteEntry {
                            id: vst_legacy_favorite_id(&path),
                            path,
                            name,
                        });
                    }
                    crate::config::VstFavoriteConfig::Entry { id, path, name } => {
                        vst_favorites.push(VstFavoriteEntry {
                            id: id.clone(),
                            path: PathBuf::from(path),
                            name: name.clone(),
                        });
                    }
                }
            }
        }
        let mut vst_recent: Vec<VstRecentEntry> = Vec::new();
        if let Some(list) = cfg.vst_recent.as_ref() {
            for item in list {
                match item {
                    crate::config::VstRecentConfig::Legacy(p) => {
                        let path = PathBuf::from(p);
                        let pk = crate::vst::path_key(&path);
                        let fav = vst_favorites
                            .iter()
                            .find(|f| crate::vst::path_key(&f.path) == pk)
                            .map(|f| f.id.clone());
                        vst_recent.push(VstRecentEntry {
                            path,
                            favorite_id: fav,
                        });
                    }
                    crate::config::VstRecentConfig::Entry { path, favorite_id } => {
                        vst_recent.push(VstRecentEntry {
                            path: PathBuf::from(path),
                            favorite_id: favorite_id.clone(),
                        });
                    }
                }
            }
        }
        let vst_active_favorite = cfg
            .vst_active_favorite
            .clone()
            .filter(|id| vst_favorites.iter().any(|f| &f.id == id));

        let mut app = Self {
            shared,
            audio,
            midi,
            preset,
            volume,
            reverb,
            lang,
            lang_pref,
            qwerty_enabled: qwerty0,
            dark,
            theme_t: if dark { 0.0 } else { 1.0 },
            pal: if dark {
                Palette::dark()
            } else {
                Palette::light()
            },
            show_log: false,
            fullscreen: false,
            export_dialog: None,
            export_rx: None,
            export_video_tx: None,
            export_cancel: None,
            export_ffmpeg_pid: std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0)),
            offline_video: None,
            offscreen_renderer: None,
            wgpu_offscreen: None,
            export_preview_tex: None,
            show_prelude: false,
            center_prelude: false,
            builtin_engine,
            engine_a4,
            engine_temperament,
            engine_tuning_dirty: false,
            prelude_params,
            prelude_patches,
            prelude_user_active,
            prelude_user_models,
            prelude_tab: PreludeTab::Tone,
            prelude_dirty: false,
            nocturne_preset,
            nocturne_custom_model,
            nocturne_user_active,
            nocturne_user_models,
            show_nocturne: false,
            center_nocturne: false,
            nocturne_tab: NocturneTab::Tone,
            nocturne_dirty: false,
            log_selection: None,
            log_selection_range: None,
            log_tab: LogTab::Output,
            show_settings: false,
            settings_tab: SettingsTab::Interface,
            about_icon: None,
            center_log: false,
            center_settings: false,
            show_stage: cfg.show_stage.unwrap_or(true),
            show_layout: cfg.show_layout.unwrap_or(true),
            show_piano: cfg.show_piano.unwrap_or(true),
            show_staff: cfg.show_staff.unwrap_or(true),
            stage_card: CardState {
                x: cfg.stage_card_x,
                y: cfg.stage_card_y,
                w: cfg.stage_card_w,
                h: cfg.stage_card_h,
                aspect: cfg.stage_card_aspect,
                aspect_lock: cfg.stage_aspect_lock.unwrap_or(true),
                docked: cfg.stage_docked.unwrap_or(true),
            },
            layout_card: CardState {
                x: cfg.layout_card_x,
                y: cfg.layout_card_y,
                w: cfg.layout_card_w,
                h: cfg.layout_card_h,
                aspect: cfg.layout_card_aspect,
                aspect_lock: cfg.layout_aspect_lock.unwrap_or(true),
                docked: cfg.layout_docked.unwrap_or(true),
            },
            piano_card: CardState {
                x: cfg.piano_card_x,
                y: cfg.piano_card_y,
                w: cfg.piano_card_w,
                h: cfg.piano_card_h,
                aspect: cfg.piano_card_aspect,
                aspect_lock: cfg.piano_aspect_lock.unwrap_or(true),
                docked: cfg.piano_docked.unwrap_or(true),
            },
            staff_card: CardState {
                x: cfg.staff_card_x,
                y: cfg.staff_card_y,
                w: cfg.staff_card_w,
                h: cfg.staff_card_h,
                aspect: cfg.staff_card_aspect,
                aspect_lock: cfg.staff_aspect_lock.unwrap_or(true),
                docked: cfg.staff_docked.unwrap_or(true),
            },
            card_order: [
                CardKind::Stage,
                CardKind::Layout,
                CardKind::Piano,
                CardKind::Staff,
            ],
            card_rects: [Rect::NOTHING; 4],
            last_canvas_size: Vec2::ZERO,
            card_window_open: [false; 4],
            card_window_snap: crate::synth::StatusSnapshot::default(),
            card_window_dirty: false,
            card_window_save_at: None,
            card_menu_target: None,
            current_card: CardKind::Stage,
            show_splash: cfg.show_splash.unwrap_or(true),
            piano_view: PianoView::from_key(cfg.piano_view.as_deref()),
            piano_3d_keys: Vec::with_capacity(88),
            piano_3d_cache: None,
            wasapi_exclusive,
            layout_kind: cfg
                .keyboard_layout
                .as_deref()
                .and_then(KeyboardLayout::from_key)
                .unwrap_or(KeyboardLayout::Full104),
            render_gpu: render_gpu.clone(),
            render_gpu_active: render_gpu,
            gpu_cache: None,
            gpu_probe_rx: None,
            graphics_quality: GraphicsQuality::from_key(cfg.graphics_quality.as_deref()),
            pending_fit: true,
            io_stage: IoStage::WaitFirstFrame,
            saved_audio_host,
            saved_audio_device,
            saved_keymap_name,
            window_last_normal: saved_window.map(|s| (s.x, s.y, s.w, s.h)),
            window_maximized: saved_window.map(|s| s.maximized).unwrap_or(false),
            window_pending_restore: saved_window,
            window_dirty: false,
            window_last_change: Instant::now(),
            window_track_after: None,
            heat: [0.0; 128],
            keys: Vec::with_capacity(64),
            piano_keys: Vec::with_capacity(88),
            mouse_note: None,
            mouse_note_channel: None,
            piano_note: None,
            mouse_func: false,
            mouse_sustain: false,
            probe_key_notes: std::collections::HashMap::new(),
            mouse_layout_vk: None,
            key_heat: [0.0; 256],
            label_style: cfg
                .key_label_style
                .as_deref()
                .and_then(KeyLabelStyle::from_key)
                .unwrap_or(KeyLabelStyle::Number),
            footer_menu: None,
            footer_dirty: false,
            kbd,
            keymaps,
            keymap,
            keymap_edit: false,
            song_group_rev: 0,
            keymap_edit_vk: None,
            keymap_dialog: None,
            keymap_edit_context_opened: false,
            keymap_preset_expanded: std::collections::HashSet::new(),
            keymap_auto_apply: true,
            keymap_edit_dirty: false,
            keymap_dialog_move_to: None,
            song_meta_editor: None,
            center_song_meta: false,
            song_meta_rev: 0,
            midi_info_editor: None,
            center_midi_info: false,
            midi_info_rev: 0,
            show_save_button: cfg.show_save_button.unwrap_or(false),
            show_save_as_button: cfg.show_save_as_button.unwrap_or(false),
            auto_play_on_open: cfg.auto_play_on_open.unwrap_or(true),
            channel_colors,
            keygroup_clipboard: None,
            midi_in_channel: midi_in_channel0,
            midi_out_channel: midi_out_channel0,
            gs,
            source_gs,
            source_vst,
            vst_path,
            vst_plugins: Vec::new(),
            vst_scan_rx: None,
            vst_load: None,
            vst_state_apply: None,
            vst_scanning: false,
            vst_scanned: false,
            vst_error: None,
            vst_search: String::new(),
            vst_tab: VstTab::from_key(cfg.vst_tab.as_deref()),
            vst_group: VstGroup::from_key(cfg.vst_group.as_deref()),
            vst_expanded: std::collections::HashSet::new(),
            vst_recent,
            vst_favorites,
            vst_active_favorite,
            vst_fav_drag: None,
            vst_rename_target: None,
            vst_rename_input: String::new(),
            vst_scan_paths,
            vst_scan_excluded,
            vst_editor_was_open: false,
            vst_reset_in_progress: false,
            vst_confirm_reset: false,
            vst_last_autosave: Instant::now(),
            show_vst: false,
            center_vst: false,
            vst_dirty: false,
            vst_dirty_since: Instant::now(),
            vst_fresh_protected: false,
            peak_l: 0.0,
            peak_r: 0.0,
            last_tick: Instant::now(),
            last_input: Instant::now() - Duration::from_secs(1),
            ui_scale: 1.0,
            ui_scale_pref,
            dialog_scale_applied: 1.0,
            reopen_window: None,
            ui_last_win: None,
            started,
            first_frame: false,
            first_paint_logged: false,
            splash_closed: false,
            shutting_down: false,
            exit_cleanup_started: false,
            beep_filter_installed: false,
            close_to_tray: cfg.close_to_tray.unwrap_or(true),
            show_tray_icon: cfg.show_tray_icon.unwrap_or(false),
            block_system_hotkeys: cfg.block_system_hotkeys.unwrap_or(false),
            background_play: cfg.background_play.unwrap_or(false),
            allow_multiple_instances: cfg.allow_multiple_instances.unwrap_or(false),
            sustain_blink: cfg.sustain_blink.unwrap_or(true),
            active_note_decay: cfg.active_note_decay.unwrap_or(0.7).clamp(0.2, 10.0),
            active_chord_decay: cfg.active_chord_decay.unwrap_or(0.7).clamp(0.2, 10.0),
            active_note_style: cfg
                .active_note_style
                .as_deref()
                .and_then(KeyLabelStyle::from_key)
                .unwrap_or_default(),
            chord_display_degree: cfg.chord_display_style.as_deref() == Some("degree"),
            chord_fade: std::array::from_fn(|_| ChordFade::default()),
            log_midi_in: cfg.log_midi_in.unwrap_or(false),
            log_midi_out: cfg.log_midi_out.unwrap_or(false),
            context_menu_terminal: cfg.context_menu_terminal.unwrap_or(false),
            vst_async_load: cfg.vst_async_load.unwrap_or(true),
            sustain_off_seq_seen: 0,
            sustain_flash_until: None,
            tray_ready: false,
            hidden_to_tray: false,
            force_exit: false,
            perf_log: std::env::var_os("KWPIANO_PERF").is_some(),
            perf_frames: 0,
            perf_acc: [0.0; 6],
            cjk_font_rx: None,
            cjk_font_pending: lang != UiLang::Zh,
            message: None,
        };
        crate::log::log(format!(
            "preset: {} 路 volume: {:.2} 路 key: {} 路 octaves L/R: {:+}/{:+} 路 velocities L/R: {}/{}",
            preset_name(preset, UiLang::En),
            volume,
            key_name(app.kbd.key_sig()),
            app.kbd.octave(0),
            app.kbd.octave(1),
            app.kbd.velocity(0),
            app.kbd.velocity(1)
        ));
        crate::log::log(format!(
            "keymap: {} ({} keys) 路 sound source: {}",
            app.keymap.name,
            app.keymap.notes.len(),
            if app.source_gs {
                "GS Wavetable Synth"
            } else if app.source_vst {
                "VST"
            } else {
                preset_name(preset, UiLang::En)
            }
        ));
        crate::log::log(format!(
            "ui language: {} (preference {})",
            match app.lang {
                UiLang::Zh => "zh",
                UiLang::En => "en",
            },
            app.lang_pref.key()
        ));
        crate::log::log(format!(
            "app state ready {:.1} ms after start",
            started.elapsed().as_secs_f64() * 1000.0
        ));
        // Adopt the background VST preload started from config in `main()`; if
        // none was passed (e.g. other entry points), start it here.
        if let Some(pre) = early_vst {
            crate::log::log(format!(
                "ui: adopting early VST preload ({})",
                pre.path.display()
            ));
            app.vst_load = Some(VstLoadJob {
                path: pre.path,
                started: pre.started,
                switch_source: false,
                restore_state: true,
                favorite_id: app.vst_active_favorite.clone(),
                rx: pre.rx,
            });
        } else if vst_pending_autoload {
            if let Some(path) = app.vst_path.clone() {
                crate::log::log(format!(
                    "ui: starting background VST load {} (parallel with UI/audio init)",
                    path.display()
                ));
                if let Some(fid) = app.vst_active_favorite.clone() {
                    app.load_vst_favorite(&path, &fid, false);
                } else {
                    app.load_vst_path(&path, false);
                }
            }
        }
        app
    }
}

/// Wait for any background exit cleanup (VST state save) before returning.
pub fn wait_exit_cleanup() {
    state::wait_exit_cleanup();
}
