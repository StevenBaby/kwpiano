//! Windows process-level helpers: exit without running atexit handlers,
//! exit-now and the discrete-GPU request marker.

/// Exit the process immediately (no atexit / static destructor handlers).
pub fn exit_now(code: i32) -> ! {
    std::process::exit(code);
}
