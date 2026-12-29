use super::native_common::read_wav_i16_stereo;
use super::*;
use ::mp4::{
    AacConfig, AudioObjectType as Mp4AudioObjectType, AvcConfig, ChannelConfig, MediaConfig,
    Mp4Config, Mp4Sample, Mp4Writer, SampleFreqIndex, TrackConfig, TrackType,
};
use fdk_aac::enc::{
    AudioObjectType, BitRate, ChannelMode, Encoder as AacEncoder, EncoderParams, Transport,
};
use openh264::encoder::{
    BitRate as OhBitRate, Complexity, Encoder as H264Encoder, EncoderConfig, FrameRate,
    IntraFramePeriod, RateControlMode, UsageType,
};
use openh264::formats::{RgbaSliceU8, YUVBuffer};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::thread::JoinHandle;

pub(super) struct AudioJob {
    pub handle: JoinHandle<Result<f64, String>>,
    pub wav_path: PathBuf,
}

fn strip_start_code(nal: &[u8]) -> &[u8] {
    if nal.starts_with(&[0, 0, 0, 1]) {
        &nal[4..]
    } else if nal.starts_with(&[0, 0, 1]) {
        &nal[3..]
    } else {
        nal
    }
}

fn sample_freq_index(sr: u32) -> Result<SampleFreqIndex, String> {
    Ok(match sr {
        96_000 => SampleFreqIndex::Freq96000,
        88_200 => SampleFreqIndex::Freq88200,
        64_000 => SampleFreqIndex::Freq64000,
        48_000 => SampleFreqIndex::Freq48000,
        44_100 => SampleFreqIndex::Freq44100,
        32_000 => SampleFreqIndex::Freq32000,
        24_000 => SampleFreqIndex::Freq24000,
        22_050 => SampleFreqIndex::Freq22050,
        16_000 => SampleFreqIndex::Freq16000,
        12_000 => SampleFreqIndex::Freq12000,
        11_025 => SampleFreqIndex::Freq11025,
        8_000 => SampleFreqIndex::Freq8000,
        7_350 => SampleFreqIndex::Freq7350,
        _ => return Err(format!("不支持的 AAC 采样率: {sr}")),
    })
}

/// Encodes the 16-bit stereo WAV into AAC-LC packets and appends an audio track.
fn add_aac_track(
    writer: &mut Mp4Writer<BufWriter<File>>,
    s: &ExportSettings,
    wav_path: &std::path::Path,
    prog_base: f32,
    prog_span: f32,
    tx: &Sender<ExportMsg>,
) -> Result<(), String> {
    let (sr, samples) = read_wav_i16_stereo(wav_path)?;
    let total_frames = samples.len() / 2;
    if total_frames == 0 {
        return Err("没有可编码的音频数据".to_string());
    }
    let kbps = s.mp4_audio_kbps.max(32);
    let aac = AacEncoder::new(EncoderParams {
        bit_rate: BitRate::Cbr(kbps * 1000),
        sample_rate: sr,
        transport: Transport::Raw,
        channels: ChannelMode::Stereo,
        audio_object_type: AudioObjectType::Mpeg4LowComplexity,
    })
    .map_err(|e| format!("AAC 初始化失败: {e}"))?;
    let info = aac.info().map_err(|e| format!("AAC 初始化失败: {e}"))?;
    let frame_len = info.frameLength as usize;
    if frame_len == 0 || frame_len > 8192 {
        return Err(format!("AAC 帧长异常: {frame_len}"));
    }
    let freq_index = sample_freq_index(sr)?;
    writer
        .add_track(&TrackConfig {
            track_type: TrackType::Audio,
            timescale: sr,
            language: "und".to_string(),
            media_conf: MediaConfig::AacConfig(AacConfig {
                bitrate: kbps * 1000,
                profile: Mp4AudioObjectType::AacLowComplexity,
                freq_index,
                chan_conf: ChannelConfig::Stereo,
            }),
        })
        .map_err(|e| format!("写入音频轨失败: {e}"))?;
    // FDK AAC emits priming silence for the codec delay (nDelay samples). Drop
    // those leading packets so the audible audio starts aligned with frame 0.
    let skip_frames = (info.nDelay as usize).div_ceil(frame_len);
    let mut outbuf = vec![0u8; (info.maxOutBufBytes as usize).max(4096)];
    let mut block = vec![0i16; frame_len * 2];
    let mut pos = 0usize;
    let mut packet_idx = 0usize;
    let mut last_report = 0usize;
    let start = std::time::Instant::now();
    while pos < total_frames {
        if is_cancelled(s) {
            return Err(cancelled_error());
        }
        let n = (total_frames - pos).min(frame_len);
        block[..n * 2].copy_from_slice(&samples[pos * 2..(pos + n) * 2]);
        if n < frame_len {
            block[n * 2..].fill(0);
        }
        let ei = aac
            .encode(&block, &mut outbuf)
            .map_err(|e| format!("AAC 编码失败: {e}"))?;
        pos += n;
        if ei.output_size > 0 {
            if packet_idx >= skip_frames {
                let sample = Mp4Sample {
                    start_time: 0,
                    duration: frame_len as u32,
                    rendering_offset: 0,
                    is_sync: true,
                    bytes: outbuf[..ei.output_size].to_vec().into(),
                };
                writer
                    .write_sample(2, &sample)
                    .map_err(|e| format!("写入音频采样失败: {e}"))?;
            }
            packet_idx += 1;
        }
        if pos.saturating_sub(last_report) >= frame_len * 128 || pos == total_frames {
            last_report = pos;
            let frac = pos as f32 / total_frames as f32;
            let elapsed = start.elapsed().as_secs_f64().max(0.001);
            let speed = (pos as f64 / sr as f64) / elapsed;
            let sp = fmt_speed_factor(speed);
            let msg = if s.english {
                format!("Encoding audio… {:.0}% ({sp})", frac * 100.0)
            } else {
                format!("正在编码音频… {:.0}% ({sp})", frac * 100.0)
            };
            progress(tx, prog_base + frac * prog_span, &msg);
        }
    }
    Ok(())
}

