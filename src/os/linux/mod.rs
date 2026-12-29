//! Linux backend: ALSA / PulseAudio / PipeWire via cpal, evdev + egui keyboard,
//! desktop-neutral no-ops for the Windows-only features (tray icon, splash
//! pre-window, single-instance mutex, beep filter).
//!
//! Every module mirrors the public surface of [`crate::os::windows`], so the
//! shared application code calls `crate::os::*` without knowing the platform.

pub mod about;
pub mod audio;
pub mod fonts;
pub mod gpu;
pub mod instance;
pub mod keys;
pub mod lang;
pub mod log;
pub mod paths;
pub mod process;
pub mod shell;
pub mod splash;
pub mod system;
pub mod ui;
pub mod vst;
pub mod wgpu;
pub mod window;
