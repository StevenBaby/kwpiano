/// Open the currently loaded ASIO driver's control panel. This is the ASIO
/// SDK's global entry point (`ASIOControlPanel()` in common/asio.cpp), which
/// acts on the driver instance loaded by cpal's ASIO host. Returns the ASIO
/// error code (0 = OK).
#[cfg(windows)]
pub(super) fn asio_control_panel() -> i32 {
    unsafe extern "C" {
        fn ASIOControlPanel() -> i32;
    }
    unsafe { ASIOControlPanel() }
}

#[cfg(not(windows))]
pub(super) fn asio_control_panel() -> i32 {
    -1
}

/// Raise the current thread to the "Pro Audio" MMCSS class (best effort, once
/// per thread). Gives the MIDI callback and the WASAPI-exclusive writer thread
/// real-time-ish scheduling so notes are picked up without extra jitter.
#[cfg(windows)]
pub(super) mod mmcss {
    use std::cell::RefCell;

    #[link(name = "avrt")]
    unsafe extern "system" {
        fn AvSetMmThreadCharacteristicsW(
            task_name: *const u16,
            task_index: *mut u32,
        ) -> *mut core::ffi::c_void;
        fn AvRevertMmThreadCharacteristics(handle: *mut core::ffi::c_void) -> i32;
    }

    struct Guard(*mut core::ffi::c_void);

    impl Drop for Guard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    AvRevertMmThreadCharacteristics(self.0);
                }
            }
        }
    }

    thread_local! {
        static CURRENT: RefCell<Option<Guard>> = const { RefCell::new(None) };
    }

    pub(super) fn ensure() {
        CURRENT.with(|slot| {
            let mut g = slot.borrow_mut();
            if g.is_none() {
                let name: Vec<u16> = "Pro Audio"
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                let mut idx = 0u32;
                let h = unsafe { AvSetMmThreadCharacteristicsW(name.as_ptr(), &mut idx) };
                *g = Some(Guard(h));
            }
        });
    }
}

/// Idempotent per-thread MMCSS "Pro Audio" promotion (no-op off Windows).
#[cfg(windows)]
pub(crate) fn ensure_pro_audio_thread() {
    mmcss::ensure();
}

#[cfg(not(windows))]
pub(crate) fn ensure_pro_audio_thread() {}
