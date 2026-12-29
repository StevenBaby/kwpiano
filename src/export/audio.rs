use super::*;
use crate::engine::nocturne::NocturneHost;
use crate::synth::{BuiltinEngine, CHUNK_FRAMES, Synth, SynthMsg, SynthShared};
use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;

// ---------------------------------------------------------------------------

/// Build the sorted export audio timeline. FPM key events are resolved through
/// the live keyboard snapshot captured when export started (so key signature,
/// velocity, octave and keymap edits are reflected in the exported audio);
/// later FPM setting-group switches update that snapshot as during playback.
fn export_audio_events(
    compiled: &crate::song::CompiledSong,
    s: &ExportSettings,
    speed: f64,
) -> Vec<(f64, SynthMsg, i8)> {
    let mut snap = s.live_keys.clone();
    let is_midi = compiled.format == crate::song::SongFormat::Midi;
    let mut events = Vec::new();
    for e in &compiled.events {
        let t = e.time_ms / speed;
        match &e.action {
            crate::song::PlayAction::Midi { msg, channel } => {
                if is_midi {
                    let delta = crate::song::midi_output_transpose(snap.as_ref());
                    if let Some(m) = crate::song::transpose_midi_export_msg(*msg, delta) {
                        events.push((t, m, *channel));
                    }
                } else {
                    events.push((t, *msg, *channel));
                }
            }
            crate::song::PlayAction::FpmKey {
                vk,
                down,
                note,
                vel,
                channel,
            } => {
                if let Some((msg, ch)) =
                    super::resolve_export_fpm_key(snap.as_ref(), *vk, *down, *note, *vel, *channel)
                {
                    events.push((t, msg, ch));
                }
            }
            crate::song::PlayAction::Config(cfg) => {
                if e.time_ms > 0.0
                    && let Some(snap) = snap.as_mut()
                {
                    crate::song::apply_fpm_group_config_to_snapshot(snap, cfg);
                }
            }
            crate::song::PlayAction::KeyMap(km) => {
                if e.time_ms > 0.0
                    && let Some(snap) = snap.as_mut()
                {
                    crate::song::apply_fpm_group_keymap_to_snapshot(snap, km);
                }
            }
            crate::song::PlayAction::Key { .. } => {}
        }
    }
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    events
}

