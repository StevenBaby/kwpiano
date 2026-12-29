//! Raw pointer to the live `kwp` app, for `show_viewport_deferred` callbacks.
//!
//! Deferred viewport callbacks must be `Send + Sync + 'static` and cannot
//! borrow `&mut self`; they run on the UI thread (inside eframe's pass for
//! their own window, never concurrently with `App::ui`), so the app can be
//! reached through this pointer — the same trick the offscreen renderer uses.

use std::sync::atomic::{AtomicUsize, Ordering};

/// Raw pointer to the `kwp` app instance (set each frame by `App::ui`).
static APP_PTR: AtomicUsize = AtomicUsize::new(0);

pub fn set_app_ptr(ptr: *mut super::kwp) {
    APP_PTR.store(ptr as usize, Ordering::Relaxed);
}

/// Run `f` with a `&mut` borrow of the live app (deferred viewport callbacks).
///
/// # Safety
/// Must only be called from an egui pass on the UI thread, while `App::ui` is
/// not on the stack (deferred viewport callbacks qualify).
pub fn with_app<R>(f: impl FnOnce(&mut super::kwp) -> R) -> R {
    let p = APP_PTR.load(Ordering::Relaxed) as *mut super::kwp;
    assert!(!p.is_null(), "with_app: app pointer not set");
    unsafe { f(&mut *p) }
}
