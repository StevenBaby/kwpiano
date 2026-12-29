//! Native window operations used to host VST plug-in editors.
//!
//! VST editors are separate top-level windows (VST2 on this process, VST3 via
//! vst3-host). These helpers read/write their Win32 window state.

#![cfg(windows)]

use winapi::shared::windef::{HWND, POINT, RECT};
use winapi::um::winuser::{
    BringWindowToTop, DispatchMessageW, FindWindowW, GA_ROOT, GetAncestor, GetDpiForWindow,
    GetWindowRect, HWND_NOTOPMOST, HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible, MSG,
    PM_REMOVE, PeekMessageW, SW_RESTORE, SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowPos, ShowWindow, TranslateMessage,
    WindowFromPoint,
};

/// Logical (DPI-independent) size of a plug-in editor window.
pub fn editor_logical_size(hwnd: isize) -> Option<(f32, f32)> {
    let h = hwnd as HWND;
    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(h, &mut rect) == 0 {
            return None;
        }
        let w = (rect.right - rect.left) as f32;
        let hgt = (rect.bottom - rect.top) as f32;
        if w < 120.0 || hgt < 80.0 {
            return None;
        }
        let dpi = GetDpiForWindow(h);
        let scale = if dpi >= 48 { dpi as f32 / 96.0 } else { 1.0 };
        Some((w / scale, hgt / scale))
    }
}

/// Resize a plug-in editor window to a logical size scaled by its DPI.
pub fn apply_editor_size(hwnd: isize, lw: f32, lh: f32) {
    let h = hwnd as HWND;
    unsafe {
        let dpi = GetDpiForWindow(h);
        let scale = if dpi >= 48 { dpi as f32 / 96.0 } else { 1.0 };
        let pw = (lw * scale).round().max(120.0) as i32;
        let ph = (lh * scale).round().max(80.0) as i32;
        SetWindowPos(
            h,
            std::ptr::null_mut(),
            0,
            0,
            pw,
            ph,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Pump the calling thread's Win32 message queue (plug-in editor threads).
pub fn pump_thread_messages() {
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    unsafe {
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Locate the top-level VST3 editor window by class + title.
pub fn find_vst3_window(title: &str) -> Option<isize> {
    let class: Vec<u16> = "VST3PluginWindow\0".encode_utf16().collect();
    let title: Vec<u16> = format!("{title}\0").encode_utf16().collect();
    let hwnd = unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) };
    if hwnd.is_null() {
        None
    } else {
        Some(hwnd as isize)
    }
}

/// Restore (if minimized), show and raise a window to the foreground.
pub fn raise_window(hwnd: isize) {
    let h = hwnd as HWND;
    unsafe {
        if IsWindow(h) == 0 {
            return;
        }
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        } else {
            ShowWindow(h, SW_SHOW);
        }
        SetWindowPos(
            h,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        SetWindowPos(
            h,
            HWND_NOTOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        SetForegroundWindow(h);
        BringWindowToTop(h);
    }
}

/// True when `hwnd` is visible and its centre is not covered by another window.
pub fn window_in_front(hwnd: isize) -> bool {
    let h = hwnd as HWND;
    unsafe {
        if IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
            return false;
        }
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(h, &mut rect) == 0 || rect.right <= rect.left || rect.bottom <= rect.top {
            return false;
        }
        let pt = POINT {
            x: (rect.left + rect.right) / 2,
            y: (rect.top + rect.bottom) / 2,
        };
        let top = WindowFromPoint(pt);
        if top.is_null() {
            return false;
        }
        let root = GetAncestor(top, GA_ROOT);
        root == h || top == h
    }
}

/// Give a VST3 editor window (created by vst3-host with a class that has no
/// icon) the same application icon as the rest of kwpiano.
pub fn set_vst3_window_icon(plugin_name: &str) {
    use std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowExW(
            parent: *mut c_void,
            after: *mut c_void,
            class: *const u16,
            title: *const u16,
        ) -> *mut c_void;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
        fn SendMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn LoadIconW(hinst: *mut c_void, name: *const u16) -> *mut c_void;
        fn LoadImageW(
            hinst: *mut c_void,
            name: *const u16,
            kind: u32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> *mut c_void;
        fn GetSystemMetrics(index: i32) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetCurrentProcessId() -> u32;
    }
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain(std::iter::once(0)).collect() };
    let class = wide("VST3PluginWindow");
    let title = wide(&format!("{plugin_name} - VST3"));
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let mut big = LoadIconW(hinst, 1usize as *const u16);
        if big.is_null() {
            big = LoadIconW(std::ptr::null_mut(), 32512usize as *const u16); // IDI_APPLICATION
        }
        let mut small = LoadImageW(
            hinst,
            1usize as *const u16,
            1,                    // IMAGE_ICON
            GetSystemMetrics(49), // SM_CXSMICON
            GetSystemMetrics(50), // SM_CYSMICON
            0,
        );
        if small.is_null() {
            small = big;
        }
        let our_pid = GetCurrentProcessId();
        let mut after: *mut c_void = std::ptr::null_mut();
        loop {
            let hwnd = FindWindowExW(std::ptr::null_mut(), after, class.as_ptr(), title.as_ptr());
            if hwnd.is_null() {
                break;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == our_pid {
                // WM_SETICON: ICON_BIG = 1, ICON_SMALL = 0
                SendMessageW(hwnd, 0x0080, 1, big as isize);
                SendMessageW(hwnd, 0x0080, 0, small as isize);
                break;
            }
            after = hwnd;
        }
    }
}
