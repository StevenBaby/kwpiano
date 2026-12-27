use super::*;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::Ordering;

pub(super) fn ffmpeg_cmd(ffmpeg: &Path) -> Command {
    let mut cmd = Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

// ---------------------------------------------------------------------------

pub(super) fn find_ffmpeg() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("KWPIANO_FFMPEG") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for name in ["ffmpeg.exe", "ffmpeg"] {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    for cand in [
        r"D:\Program Files\ffmpeg\bin\ffmpeg.exe",
        r"C:\Program Files\ffmpeg\bin\ffmpeg.exe",
        r"C:\ffmpeg\bin\ffmpeg.exe",
    ] {
        let p = PathBuf::from(cand);
        if p.is_file() {
            return Some(p);
        }
    }
    if ffmpeg_cmd(Path::new("ffmpeg"))
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
    {
        return Some(PathBuf::from("ffmpeg"));
    }
    None
}

pub(super) fn video_encoders(pref: ExportGpu) -> Vec<&'static str> {
    match pref {
        ExportGpu::Off => vec!["libx264"],
        ExportGpu::NvidiaNvenc => vec!["h264_nvenc", "libx264"],
        ExportGpu::IntelQsv => vec!["h264_qsv", "libx264"],
        ExportGpu::AmdAmf => vec!["h264_amf", "libx264"],
        // Auto: prefer a hardware H.264 encoder, fall back to libx264.
        ExportGpu::Auto => vec!["h264_nvenc", "h264_qsv", "h264_amf", "libx264"],
    }
}

pub(super) fn encoder_works(ffmpeg: &Path, enc: &str) -> bool {
    ffmpeg_cmd(ffmpeg)
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=640x360:r=10:d=0.2",
            "-frames:v",
            "1",
            "-c:v",
            enc,
            "-f",
            "null",
            "-",
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

pub(super) fn mux_audio_video(
    s: &ExportSettings,
    ffmpeg: &Path,
    video: &Path,
    wav: &Path,
    tx: &Sender<ExportMsg>,
) -> Result<(), String> {
    let err_log = std::env::temp_dir().join(format!(
        "kwpiano-mux-{}-{}.log",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let err_file = File::create(&err_log).map_err(|e| format!("create ffmpeg log: {e}"))?;
    let audio_bitrate = format!("{}k", s.mp4_audio_kbps);
    let title_meta = format!("title={}", s.title);
    let mut cmd = ffmpeg_cmd(ffmpeg);
    cmd.args([
        "-y",
        "-hide_banner",
        "-loglevel",
        "error",
        "-i",
        video.to_str().unwrap_or(""),
        "-i",
        wav.to_str().unwrap_or(""),
        "-map",
        "0:v:0",
        "-map",
        "1:a:0",
        "-c:v",
        "copy",
        "-c:a",
        "aac",
        "-b:a",
        &audio_bitrate,
        "-shortest",
        "-metadata",
        &title_meta,
        s.output.to_str().unwrap_or(""),
    ]);
    let mut child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::from(err_file))
        .spawn()
        .map_err(|e| format!("run ffmpeg mux: {e}"))?;
    s.ffmpeg_pid.store(child.id(), Ordering::Relaxed);
    let status = loop {
        if is_cancelled(s) {
            let _ = child.kill();
            let _ = child.wait();
            s.ffmpeg_pid.store(0, Ordering::Relaxed);
            let _ = std::fs::remove_file(&err_log);
            return Err(cancelled_error());
        }
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(15)),
            Err(e) => {
                s.ffmpeg_pid.store(0, Ordering::Relaxed);
                let _ = std::fs::remove_file(&err_log);
                return Err(format!("wait ffmpeg mux: {e}"));
            }
        }
    };
    s.ffmpeg_pid.store(0, Ordering::Relaxed);
    if !status.success() {
        let log = std::fs::read_to_string(&err_log).unwrap_or_default();
        let _ = std::fs::remove_file(&err_log);
        return Err(format!("合成音视频失败: {}", log.trim()));
    }
    let _ = std::fs::remove_file(&err_log);
    let _ = tx;
    Ok(())
}
