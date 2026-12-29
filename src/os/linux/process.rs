//! Linux process helpers.

use std::process::Command;

/// Linux child processes do not create console windows; nothing to do.
pub fn hide_console(_cmd: &mut Command) {}

/// Linux installs ffmpeg through the package manager: PATH lookup only.
pub fn ffmpeg_system_paths() -> Vec<std::path::PathBuf> {
    Vec::new()
}

/// Executable name tried next to the app / on PATH.
pub fn ffmpeg_exe_names() -> &'static [&'static str] {
    &["ffmpeg"]
}

/// Terminate a process by PID.
pub fn kill(pid: u32) {
    if pid == 0 {
        return;
    }
    let _ = Command::new("kill")
        .args(["-9", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}
