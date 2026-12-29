//! Windows shell helpers: reveal a folder in Explorer.

use std::path::Path;

/// Open `dir` in the system file manager.
pub fn open_dir(dir: &Path) {
    let _ = std::process::Command::new("explorer").arg(dir).spawn();
}
