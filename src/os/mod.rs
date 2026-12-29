//! OS-specific backends.
//!
//! Everything that talks to OS APIs directly lives below `os::<os>`:
//! Windows-only code is in [`windows`]. This module re-exports the backend
//! under the `os` names, so shared code does not need to know which platform
//! it is built for.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;
