#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod config;
mod engine;
mod export;
mod keymap;
mod keys;
mod log;
#[cfg(feature = "mcp")]
mod mcp;
mod midi;
mod os;
mod paths;
mod probe;
mod song;
mod synth;
mod ui;
mod vst;

pub(crate) use os::{instance, splash};

/// Cargo profile this binary was built with: `debug`, `fast` or `release`.
pub fn build_profile() -> &'static str {
    option_env!("KWPIANO_PROFILE").unwrap_or("unknown")
}

/// Build timestamp (`YYYY-MM-DD HH:MM:SS`, local time) stamped by build.rs.
pub fn build_time() -> Option<&'static str> {
    option_env!("KWPIANO_BUILD_TIME").filter(|t| !t.is_empty())
}

/// Short git commit the binary was built from (absent for snapshot builds).
pub fn build_commit() -> Option<&'static str> {
    option_env!("KWPIANO_GIT_COMMIT").filter(|c| !c.is_empty())
}

/// Target triple the binary was built for.
pub fn build_target() -> &'static str {
    option_env!("KWPIANO_TARGET").unwrap_or("unknown")
}

/// True for non-release builds (dev / fast / `build.ps1 -Fast`).
pub fn is_debug_build() -> bool {
    option_env!("KWPIANO_BUILD_LABEL").is_some()
        || option_env!("KWPIANO_DEBUG_BUILD").is_some()
        || cfg!(debug_assertions)
}

/// Build tag shown after the version in debug/fast builds.
fn build_tag() -> &'static str {
    if build_profile() == "fast" {
        "fast"
    } else {
        "debug"
    }
}

/// Version string for MCP `app_info` / `/api/info` / initialize: `0.4.0` for
/// releases, `0.4.0 fast 2026-12-29 15:39:17` for fast builds.
pub fn version_full() -> String {
    let label = version_label();
    label.strip_prefix('v').unwrap_or(&label).to_string()
}

/// One-line build fingerprint for logs / diagnostics ("备查"): version,
/// profile, commit and target.
pub fn build_info_line() -> String {
    let mut s = format!("build {} ({})", version_full(), build_profile());
    if let Some(c) = build_commit() {
        s.push_str(&format!(" commit {c}"));
    }
    s.push_str(&format!(" target {}", build_target()));
    s
}

/// Build metadata as JSON for MCP `app_info` / `/api/info`.
pub fn build_info_json() -> serde_json::Value {
    serde_json::json!({
        "profile": build_profile(),
        "time": build_time(),
        "debug": is_debug_build(),
        "commit": build_commit(),
        "target": build_target(),
    })
}

/// Version text shown in the UI/logs: `v0.4.0` for releases,
/// `v0.4.0 fast 2026-12-29 15:39:17` for fast builds,
/// `v0.4.0 debug 2026-12-29 15:39:17` for dev builds.
pub fn version_label() -> String {
    let base = format!("v{}", env!("CARGO_PKG_VERSION"));
    if !is_debug_build() {
        return base;
    }
    match build_time() {
        Some(t) => format!("{base} {} {t}", build_tag()),
        None => format!("{base} {}", build_tag()),
    }
}

/// Main-window title: `kwpiano v0.4.0` (release) or
/// `kwpiano v0.4.0 fast 2026-12-29 15:39:17` (fast build).
pub fn window_title() -> String {
    format!("kwpiano {}", version_label())
}

use std::sync::Arc;
use std::time::Instant;

use eframe::egui;

/// Window/taskbar icon (512x512 RGBA), reused from the keytone icon asset.
const ICON_SIZE: u32 = 512;
const ICON_RGBA: &[u8] = include_bytes!("icon.rgba");

/// `--splash-preview[=seconds]` or `KWPIANO_SPLASH_PREVIEW[=seconds]` shows the
/// native splash alone (default 6 s) for visual tuning.
fn splash_preview_secs() -> Option<f64> {
    let mut raw: Option<String> = None;
    for arg in std::env::args().skip(1) {
        if arg == "--splash-preview" {
            raw = Some(String::new());
        } else if let Some(v) = arg.strip_prefix("--splash-preview=") {
            raw = Some(v.to_string());
        }
    }
    if raw.is_none() {
        raw = std::env::var("KWPIANO_SPLASH_PREVIEW").ok();
    }
    let raw = raw?;
    if raw.is_empty() || raw == "1" || raw.eq_ignore_ascii_case("true") {
        return Some(6.0);
    }
    raw.parse::<f64>().ok().map(|s| s.clamp(0.5, 120.0))
}

