//! In-app log buffer + persistent log file: startup timings, device info, errors.
//!
//! Lines are kept in memory for the right-click → Terminal window, mirrored to
//! stderr when a console or redirected handle is attached, and appended to
//! `<data dir>/log/kwpiano.log` (program directory, or `%APPDATA%\kwpiano`
//! fallback when the program directory is not writable).

use std::io::Write as _;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);
static START: OnceLock<Instant> = OnceLock::new();
const MAX_LINES: usize = 400;
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

pub fn init(start: Instant) {
    let _ = START.set(start);
    open_log_file();
}

fn open_log_file() {
    let dir = crate::paths::log_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("kwpiano.log");
    if std::fs::metadata(&path)
        .map(|m| m.len() > MAX_FILE_BYTES)
        .unwrap_or(false)
    {
        let old = dir.join("kwpiano.prev.log");
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(&path, &old);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(
            f,
            "===== kwpiano {} start (pid {}) @ {} =====",
            crate::version_full(),
            std::process::id(),
            local_stamp()
        );
        if let Ok(mut g) = LOG_FILE.lock() {
            *g = Some(f);
        }
    }
}

/// Append one timestamped line to the in-app log (and echo it to stderr/file).
pub fn log(msg: impl AsRef<str>) {
    let msg = msg.as_ref();
    let ms = START
        .get()
        .map(|s| s.elapsed().as_secs_f64() * 1000.0)
        .unwrap_or(0.0);
    if let Ok(mut g) = LINES.lock() {
        g.push(format!("{ms:8.1} ms  {msg}"));
        if g.len() > MAX_LINES {
            let extra = g.len() - MAX_LINES;
            g.drain(..extra);
        }
    }
    if stderr_usable() {
        let line = format!("kwpiano: {ms:8.1} ms  {msg}");
        // Plugin stdio capture owns fd 1/2 on Unix; echo through the OS layer
        // so the line still reaches the real terminal stderr (not the pipe).
        crate::os::log::write_stderr(&line);
    }
    if let Ok(mut g) = LOG_FILE.lock()
        && let Some(f) = g.as_mut()
    {
        let _ = writeln!(f, "[{}] kwpiano: {ms:8.1} ms  {msg}", local_stamp());
    }
}

/// Milliseconds since process start (for secondary log buffers).
pub fn elapsed_ms() -> f64 {
    START
        .get()
        .map(|s| s.elapsed().as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

pub fn snapshot() -> Vec<String> {
    LINES.lock().map(|g| g.clone()).unwrap_or_default()
}

/// Clear the in-memory log buffer (terminal right-click → Clear).
pub fn clear() {
    if let Ok(mut g) = LINES.lock() {
        g.clear();
    }
}

/// Local wall-clock timestamp `YYYY-MM-DD HH:MM:SS.mmm` for the log file.
fn local_stamp() -> String {
    crate::os::log::local_stamp()
}

/// True when stderr points at a real console or a redirected file/pipe.
fn stderr_usable() -> bool {
    crate::os::log::stderr_usable()
}

/// Third-party plug-in stdout/stderr capture (Unix): fd 1/2 are replaced with
/// a pipe and every line read from it lands in this buffer, shown in
/// Terminal → Plugin tab. Plug-in C/C++ prints (e.g. `[sfizz] ...`) never pass
/// through `log::log`, so they would otherwise only appear on the terminal.
static PLUGIN_LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
const MAX_PLUGIN_LINES: usize = 800;

pub fn plugin_snapshot() -> Vec<String> {
    PLUGIN_LINES.lock().map(|g| g.clone()).unwrap_or_default()
}

pub fn clear_plugin() {
    if let Ok(mut g) = PLUGIN_LINES.lock() {
        g.clear();
    }
}

fn plugin_push(line: &str) {
    if let Ok(mut g) = PLUGIN_LINES.lock() {
        g.push(line.to_string());
        if g.len() > MAX_PLUGIN_LINES {
            let extra = g.len() - MAX_PLUGIN_LINES;
            g.drain(..extra);
        }
    }
}

/// Redirect this process's stdout/stderr into a pipe and copy every line into
/// the plug-in log buffer (also echoed to the original stderr so the terminal
/// keeps showing it). Call once, as early as possible, before plug-ins load.
pub fn capture_plugin_stdio() {
    crate::os::log::capture_plugin_stdio(plugin_push);
}
