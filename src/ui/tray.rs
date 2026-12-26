//! Windows system tray icon + context menu.
//!
//! The icon is owned by the main window (whose WndProc is subclassed by
//! `win_beep`, which forwards tray messages here). Left-click restores the
//! window; right-click shows Show / Exit. The menu language follows the UI.

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock};

    use winapi::shared::windef::{HICON, HWND, POINT};
    use winapi::um::libloaderapi::GetModuleHandleW;
    use winapi::um::shellapi::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use winapi::um::winuser::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, GetSystemMetrics,
        GetWindowPlacement, IDI_APPLICATION, IMAGE_ICON, IsIconic, LoadIconW, LoadImageW,
        MF_STRING, PostMessageW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON, SW_RESTORE,
        SW_SHOW, SW_SHOWMINIMIZED, SW_SHOWNORMAL, SetForegroundWindow, SetWindowPlacement,
        ShowWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WINDOWPLACEMENT,
        WM_CLOSE, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP,
    };

    const WM_TRAY: u32 = 0x8000 + 0x51;
    const TRAY_UID: u32 = 1;
    const ID_SHOW: u32 = 1;
    const ID_EXIT: u32 = 2;

    static SHOW_REQUESTED: AtomicBool = AtomicBool::new(false);
    static EXIT_REQUESTED: AtomicBool = AtomicBool::new(false);
    static LANGUAGE_ZH: AtomicBool = AtomicBool::new(true);

    struct TrayState {
        hwnd: isize,
        ctx: Option<eframe::egui::Context>,
        visible: bool,
        added: bool,
        icon: isize,
    }

    static STATE: Mutex<Option<TrayState>> = Mutex::new(None);
    static TASKBAR_MSG: OnceLock<u32> = OnceLock::new();
    /// Exact Win32 window placement captured before hiding to the tray.
    static PLACEMENT: Mutex<Option<WINDOWPLACEMENT>> = Mutex::new(None);

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn load_tray_icon() -> isize {
        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            let cx = GetSystemMetrics(SM_CXSMICON);
            let cy = GetSystemMetrics(SM_CYSMICON);
            let mut h = LoadImageW(
                hinst,
                1usize as *const u16,
                IMAGE_ICON,
                if cx > 0 { cx } else { 16 },
                if cy > 0 { cy } else { 16 },
                0x8000, // LR_SHARED
            ) as HICON;
            if h.is_null() {
                h = LoadIconW(hinst, 1usize as *const u16);
            }
            if h.is_null() {
                h = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
            }
            h as isize
        }
    }

    fn fill_nid(hwnd: isize, icon: isize) -> NOTIFYICONDATAW {
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd as HWND;
        nid.uID = TRAY_UID;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = icon as HICON;
        let tip = "kwpiano";
        for (i, ch) in tip.encode_utf16().take(nid.szTip.len() - 1).enumerate() {
            nid.szTip[i] = ch;
        }
        nid
    }

    fn add_icon(hwnd: isize, icon: isize) -> bool {
        let mut nid = fill_nid(hwnd, icon);
        let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &mut nid) } != 0;
        if ok {
            crate::log::log("tray: icon added");
        }
        ok
    }

    fn remove_icon(hwnd: isize) -> bool {
        let mut nid = fill_nid(hwnd, 0);
        let ok = unsafe { Shell_NotifyIconW(NIM_DELETE, &mut nid) } != 0;
        if ok {
            crate::log::log("tray: icon removed");
        }
        ok
    }

    fn request_repaint() {
        let ctx = STATE
            .lock()
            .ok()
            .and_then(|g| g.as_ref().and_then(|s| s.ctx.clone()));
        if let Some(ctx) = ctx {
            ctx.request_repaint();
        }
    }

    fn restore_main_placement(hwnd: HWND) {
        let saved = PLACEMENT.lock().ok().and_then(|g| g.as_ref().copied());
        let Some(mut wp) = saved else {
            return;
        };
        // If the window was minimized when hidden, restore to its stored
        // normal/maximized size instead of minimized.
        if wp.showCmd == SW_SHOWMINIMIZED as u32 {
            wp.showCmd = SW_SHOWNORMAL as u32;
        }
        unsafe {
            SetWindowPlacement(hwnd, &wp);
        }
    }

    fn request_show() {
        SHOW_REQUESTED.store(true, Ordering::SeqCst);
        if let Ok(g) = STATE.lock()
            && let Some(st) = g.as_ref()
        {
            let h = st.hwnd as HWND;
            unsafe {
                if IsIconic(h) != 0 {
                    ShowWindow(h, SW_RESTORE);
                } else {
                    ShowWindow(h, SW_SHOW);
                }
                restore_main_placement(h);
                SetForegroundWindow(h);
            }
        }
        request_repaint();
    }

    fn request_exit() {
        EXIT_REQUESTED.store(true, Ordering::SeqCst);
        if let Ok(g) = STATE.lock()
            && let Some(st) = g.as_ref()
        {
            unsafe {
                PostMessageW(st.hwnd as HWND, WM_CLOSE, 0, 0);
            }
        }
        request_repaint();
    }

    fn show_menu(hwnd: isize) {
        let zh = LANGUAGE_ZH.load(Ordering::Relaxed);
        let (show, exit) = if zh {
            ("显示主窗口", "退出")
        } else {
            ("Show window", "Exit")
        };
        let show_w = wide(show);
        let exit_w = wide(exit);
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            AppendMenuW(menu, MF_STRING, ID_SHOW as usize, show_w.as_ptr());
            AppendMenuW(menu, MF_STRING, ID_EXIT as usize, exit_w.as_ptr());
            let mut pt: POINT = std::mem::zeroed();
            GetCursorPos(&mut pt);
            let h = hwnd as HWND;
            SetForegroundWindow(h);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                pt.x,
                pt.y,
                0,
                h,
                std::ptr::null_mut(),
            );
            DestroyMenu(menu);
            PostMessageW(h, WM_NULL, 0, 0);
            if cmd == ID_SHOW as i32 {
                request_show();
            } else if cmd == ID_EXIT as i32 {
                request_exit();
            }
        }
    }

    pub fn install(hwnd: isize, ctx: eframe::egui::Context, visible: bool) {
        if let Ok(mut g) = STATE.lock() {
            if let Some(st) = g.as_mut() {
                st.ctx = Some(ctx);
                st.visible = visible;
                if visible && !st.added {
                    st.added = add_icon(st.hwnd, st.icon);
                } else if !visible && st.added {
                    remove_icon(st.hwnd);
                    st.added = false;
                }
                return;
            }
            let icon = load_tray_icon();
            let _ = TASKBAR_MSG.get_or_init(|| unsafe {
                let name = wide("TaskbarCreated");
                RegisterWindowMessageW(name.as_ptr())
            });
            let mut st = TrayState {
                hwnd,
                ctx: Some(ctx),
                visible,
                added: false,
                icon,
            };
            if visible {
                st.added = add_icon(hwnd, icon);
            }
            crate::log::log(format!(
                "tray: installed (show_icon={visible}, added={})",
                st.added
            ));
            *g = Some(st);
        }
    }

    pub fn set_visible(visible: bool) {
        if let Ok(mut g) = STATE.lock()
            && let Some(st) = g.as_mut()
        {
            st.visible = visible;
            if visible && !st.added {
                st.added = add_icon(st.hwnd, st.icon);
            } else if !visible && st.added {
                remove_icon(st.hwnd);
                st.added = false;
            }
        }
    }

    pub fn set_language(zh: bool) {
        LANGUAGE_ZH.store(zh, Ordering::Relaxed);
    }

    pub fn shutdown() {
        if let Ok(mut g) = STATE.lock()
            && let Some(st) = g.take()
            && st.added
        {
            remove_icon(st.hwnd);
        }
    }

    pub fn take_show_request() -> bool {
        SHOW_REQUESTED.swap(false, Ordering::SeqCst)
    }

    pub fn remember_window(hwnd: isize) {
        if let Ok(mut g) = PLACEMENT.lock() {
            let mut wp: WINDOWPLACEMENT = unsafe { std::mem::zeroed() };
            wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
            if unsafe { GetWindowPlacement(hwnd as HWND, &mut wp) } != 0 {
                *g = Some(wp);
            }
        }
    }

    pub fn restore_window_placement(hwnd: isize) {
        restore_main_placement(hwnd as HWND);
    }

    pub fn take_exit_request() -> bool {
        EXIT_REQUESTED.swap(false, Ordering::SeqCst)
    }

    pub fn handle_message(hwnd: *mut c_void, msg: u32, _wp: usize, lp: isize) -> bool {
        let taskbar_msg = TASKBAR_MSG.get().copied().unwrap_or(0);
        if taskbar_msg != 0 && msg == taskbar_msg {
            // Explorer restarted: re-add the icon.
            if let Ok(mut g) = STATE.lock()
                && let Some(st) = g.as_mut()
                && st.visible
            {
                st.added = add_icon(st.hwnd, st.icon);
            }
            return true;
        }
        if msg != WM_TRAY {
            return false;
        }
        let event = (lp as u32) & 0xFFFF;
        match event {
            WM_LBUTTONUP | WM_LBUTTONDBLCLK => request_show(),
            WM_RBUTTONUP => show_menu(hwnd as isize),
            _ => {}
        }
        true
    }
}

#[cfg(windows)]
pub use imp::{
    handle_message, install, remember_window, restore_window_placement, set_language, set_visible,
    shutdown, take_exit_request, take_show_request,
};

#[cfg(not(windows))]
pub fn install(_hwnd: isize, _ctx: eframe::egui::Context, _visible: bool) {}
#[cfg(not(windows))]
pub fn set_visible(_visible: bool) {}
#[cfg(not(windows))]
pub fn set_language(_zh: bool) {}
#[cfg(not(windows))]
pub fn shutdown() {}
#[cfg(not(windows))]
pub fn take_show_request() -> bool {
    false
}
#[cfg(not(windows))]
pub fn take_exit_request() -> bool {
    false
}
#[cfg(not(windows))]
pub fn handle_message(_hwnd: *mut std::ffi::c_void, _msg: u32, _wp: usize, _lp: isize) -> bool {
    false
}
#[cfg(not(windows))]
pub fn remember_window(_hwnd: isize) {}
#[cfg(not(windows))]
pub fn restore_window_placement(_hwnd: isize) {}
