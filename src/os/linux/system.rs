//! Linux process-level helpers.

/// Exit the process without running atexit / C++ static destructors.
///
/// `std::process::exit` runs the static destructors, which triggers sfizz's
/// LeakDetector assert (the plug-in instance is still alive — we deliberately
/// don't tear it down, teardown can hang) → SIGTRAP coredump. `_exit(2)`
/// skips those handlers.
pub fn exit_now(code: i32) -> ! {
    unsafe { libc::_exit(code) }
}
