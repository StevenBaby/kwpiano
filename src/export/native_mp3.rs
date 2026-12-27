use super::native_common::read_wav_i16_stereo;
use super::*;
use mp3lame_encoder::{Bitrate, Builder, DualPcm, FlushNoGap, Quality};
use std::fs::File;
use std::io::Write;
use std::path::Path;

fn bitrate_for(kbps: u32) -> Bitrate {
    match kbps {
        8 => Bitrate::Kbps8,
        16 => Bitrate::Kbps16,
        24 => Bitrate::Kbps24,
        32 => Bitrate::Kbps32,
        40 => Bitrate::Kbps40,
        48 => Bitrate::Kbps48,
        64 => Bitrate::Kbps64,
        80 => Bitrate::Kbps80,
        96 => Bitrate::Kbps96,
        112 => Bitrate::Kbps112,
        128 => Bitrate::Kbps128,
        160 => Bitrate::Kbps160,
        192 => Bitrate::Kbps192,
        224 => Bitrate::Kbps224,
        256 => Bitrate::Kbps256,
        _ => Bitrate::Kbps320,
    }
}

/// Encodes the rendered 16-bit stereo WAV to MP3 with the bundled LAME encoder.
pub(super) fn encode_mp3_wav(
    s: &ExportSettings,
    wav_path: &Path,
    tx: &Sender<ExportMsg>,
) -> Result<(), String> {
    let (sr, samples) = read_wav_i16_stereo(wav_path)?;
    let total_frames = samples.len() / 2;
    if total_frames == 0 {
        return Err("没有可编码的音频数据".to_string());
    }
    let builder = Builder::new()
        .ok_or_else(|| "LAME 初始化失败".to_string())?
        .with_num_channels(2)
        .map_err(|e| format!("LAME 通道设置失败: {e}"))?
        .with_sample_rate(sr)
        .map_err(|e| format!("LAME 采样率设置失败: {e}"))?
        .with_brate(bitrate_for(s.mp3_kbps))
        .map_err(|e| format!("LAME 码率设置失败: {e}"))?
        .with_quality(Quality::NearBest)
        .map_err(|e| format!("LAME 质量设置失败: {e}"))?;
    let mut enc = builder
        .build()
        .map_err(|e| format!("LAME 初始化失败: {e}"))?;
    let mut file =
        File::create(&s.output).map_err(|e| format!("create {}: {e}", s.output.display()))?;
    let chunk_frames = 4096usize;
    let mut left = vec![0i16; chunk_frames];
    let mut right = vec![0i16; chunk_frames];
    let mut out = Vec::with_capacity(mp3lame_encoder::max_required_buffer_size(chunk_frames));
    let mut pos = 0usize;
    let mut last_report = 0usize;
    let start = std::time::Instant::now();
    while pos < total_frames {
        if is_cancelled(s) {
            let _ = std::fs::remove_file(&s.output);
            return Err(cancelled_error());
        }
        let n = (total_frames - pos).min(chunk_frames);
        for i in 0..n {
            left[i] = samples[(pos + i) * 2];
            right[i] = samples[(pos + i) * 2 + 1];
        }
        let input = DualPcm {
            left: &left[..n],
            right: &right[..n],
        };
        out.clear();
        let encoded = enc
            .encode(input, out.spare_capacity_mut())
            .map_err(|e| format!("MP3 编码失败: {e}"))?;
        unsafe { out.set_len(encoded) };
        file.write_all(&out)
            .map_err(|e| format!("write mp3: {e}"))?;
        pos += n;
        if pos.saturating_sub(last_report) >= sr as usize / 2 || pos == total_frames {
            last_report = pos;
            let frac = pos as f32 / total_frames as f32;
            let elapsed = start.elapsed().as_secs_f64().max(0.001);
            let speed = (pos as f64 / sr as f64) / elapsed;
            let sp = fmt_speed_factor(speed);
            let msg = if s.english {
                format!("Encoding MP3… {:.0}% ({sp})", frac * 100.0)
            } else {
                format!("正在编码 MP3… {:.0}% ({sp})", frac * 100.0)
            };
            progress(tx, 0.88 + frac * 0.10, &msg);
        }
    }
    out.clear();
    let flushed = enc
        .flush::<FlushNoGap>(out.spare_capacity_mut())
        .map_err(|e| format!("MP3 收尾失败: {e}"))?;
    unsafe { out.set_len(flushed) };
    file.write_all(&out)
        .map_err(|e| format!("write mp3: {e}"))?;
    file.flush().map_err(|e| format!("flush mp3: {e}"))?;
    if is_cancelled(s) {
        let _ = std::fs::remove_file(&s.output);
        return Err(cancelled_error());
    }
    Ok(())
}
