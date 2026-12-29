//! Offline export: render the loaded song to WAV/MP3/MP4 or write a Standard
//! MIDI File. Audio rendering uses a private offline instance of the selected
//! built-in engine; MP3 is encoded with the embedded LAME encoder and MP4
//! with embedded OpenH264 + FDK-AAC (ffmpeg is optional for GPU encoding).
#![allow(unsafe_op_in_unsafe_fn)]

mod audio;
mod ffmpeg;
mod midi;
mod mp4;
mod native_common;
mod native_mp3;
mod native_mp4;

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender};

use crate::synth::{BuiltinEngine, PreludeParams, PreludePatch, Preset, Temperament};

use audio::render_audio_to_wav;
use ffmpeg::{find_ffmpeg, mux_audio_video};
use midi::write_midi_export;
use mp4::encode_mp4_offline;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExportFormat {
    #[default]
    Mp3,
    Wav,
    Mp4,
    Midi,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 4] = [
        ExportFormat::Midi,
        ExportFormat::Mp3,
        ExportFormat::Wav,
        ExportFormat::Mp4,
    ];
    pub fn key(self) -> &'static str {
        match self {
            ExportFormat::Mp3 => "mp3",
            ExportFormat::Wav => "wav",
            ExportFormat::Mp4 => "mp4",
            ExportFormat::Midi => "mid",
        }
    }
}

/// Selectable MP4 frame rates as (numerator, denominator, label).
pub const FPS_OPTIONS: [(u32, u32, &str); 9] = [
    (12, 1, "12"),
    (15, 1, "15"),
    (24000, 1001, "23.976"),
    (24, 1, "24"),
    (25, 1, "25"),
    (30, 1, "30"),
    (48, 1, "48"),
    (50, 1, "50"),
    (60, 1, "60"),
];

/// GPU used to render the offscreen MP4 frames. Independent from the main
/// window renderer: selecting a specific GPU creates a dedicated wgpu device
/// for export without restarting the app.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum ExportRenderGpu {
    #[default]
    MainWindow,
    Dx12Auto,
    Adapter(String),
}

pub struct ExportRenderDevice {
    pub device: eframe::wgpu::Device,
    pub queue: eframe::wgpu::Queue,
}

/// Encoder implementation for MP4 export. The embedded OpenH264 + FDK-AAC
/// encoder is always available; ffmpeg is offered as an optional alternative.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExportEncoder {
    #[default]
    Builtin,
    FFmpeg,
}

/// Hardware acceleration preference for MP4 export. This is independent of
/// the encoder implementation: the embedded OpenH264 encoder is always the
/// CPU fallback when hardware encoding is unavailable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExportGpu {
    #[default]
    Auto,
    Off,
    NvidiaNvenc,
    IntelQsv,
    AmdAmf,
}

impl ExportGpu {
    pub const ALL: [ExportGpu; 5] = [
        ExportGpu::Auto,
        ExportGpu::Off,
        ExportGpu::NvidiaNvenc,
        ExportGpu::IntelQsv,
        ExportGpu::AmdAmf,
    ];
}

/// Which sound source was active when the export started.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExportSourceKind {
    #[default]
    Synth,
    Vst,
    Gs,
}

#[derive(Clone)]
pub struct ExportVstConfig {
    pub path: PathBuf,
    pub state: Option<Vec<u8>>,
}

/// Snapshot of the UI's built-in engine configuration at export time.
#[derive(Clone)]
pub struct ExportEngineConfig {
    pub builtin_engine: BuiltinEngine,
    pub preset: Preset,
    pub prelude_params: PreludeParams,
    pub prelude_patch: PreludePatch,
    pub nocturne_model: crate::engine::nocturne::params::PianoModel,
    pub a4: f32,
    pub temperament: Temperament,
    pub master: f32,
    pub reverb: f32,
}