/// GPU backends wgpu uses on this platform: DX12 on Windows, Vulkan on Linux.
pub(crate) const WGPU_BACKENDS: eframe::wgpu::Backends = os::wgpu::WGPU_BACKENDS;

/// Human-readable name for `WGPU_BACKENDS`, used in the startup log.
pub(crate) const fn wgpu_backend_name() -> &'static str {
    os::wgpu::wgpu_backend_name()
}

/// Build a wgpu instance + adapter + device without enumerating every
/// adapter when possible (adapter enumeration can take ~1s on hybrid/eGPU
/// systems). Target GPU is matched by trying high-performance/low-power
/// request_adapter first, falling back to enumeration only when needed.
pub(crate) fn build_fast_wgpu_existing(
    target_adapter: Option<&str>,
) -> Result<eframe::egui_wgpu::WgpuSetupExisting, String> {
    use eframe::wgpu;
    let started = std::time::Instant::now();
    let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = WGPU_BACKENDS;
    let desc_builder = setup.device_descriptor.clone();
    let instance = wgpu::Instance::new(setup.instance_descriptor);
    let t_inst = started.elapsed();
    log::log(format!(
        "startup: wgpu instance created in {:.1} ms",
        t_inst.as_secs_f64() * 1000.0
    ));
    let adapter = if let Some(target) = target_adapter {
        let mut found: Option<wgpu::Adapter> = None;
        for pref in [
            wgpu::PowerPreference::HighPerformance,
            wgpu::PowerPreference::LowPower,
        ] {
            if let Ok(a) =
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: pref,
                    compatible_surface: None,
                    force_fallback_adapter: false,
                    apply_limit_buckets: false,
                }))
            {
                if a.get_info().name.eq_ignore_ascii_case(target) {
                    found = Some(a);
                    break;
                }
            }
        }
        if found.is_none() {
            let t_enum = std::time::Instant::now();
            log::log("startup: wgpu falling back to full adapter enumeration");
            let adapters = pollster::block_on(instance.enumerate_adapters(WGPU_BACKENDS));
            log::log(format!(
                "startup: wgpu enumerate_adapters in {:.1} ms",
                t_enum.elapsed().as_secs_f64() * 1000.0
            ));
            found = adapters
                .into_iter()
                .find(|a| a.get_info().name.eq_ignore_ascii_case(target));
        }
        found.ok_or_else(|| format!("selected render GPU not found: {target}"))?
    } else {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|e| format!("no high-performance GPU adapter: {e}"))?
    };
    let adapter_name = adapter.get_info().name;
    let device_desc = desc_builder(&adapter);
    let t_dev = std::time::Instant::now();
    let (device, queue) = pollster::block_on(adapter.request_device(&device_desc))
        .map_err(|e| format!("request_device: {e}"))?;
    log::log(format!(
        "startup: wgpu request_device in {:.1} ms",
        t_dev.elapsed().as_secs_f64() * 1000.0
    ));
    log::log(format!(
        "startup: fast wgpu setup for {adapter_name} in {:.1} ms",
        started.elapsed().as_secs_f64() * 1000.0
    ));
    Ok(eframe::egui_wgpu::WgpuSetupExisting {
        instance,
        adapter,
        device,
        queue,
    })
}

