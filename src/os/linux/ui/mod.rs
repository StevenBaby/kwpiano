//! Linux UI backends: no system-tray icon and no Win32 beep filter.

pub mod tray;
pub mod win_beep;
pub mod window;
pub use window::dialog_scale;
