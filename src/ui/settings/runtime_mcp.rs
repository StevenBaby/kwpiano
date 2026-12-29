use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::super::*;
use crate::export::{ExportEncoder, ExportFormat, ExportGpu, ExportRenderGpu};
use serde_json::{Value, json};

static RUNTIME_SNAPSHOT: Mutex<Option<Value>> = Mutex::new(None);
static LAST_PUBLISH: Mutex<Option<Instant>> = Mutex::new(None);

pub(crate) fn runtime_snapshot() -> Value {
    RUNTIME_SNAPSHOT
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_else(|| json!({"error": "runtime state not ready yet"}))
}

fn export_format_key(f: ExportFormat) -> &'static str {
    match f {
        ExportFormat::Mp3 => "mp3",
        ExportFormat::Wav => "wav",
        ExportFormat::Mp4 => "mp4",
        ExportFormat::Midi => "midi",
    }
}

fn export_encoder_key(e: ExportEncoder) -> &'static str {
    match e {
        ExportEncoder::Builtin => "builtin",
        ExportEncoder::FFmpeg => "ffmpeg",
    }
}

fn export_gpu_key(g: ExportGpu) -> &'static str {
    match g {
        ExportGpu::Auto => "auto",
        ExportGpu::Off => "off",
        ExportGpu::NvidiaNvenc => "nvenc",
        ExportGpu::IntelQsv => "qsv",
        ExportGpu::AmdAmf => "amf",
    }
}

fn export_resolution(idx: usize) -> (u32, u32) {
    match idx {
        0 => (1280, 720),
        2 => (2560, 1440),
        3 => (3840, 2160),
        _ => (1920, 1080),
    }
}

fn render_gpu_json(g: &ExportRenderGpu) -> Value {
    match g {
        ExportRenderGpu::MainWindow => json!("main"),
        ExportRenderGpu::Dx12Auto => json!("dx12"),
        ExportRenderGpu::Adapter(n) => json!({"adapter": n}),
    }
}

fn func_kind_key(k: crate::keymap::FuncKind) -> &'static str {
    use crate::keymap::FuncKind::*;
    match k {
        KeyUp => "key_up",
        KeyDown => "key_down",
        OctUp => "oct_up",
        OctDown => "oct_down",
        VelUp => "vel_up",
        VelDown => "vel_down",
        Sustain => "sustain",
        SustainSwitch => "sustain_switch",
        GroupUp => "group_up",
        GroupDown => "group_down",
        GroupSet => "group_set",
        Play => "play",
        Pause => "pause",
        Record => "record",
        Stop => "stop",
        PlayPause => "play_pause",
        RecordStop => "record_stop",
    }
}

fn func_kind_from_key(k: &str) -> Option<crate::keymap::FuncKind> {
    use crate::keymap::FuncKind::*;
    Some(match k.to_ascii_lowercase().as_str() {
        "key_up" => KeyUp,
        "key_down" => KeyDown,
        "oct_up" => OctUp,
        "oct_down" => OctDown,
        "vel_up" => VelUp,
        "vel_down" => VelDown,
        "sustain" => Sustain,
        "sustain_switch" => SustainSwitch,
        "group_up" => GroupUp,
        "group_down" => GroupDown,
        "group_set" => GroupSet,
        "play" => Play,
        "pause" => Pause,
        "record" => Record,
        "stop" => Stop,
        "play_pause" => PlayPause,
        "record_stop" => RecordStop,
        _ => return None,
    })
}

fn log_tab_key(t: LogTab) -> &'static str {
    match t {
        LogTab::Output => "output",
        LogTab::MidiIn => "midi_in",
        LogTab::MidiOut => "midi_out",
        #[cfg(feature = "mcp")]
        LogTab::Mcp => "mcp",
        LogTab::Plugin => "plugin",
    }
}

fn settings_tab_key(t: SettingsTab) -> &'static str {
    match t {
        SettingsTab::Audio => "audio",
        SettingsTab::Midi => "midi",
        SettingsTab::Sound => "sound",
        SettingsTab::Engine => "engine",
        SettingsTab::File => "file",
        SettingsTab::Channels => "channels",
        SettingsTab::Interface => "interface",
        SettingsTab::Advanced => "advanced",
        SettingsTab::About => "about",
    }
}

fn settings_tab_from_key(s: &str) -> Option<SettingsTab> {
    Some(match s.to_ascii_lowercase().as_str() {
        "audio" => SettingsTab::Audio,
        "midi" => SettingsTab::Midi,
        "sound" => SettingsTab::Sound,
        "engine" => SettingsTab::Engine,
        "file" => SettingsTab::File,
        "channels" => SettingsTab::Channels,
        "interface" => SettingsTab::Interface,
        "advanced" => SettingsTab::Advanced,
        "about" => SettingsTab::About,
        _ => return None,
    })
}

