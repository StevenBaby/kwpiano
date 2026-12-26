//! Single-instance guard (default) and activation of the running window.
//!
//! When `allow_multiple_instances` is off, starting kwpiano a second time
//! activates the existing main window (including restoring it from the tray)
//! and exits the new process.

#[cfg(windows)]
mod imp {
    use std::sync::atomic::AtomicIsize;
    use winapi::shared::windef::HWND;
    use winapi::um::errhandlingapi::GetLastError;
    use winapi::um::handleapi::CloseHandle;
    use winapi::um::processthreadsapi::GetCurrentProcessId;
    use winapi::um::synchapi::CreateMutexW;
    use winapi::um::winuser::{
        EnumWindows, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, PostMessageW, WS_CAPTION,
    };

    const ERROR_ALREADY_EXISTS: u32 = 183;
    const GWL_STYLE: i32 = -16;
    const WM_TRAY_SHOW_CLICK: u32 = 0x8000 + 0x51;
    const WM_LBUTTONUP: isize = 0x0202;

    static MUTEX: AtomicIsize = AtomicIsize::new(0);

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct Find {
        pid: u32,
        found: Option<(isize, u32)>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lp: isize) -> i32 {
        let ctx = unsafe { &mut *(lp as *mut Find) };
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }
        if pid == 0 || pid == ctx.pid {
            return 1;
        }
        let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
        // Only normal framed top-level windows (skip the borderless splash).
        if style & (WS_CAPTION as u32) != (WS_CAPTION as u32) {
            return 1;
        }
        let len = unsafe { GetWindowTextLengthW(hwnd) };
        if len <= 0 {
            return 1;
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1) };
        if n <= 0 {
            return 1;
        }
        let title = String::from_utf16_lossy(&buf[..n as usize]);
        if title == "kwpiano" {
            ctx.found = Some((hwnd as isize, pid));
            return 0;
        }
        1
    }

    fn activate_existing() -> Option<u32> {
        let mut find = Find {
            pid: unsafe { GetCurrentProcessId() },
            found: None,
        };
        unsafe {
            EnumWindows(Some(enum_proc), &mut find as *mut Find as isize);
        }
        let (hwnd, pid) = find.found?;
        // Same message as a left click on the tray icon: the running instance
        // restores its windows with saved placement and raises itself.
        unsafe {
            PostMessageW(hwnd as HWND, WM_TRAY_SHOW_CLICK, 0, WM_LBUTTONUP);
        }
        Some(pid)
    }

    pub fn enforce_single_instance() -> bool {
        if let Some(pid) = activate_existing() {
            crate::log::log(format!(
                "single instance: existing kwpiano window found (pid {pid}) -> activated and exiting"
            ));
            return false;
        }
        let name = wide(r"Local\kwpiano-single-instance");
        let h = unsafe { CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
        if h.is_null() {
            crate::log::log("single instance: CreateMutexW failed; continuing startup");
            return true;
        }
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe {
                CloseHandle(h);
            }
            // The other instance may not have created its window yet.
            let _ = activate_existing();
            crate::log::log(
                "single instance: another kwpiano instance is already starting/running -> exiting",
            );
            return false;
        }
        MUTEX.store(h as isize, std::sync::atomic::Ordering::SeqCst);
        true
    }
}

#[cfg(windows)]
pub fn enforce_single_instance() -> bool {
    imp::enforce_single_instance()
}

#[cfg(not(windows))]
pub fn enforce_single_instance() -> bool {
    true
}
