//! OS-specific backends (Windows / Linux / …).
//!
//! Everything that talks to OS APIs directly lives below `os::<os>`:
//! Windows-only code is in [`windows`], Linux code is in [`linux`]. This
//! module re-exports one backend under the `os` names, so shared code does
//! not need to know which platform it is built for.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;
