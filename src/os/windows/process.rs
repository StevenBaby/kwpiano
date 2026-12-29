//! Windows process helpers: hide child consoles, terminate a PID.

use std::process::Command;

/// Ask the OS not to create a console window for `cmd` (CREATE_NO_WINDOW).
pub fn hide_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

/// Well-known ffmpeg install locations on Windows.
pub fn ffmpeg_system_paths() -> Vec<std::path::PathBuf> {
    [
        r"D:\Program Files\ffmpeg\bin\ffmpeg.exe",
        r"C:\Program Files\ffmpeg\bin\ffmpeg.exe",
        r"C:\ffmpeg\bin\ffmpeg.exe",
    ]
    .iter()
    .map(std::path::PathBuf::from)
    .collect()
}

/// Executable names tried next to the app (Windows ships `.exe`).
pub fn ffmpeg_exe_names() -> &'static [&'static str] {
    &["ffmpeg.exe", "ffmpeg"]
}

/// Terminate a process by PID.
pub fn kill(pid: u32) {
    if pid == 0 {
        return;
    }
    let mut cmd = Command::new("taskkill");
    cmd.args(["/F", "/PID", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    hide_console(&mut cmd);
    let _ = cmd.spawn();
}
