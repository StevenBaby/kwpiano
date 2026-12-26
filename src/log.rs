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
            "===== kwpiano v{} start (pid {}) @ {} =====",
            env!("CARGO_PKG_VERSION"),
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
        eprintln!("kwpiano: {ms:8.1} ms  {msg}");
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
#[cfg(windows)]
fn local_stamp() -> String {
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    unsafe extern "system" {
        fn GetLocalTime(st: *mut SystemTime);
    }
    let mut st = SystemTime {
        year: 0,
        month: 0,
        day_of_week: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        milliseconds: 0,
    };
    unsafe {
        GetLocalTime(&mut st);
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        st.year, st.month, st.day, st.hour, st.minute, st.second, st.milliseconds
    )
}

#[cfg(not(windows))]
fn local_stamp() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| format!("unix {}.{:03}", d.as_secs(), d.subsec_millis()))
        .unwrap_or_else(|_| "unknown".to_string())
}

/// True when stderr points at a real console or a redirected file/pipe.
#[cfg(windows)]
fn stderr_usable() -> bool {
    unsafe extern "system" {
        fn GetStdHandle(std_handle: u32) -> *mut core::ffi::c_void;
    }
    const STD_ERROR_HANDLE: u32 = 0xFFFF_FFF4; // (DWORD)-12
    let h = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
    !h.is_null() && h as isize != -1
}

#[cfg(not(windows))]
fn stderr_usable() -> bool {
    true
}
