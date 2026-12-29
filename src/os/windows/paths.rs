//! Windows environment-derived directories.

use std::path::PathBuf;

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Roaming app data root (`%APPDATA%`), falling back to `%LOCALAPPDATA%`.
pub fn app_data_dir() -> Option<PathBuf> {
    env_dir("APPDATA").or_else(|| env_dir("LOCALAPPDATA"))
}

/// Per-user cache root: `%LOCALAPPDATA%`, with `$XDG_CACHE_HOME` / `$HOME/.cache`
/// honoured first when present.
pub fn cache_dir() -> Option<PathBuf> {
    env_dir("XDG_CACHE_HOME")
        .or_else(|| env_dir("HOME").map(|h| h.join(".cache")))
        .or_else(|| env_dir("LOCALAPPDATA"))
}