#[derive(Clone)]
pub struct ExportSettings {
    pub source: PathBuf,
    pub title: String,
    pub format: ExportFormat,
    pub output: PathBuf,
    pub sample_rate: u32,
    /// WAV bit depth: 16, 24 or 32 (32 = IEEE float).
    pub wav_bits: u8,
    pub mp3_kbps: u32,
    pub mp4_width: u32,
    pub mp4_height: u32,
    pub mp4_fps_num: u32,
    pub mp4_fps_den: u32,
    pub mp4_video_mbps: u32,
    pub mp4_audio_kbps: u32,
    /// MP4: include the offline-rendered audio track (off = video only).
    pub mp4_export_audio: bool,
    /// Playback speed multiplier for audio/video export (1.0 = normal).
    pub playback_speed: f32,
    pub encoder: ExportEncoder,
    pub export_render_gpu: ExportRenderGpu,
    pub gpu: ExportGpu,
    pub midi_ppqn: u16,
    pub source_kind: ExportSourceKind,
    pub vst: Option<ExportVstConfig>,
    pub engine: ExportEngineConfig,
    /// Cooperative cancel flag set by the UI.
    pub cancel: Arc<AtomicBool>,
    /// PID of the currently running ffmpeg child (for immediate cancellation).
    pub ffmpeg_pid: Arc<AtomicU32>,
    /// Per-frame voice counts shared with the offscreen video UI.
    pub voice_timeline: Arc<std::sync::Mutex<VoiceTimeline>>,
    /// Live keyboard snapshot at export start (current key signature, play
    /// velocities, octaves, hand mapping and keymap) used to render FPM key
    /// events the same way live playback does.
    pub live_keys: Option<crate::keys::LiveKeySnapshot>,
    /// Use English progress/status text.
    pub english: bool,
}

pub(super) const CANCELLED: &str = "__kwpiano_export_cancelled__";

pub fn cancelled_error() -> String {
    CANCELLED.to_string()
}

pub(super) fn is_cancelled(s: &ExportSettings) -> bool {
    s.cancel.load(Ordering::Relaxed)
}

/// Resolve one FPM key event for offline export using the live keyboard
/// snapshot captured at export start (current key signature, velocities,
/// octaves and keymap). `None` means the key is unmapped in the live keymap
/// and should stay silent. Falls back to the compiled FPM values when no live
/// snapshot is present.
pub(super) fn resolve_export_fpm_key(
    snap: Option<&crate::keys::LiveKeySnapshot>,
    vk: u16,
    down: bool,
    note: u8,
    vel: u8,
    channel: i8,
) -> Option<(crate::synth::SynthMsg, i8)> {
    if let Some(snap) = snap {
        let (n, v, ch) = crate::song::live_fpm_note(snap, vk)?;
        let msg = if down {
            crate::synth::SynthMsg::NoteOn { note: n, vel: v }
        } else {
            crate::synth::SynthMsg::NoteOff { note: n }
        };
        Some((msg, ch))
    } else {
        let msg = if down {
            crate::synth::SynthMsg::NoteOn {
                note,
                vel: vel.max(1),
            }
        } else {
            crate::synth::SynthMsg::NoteOff { note }
        };
        Some((msg, channel))
    }
}

