//! Windows plug-in helpers: DLL version-resource vendor, editor window
//! operations, system VST3/VST2 scan folders and the async-load toggle.

use std::path::PathBuf;

pub mod vst2;

pub use super::vst_file::file_vendor;
pub use super::vst_window::{
    apply_editor_size, editor_logical_size, find_vst3_window, pump_thread_messages, raise_window,
    set_vst3_window_icon, window_in_front,
};

/// Windows always loads plug-ins on the loader/editor thread; the Settings
/// toggle is Linux-only.
pub fn async_load_option() -> bool {
    false
}

/// The plug-in editor lives on its own loader thread on Windows (no per-frame
/// UI-thread editor service needed).
pub fn editor_needs_ui_service() -> bool {
    false
}

/// Windows creates/services the plug-in editor on its own loader thread.
pub fn editor_runs_on_ui_thread() -> bool {
    false
}

/// System VST3 scan folders on Windows (`%ProgramFiles%`, `%ProgramFiles(x86)%`,
/// `%LOCALAPPDATA%`).
pub fn vst3_scan_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        let pf = PathBuf::from(pf);
        dirs.push(pf.join("Common Files").join("VST3"));
        dirs.push(pf.join("Common Files").join("Steinberg").join("VST3"));
        dirs.push(pf.join("Steinberg").join("VSTPlugins"));
        dirs.push(pf.join("VstPlugins"));
        dirs.push(pf.join("VSTPlugins"));
    }
    if let Some(pf86) = std::env::var_os("ProgramFiles(x86)") {
        let pf86 = PathBuf::from(pf86);
        dirs.push(pf86.join("Common Files").join("VST3"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(
            PathBuf::from(local)
                .join("Programs")
                .join("Common")
                .join("VST3"),
        );
    }
    dirs
}

/// System VST2 scan folders on Windows (under `%ProgramFiles%` / `%ProgramFiles(x86)%`).
pub fn vst2_scan_bases() -> Vec<(PathBuf, Vec<&'static str>)> {
    let mut out = Vec::new();
    let mut add = |base: Option<std::ffi::OsString>, rel: &[&'static str]| {
        if let Some(base) = base {
            out.push((PathBuf::from(base), rel.to_vec()));
        }
    };
    let pf = std::env::var_os("ProgramFiles");
    add(pf.clone(), &["Steinberg", "VSTPlugins"]);
    add(pf.clone(), &["Common Files", "Steinberg", "VSTPlugins"]);
    add(pf.clone(), &["Common Files", "VST2"]);
    add(pf.clone(), &["VstPlugins"]);
    add(pf.clone(), &["VSTPlugins"]);
    let pf86 = std::env::var_os("ProgramFiles(x86)");
    add(pf86.clone(), &["Steinberg", "VSTPlugins"]);
    add(pf86.clone(), &["Common Files", "Steinberg", "VSTPlugins"]);
    add(pf86.clone(), &["Common Files", "VST2"]);
    add(pf86.clone(), &["VstPlugins"]);
    add(pf86.clone(), &["VSTPlugins"]);
    out
}
