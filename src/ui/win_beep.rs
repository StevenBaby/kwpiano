//! Windows main-window message filter to suppress the system alert beep.
//!
//! Winit passes `WM_SYSKEYDOWN` (Alt / F10 combinations) to `DefWindowProc`,
//! and Win32 plays the default "alert" sound when such keyboard input reaches a
//! window without a menu/control handler. kwpiano reads the computer keyboard
//! by polling (`GetAsyncKeyState`), so it does not need those system-menu
//! messages. Swallowing Alt / F10 system-key and system-char messages here
//! removes the random beeps while keeping Ctrl+, shortcuts and AltGr (Ctrl+Alt)
//! text input working; Alt+F4 is still passed through to winit.

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    type HWND = *mut c_void;
    type WPARAM = usize;
    type LPARAM = isize;
    type LRESULT = isize;

    unsafe extern "system" {
        fn SetWindowLongPtrW(hwnd: HWND, index: i32, new: isize) -> isize;
        fn CallWindowProcW(prev: isize, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
        fn GetKeyState(vk: i32) -> i16;
    }

    static ORIG_WNDPROC: AtomicIsize = AtomicIsize::new(0);

    const GWLP_WNDPROC: i32 = -4;
    const WM_CHAR: u32 = 0x0102;
    const WM_SYSKEYDOWN: u32 = 0x0104;
    const WM_SYSKEYUP: u32 = 0x0105;
    const WM_SYSCHAR: u32 = 0x0106;
    const WM_SYSDEADCHAR: u32 = 0x0107;
    const VK_CONTROL: i32 = 0x11;
    const VK_F4: usize = 0x73;
    const VK_F10: usize = 0x79;

    unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if crate::ui::tray::handle_message(hwnd, msg, wp, lp) {
            return 0;
        }
        let ctrl = (unsafe { GetKeyState(VK_CONTROL) } as u16 & 0x8000) != 0;
        match msg {
            WM_SYSKEYDOWN | WM_SYSKEYUP => {
                // Allow Alt+F4 through so the normal close path still works.
                if !(wp == VK_F4 && !ctrl) && (wp == VK_F10 || !ctrl) {
                    return 0;
                }
            }
            WM_SYSCHAR | WM_SYSDEADCHAR => {
                if !ctrl {
                    return 0;
                }
            }
            // Control characters are handled through key events by egui; if one
            // reaches DefWindowProc it can trigger the alert beep.
            WM_CHAR => {
                if wp < 0x20 || wp == 0x7f {
                    return 0;
                }
            }
            _ => {}
        }
        let orig = ORIG_WNDPROC.load(Ordering::Relaxed);
        if orig != 0 {
            unsafe { CallWindowProcW(orig, hwnd, msg, wp, lp) }
        } else {
            0
        }
    }

    pub fn install(window: &winit::window::Window) {
        if ORIG_WNDPROC.load(Ordering::Relaxed) != 0 {
            return;
        }
        let Ok(handle) = window.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(win) = handle.as_raw() else {
            return;
        };
        let hwnd = win.hwnd.get() as HWND;
        let proc_ptr: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT = wnd_proc;
        let prev = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc_ptr as usize as isize) };
        if prev != 0 {
            ORIG_WNDPROC.store(prev, Ordering::Relaxed);
            crate::log::log("input: installed system-beep message filter on main window");
        }
    }
}

#[cfg(windows)]
pub(super) fn install(window: &winit::window::Window) {
    imp::install(window);
}

#[cfg(not(windows))]
pub(super) fn install(_window: &winit::window::Window) {}