pub fn kill_pid(pid: u32) {
    if pid == 0 {
        return;
    }
    let mut cmd = Command::new("taskkill");
    cmd.args(["/F", "/PID", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let _ = cmd.spawn();
}

/// One RGBA frame rendered offscreen from the app's main UI.
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Per-frame voice counts recorded by the offline audio synth so the video UI
/// shows the same voice count/capacity as live playback.
pub struct VoiceTimeline {
    pub fps: u32,
    pub voices: Vec<u32>,
    pub voice_cap: u32,
}

fn fmt_speed_factor(speed: f64) -> String {
    if speed >= 10.0 {
        format!("{speed:.0}×")
    } else if speed >= 1.0 {
        format!("{speed:.1}×")
    } else {
        format!("{speed:.2}×")
    }
}

pub(super) fn loc(en: bool, zh: &str, en_s: &str) -> String {
    if en { en_s.to_string() } else { zh.to_string() }
}

pub enum ExportMsg {
    Progress(f32, String),
    /// Audio is ready; ask the UI to start offline virtual-clock frame rendering.
    StartVideo {
        fps_num: u32,
        fps_den: u32,
        render_frames: u64,
        width: u32,
        height: u32,
        voice_timeline: Arc<std::sync::Mutex<VoiceTimeline>>,
        render_device: Option<ExportRenderDevice>,
        playback_speed: f32,
        live_keys: Option<crate::keys::LiveKeySnapshot>,
    },
    Cancelled,
    Done(Result<PathBuf, String>),
}

/// True when an external ffmpeg executable is available (for GPU MP4 encoders).
pub fn ffmpeg_available() -> bool {
    find_ffmpeg().is_some()
}

pub fn start_export(
    settings: ExportSettings,
    video_rx: Option<Receiver<VideoFrame>>,
    tx: Sender<ExportMsg>,
) {
    std::thread::Builder::new()
        .name("kwpiano-export".to_string())
        .spawn(move || {
            let result = run_export(&settings, video_rx.as_ref(), &tx);
            if let Err(e) = &result {
                if e == CANCELLED || settings.cancel.load(Ordering::Relaxed) {
                    crate::log::log("export: cancelled");
                    let _ = tx.send(ExportMsg::Cancelled);
                    return;
                }
                crate::log::log(format!("export: failed: {e}"));
            } else if let Ok(p) = &result {
                crate::log::log(format!(
                    "export: wrote {} ({})",
                    p.display(),
                    settings.format.key()
                ));
            }
            let _ = tx.send(ExportMsg::Done(result));
        })
        .ok();
}

pub(super) fn progress(tx: &Sender<ExportMsg>, frac: f32, status: &str) {
    let _ = tx.send(ExportMsg::Progress(
        frac.clamp(0.0, 1.0),
        status.to_string(),
    ));
}

pub(super) fn export_render_device(s: &ExportSettings) -> Option<ExportRenderDevice> {
    let target = match &s.export_render_gpu {
        ExportRenderGpu::MainWindow => return None,
        ExportRenderGpu::Dx12Auto => None,
        ExportRenderGpu::Adapter(name) => Some(name.as_str()),
    };
    match crate::build_fast_wgpu_existing(target) {
        Ok(existing) => Some(ExportRenderDevice {
            device: existing.device,
            queue: existing.queue,
        }),
        Err(e) => {
            crate::log::log(format!(
                "export: dedicated render GPU init failed ({e}); falling back to main renderer"
            ));
            None
        }
    }
}

fn render_audio_for(
    s: &ExportSettings,
    wav_path: &std::path::Path,
    tx: &Sender<ExportMsg>,
) -> Result<f64, String> {
    if s.source_kind == ExportSourceKind::Vst && s.vst.is_some() {
        audio::render_vst_audio_to_wav(s, wav_path, tx)
    } else {
        render_audio_to_wav(s, wav_path, tx)
    }
}

fn run_export(
    s: &ExportSettings,
    video_rx: Option<&Receiver<VideoFrame>>,
    tx: &Sender<ExportMsg>,
) -> Result<PathBuf, String> {
    if is_cancelled(s) {
        return Err(cancelled_error());
    }
    if !s.source.is_file() {
        return Err(format!("song file not found: {}", s.source.display()));
    }
    // Always encode into a sibling temp file first; replace the destination only
    // after success so cancel/failure never destroys an existing output file.
    let final_output = s.output.clone();
    let file_name = final_output
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| format!("output.{}", s.format.key()));
    let temp_output = final_output.with_file_name(format!(
        ".kwpiano-tmp-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
        file_name
    ));
    if let Some(parent) = temp_output.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut work = s.clone();
    work.output = temp_output.clone();
    let s = &work;

    // MP3 always uses the embedded LAME encoder. For MP4, ffmpeg is optional
    // and only used to try hardware encoders (Auto / vendor-specific); the
    // embedded OpenH264 + FDK-AAC path is the CPU fallback.
    let ffmpeg = if s.format == ExportFormat::Mp4 && s.encoder == ExportEncoder::FFmpeg {
        find_ffmpeg()
    } else {
        None
    };

    let (wav_path, temp_wav) = if s.format == ExportFormat::Wav {
        (s.output.clone(), false)
    } else {
        let tmp = std::env::temp_dir().join(format!(
            "kwpiano-export-{}-{}.wav",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        (tmp, true)
    };
    if let Some(parent) = wav_path.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }

    let result = (|| -> Result<(), String> {
        if s.format == ExportFormat::Midi {
            progress(tx, 0.05, &loc(s.english, "正在写入 MIDI…", "Writing MIDI…"));
            write_midi_export(s)?;
            return Ok(());
        }
        let mut mix_spec = s.clone();
        if s.format != ExportFormat::Wav {
            // MP3/MP4 temp WAV is always 16-bit PCM for the embedded encoders.
            mix_spec.wav_bits = 16;
        }
        let wav16 = if s.mp4_export_audio {
            let mut w = s.clone();
            w.wav_bits = 16;
            w
        } else {
            mix_spec.clone()
        };
        if s.format == ExportFormat::Mp4 {
            let compiled = crate::song::compile_song(&s.source)?;
            let speed = s.playback_speed.clamp(0.25, 4.0) as f64;
            let content_ms = compiled.duration_ms.max(0.0) / speed;
            if content_ms <= 0.0 {
                return Err(format!("{}: no playable events", s.source.display()));
            }
            let use_native = s.encoder != ExportEncoder::FFmpeg || ffmpeg.is_none();
            if !s.mp4_export_audio {
                progress(
                    tx,
                    0.05,
                    &loc(
                        s.english,
                        "正在准备离线渲染画面…",
                        "Preparing offline frame rendering…",
                    ),
                );
                if use_native {
                    return native_mp4::encode_mp4_native(
                        s, &s.output, content_ms, content_ms, video_rx, None, 0.05, 0.93, tx,
                    );
                }
                return encode_mp4_offline(
                    s,
                    ffmpeg.as_deref().unwrap(),
                    &s.output,
                    None,
                    content_ms,
                    content_ms,
                    video_rx,
                    0.05,
                    0.93,
                    tx,
                );
            }
            // Audio + video: render audio and offscreen video frames in parallel.
            let audio_duration_ms = content_ms + 2500.0;
            progress(
                tx,
                0.02,
                &loc(
                    s.english,
                    "正在并行渲染音频与画面…",
                    "Rendering audio and video in parallel…",
                ),
            );
            let audio_wav = wav_path.clone();
            let cancel_audio = s.cancel.clone();
            let (ptx, prx) = std::sync::mpsc::channel::<ExportMsg>();
            std::mem::forget(prx); // audio thread progress sends are discarded
            let audio_spec = wav16;
            let audio_handle = std::thread::Builder::new()
                .name("kwpiano-export-audio".to_string())
                .spawn(move || {
                    let r = render_audio_for(&audio_spec, &audio_wav, &ptx);
                    if r.is_err() {
                        cancel_audio.store(true, Ordering::SeqCst);
                    }
                    r
                })
                .map_err(|e| format!("spawn audio render: {e}"))?;
            if use_native {
                return native_mp4::encode_mp4_native(
                    s,
                    &s.output,
                    audio_duration_ms,
                    content_ms,
                    video_rx,
                    Some(native_mp4::AudioJob {
                        handle: audio_handle,
                        wav_path: wav_path.clone(),
                    }),
                    0.03,
                    0.87,
                    tx,
                );
            }
            let temp_video = std::env::temp_dir().join(format!(
                "kwpiano-export-video-{}-{}.mp4",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0)
            ));
            let video_res = encode_mp4_offline(
                s,
                ffmpeg.as_deref().unwrap(),
                &temp_video,
                None,
                audio_duration_ms,
                content_ms,
                video_rx,
                0.03,
                0.87,
                tx,
            );
            if video_res.is_err() {
                s.cancel.store(true, Ordering::SeqCst);
            }
            let audio_res = audio_handle
                .join()
                .unwrap_or_else(|_| Err("audio render thread panicked".to_string()));
            if video_res.is_err() || audio_res.is_err() {
                let _ = std::fs::remove_file(&temp_video);
            }
            video_res?;
            audio_res?;
            // Second pass: mux copied video with the rendered audio.
            progress(
                tx,
                0.92,
                &loc(s.english, "正在合成音视频…", "Muxing audio and video…"),
            );
            let mux = mux_audio_video(s, ffmpeg.as_deref().unwrap(), &temp_video, &wav_path, tx);
            let _ = std::fs::remove_file(&temp_video);
            mux?;
            return Ok(());
        }
        render_audio_for(&mix_spec, &wav_path, tx)?;
        match s.format {
            ExportFormat::Wav => Ok(()),
            ExportFormat::Mp3 => native_mp3::encode_mp3_wav(s, &wav_path, tx),
            ExportFormat::Mp4 | ExportFormat::Midi => unreachable!(),
        }
    })();
    if temp_wav {
        let _ = std::fs::remove_file(&wav_path);
    }
    if let Err(e) = result {
        let _ = std::fs::remove_file(&temp_output);
        return Err(e);
    }
    // Replace destination only after the entire export succeeded.
    let moved = match std::fs::rename(&temp_output, &final_output) {
        Ok(()) => Ok(()),
        Err(first_err) => {
            if final_output.exists() {
                match std::fs::remove_file(&final_output) {
                    Ok(()) => std::fs::rename(&temp_output, &final_output),
                    Err(_) => Err(first_err),
                }
            } else {
                Err(first_err)
            }
        }
    };
    if let Err(e) = moved {
        let _ = std::fs::remove_file(&temp_output);
        return Err(format!("无法写入输出文件 {}: {e}", final_output.display()));
    }
    progress(tx, 1.0, &loc(s.english, "导出完成", "Export complete"));
    Ok(final_output)
}
