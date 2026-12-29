//! Linux plug-in helpers: no Win32 version-resource or HWND operations; the
//! VST3 spec's Linux scan folders and the UI-thread editor model live here.

use std::path::PathBuf;

pub mod vst2;

/// Linux has no Win32 version-resource reader.
pub fn file_vendor(_path: &std::path::Path) -> String {
    String::new()
}

pub fn editor_logical_size(_hwnd: isize) -> Option<(f32, f32)> {
    None
}

pub fn apply_editor_size(_hwnd: isize, _lw: f32, _lh: f32) {}

pub fn pump_thread_messages() {}

pub fn find_vst3_window(_title: &str) -> Option<isize> {
    None
}

pub fn raise_window(_hwnd: isize) {}

pub fn window_in_front(_hwnd: isize) -> bool {
    true
}

pub fn set_vst3_window_icon(_plugin_name: &str) {}

/// Linux offers the worker-thread vs main-thread plug-in load toggle.
pub fn async_load_option() -> bool {
    true
}

/// Linux creates/services the plug-in editor on the UI thread (JUCE requires
/// the main thread for its GUI), so it must be serviced every frame.
pub fn editor_needs_ui_service() -> bool {
    true
}

/// Linux creates/services the plug-in editor on the UI thread.
pub fn editor_runs_on_ui_thread() -> bool {
    true
}

/// Standard Linux VST3 folders (VST3 spec: `~/.vst3`, `/usr/lib/vst3`, …).
pub fn vst3_scan_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join(".vst3"));
    }
    dirs.push(PathBuf::from("/usr/lib/vst3"));
    dirs.push(PathBuf::from("/usr/local/lib/vst3"));
    dirs.push(PathBuf::from("/usr/lib/x86_64-linux-gnu/vst3"));
    dirs
}

/// Linux has no Windows-style VST2 folders under Program Files.
pub fn vst2_scan_bases() -> Vec<(PathBuf, Vec<&'static str>)> {
    Vec::new()
}
