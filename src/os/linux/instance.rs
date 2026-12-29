//! Single-instance guard: Linux has no Win32 mutex / window-activation helper,
//! so multiple instances are always allowed.

pub fn enforce_single_instance() -> bool {
    true
}
