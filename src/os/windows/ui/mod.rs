//! Windows UI backends: system tray icon + main-window beep filter.

pub mod tray;
pub mod win_beep;
pub mod window;
pub use window::dialog_scale;
