//! Linux shell helpers: open a folder in the desktop file manager.

use std::path::Path;

pub fn open_dir(dir: &Path) {
    let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
}
