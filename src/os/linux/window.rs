//! Native window-handle extraction: Linux has no Win32 `HWND`, so tray and
//! beep-filter installation are no-ops.

pub fn native_window_handle(_win: &winit::window::Window) -> Option<isize> {
    None
}