pub(super) fn render_audio_to_wav(
    s: &ExportSettings,
    wav_path: &Path,
    tx: &Sender<ExportMsg>,
) -> Result<f64, String> {
    let compiled = crate::song::compile_song(&s.source)?;
    let speed = s.playback_speed.clamp(0.25, 4.0) as f64;
    let events = export_audio_events(&compiled, s, speed);
    let sr = s.sample_rate.max(8000);
    let duration_ms = (compiled.duration_ms.max(0.0) / speed + 2500.0).max(1000.0);
    let total_frames = ((duration_ms / 1000.0) * sr as f64).ceil() as usize;

    progress(
        tx,
        0.02,
        &loc(s.english, "正在初始化引擎…", "Initializing engine…"),
    );
    let shared = SynthShared::new();
    shared.set_master(s.engine.master.clamp(0.0, 2.0));
    shared.set_reverb_scale(s.engine.reverb.clamp(0.0, 2.0));
    shared.set_tuning(s.engine.a4, s.engine.temperament);
    shared.set_prelude_params(&s.engine.prelude_params);
    shared.set_prelude_patch(s.engine.preset, &s.engine.prelude_patch);
    shared.set_builtin_engine(s.engine.builtin_engine);
    let mut synth = Synth::new(sr, shared.clone(), s.engine.preset);
    if s.engine.builtin_engine == BuiltinEngine::Nocturne {
        // Build synchronously so every event lands in the ready engine.
        let host = NocturneHost::new(sr, s.engine.nocturne_model);
        synth.active_builtin = BuiltinEngine::Nocturne;
        synth.nocturne_host = Some(Box::new(host));
    }

    let mut wav = WavStream::create(wav_path, sr, s.wav_bits)?;
    let mut buf = vec![0f32; CHUNK_FRAMES * 2];
    let mut idx = 0usize;
    let mut pos = 0usize;
    let mut last_report = 0usize;
    let render_start = std::time::Instant::now();
    while pos < total_frames {
        if is_cancelled(s) {
            return Err(cancelled_error());
        }
        let n = (total_frames - pos).min(CHUNK_FRAMES);
        let t_ms = pos as f64 / sr as f64 * 1000.0;
        while idx < events.len() && events[idx].0 <= t_ms {
            let msg = events[idx].1;
            if shared.queue.push(msg).is_err() {
                // Queue full: render one block with what is already queued.
                synth.render(&mut buf);
                wav.write(&buf[..n * 2])?;
                pos += n;
                continue;
            }
            idx += 1;
        }
        synth.render(&mut buf[..n * 2]);
        wav.write(&buf[..n * 2])?;
        pos += n;
        {
            let fps = s.mp4_fps_num.max(1) as f64 / s.mp4_fps_den.max(1) as f64;
            let total_tl = ((duration_ms / 1000.0) * fps).ceil().max(1.0) as usize;
            let upto = ((pos as f64 / sr as f64 * fps).floor() as usize).min(total_tl);
            let voices_now = shared.status.voices.load(Ordering::Relaxed);
            let cap_now = shared.status.voice_cap.load(Ordering::Relaxed);
            if let Ok(mut tl) = s.voice_timeline.lock() {
                tl.fps = fps.round().max(1.0) as u32;
                if cap_now > 0 {
                    tl.voice_cap = cap_now;
                }
                while tl.voices.len() < upto {
                    tl.voices.push(voices_now);
                }
            }
        }
        if pos.saturating_sub(last_report) >= sr as usize / 4 {
            last_report = pos;
            let frac = pos as f32 / total_frames.max(1) as f32;
            let audio_secs = pos as f64 / sr as f64;
            let elapsed = render_start.elapsed().as_secs_f64().max(0.001);
            let speed = audio_secs / elapsed;
            let speed_txt = fmt_speed_factor(speed);
            let msg = if s.english {
                format!("Rendering audio… {:.0}% ({speed_txt})", frac * 100.0)
            } else {
                format!("正在渲染音频… {:.0}% ({speed_txt})", frac * 100.0)
            };
            progress(tx, 0.03 + frac * 0.84, &msg);
        }
    }
    wav.finish()?;
    Ok(duration_ms)
}

/// Renders the song through a private offline instance of the selected VST
/// instrument (VST3 / VST2 64-bit / VST2 32-bit bridge) into a WAV file.
pub(super) fn render_vst_audio_to_wav(
    s: &ExportSettings,
    wav_path: &Path,
    tx: &Sender<ExportMsg>,
) -> Result<f64, String> {
    let vst = s
        .vst
        .as_ref()
        .ok_or_else(|| "未配置 VST 插件".to_string())?;
    let compiled = crate::song::compile_song(&s.source)?;
    let speed = s.playback_speed.clamp(0.25, 4.0) as f64;
    let events = export_audio_events(&compiled, s, speed);
    let sr = s.sample_rate.max(8000);
    let duration_ms = (compiled.duration_ms.max(0.0) / speed + 2500.0).max(1000.0);
    let total_frames = ((duration_ms / 1000.0) * sr as f64).ceil() as usize;

    progress(
        tx,
        0.02,
        &loc(
            s.english,
            "正在加载 VST 离线实例…",
            "Loading offline VST instance…",
        ),
    );
    let handle =
        crate::vst::load_offline(&vst.path, sr).map_err(|e| format!("加载 VST 失败: {e}"))?;
    if let Some(blob) = &vst.state {
        handle
            .apply_state_blob(blob)
            .map_err(|e| format!("恢复 VST 状态失败: {e}"))?;
    }
    let shared = crate::vst::VstShared::new();
    shared.set_instance(Some(handle));
    shared.set_active(true);
    let mut scratch = crate::vst::VstRenderScratch::default();
    let mut wav = WavStream::create(wav_path, sr, s.wav_bits)?;
    let mut buf = vec![0f32; CHUNK_FRAMES * 2];
    let mut idx = 0usize;
    let mut pos = 0usize;
    let mut last_report = 0usize;
    let render_start = std::time::Instant::now();
    let result = (|| -> Result<(), String> {
        while pos < total_frames {
            if is_cancelled(s) {
                return Err(cancelled_error());
            }
            let n = (total_frames - pos).min(CHUNK_FRAMES);
            let t_ms = pos as f64 / sr as f64 * 1000.0;
            while idx < events.len() && events[idx].0 <= t_ms {
                shared.push_msg(events[idx].1);
                idx += 1;
            }
            if !shared.render(&mut scratch, &mut buf[..n * 2], sr as f32) {
                return Err(shared
                    .take_error()
                    .unwrap_or_else(|| "VST 离线渲染失败".to_string()));
            }
            wav.write(&buf[..n * 2])?;
            pos += n;
            if pos.saturating_sub(last_report) >= sr as usize / 4 {
                last_report = pos;
                let frac = pos as f32 / total_frames.max(1) as f32;
                let audio_secs = pos as f64 / sr as f64;
                let elapsed = render_start.elapsed().as_secs_f64().max(0.001);
                let speed = audio_secs / elapsed;
                let speed_txt = fmt_speed_factor(speed);
                let msg = if s.english {
                    format!("Rendering audio… {:.0}% ({speed_txt})", frac * 100.0)
                } else {
                    format!("正在渲染音频… {:.0}% ({speed_txt})", frac * 100.0)
                };
                progress(tx, 0.03 + frac * 0.84, &msg);
            }
        }
        wav.finish()?;
        Ok(())
    })();
    shared.set_active(false);
    shared.set_instance(None);
    result?;
    Ok(duration_ms)
}

