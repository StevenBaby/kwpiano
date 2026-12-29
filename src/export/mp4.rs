use super::ffmpeg::{encoder_works, ffmpeg_cmd, video_encoders};
use super::*;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;

pub(super) fn encode_mp4_offline(
    s: &ExportSettings,
    ffmpeg: &Path,
    output_path: &Path,
    wav: Option<&Path>,
    duration_ms: f64,
    content_ms: f64,
    video_rx: Option<&Receiver<VideoFrame>>,
    prog_base: f32,
    prog_span: f32,
    tx: &Sender<ExportMsg>,
) -> Result<(), String> {
    let ow = s.mp4_width.max(320) & !1;
    let oh = s.mp4_height.max(180) & !1;
    let fps_num = s.mp4_fps_num.max(1);
    let fps_den = s.mp4_fps_den.max(1);
    let fps = fps_num as f64 / fps_den as f64;
    progress(
        tx,
        prog_base,
        &loc(s.english, "正在检测视频编码器…", "Detecting video encoder…"),
    );
    let enc = video_encoders(s.gpu)
        .into_iter()
        .find(|e| encoder_works(ffmpeg, e))
        .unwrap_or("libx264");
    crate::log::log(format!("export: MP4 offline using video encoder {enc}"));

    let rx = video_rx.ok_or_else(|| "missing video frame receiver".to_string())?;
    let total_frames = ((duration_ms / 1000.0) * fps).ceil().max(1.0) as u64;
    let render_frames = (((content_ms / 1000.0) * fps).ceil() as u64)
        .max(1)
        .min(total_frames);
    if is_cancelled(s) {
        return Err(cancelled_error());
    }
    let _ = tx.send(ExportMsg::StartVideo {
        fps_num,
        fps_den,
        render_frames,
        width: ow,
        height: oh,
        voice_timeline: s.voice_timeline.clone(),
        render_device: super::export_render_device(s),
        playback_speed: s.playback_speed,
        live_keys: s.live_keys.clone(),
    });
    let render_start = std::time::Instant::now();
    let first = rx.recv().map_err(|_| {
        if is_cancelled(s) {
            cancelled_error()
        } else {
            "离线画面渲染已中止 (未收到首帧)".to_string()
        }
    })?;
    let fw = first.width;
    let fh = first.height;
    if fw == 0 || fh == 0 {
        return Err("invalid video frame size".to_string());
    }
    let mut last_rgba = first.rgba;
    let scale_filter = format!(
        "scale={ow}:{oh}:force_original_aspect_ratio=decrease,pad={ow}:{oh}:(ow-iw)/2:(oh-ih)/2:color=0x0a0c11"
    );
    let err_log = std::env::temp_dir().join(format!(
        "kwpiano-ffmpeg-{}-{}.log",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let err_file = File::create(&err_log).map_err(|e| format!("create ffmpeg log: {e}"))?;
    let input_size = format!("{fw}x{fh}");
    let fps_s = if fps_den == 1 {
        fps_num.to_string()
    } else {
        format!("{fps_num}/{fps_den}")
    };
    let video_bitrate = format!("{}M", s.mp4_video_mbps.max(1));
    let audio_bitrate = format!("{}k", s.mp4_audio_kbps);
    let title_meta = format!("title={}", s.title);
    let mut cmd = ffmpeg_cmd(ffmpeg);
    cmd.args([
        "-y",
        "-hide_banner",
        "-loglevel",
        "error",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgba",
        "-s",
        &input_size,
        "-r",
        &fps_s,
        "-i",
        "pipe:0",
    ]);
    if let Some(w) = wav {
        cmd.args([
            "-i",
            w.to_str().unwrap_or(""),
            "-map",
            "0:v:0",
            "-map",
            "1:a:0",
        ]);
    } else {
        cmd.args(["-map", "0:v:0", "-an"]);
    }
    cmd.args([
        "-vf",
        &scale_filter,
        "-c:v",
        enc,
        "-b:v",
        &video_bitrate,
        "-pix_fmt",
        "yuv420p",
    ]);
    if wav.is_some() {
        cmd.args(["-c:a", "aac", "-b:a", &audio_bitrate, "-shortest"]);
    }
    cmd.args(["-metadata", &title_meta, output_path.to_str().unwrap_or("")]);
    let mut child = cmd
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::from(err_file))
        .spawn()
        .map_err(|e| format!("run ffmpeg: {e}"))?;
    s.ffmpeg_pid.store(child.id(), Ordering::Relaxed);
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "ffmpeg stdin unavailable".to_string())?;
    stdin
        .write_all(&last_rgba)
        .map_err(|e| format!("ffmpeg 写入失败: {e}"))?;
    let mut written = 1u64;
    while written < render_frames {
        if is_cancelled(s) {
            drop(stdin);
            s.ffmpeg_pid.store(0, Ordering::Relaxed);
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&err_log);
            return Err(cancelled_error());
        }
        let frame = rx.recv().map_err(|_| {
            if is_cancelled(s) {
                cancelled_error()
            } else {
                "离线画面渲染已中止 (帧流提前结束)".to_string()
            }
        })?;
        if frame.width != fw || frame.height != fh {
            return Err("画面尺寸在导出期间发生变化，视频导出已中止".to_string());
        }
        last_rgba = frame.rgba;
        if let Err(e) = stdin.write_all(&last_rgba) {
            s.ffmpeg_pid.store(0, Ordering::Relaxed);
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&err_log);
            if is_cancelled(s) {
                return Err(cancelled_error());
            }
            return Err(format!("ffmpeg 写入失败: {e}"));
        }
        written += 1;
        if written % (fps.round().max(1.0) as u64) == 0 || written == render_frames {
            let frac = written as f32 / render_frames as f32;
            let elapsed = render_start.elapsed().as_secs_f64().max(0.001);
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
    // Freeze the final UI frame across the audio release tail.
    while written < total_frames {
        if is_cancelled(s) {
            drop(stdin);
            s.ffmpeg_pid.store(0, Ordering::Relaxed);
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&err_log);
            return Err(cancelled_error());
        }
        if let Err(e) = stdin.write_all(&last_rgba) {
            s.ffmpeg_pid.store(0, Ordering::Relaxed);
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&err_log);
            if is_cancelled(s) {
                return Err(cancelled_error());
            }
            return Err(format!("ffmpeg 写入失败: {e}"));
        }
        written += 1;
    }
    drop(stdin);
    let status = child.wait().map_err(|e| format!("wait ffmpeg: {e}"))?;
    s.ffmpeg_pid.store(0, Ordering::Relaxed);
    if !status.success() {
        let log = std::fs::read_to_string(&err_log).unwrap_or_default();
        let _ = std::fs::remove_file(&err_log);
        let detail = log.trim();
        let detail = if detail.len() > 800 {
            &detail[detail.len() - 800..]
        } else {
            detail
        };
        return Err(format!("MP4 编码失败: {detail}"));
    }
    let _ = std::fs::remove_file(&err_log);
    if is_cancelled(s) {
        return Err(cancelled_error());
    }
    Ok(())
}
