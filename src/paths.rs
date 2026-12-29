//! Data locations for kwpiano.
//!
//! Portable by default: config, keymaps, VST state, user plug-in folders and
//! logs live next to the executable (`<exe dir>/config.json`,
//! `<exe dir>/keymap`, `<exe dir>/engine`, `<exe dir>/vst_state`, `<exe dir>/vst3`, `<exe dir>/vst2`,
//! `<exe dir>/log`, `<exe dir>/song`). If the program directory is not writable (e.g. installed
//! under `Program Files`), everything falls back to `%APPDATA%\kwpiano` (or
//! `%LOCALAPPDATA%\kwpiano` when APPDATA is missing).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

struct Root {
    dir: PathBuf,
    appdata_fallback: bool,
}

static ROOT: OnceLock<Root> = OnceLock::new();

pub fn program_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("."))
}

fn appdata_root() -> Option<PathBuf> {
    crate::os::paths::app_data_dir().map(|base| base.join("kwpiano"))
}

fn probe_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".kwpiano_write_test_{}", std::process::id()));
    let ok = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(mut f) => {
            use std::io::Write as _;
            let _ = f.write_all(b"ok");
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    };
    if !ok {
        return false;
    }
    // An existing config file could be read-only even when the directory is
    // writable; that would make every settings save fail, so treat it as
    // non-writable and use the APPDATA fallback instead.
    let cfg = dir.join("config.json");
    if cfg.exists() && std::fs::OpenOptions::new().write(true).open(&cfg).is_err() {
        return false;
    }
    true
}

fn pick_root() -> Root {
    let prog = program_dir();
    let force_appdata = std::env::var_os("KWPIANO_FORCE_APPDATA").is_some();
    if !force_appdata && probe_writable(&prog) {
        return Root {
            dir: prog,
            appdata_fallback: false,
        };
    }
    let dir = appdata_root().unwrap_or(prog);
    Root {
        dir,
        appdata_fallback: true,
    }
}

fn root() -> &'static Root {
    ROOT.get_or_init(pick_root)
}

pub fn data_dir() -> PathBuf {
    root().dir.clone()
}

pub fn is_appdata_fallback() -> bool {
    root().appdata_fallback
}

pub fn config_file() -> PathBuf {
    data_dir().join("config.json")
}

pub fn keymap_dir() -> PathBuf {
    data_dir().join("keymap")
}

/// User-save Nocturne engine models (`<data dir>\engine`).
pub fn engine_dir() -> PathBuf {
    data_dir().join("engine")
}

pub fn vst_state_dir() -> PathBuf {
    data_dir().join("vst_state")
}

pub fn vst3_dir() -> PathBuf {
    data_dir().join("vst3")
}

pub fn vst2_dir() -> PathBuf {
    data_dir().join("vst2")
}

pub fn log_dir() -> PathBuf {
    data_dir().join("log")
}

/// Default song folder next to the executable (`<program dir>/song`).
pub fn song_dir() -> PathBuf {
    program_dir().join("song")
}

/// Per-user cache directory for `app` (`%LOCALAPPDATA%\<app>` on Windows,
/// `$XDG_CACHE_HOME/<app>` or `$HOME/.cache/<app>` elsewhere).
pub fn user_cache_dir(app: &str) -> Option<PathBuf> {
    crate::os::paths::cache_dir().map(|d| d.join(app))
}

/// Cached plug-in kind/vendor metadata (invalidated when path metadata changes).
pub fn vst_meta_cache_file() -> PathBuf {
    data_dir().join("vst_meta_cache.json")
}
