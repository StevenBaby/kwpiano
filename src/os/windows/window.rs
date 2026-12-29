//! OS window-handle extraction for winit windows (used by tray / beep filter).

use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Native window handle (`HWND` as isize) of a winit window.
pub fn native_window_handle(win: &winit::window::Window) -> Option<isize> {
    let handle = win.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get() as isize),
        _ => None,
    }
}
