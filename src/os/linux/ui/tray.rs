//! Linux system tray: not implemented, so every entry point is a no-op.

pub fn install(_hwnd: isize, _ctx: eframe::egui::Context, _visible: bool) {}
pub fn set_visible(_visible: bool) {}
pub fn set_language(_zh: bool) {}
pub fn shutdown() {}
pub fn take_show_request() -> bool {
    false
}
pub fn take_exit_request() -> bool {
    false
}
pub fn handle_message(_hwnd: *mut std::ffi::c_void, _msg: u32, _wp: usize, _lp: isize) -> bool {
    false
}
pub fn remember_window(_hwnd: isize) {}
pub fn restore_window_placement(_hwnd: isize) {}