pub(super) fn encode_mp4_native(
    s: &ExportSettings,
    output: &std::path::Path,
    duration_ms: f64,
    content_ms: f64,
    video_rx: Option<&Receiver<VideoFrame>>,
    mut audio_job: Option<AudioJob>,
    prog_base: f32,
    prog_span: f32,
    tx: &Sender<ExportMsg>,
) -> Result<(), String> {
    let res = (|| -> Result<(), String> {
        let rx = video_rx.ok_or_else(|| "missing video frame receiver".to_string())?;
        let fps_num = s.mp4_fps_num.max(1);
        let fps_den = s.mp4_fps_den.max(1);
        let fps = fps_num as f64 / fps_den as f64;
        let total_frames = ((duration_ms / 1000.0) * fps).ceil().max(1.0) as u64;
        let render_frames =
            (((content_ms / 1000.0) * fps).ceil() as u64).clamp(1, total_frames.max(1));
        let bitrate_bps = s.mp4_video_mbps.max(1).saturating_mul(1_000_000);
        let intra_period = (fps * 2.0).round().max(1.0) as u32;
        let mut encoder = H264Encoder::with_api_config(
            openh264::OpenH264API::from_source(),
            EncoderConfig::new()
                .bitrate(OhBitRate::from_bps(bitrate_bps))
                .max_frame_rate(FrameRate::from_hz(fps as f32))
                .rate_control_mode(RateControlMode::Bitrate)
                .usage_type(UsageType::CameraVideoRealTime)
                .complexity(Complexity::Low)
                .skip_frames(false)
                .intra_frame_period(IntraFramePeriod::from_num_frames(intra_period)),
        )
        .map_err(|e| format!("OpenH264 初始化失败: {e}"))?;

        let mut writer: Option<Mp4Writer<BufWriter<File>>> = None;
        let mut sps: Option<Vec<u8>> = None;
        let mut pps: Option<Vec<u8>> = None;
        let mut last_rgba: Vec<u8> = Vec::new();
        let video_timescale = fps_num.saturating_mul(1000).max(1000);
        let video_duration = fps_den.saturating_mul(1000).max(1);
        let _ = tx.send(ExportMsg::StartVideo {
            fps_num,
            fps_den,
            render_frames,
            width: s.mp4_width,
            height: s.mp4_height,
            voice_timeline: s.voice_timeline.clone(),
            render_device: super::export_render_device(s),
            playback_speed: s.playback_speed,
            live_keys: s.live_keys.clone(),
        });
        let start = std::time::Instant::now();
        let mut width = 0u32;
        let mut height = 0u32;
        for i in 0..total_frames {
            if is_cancelled(s) {
                return Err(cancelled_error());
            }
            if i < render_frames {
                let frame = rx.recv().map_err(|_| {
                    if is_cancelled(s) {
                        cancelled_error()
                    } else {
                        "离线画面渲染已中止 (帧流提前结束)".to_string()
                    }
                })?;
                if i == 0 {
                    width = frame.width;
                    height = frame.height;
                } else if frame.width != width || frame.height != height {
                    return Err("画面尺寸在导出期间发生变化，视频导出已中止".to_string());
                }
                last_rgba = frame.rgba;
            } else if last_rgba.is_empty() {
                return Err("未收到首帧画面".to_string());
            }
            let yuv = YUVBuffer::from_rgba8_source(RgbaSliceU8::new(
                &last_rgba,
                (width as usize, height as usize),
            ));
            let bs = encoder
                .encode(&yuv)
                .map_err(|e| format!("H.264 编码失败: {e}"))?;
            let mut avcc = Vec::new();
            let mut is_sync = false;
            for li in 0..bs.num_layers() {
                let Some(layer) = bs.layer(li) else { continue };
                for ni in 0..layer.nal_count() {
                    let Some(nal) = layer.nal_unit(ni) else {
                        continue;
                    };
                    let nal = strip_start_code(nal);
                    if nal.is_empty() {
                        continue;
                    }
                    match nal[0] & 0x1f {
                        7 => {
                            if sps.is_none() {
                                sps = Some(nal.to_vec());
                            }
                        }
                        8 => {
                            if pps.is_none() {
                                pps = Some(nal.to_vec());
                            }
                        }
                        5 => {
                            is_sync = true;
                            avcc.extend_from_slice(&(nal.len() as u32).to_be_bytes());
                            avcc.extend_from_slice(nal);
                        }
                        _ => {
                            avcc.extend_from_slice(&(nal.len() as u32).to_be_bytes());
                            avcc.extend_from_slice(nal);
                        }
                    }
                }
            }
            if avcc.is_empty() {
                return Err("H.264 编码输出为空".to_string());
            }
            if writer.is_none() {
                let sps = sps
                    .as_ref()
                    .ok_or_else(|| "H.264 缺少 SPS".to_string())?
                    .clone();
                let pps = pps
                    .as_ref()
                    .ok_or_else(|| "H.264 缺少 PPS".to_string())?
                    .clone();
                let file = File::create(output)
                    .map_err(|e| format!("create {}: {e}", output.display()))?;
                let cfg = Mp4Config {
                    major_brand: "isom".parse().unwrap(),
                    minor_version: 512,
                    compatible_brands: vec![
                        "isom".parse().unwrap(),
                        "iso2".parse().unwrap(),
                        "avc1".parse().unwrap(),
                        "mp41".parse().unwrap(),
                    ],
                    timescale: 1000,
                };
                let mut w = Mp4Writer::write_start(BufWriter::new(file), &cfg)
                    .map_err(|e| format!("MP4 初始化失败: {e}"))?;
                w.add_track(&TrackConfig {
                    track_type: TrackType::Video,
                    timescale: video_timescale,
                    language: "und".to_string(),
                    media_conf: MediaConfig::AvcConfig(AvcConfig {
                        width: width as u16,
                        height: height as u16,
                        seq_param_set: sps,
                        pic_param_set: pps,
                    }),
                })
                .map_err(|e| format!("写入视频轨失败: {e}"))?;
                writer = Some(w);
            }
            let sample = Mp4Sample {
                start_time: 0,
                duration: video_duration,
                rendering_offset: 0,
                is_sync,
                bytes: avcc.into(),
            };
            writer
                .as_mut()
                .unwrap()
                .write_sample(1, &sample)
                .map_err(|e| format!("写入视频采样失败: {e}"))?;
            let written = i + 1;
            if written % (fps.round().max(1.0) as u64) == 0 || written == total_frames {
                let frac = written as f32 / total_frames as f32;
                let elapsed = start.elapsed().as_secs_f64().max(0.001);
                let fps_now = written as f64 / elapsed;
                let realtime = (written as f64 / fps) / elapsed;
                let factor = fmt_speed_factor(realtime);
                let msg = if s.english {
                    format!(
                        "Rendering frames offline… {:.0}% ({fps_now:.1} fps, {factor})",
                        frac * 100.0
                    )
                } else {
                    format!(
                        "正在离线渲染画面… {:.0}% ({fps_now:.1} fps, {factor})",
                        frac * 100.0
                    )
                };
                progress(tx, prog_base + frac * prog_span, &msg);
            }
        }
        let mut writer = writer.ok_or_else(|| "未能创建 MP4 输出".to_string())?;
        if let Some(job) = audio_job.take() {
            let audio_res = job
                .handle
                .join()
                .unwrap_or_else(|_| Err("audio render thread panicked".to_string()));
            audio_res?;
            let aac_res = add_aac_track(
                &mut writer,
                s,
                &job.wav_path,
                prog_base + prog_span,
                0.08,
                tx,
            );
            let _ = std::fs::remove_file(&job.wav_path);
            aac_res?;
        }
        writer
            .write_end()
            .map_err(|e| format!("MP4 收尾失败: {e}"))?;
        let mut inner = writer.into_writer();
        inner.flush().map_err(|e| format!("flush mp4: {e}"))?;
        if is_cancelled(s) {
            return Err(cancelled_error());
        }
        Ok(())
    })();
    if res.is_err() {
        s.cancel.store(true, Ordering::SeqCst);
        if let Some(job) = audio_job.take() {
            let _ = job.handle.join();
            let _ = std::fs::remove_file(&job.wav_path);
        }
        let _ = std::fs::remove_file(output);
    }
    res
}