fn main() -> eframe::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--vst-probe")
        && let Some(target) = std::env::args().nth(2)
    {
        // Child-process plug-in probe used by the VST scanner (no UI/log/splash).
        vst::probe_cli(std::path::Path::new(&target));
        return Ok(());
    }
    let started = Instant::now();
    log::init(started);
    // Capture third-party plug-in stdout/stderr (sfizz etc.) into the
    // Terminal → Plugin tab (Unix: fd 1/2 are redirected into a pipe).
    log::capture_plugin_stdio();
    splash::init_process_dpi();
    log::log(format!(
        "kwpiano {} starting (pid {})",
        version_full(),
        std::process::id()
    ));
    log::log(build_info_line());
    // Launched by an external restart hook (e.g. MCP app_restart): let the old
    // process send its response and drop its single-instance mutex before we
    // initialize audio.
    let restart_child = std::env::var_os(crate::probe::RESTART_CHILD_ENV).is_some();
    if restart_child {
        log::log("startup: restart child - waiting briefly for previous instance to exit");
        std::thread::sleep(std::time::Duration::from_millis(350));
    }

    log::log(format!(
        "paths: data dir = {} ({})",
        paths::data_dir().display(),
        if paths::is_appdata_fallback() {
            "APPDATA fallback: program dir not writable"
        } else {
            "program directory"
        }
    ));
    log::log("startup: loading config");
    let cfg = config::load();
    midi::set_midi_log_enabled(
        cfg.log_midi_in.unwrap_or(false),
        cfg.log_midi_out.unwrap_or(false),
    );
    if let Some(prev) = config::sync_app_version() {
        log::log(format!(
            "config: app_version {prev} -> {} (config_version {}); previous config backed up if present",
            config::current_app_version(),
            config::CURRENT_CONFIG_VERSION
        ));
    }
    // Default: only one running kwpiano instance. A second launch activates
    // the existing window instead. The setting can allow multiple instances.
    if !restart_child
        && splash_preview_secs().is_none()
        && !cfg.allow_multiple_instances.unwrap_or(false)
        && !instance::enforce_single_instance()
    {
        return Ok(());
    }
    // Show a small native pre-window with spinner immediately; eframe's real
    // window takes ~150-230 ms to initialize and paint, this hand-off window
    // appears in ~20-40 ms using the same title/theme, centred near the saved
    // main-window position.
    let saved_win = match (cfg.window_x, cfg.window_y, cfg.window_w, cfg.window_h) {
        (Some(x), Some(y), Some(w), Some(h)) if w > 0 && h > 0 => Some((x, y, w, h)),
        _ => None,
    };
    if std::env::var_os("KWPIANO_NO_SPLASH").is_some() {
        log::log("startup: splash pre-window disabled by KWPIANO_NO_SPLASH");
    } else if !cfg.show_splash.unwrap_or(true) {
        log::log("startup: splash pre-window disabled in settings (show_splash=false)");
    } else {
        splash::show(splash::Options {
            title: "kwpiano".to_string(),
            dark: cfg.theme.as_deref() != Some("light"),
            saved: saved_win,
            maximized: cfg.window_maximized.unwrap_or(false),
            started,
        });
    }
    if let Some(secs) = splash_preview_secs() {
        log::log(format!(
            "splash preview: showing standalone pre-window for {secs:.1} s (no eframe/audio/VST/MIDI startup)"
        ));
        std::thread::sleep(std::time::Duration::from_secs_f64(secs));
        splash::close();
        std::thread::sleep(std::time::Duration::from_millis(350));
        return Ok(());
    }
    let cfg_path = config::config_path()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "<unavailable>".to_string());
    log::log(format!(
        "config: {cfg_path} · app_version={} · theme={} · language={} · sound={} · audio_host={} · wasapi={} · gpu={} · quality={} · view={} · layout={} · keymap={}",
        config::current_app_version(),
        cfg.theme.as_deref().unwrap_or("dark(default)"),
        cfg.language.as_deref().unwrap_or("system"),
        cfg.sound_source.as_deref().unwrap_or("synth"),
        cfg.audio_host.as_deref().unwrap_or("auto"),
        cfg.wasapi_mode.as_deref().unwrap_or("shared"),
        cfg.render_gpu.as_deref().unwrap_or("auto"),
        cfg.graphics_quality.as_deref().unwrap_or("high(default)"),
        cfg.piano_view.as_deref().unwrap_or("flat"),
        cfg.keyboard_layout.as_deref().unwrap_or("full104"),
        cfg.keymap.as_deref().unwrap_or("default"),
    ));

    let env_renderer = std::env::var_os("KWPIANO_RENDERER");
    let env_discrete = std::env::var_os("KWPIANO_GL_DISCRETE");
    let render_cfg = cfg.render_gpu.as_deref().unwrap_or("auto");
    let selected_adapter = render_cfg
        .strip_prefix("adapter:")
        .map(str::to_string)
        .filter(|s| !s.is_empty());
    let use_wgpu = env_renderer.as_deref().is_some_and(|v| v == "wgpu")
        || render_cfg == "wgpu"
        || selected_adapter.is_some();
    let gpu_discrete = !use_wgpu
        && (env_discrete.as_deref().is_some_and(|v| v != "0") || render_cfg == "discrete");
    log::log(format!(
        "startup: renderer plan = {} · env KWPIANO_RENDERER={} KWPIANO_GL_DISCRETE={}",
        if use_wgpu {
            format!("wgpu ({})", wgpu_backend_name())
        } else if gpu_discrete {
            "glow (discrete GPU requested)".to_string()
        } else {
            "glow (auto GPU)".to_string()
        },
        env_renderer
            .as_deref()
            .and_then(|v| v.to_str())
            .unwrap_or("<unset>"),
        env_discrete
            .as_deref()
            .and_then(|v| v.to_str())
            .unwrap_or("<unset>"),
    ));
    if gpu_discrete {
        os::gpu::request_discrete_gpu();
        log::log("startup: exported NvOptimusEnablement / AmdPowerXpressRequestHighPerformance");
    }

    // ASIO driver enumeration is slow (~400 ms) and independent of the
    // window/UI, so start it right now and let it overlap eframe startup.
    let asio_probe =
        if audio::want_direct_asio(cfg.audio_host.as_deref(), cfg.audio_device.as_deref()) {
            log::log(format!(
                "startup: saved ASIO device {} -> skip ASIO probe, direct start will be attempted",
                cfg.audio_device.as_deref().unwrap_or("")
            ));
            None
        } else {
            log::log("startup: ASIO host probe spawned in background");
            Some(audio::spawn_asio_probe())
        };

    // The config already tells us whether a VST source will be needed, so we
    // can start loading it before the window even exists. The provisional rate
    // is 48 kHz; if the audio device runs at another rate the normal sample-rate
    // check reloads it in the background once the stream starts.
    let early_vst = if cfg.sound_source.as_deref() == Some("vst") {
        match cfg.vst_plugin.as_deref().filter(|p| !p.trim().is_empty()) {
            Some(p) => {
                log::log(format!(
                    "startup: config sound=vst -> VST preload spawned in background: {p}"
                ));
                let fav_blob = cfg
                    .vst_active_favorite
                    .as_deref()
                    .and_then(|id| vst::read_favorite_state_blob(id).ok().flatten());
                Some(vst::spawn_preload(
                    std::path::PathBuf::from(p),
                    48_000,
                    fav_blob.is_none(),
                    fav_blob,
                    cfg.vst_async_load.unwrap_or(true),
                ))
            }
            None => {
                log::log("startup: config sound=vst but vst_plugin is empty (no preload)");
                None
            }
        }
    } else {
        log::log(format!(
            "startup: config sound={} (no VST preload needed)",
            cfg.sound_source.as_deref().unwrap_or("synth")
        ));
        None
    };

    // Create the synth/audio core before the window exists so the VST preload,
    // ASIO prebuild and WASAPI prebuild can all run in parallel from t ≈ 0.
    let preset = cfg
        .preset
        .as_deref()
        .and_then(synth::Preset::from_key)
        .unwrap_or(synth::Preset::Grand);
    let volume = cfg.volume.unwrap_or(0.82).clamp(0.0, 1.0);
    let reverb = cfg.reverb.unwrap_or(1.0).clamp(0.0, 2.0);
    let shared = synth::SynthShared::new();
    synth::set_live_shared(&shared);
    shared.set_master(volume);
    shared.set_reverb_scale(reverb);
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
            audio::API_WASAPI_EX
        } else {
            audio::API_WASAPI
        }),
        other => other,
    };
    log::log("startup: spawning background audio prebuild workers");
    let audio_engine = audio::AudioEngine::new_deferred(
        shared.clone(),
        asio_probe,
        preset,
        engine_host.map(str::to_string),
        cfg.audio_device.clone(),
    );

    // MIDI input also starts right now; its repaint context is attached once
    // eframe hands the egui context to `kwp::new`.
    let mut midi_engine = midi::MidiEngine::new_deferred(shared.clone());
    midi_engine.rescan_async(None);
    log::log("startup: MIDI background scan + connect spawned");

    log::log("startup: preparing window options / icon");
    let icon = egui::IconData {
        rgba: ICON_RGBA.to_vec(),
        width: ICON_SIZE,
        height: ICON_SIZE,
    };

    let mut wgpu_options = eframe::egui_wgpu::WgpuConfiguration::default();
    if use_wgpu {
        match build_fast_wgpu_existing(selected_adapter.as_deref()) {
            Ok(existing) => {
                wgpu_options.wgpu_setup = eframe::egui_wgpu::WgpuSetup::Existing(existing);
            }
            Err(e) => {
                log::log(format!(
                    "startup: fast wgpu setup failed ({e}); falling back to adapter enumeration"
                ));
                if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut wgpu_options.wgpu_setup
                {
                    setup.instance_descriptor.backends = WGPU_BACKENDS;
                    if let Some(target) = selected_adapter.clone() {
                        setup.native_adapter_selector =
                            Some(std::sync::Arc::new(move |adapters, _surface| {
                                adapters
                                    .iter()
                                    .find(|a| a.get_info().name.eq_ignore_ascii_case(&target))
                                    .cloned()
                                    .ok_or_else(|| {
                                        format!("selected render GPU not found: {target}")
                                    })
                            }));
                    }
                }
            }
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240.0, 780.0])
            .with_min_inner_size([900.0, 140.0])
            .with_title(window_title())
            .with_icon(Arc::new(icon)),
        centered: true,
        renderer: if use_wgpu {
            eframe::Renderer::Wgpu
        } else {
            eframe::Renderer::Glow
        },
        // Keep vsync ON: disabling it caused visible tearing/flicker in the
        // secondary Settings window (and Intel GL triangle artifacts). The
        // earlier Intel 100%-core busy-spin came from asking for immediate
        // repaints every frame; the app now paces animated frames with
        // request_repaint_after(16/22/33 ms), so vsync waits stay short and CPU
        // usage stays low without tearing.
        glow_options: eframe::egui_glow::GlowConfiguration {
            vsync: true,
            ..Default::default()
        },
        wgpu_options,
        ..Default::default()
    };

    log::log("startup: entering eframe event loop (creating native window / renderer)");
    let run_result = eframe::run_native(
        "kwpiano",
        options,
        Box::new(move |cc| {
            log::log("startup: eframe init callback -> constructing kwp");
            Ok(Box::new(ui::kwp::new(
                cc,
                started,
                early_vst,
                shared,
                audio_engine,
                midi_engine,
            )))
        }),
    );
    ui::wait_exit_cleanup();
    let exit_code = match &run_result {
        Ok(()) => 0,
        Err(e) => {
            log::log(format!("shutdown: eframe returned error: {e}"));
            1
        }
    };
    // Exit immediately once the window state and VST state have been flushed.
    // Dropping the audio engine / VST handles here can block indefinitely in
    // third-party driver or plug-in teardown, leaving a hidden zombie process
    // that blocks the single-instance guard on the next launch.
    log::log(format!("shutdown: forcing process exit (code {exit_code})"));
    exit_now(exit_code);
}

/// Exit without running atexit / C++ static destructors.
///
/// On Linux `std::process::exit` runs the static destructors, which triggers
/// sfizz's LeakDetector assert (the plug-in instance is still alive — we
/// deliberately don't tear it down, teardown can hang) → SIGTRAP coredump.
/// `_exit(2)` skips those handlers. Used by the main shutdown path and by the
/// MCP `app_restart` / `app_quit` tools.
pub fn exit_now(code: i32) -> ! {
    os::system::exit_now(code)
}

#[cfg(test)]
mod version_tests {
    use super::*;

    #[test]
    fn version_label_shape() {
        let label = version_label();
        assert!(label.starts_with("v"), "{label}");
        assert!(
            window_title().starts_with("kwpiano v"),
            "{}",
            window_title()
        );
        if is_debug_build() {
            assert!(
                label.contains("fast") || label.contains("debug"),
                "debug/fast label should carry its tag: {label}"
            );
        } else {
            assert_eq!(label, format!("v{}", env!("CARGO_PKG_VERSION")));
        }
    }
}