struct WavStream {
    file: File,
    bits: u8,
    data_bytes: u32,
}

impl WavStream {
    fn create(path: &Path, sr: u32, bits: u8) -> Result<Self, String> {
        let file = File::create(path).map_err(|e| format!("create {}: {e}", path.display()))?;
        let mut f = Self {
            file,
            bits,
            data_bytes: 0,
        };
        let tag: u16 = if f.bits == 32 { 3 } else { 1 };
        let block_align = 2 * (f.bits as u16 / 8);
        let byte_rate = sr * block_align as u32;
        let mut h = Vec::with_capacity(44);
        h.extend_from_slice(b"RIFF");
        h.extend_from_slice(&0u32.to_le_bytes());
        h.extend_from_slice(b"WAVEfmt ");
        h.extend_from_slice(&16u32.to_le_bytes());
        h.extend_from_slice(&tag.to_le_bytes());
        h.extend_from_slice(&2u16.to_le_bytes());
        h.extend_from_slice(&sr.to_le_bytes());
        h.extend_from_slice(&byte_rate.to_le_bytes());
        h.extend_from_slice(&block_align.to_le_bytes());
        h.extend_from_slice(&(f.bits as u16).to_le_bytes());
        h.extend_from_slice(b"data");
        h.extend_from_slice(&0u32.to_le_bytes());
        f.file
            .write_all(&h)
            .map_err(|e| format!("write wav header: {e}"))?;
        Ok(f)
    }

    fn write(&mut self, samples: &[f32]) -> Result<(), String> {
        let mut bytes = Vec::with_capacity(samples.len() * (self.bits as usize / 8));
        for &x in samples {
            let x = x.clamp(-1.0, 1.0);
            match self.bits {
                16 => bytes.extend_from_slice(&((x * 32767.0).round() as i16).to_le_bytes()),
                24 => {
                    let v = (x * 8_388_607.0).round() as i32;
                    bytes.extend_from_slice(&v.to_le_bytes()[..3]);
                }
                _ => bytes.extend_from_slice(&x.to_le_bytes()),
            }
        }
        self.file
            .write_all(&bytes)
            .map_err(|e| format!("write wav data: {e}"))?;
        self.data_bytes = self.data_bytes.saturating_add(bytes.len() as u32);
        Ok(())
    }

    fn finish(mut self) -> Result<(), String> {
        self.file.flush().map_err(|e| format!("flush wav: {e}"))?;
        self.file
            .seek(SeekFrom::Start(4))
            .map_err(|e| format!("seek wav riff: {e}"))?;
        let riff = 36u32.saturating_add(self.data_bytes);
        self.file
            .write_all(&riff.to_le_bytes())
            .map_err(|e| format!("patch wav riff: {e}"))?;
        self.file
            .seek(SeekFrom::Start(40))
            .map_err(|e| format!("seek wav data: {e}"))?;
        self.file
            .write_all(&self.data_bytes.to_le_bytes())
            .map_err(|e| format!("patch wav data: {e}"))?;
        self.file.flush().map_err(|e| format!("flush wav: {e}"))?;
        Ok(())
    }
}