fn merge_json(base: &mut Value, patch: &Value) {
    match (base, patch) {
        (Value::Object(b), Value::Object(p)) => {
            for (k, v) in p {
                match b.get_mut(k) {
                    Some(bv) => merge_json(bv, v),
                    None => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (b, p) => *b = p.clone(),
    }
}

fn parse_hex_rgb(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some([r, g, b])
}

impl kwp {
    pub(crate) fn publish_runtime_snapshot(&self) {
        // Throttle heavy snapshots (VST list / Nocturne model) to ~4 Hz.
        if let Ok(mut last) = LAST_PUBLISH.lock() {
            if let Some(t) = *last
                && t.elapsed() < Duration::from_millis(250)
            {
                return;
            }
            *last = Some(Instant::now());
        }
        let snap = self.build_runtime_snapshot();
        if let Ok(mut g) = RUNTIME_SNAPSHOT.lock() {
            *g = Some(snap);
        }
    }

    pub(crate) fn publish_runtime_snapshot_now(&self) {
        if let Ok(mut last) = LAST_PUBLISH.lock() {
            *last = Some(Instant::now());
        }
        let snap = self.build_runtime_snapshot();
        if let Ok(mut g) = RUNTIME_SNAPSHOT.lock() {
            *g = Some(snap);
        }
    }

    fn build_runtime_snapshot(&self) -> Value {
        let cfg = crate::config::load();
        let hosts: Vec<Value> = self
            .audio
            .hosts
            .iter()
            .enumerate()
            .map(|(i, h)| {
                json!({
                    "index": i,
                    "api": h.api,
                    "default_device": h.default_device,
                    "devices": h.devices.iter().enumerate().map(|(j, d)| json!({"index": j, "name": d.name, "id": d.id})).collect::<Vec<_>>(),
                })
            })
            .collect();
        let audio = json!({
            "api": self.audio.api(),
            "device": self.audio.device().map(|d| d.name.clone()),
            "device_id": self.audio.device().map(|d| d.id.clone()),
            "host_idx": self.audio.host_idx,
            "dev_idx": self.audio.dev_idx,
            "sample_rate": self.audio.sample_rate,
            "channels": self.audio.channels,
            "buffer_frames": self.audio.buffer_frames,
            "running": self.audio.running,
            "error": self.audio.error_text,
            "wasapi_exclusive": self.wasapi_exclusive,
            "hosts_pending": self.audio.hosts_pending(),
            "hosts": hosts,
        });

        let export = match &self.export_dialog {
            Some(d) => json!({
                "open": true,
                "source": d.source.display().to_string(),
                "title": d.title,
                "format": export_format_key(d.format),
                "output": d.output,
                "sample_rate": d.sample_rate,
                "wav_bits": d.wav_bits,
                "mp3_kbps": d.mp3_kbps,
                "mp4_res_idx": d.mp4_res_idx,
                "mp4_width": export_resolution(d.mp4_res_idx).0,
                "mp4_height": export_resolution(d.mp4_res_idx).1,
                "mp4_fps_num": d.mp4_fps_num,
                "mp4_fps_den": d.mp4_fps_den,
                "mp4_video_mbps": d.mp4_video_mbps,
                "mp4_audio_kbps": d.mp4_audio_kbps,
                "mp4_export_audio": d.mp4_export_audio,
                "playback_speed": d.playback_speed,
                "overwrite_existing": d.overwrite_existing,
                "encoder": export_encoder_key(d.encoder),
                "render_gpu": render_gpu_json(&d.export_render_gpu),
                "gpu": export_gpu_key(d.gpu),
                "midi_ppqn": d.midi_ppqn,
                "progress": d.progress,
                "status": d.status,
                "running": d.running,
                "error": d.error,
                "done": d.done,
            }),
            None => Value::Null,
        };

        let vst = json!({
            "path": self.vst_path.as_ref().map(|p| p.display().to_string()),
            "display_name": self.vst_display_name(),
            "loading": self.vst_load.is_some(),
            "scanning": self.vst_scanning,
            "scanned": self.vst_scanned,
            "error": self.vst_error,
            "editor_open": self.vst_editor_is_open(),
            "active_favorite": self.vst_active_favorite,
            "tab": self.vst_tab.key(),
            "group": self.vst_group.key(),
            "scan_paths": self.vst_scan_paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
            "scan_excluded": self.vst_scan_excluded.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
            "plugins": self.vst_plugins.iter().map(|e| json!({
                "name": e.name, "vendor": e.vendor, "path": e.path.display().to_string(),
                "format": e.format.badge(),
                "kind": match e.kind { crate::vst::VstKind::Instrument => "instrument", crate::vst::VstKind::Effect => "effect", crate::vst::VstKind::Unknown => "unknown" },
            })).collect::<Vec<_>>(),
            "favorites": self.vst_favorites.iter().map(|f| json!({"id": f.id, "path": f.path.display().to_string(), "name": f.name})).collect::<Vec<_>>(),
            "recent": self.vst_recent.iter().map(|r| json!({"path": r.path.display().to_string(), "favorite_id": r.favorite_id})).collect::<Vec<_>>(),
            "instance": self.shared.vst.instance().map(|i| json!({
                "name": i.name(), "vendor": i.vendor(), "kind": i.kind_badge(),
                "sample_rate": i.sample_rate(), "has_editor": i.has_editor(), "editor_open": i.editor_is_open(),
            })),
        });

        let prelude_params = serde_json::to_value(self.prelude_params).unwrap_or(Value::Null);
        let prelude_patch =
            serde_json::to_value(self.prelude_patches[self.preset.index()]).unwrap_or(Value::Null);
        let nocturne_model =
            serde_json::to_value(self.active_nocturne_model()).unwrap_or(Value::Null);
        let engine = json!({
            "builtin_engine": self.builtin_engine.key(),
            "prelude_preset": self.preset.key(),
            "prelude_params": prelude_params,
            "prelude_patch": prelude_patch,
            "prelude_patches_user_count": self.prelude_patches.iter().enumerate().filter(|(i, p)| **p != PreludePatch::factory(Preset::ALL[*i])).count(),
            "prelude_user_models": self.prelude_user_models.iter().map(|(n, _)| n).collect::<Vec<_>>(),
            "prelude_user_active": self.prelude_user_active,
            "prelude_dirty": self.prelude_dirty,
            "nocturne_preset": self.nocturne_preset.key(),
            "nocturne_user_models": self.nocturne_user_models.iter().map(|(n, _)| n).collect::<Vec<_>>(),
            "nocturne_user_active": self.nocturne_user_active,
            "nocturne_dirty": self.nocturne_dirty,
            "engine_a4": self.engine_a4,
            "engine_temperament": self.engine_temperament.key(),
            "nocturne_model": nocturne_model,
        });

        let channels: Vec<Value> = [0usize, 1, 2, 3]
            .iter()
            .map(|&slot| {
                let ch = [-2i8, -1, 0, 1][slot];
                let c = self.channel_colors[slot];
                json!({"slot": slot, "channel": ch, "rgb": [c.r(), c.g(), c.b()], "hex": format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())})
            })
            .collect();

        let notes: Vec<Value> = self
            .keymap
            .notes
            .iter()
            .map(|(&vk, &(off, ch))| json!({"vk": vk, "offset": off, "hand": ch}))
            .collect();
        let funcs: Vec<Value> = self.keymap.funcs.iter().map(|(&vk, f)| json!({"vk": vk, "kind": func_kind_key(f.kind), "hand": f.ch, "step": f.step})).collect();

        json!({
            "audio": audio,
            "export": export,
            "vst": vst,
            "engine": engine,
            "channels": channels,
            "settings": {
                "tab": settings_tab_key(self.settings_tab),
                "log_tab": log_tab_key(self.log_tab),
                "show_settings": self.show_settings,
                "show_log": self.show_log,
            },
            "keymap": {
                "name": self.keymap.name,
                "user": self.keymap.user,
                "base_vel": [self.keymap.base_vel[0], self.keymap.base_vel[1]],
                "bindings": notes,
                "functions": funcs,
                "edit_mode": self.keymap_edit,
            },
            "config": serde_json::to_value(&cfg).unwrap_or_else(|_| json!({})),
        })
    }

    pub(crate) fn apply_probe_runtime_json(&mut self, ctx: &egui::Context, patch_json: &str) {
        let p: Value = match serde_json::from_str(patch_json) {
            Ok(v) => v,
            Err(e) => {
                crate::log::log(format!("runtime: bad MCP patch JSON: {e}"));
                return;
            }
        };
        let Some(obj) = p.as_object() else {
            crate::log::log("runtime: MCP patch must be a JSON object");
            return;
        };
        if let Some(v) = obj.get("export") {
            self.probe_export(v);
        }
        if let Some(v) = obj.get("vst") {
            self.probe_vst(v);
        }
        if let Some(v) = obj.get("engine") {
            self.probe_engine(v);
        }
        if let Some(v) = obj.get("audio") {
            self.probe_audio(v);
        }
        if let Some(v) = obj.get("keymap") {
            self.probe_keymap(v);
        }
        if let Some(v) = obj.get("channels") {
            self.probe_channels(v);
        }
        if let Some(v) = obj.get("settings") {
            self.probe_ui_settings(v);
        }
        if let Some(v) = obj.get("terminal") {
            self.probe_terminal(v);
        }
        self.publish_runtime_snapshot_now();
        ctx.request_repaint();
    }

    fn probe_export(&mut self, v: &Value) {
        let Some(e) = v.as_object() else { return };
        let b = |k: &str| e.get(k).and_then(Value::as_bool);
        let s = |k: &str| e.get(k).and_then(Value::as_str).map(str::to_string);
        if b("open") == Some(true) {
            self.open_export_dialog();
        }
        if b("cancel") == Some(true) {
            self.cancel_export();
        }
        if b("close") == Some(true) {
            if self.export_rx.is_none() {
                self.export_dialog = None;
            } else {
                crate::log::log("export: cannot close while export is running (MCP)");
            }
        }
        let has_opts = e.len()
            - usize::from(b("open").is_some())
            - usize::from(b("cancel").is_some())
            - usize::from(b("close").is_some())
            - usize::from(b("start").is_some())
            > 0;
        if (has_opts || b("start") == Some(true)) && self.export_dialog.is_none() {
            self.open_export_dialog();
        }
        if let Some(d) = self.export_dialog.as_mut() {
            if let Some(f) = s("format") {
                match f.to_ascii_lowercase().as_str() {
                    "mp3" => d.format = ExportFormat::Mp3,
                    "wav" => d.format = ExportFormat::Wav,
                    "mp4" => d.format = ExportFormat::Mp4,
                    "midi" | "mid" => d.format = ExportFormat::Midi,
                    other => crate::log::log(format!("export: unknown format: {other}")),
                }
            }
            if let Some(x) = s("output") {
                d.output = x;
            }
            if let Some(x) = e.get("sample_rate").and_then(Value::as_u64) {
                d.sample_rate = x as u32;
            }
            if let Some(x) = e.get("wav_bits").and_then(Value::as_u64) {
                d.wav_bits = x as u8;
            }
            if let Some(x) = e.get("mp3_kbps").and_then(Value::as_u64) {
                d.mp3_kbps = x as u32;
            }
            if let Some(x) = e.get("mp4_res_idx").and_then(Value::as_u64) {
                d.mp4_res_idx = (x as usize).min(3);
            }
            if let Some(w) = e.get("width").and_then(Value::as_u64)
                && let Some(h) = e.get("height").and_then(Value::as_u64)
            {
                let target = (w as u32, h as u32);
                d.mp4_res_idx = [(1280u32, 720u32), (1920, 1080), (2560, 1440), (3840, 2160)]
                    .iter()
                    .position(|&x| x == target)
                    .unwrap_or(d.mp4_res_idx);
            }
            if let Some(x) = e.get("mp4_fps_num").and_then(Value::as_u64)
                && let Some(y) = e.get("mp4_fps_den").and_then(Value::as_u64)
            {
                d.mp4_fps_num = x as u32;
                d.mp4_fps_den = (y as u32).max(1);
            } else if let Some(fps) = e.get("fps").and_then(Value::as_f64) {
                d.mp4_fps_num = fps.round().max(1.0) as u32;
                d.mp4_fps_den = 1;
            }
            if let Some(x) = e.get("mp4_video_mbps").and_then(Value::as_u64) {
                d.mp4_video_mbps = x as u32;
            }
            if let Some(x) = e.get("mp4_audio_kbps").and_then(Value::as_u64) {
                d.mp4_audio_kbps = x as u32;
            }
            if let Some(x) = b("mp4_export_audio") {
                d.mp4_export_audio = x;
            }
            if let Some(x) = e.get("playback_speed").and_then(Value::as_f64) {
                d.playback_speed = (x as f32).clamp(0.25, 4.0);
            }
            if let Some(x) = b("overwrite_existing") {
                d.overwrite_existing = x;
            }
            if let Some(x) = e.get("auto_overwrite") {
                d.overwrite_existing = x.as_bool().unwrap_or(d.overwrite_existing);
            }
            if let Some(x) = s("encoder") {
                d.encoder = match x.to_ascii_lowercase().as_str() {
                    "ffmpeg" => ExportEncoder::FFmpeg,
                    _ => ExportEncoder::Builtin,
                };
            }
            if let Some(x) = e.get("gpu").and_then(Value::as_str) {
                d.gpu = match x.to_ascii_lowercase().as_str() {
                    "off" | "cpu" => ExportGpu::Off,
                    "nvenc" | "nvidia" => ExportGpu::NvidiaNvenc,
                    "qsv" | "intel" => ExportGpu::IntelQsv,
                    "amf" | "amd" => ExportGpu::AmdAmf,
                    _ => ExportGpu::Auto,
                };
            }
            if let Some(x) = e.get("render_gpu") {
                d.export_render_gpu = match x {
                    Value::String(s) if s.eq_ignore_ascii_case("dx12") => ExportRenderGpu::Dx12Auto,
                    Value::String(s) if s.eq_ignore_ascii_case("main") => {
                        ExportRenderGpu::MainWindow
                    }
                    Value::String(s) => ExportRenderGpu::Adapter(s.clone()),
                    Value::Object(o) => o
                        .get("adapter")
                        .and_then(Value::as_str)
                        .map(|n| ExportRenderGpu::Adapter(n.to_string()))
                        .unwrap_or(ExportRenderGpu::MainWindow),
                    _ => ExportRenderGpu::MainWindow,
                };
            }
            if let Some(x) = e.get("midi_ppqn").and_then(Value::as_u64) {
                d.midi_ppqn = x.clamp(24, 960) as u16;
            }
        }
        if b("start") == Some(true) {
            if let Some(d) = self.export_dialog.as_mut() {
                if d.running {
                    crate::log::log("export: already running (MCP)");
                } else if d.output.trim().is_empty() {
                    let msg = "export output path is empty".to_string();
                    crate::log::log(format!("export: {msg}"));
                    d.error = Some(msg);
                } else {
                    let out = PathBuf::from(&d.output);
                    if out.exists() && !d.overwrite_existing {
                        let msg = format!(
                            "output exists and overwrite_existing=false: {}",
                            out.display()
                        );
                        crate::log::log(format!("export: {msg} (MCP)"));
                        d.error = Some(msg);
                    } else {
                        d.error = None;
                        d.overwrite_existing = true;
                        self.start_export_from_dialog();
                        crate::log::log("export: started by MCP");
                    }
                }
            }
        }
    }

    fn probe_vst(&mut self, v: &Value) {
        let Some(o) = v.as_object() else { return };
        let b = |k: &str| o.get(k).and_then(Value::as_bool);
        let s = |k: &str| o.get(k).and_then(Value::as_str).map(str::to_string);
        if b("scan") == Some(true) {
            self.vst_scanned = false;
            self.start_vst_scan();
            crate::log::log("vst: scan started (MCP)");
        }
        if let Some(p) = s("load_path") {
            let path = PathBuf::from(&p);
            if path.exists() {
                self.load_vst_path(&path, true);
            } else {
                crate::log::log(format!("vst: path not found: {p}"));
            }
        }
        if let Some(name) = s("load_name") {
            let needle = name.to_lowercase();
            if let Some(entry) = self.vst_plugins.iter().find(|e| {
                e.name.eq_ignore_ascii_case(&name) || e.name.to_lowercase().contains(&needle)
            }) {
                let path = entry.path.clone();
                if b("fresh") == Some(true) {
                    self.load_vst_path_fresh(&path, true);
                } else {
                    self.load_vst_path(&path, true);
                }
            } else {
                crate::log::log(format!("vst: plugin not found in scanned list: {name}"));
            }
        }
        if let Some(fav) = s("load_favorite") {
            let needle = fav.to_lowercase();
            let found = self.vst_favorites.iter().find(|f| {
                f.id.eq_ignore_ascii_case(&fav)
                    || f.name.as_deref().is_some_and(|n| {
                        n.eq_ignore_ascii_case(&fav) || n.to_lowercase().contains(&needle)
                    })
                    || f.path
                        .file_stem()
                        .map(|n| n.to_string_lossy().to_lowercase().contains(&needle))
                        .unwrap_or(false)
            });
            if let Some(f) = found {
                let path = f.path.clone();
                let id = f.id.clone();
                self.load_vst_favorite(&path, &id, b("switch_source").unwrap_or(true));
            } else {
                crate::log::log(format!("vst: favorite not found: {fav}"));
            }
        }
        if let Some(ed) = s("editor") {
            match ed.to_ascii_lowercase().as_str() {
                "open" => {
                    if let Some(inst) = self.shared.vst.instance() {
                        let _ = inst.open_editor();
                    }
                }
                "close" => {
                    if let Some(inst) = self.shared.vst.instance() {
                        let _ = inst.close_editor();
                    }
                }
                _ => self.toggle_vst_editor(),
            }
        } else if b("toggle_editor") == Some(true) {
            self.toggle_vst_editor();
        }
        if b("save_state") == Some(true) {
            self.save_vst_state("MCP");
        }
        if b("reset") == Some(true) {
            self.reset_vst_configuration();
            crate::log::log("vst: reset requested (MCP)");
        }
        if let Some(fav) = o.get("favorite") {
            if let Some(f) = fav.as_object() {
                let op = f.get("op").and_then(Value::as_str).unwrap_or("");
                match op.to_ascii_lowercase().as_str() {
                    "add" => {
                        let path = f
                            .get("path")
                            .and_then(Value::as_str)
                            .map(PathBuf::from)
                            .or_else(|| self.vst_path.clone());
                        if let Some(path) = path {
                            self.toggle_vst_favorite(&path, None);
                        }
                    }
                    "remove" => {
                        if let Some(id) = f.get("id").and_then(Value::as_str) {
                            self.remove_vst_favorite_by_id(id);
                        }
                    }
                    "rename" => {
                        if let (Some(id), Some(name)) = (
                            f.get("id").and_then(Value::as_str),
                            f.get("name").and_then(Value::as_str),
                        ) {
                            self.rename_vst_favorite_state(id, name);
                        }
                    }
                    "copy" => {
                        if let Some(id) = f.get("id").and_then(Value::as_str) {
                            self.copy_vst_favorite(id, "copy");
                        }
                    }
                    "move" => {
                        if let (Some(id), Some(target)) = (
                            f.get("id").and_then(Value::as_str),
                            f.get("target").and_then(Value::as_str),
                        ) {
                            self.move_vst_favorite(
                                id,
                                target,
                                f.get("after").and_then(Value::as_bool).unwrap_or(false),
                            );
                        }
                    }
                    "clear" => self.clear_vst_favorites(),
                    other => crate::log::log(format!("vst: unknown favorite op: {other}")),
                }
            }
        }
        if let Some(rec) = o.get("recent") {
            if let Some(r) = rec.as_object() {
                let op = r.get("op").and_then(Value::as_str).unwrap_or("");
                match op.to_ascii_lowercase().as_str() {
                    "remove" => {
                        if let Some(i) = r.get("index").and_then(Value::as_u64) {
                            if let Some(entry) = self.vst_recent.get(i as usize).cloned() {
                                self.remove_vst_recent(&entry.path, entry.favorite_id.as_deref());
                            }
                        } else if let Some(p) = r.get("path").and_then(Value::as_str) {
                            let path = PathBuf::from(p);
                            let fid = self
                                .vst_recent
                                .iter()
                                .find(|x| {
                                    crate::vst::path_key(&x.path) == crate::vst::path_key(&path)
                                })
                                .and_then(|x| x.favorite_id.clone());
                            self.remove_vst_recent(&path, fid.as_deref());
                        }
                    }
                    "clear" => self.clear_vst_recent(),
                    other => crate::log::log(format!("vst: unknown recent op: {other}")),
                }
            }
        }
        if let Some(d) = s("scan_path_add") {
            self.add_vst_scan_dir(PathBuf::from(d));
        }
        if let Some(d) = s("scan_path_remove") {
            self.remove_vst_scan_dir(&PathBuf::from(d));
        }
        if let Some(tab) = s("tab") {
            self.vst_tab = VstTab::from_key(Some(&tab.to_ascii_lowercase()));
            crate::config::update(|c| c.vst_tab = Some(self.vst_tab.key().to_string()));
        }
        if let Some(group) = s("group") {
            self.vst_group = VstGroup::from_key(Some(&group.to_ascii_lowercase()));
            crate::config::update(|c| c.vst_group = Some(self.vst_group.key().to_string()));
        }
    }

    fn probe_engine(&mut self, v: &Value) {
        let Some(o) = v.as_object() else { return };
        if let Some(pp) = o.get("prelude_params") {
            if let Ok(mut cur) = serde_json::to_value(self.prelude_params) {
                merge_json(&mut cur, pp);
                if let Ok(mut next) = serde_json::from_value::<PreludeParams>(cur) {
                    next = next.clamped();
                    self.prelude_params = next;
                    self.shared.set_prelude_params(&next);
                    self.prelude_dirty = true;
                    self.persist_prelude();
                    crate::log::log(format!(
                        "Prelude params set by MCP: tune={:+.0}ct width={:.0}% sustain_voices={}",
                        next.tune_cents, next.width, next.sustain_voices
                    ));
                }
            }
        }
        if let Some(patch) = o.get("prelude_patch") {
            let idx = self.preset.index();
            if let Ok(mut cur) = serde_json::to_value(self.prelude_patches[idx]) {
                merge_json(&mut cur, patch);
                if let Ok(mut next) = serde_json::from_value::<PreludePatch>(cur) {
                    next = next.clamped();
                    if self.preset == Preset::Custom {
                        self.prelude_patches[idx] = next;
                        self.shared.set_prelude_patch(Preset::Custom, &next);
                    } else {
                        let ci = Preset::Custom.index();
                        self.prelude_patches[ci] = next;
                        self.shared.set_prelude_patch(Preset::Custom, &next);
                        self.set_preset(Preset::Custom);
                    }
                    self.prelude_dirty = true;
                    self.persist_prelude();
                    crate::log::log("Prelude preset patch updated by MCP");
                }
            }
        }
        if o.get("prelude_reset_patch").and_then(Value::as_bool) == Some(true) {
            let idx = self.preset.index();
            let factory = PreludePatch::factory(self.preset);
            self.prelude_patches[idx] = factory;
            self.shared.set_prelude_patch(self.preset, &factory);
            self.prelude_dirty = true;
            self.persist_prelude();
            crate::log::log("Prelude preset patch reset by MCP");
        }
        if o.get("prelude_save").and_then(Value::as_bool) == Some(true) {
            self.save_prelude_user();
        }
        if let Some(name) = o.get("prelude_save_as").and_then(Value::as_str) {
            let model = crate::engine::prelude_user::PreludeUserEngine {
                params: self.prelude_params,
                patch: self.prelude_patches[Preset::Custom.index()],
            }
            .clamped();
            match crate::engine::prelude_user::save(name, &model) {
                Ok(path) => {
                    if let Some(pos) = self
                        .prelude_user_models
                        .iter()
                        .position(|(n, _)| n.eq_ignore_ascii_case(name))
                    {
                        self.prelude_user_models[pos] = (name.to_string(), model);
                    } else {
                        self.prelude_user_models.push((name.to_string(), model));
                    }
                    self.prelude_user_models
                        .sort_by(|(a, _), (b, _)| a.to_lowercase().cmp(&b.to_lowercase()));
                    self.activate_prelude_user(name);
                    crate::log::log(format!(
                        "Prelude: saved user engine {} (MCP)",
                        path.display()
                    ));
                }
                Err(e) => crate::log::log(format!("Prelude: save user engine failed: {e}")),
            }
        }
        if let Some(path_s) = o.get("prelude_import").and_then(Value::as_str) {
            let path = PathBuf::from(path_s);
            match crate::engine::prelude_user::load_file(&path) {
                Ok((name, model)) => {
                    if let Err(e) = crate::engine::prelude_user::save(&name, &model) {
                        crate::log::log(format!("Prelude: import save failed: {e}"));
                    }
                    if let Some(pos) = self
                        .prelude_user_models
                        .iter()
                        .position(|(n, _)| n.eq_ignore_ascii_case(&name))
                    {
                        self.prelude_user_models[pos] = (name.clone(), model);
                    } else {
                        self.prelude_user_models.push((name.clone(), model));
                    }
                    self.prelude_user_models
                        .sort_by(|(a, _), (b, _)| a.to_lowercase().cmp(&b.to_lowercase()));
                    self.activate_prelude_user(&name);
                    crate::log::log(format!(
                        "Prelude: imported user engine '{name}' from {} (MCP)",
                        path.display()
                    ));
                }
                Err(e) => crate::log::log(format!("Prelude: import user engine failed: {e}")),
            }
        }
        if let Some(name) = o.get("prelude_user").and_then(Value::as_str) {
            self.activate_prelude_user(name);
        }
        if let Some(name) = o.get("prelude_remove").and_then(Value::as_str) {
            if let Err(e) = crate::engine::prelude_user::remove(name) {
                crate::log::log(format!("Prelude: remove user engine failed: {e}"));
            }
            self.prelude_user_models
                .retain(|(n, _)| !n.eq_ignore_ascii_case(name));
            if self
                .prelude_user_active
                .as_deref()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
            {
                self.set_preset(Preset::Grand);
            }
            crate::log::log(format!("Prelude: removed user engine '{name}' (MCP)"));
        }
        if let Some(model_patch) = o.get("nocturne_model") {
            if let Ok(mut cur) = serde_json::to_value(self.active_nocturne_model()) {
                merge_json(&mut cur, model_patch);
                match serde_json::from_value::<crate::engine::nocturne::params::PianoModel>(cur) {
                    Ok(mut model) => {
                        model.a4 = self.engine_a4 as f64;
                        model.temperament = self.engine_temperament.nocturne_law();
                        self.nocturne_custom_model = model;
                        self.nocturne_preset = NocturnePreset::Custom;
                        self.nocturne_user_active = None;
                        self.shared.set_nocturne_model(model);
                        crate::config::update(|c| {
                            c.nocturne_preset = Some("custom".to_string());
                            c.nocturne_custom_model = Some(model);
                            c.nocturne_user_model = None;
                        });
                        self.nocturne_dirty = false;
                        crate::log::log("Nocturne model updated by MCP");
                    }
                    Err(e) => crate::log::log(format!("Nocturne model patch invalid: {e}")),
                }
            }
        }
        if o.get("nocturne_save").and_then(Value::as_bool) == Some(true) {
            self.save_nocturne_user();
        }
        if let Some(name) = o.get("nocturne_save_as").and_then(Value::as_str) {
            let model = self.active_nocturne_model();
            match crate::engine::nocturne::user::save(name, &model) {
                Ok(path) => {
                    if let Some(pos) = self
                        .nocturne_user_models
                        .iter()
                        .position(|(n, _)| n.eq_ignore_ascii_case(name))
                    {
                        self.nocturne_user_models[pos] = (name.to_string(), model);
                    } else {
                        self.nocturne_user_models.push((name.to_string(), model));
                    }
                    self.nocturne_user_models
                        .sort_by(|(a, _), (b, _)| a.to_lowercase().cmp(&b.to_lowercase()));
                    self.activate_nocturne_user(name);
                    crate::log::log(format!(
                        "Nocturne: saved user engine {} (MCP)",
                        path.display()
                    ));
                }
                Err(e) => crate::log::log(format!("Nocturne: save user engine failed: {e}")),
            }
        }
        if let Some(path_s) = o.get("nocturne_import").and_then(Value::as_str) {
            let path = PathBuf::from(path_s);
            match crate::engine::nocturne::user::load_file(&path) {
                Ok((name, model)) => {
                    if let Err(e) = crate::engine::nocturne::user::save(&name, &model) {
                        crate::log::log(format!("Nocturne: import save failed: {e}"));
                    }
                    if let Some(pos) = self
                        .nocturne_user_models
                        .iter()
                        .position(|(n, _)| n.eq_ignore_ascii_case(&name))
                    {
                        self.nocturne_user_models[pos] = (name.clone(), model);
                    } else {
                        self.nocturne_user_models.push((name.clone(), model));
                    }
                    self.nocturne_user_models
                        .sort_by(|(a, _), (b, _)| a.to_lowercase().cmp(&b.to_lowercase()));
                    self.activate_nocturne_user(&name);
                    crate::log::log(format!(
                        "Nocturne: imported user engine '{name}' from {} (MCP)",
                        path.display()
                    ));
                }
                Err(e) => crate::log::log(format!("Nocturne: import user engine failed: {e}")),
            }
        }
        if let Some(name) = o.get("nocturne_user").and_then(Value::as_str) {
            self.activate_nocturne_user(name);
        }
        if let Some(name) = o.get("nocturne_remove").and_then(Value::as_str) {
            self.remove_nocturne_user(name);
        }
    }

    fn probe_audio(&mut self, v: &Value) {
        let Some(o) = v.as_object() else { return };
        if o.get("asio_panel").and_then(Value::as_bool) == Some(true) {
            if self.audio.open_asio_control_panel() {
                crate::log::log("audio: ASIO control panel opened (MCP)");
            } else {
                crate::log::log("audio: ASIO control panel unavailable (MCP)");
            }
        }
        if o.get("restart").and_then(Value::as_bool) == Some(true) {
            self.audio.restart(self.preset);
            crate::log::log("audio: output restarted (MCP)");
        }
    }

    fn probe_keymap(&mut self, v: &Value) {
        let Some(o) = v.as_object() else { return };
        if o.get("reset").and_then(Value::as_bool) == Some(true) {
            self.restore_default_keymap();
            return;
        }
        if let Some(on) = o.get("edit_mode").and_then(Value::as_bool) {
            self.keymap_edit = on;
            crate::log::log(format!("keymap edit mode: {on} (MCP)"));
        }
        if o.get("reload").and_then(Value::as_bool) == Some(true) {
            self.reload_keymaps();
        }
        if let Some(name) = o.get("apply").and_then(Value::as_str) {
            self.apply_keymap(name);
        }
        let mut map = self.keymap.clone();
        let mut map_changed = false;
        let mut save_user = false;

        let get_vk = |val: &Value| -> Option<u16> {
            if let Some(n) = val.as_u64() {
                return (n <= u16::MAX as u64).then_some(n as u16);
            }
            val.as_str().and_then(crate::keymap::vk_from_name)
        };

        if let Some(bind) = o.get("bind").and_then(Value::as_object) {
            if let Some(vk) = bind.get("key").or_else(|| bind.get("vk")).and_then(get_vk) {
                let note_str = bind.get("note").and_then(Value::as_str);
                let offset = note_str
                    .and_then(crate::keymap::note_offset)
                    .or_else(|| {
                        // Allow numeric MIDI note (C4 = 60)
                        bind.get("note")
                            .and_then(Value::as_i64)
                            .map(|n| n as i32 - 60)
                    })
                    .or_else(|| bind.get("offset").and_then(Value::as_i64).map(|n| n as i32));
                if let Some(off) = offset {
                    let hand = bind
                        .get("hand")
                        .and_then(Value::as_u64)
                        .unwrap_or_else(|| {
                            map.notes.get(&vk).map(|&(_, ch)| ch as u64).unwrap_or(0)
                        })
                        .min(crate::keys::CHANNELS as u64 - 1) as u8;
                    map.notes.insert(vk, (off, hand));
                    map.funcs.remove(&vk);
                    map_changed = true;
                    save_user = true;
                }
            }
        }
        if let Some(unbind) = o.get("unbind") {
            if let Some(vk) = unbind
                .as_object()
                .and_then(|m| m.get("key").or_else(|| m.get("vk")))
                .and_then(get_vk)
                .or_else(|| get_vk(unbind))
            {
                map.notes.remove(&vk);
                map.funcs.remove(&vk);
                map_changed = true;
                save_user = true;
            }
        }
        if let Some(func) = o.get("func").and_then(Value::as_object) {
            if let Some(vk) = func.get("key").or_else(|| func.get("vk")).and_then(get_vk) {
                if let Some(kind) = func
                    .get("kind")
                    .and_then(Value::as_str)
                    .and_then(func_kind_from_key)
                {
                    let ch = func
                        .get("hand")
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        .min(crate::keys::CHANNELS as u64 - 1) as u8;
                    let step = func.get("step").and_then(Value::as_i64).unwrap_or(0) as i32;
                    map.notes.remove(&vk);
                    map.funcs
                        .insert(vk, crate::keymap::KeyFunc { kind, ch, step });
                    map_changed = true;
                    save_user = true;
                }
            }
        }
        if let Some(bv) = o.get("base_vel").and_then(Value::as_array)
            && bv.len() == 2
            && let (Some(l), Some(r)) = (bv[0].as_u64(), bv[1].as_u64())
        {
            map.base_vel = [l.min(127) as u8, r.min(127) as u8];
            map_changed = true;
            save_user = true;
        }
        if let Some(name) = o.get("save_as").and_then(Value::as_str) {
            let name = name.trim().trim_end_matches(".map");
            if !name.is_empty()
                && let Some(dir) = crate::keymap::ensure_user_keymap_dir()
            {
                let path = dir.join(format!("{name}.map"));
                map.name = name.to_string();
                map.user = true;
                match map.save_to_file(&path) {
                    Ok(()) => {
                        crate::config::update(|c| c.keymap = Some(name.to_string()));
                        self.keymaps = crate::keymap::available_maps();
                        self.keymaps.retain(|m| !m.name.eq_ignore_ascii_case(name));
                        self.keymaps.push(map.clone());
                        self.keymaps
                            .sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                        map_changed = true;
                        save_user = false;
                        crate::log::log(format!("keymap: saved as {} (MCP)", path.display()));
                    }
                    Err(e) => crate::log::log(format!("keymap: save failed: {e}")),
                }
            }
        }
        if let Some(name) = o.get("delete").and_then(Value::as_str) {
            if let Some(dir) = crate::keymap::user_keymap_dir() {
                let path = dir.join(format!("{}.map", name.trim().trim_end_matches(".map")));
                if path.is_file() {
                    match std::fs::remove_file(&path) {
                        Ok(()) => {
                            crate::log::log(format!("keymap: deleted {} (MCP)", path.display()));
                            self.keymaps = crate::keymap::available_maps();
                            if self.keymap.name.eq_ignore_ascii_case(name) {
                                if let Some(m) =
                                    crate::keymap::pick_map(&self.keymaps, None).cloned()
                                {
                                    map = m;
                                    map_changed = true;
                                    save_user = false;
                                }
                            }
                        }
                        Err(e) => crate::log::log(format!("keymap: delete failed: {e}")),
                    }
                }
            }
        }
        if map_changed {
            let user = map.user;
            self.keymap = map.clone();
            self.kbd.set_keymap(map.clone());
            if user
                && save_user
                && let Some(dir) = crate::keymap::user_keymap_dir()
            {
                let path = dir.join(format!("{}.map", map.name));
                if let Err(e) = map.save_to_file(&path) {
                    crate::log::log(format!("keymap: autosave failed: {e}"));
                }
            }
            if let Some(entry) = self
                .keymaps
                .iter_mut()
                .find(|m| m.name.eq_ignore_ascii_case(&map.name))
            {
                *entry = map.clone();
            }
            crate::log::log(format!("keymap updated: {} (MCP)", map.name));
        }
    }

    fn probe_channels(&mut self, v: &Value) {
        let Some(o) = v.as_object() else { return };
        let Some(colors) = o.get("colors") else {
            return;
        };
        let mut set_slot = |slot: usize, val: &Value| {
            let rgb = if let Some(s) = val.as_str() {
                parse_hex_rgb(s)
            } else if let Some(a) = val.as_array()
                && a.len() >= 3
            {
                Some([
                    a[0].as_u64().unwrap_or(0).min(255) as u8,
                    a[1].as_u64().unwrap_or(0).min(255) as u8,
                    a[2].as_u64().unwrap_or(0).min(255) as u8,
                ])
            } else {
                None
            };
            if let Some([r, g, b]) = rgb {
                self.channel_colors[slot] = Color32::from_rgb(r, g, b);
            }
        };
        if let Some(obj) = colors.as_object() {
            for (k, v) in obj {
                match k.as_str() {
                    "-2" => set_slot(0, v),
                    "-1" => set_slot(1, v),
                    "0" => set_slot(2, v),
                    "1" => set_slot(3, v),
                    other => {
                        crate::log::log(format!("channels: unknown channel color key: {other}"))
                    }
                }
            }
        } else if let Some(arr) = colors.as_array() {
            for (slot, v) in arr.iter().enumerate().take(4) {
                set_slot(slot, v);
            }
        } else {
            return;
        }
        self.save_channel_colors();
        crate::log::log("channels: colours updated (MCP)");
    }

    fn probe_ui_settings(&mut self, v: &Value) {
        let Some(o) = v.as_object() else { return };
        if let Some(tab) = o.get("tab").and_then(Value::as_str) {
            if let Some(t) = settings_tab_from_key(tab) {
                self.settings_tab = t;
                crate::log::log(format!("settings: tab -> {} (MCP)", settings_tab_key(t)));
            } else {
                crate::log::log(format!("settings: unknown tab: {tab}"));
            }
        }
    }

    fn probe_terminal(&mut self, v: &Value) {
        let Some(o) = v.as_object() else { return };
        if let Some(tab) = o.get("tab").and_then(Value::as_str) {
            match tab.to_ascii_lowercase().as_str() {
                "output" => self.log_tab = LogTab::Output,
                "midi_in" | "midiin" | "in" => self.log_tab = LogTab::MidiIn,
                "midi_out" | "midiout" | "out" => self.log_tab = LogTab::MidiOut,
                #[cfg(feature = "mcp")]
                "mcp" => self.log_tab = LogTab::Mcp,
                "plugin" => self.log_tab = LogTab::Plugin,
                other => crate::log::log(format!("terminal: unknown tab: {other}")),
            }
        }
        if let Some(c) = o.get("clear").and_then(Value::as_str) {
            match c.to_ascii_lowercase().as_str() {
                "output" | "log" => crate::log::clear(),
                "midi_in" | "in" => crate::midi::clear_midi_in_log(),
                "midi_out" | "out" => crate::midi::clear_midi_out_log(),
                "plugin" => crate::log::clear_plugin(),
                "all" => {
                    crate::log::clear();
                    crate::midi::clear_midi_in_log();
                    crate::midi::clear_midi_out_log();
                }
                other => crate::log::log(format!("terminal: unknown clear target: {other}")),
            }
        }
    }
}
