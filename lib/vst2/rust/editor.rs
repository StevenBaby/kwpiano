//! Win32 window hosting a VST2 plug-in editor (used directly on the UI thread
//! for 64-bit VST2 and inside the 32-bit bridge worker).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::UpdateWindow;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, FindWindowExW, GWLP_USERDATA, GetSystemMetrics, GetWindowRect, HICON,
    IDC_ARROW, IDI_APPLICATION, IMAGE_ICON, IsWindow, LoadCursorW, LoadIconW, LoadImageW, MSG,
    PM_REMOVE, PeekMessageW, RegisterClassExW, SM_CXSMICON, SM_CYSMICON, SW_SHOW, SWP_NOMOVE,
    SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, WM_CLOSE,
    WNDCLASSEXW, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

use crate::{OP_EDIT_CLOSE, OP_EDIT_IDLE, OP_EDIT_OPEN, Vst2Instance};

const CLASS_NAME: &str = "KwpianoVst2Editor";

fn class_name_wide() -> &'static [u16] {
    static NAME: OnceLock<Vec<u16>> = OnceLock::new();
    NAME.get_or_init(|| {
        CLASS_NAME
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect()
    })
}

static WINDOW_FLAGS: OnceLock<Mutex<HashMap<isize, Arc<AtomicBool>>>> = OnceLock::new();

fn window_flags() -> &'static Mutex<HashMap<isize, Arc<AtomicBool>>> {
    WINDOW_FLAGS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn close_flag_for(hwnd: HWND) -> Option<Arc<AtomicBool>> {
    window_flags().lock().ok()?.get(&(hwnd as isize)).cloned()
}

fn register_window_class() {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(|| unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class = class_name_wide();
        // Icon resource #1 embedded by build.rs (assets/favicon.ico); fall back
        // to the generic application icon if the host lacks one.
        let mut icon = LoadIconW(hinst, 1usize as *const u16);
        if icon.is_null() {
            icon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
        }
        let mut small = LoadImageW(
            hinst,
            1usize as *const u16,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            0,
        ) as HICON;
        if small.is_null() {
            small = icon;
        }
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: icon,
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
            hIconSm: small,
        };
        RegisterClassExW(&wc);
    });
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLOSE => {
            if let Some(flag) = close_flag_for(hwnd) {
                flag.store(true, Ordering::Release);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn child_window_size(hwnd: HWND) -> Option<(i32, i32)> {
    let child = unsafe {
        FindWindowExW(
            hwnd,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if child.is_null() {
        return None;
    }
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(child, &mut rect) } == 0 {
        return None;
    }
    let w = (rect.right - rect.left).max(0);
    let h = (rect.bottom - rect.top).max(0);
    (w > 0 && h > 0).then_some((w, h))
}

/// A VST2 editor window (owned by the UI thread / worker main thread).
pub struct Vst2EditorWindow {
    hwnd: HWND,
    instance: Arc<Vst2Instance>,
    closed: Arc<AtomicBool>,
    last_idle: Instant,
    pub width: i32,
    pub height: i32,
}

// The window belongs to the thread that created it; callers keep it on that
// thread (UI thread in the app, main thread in the bridge worker).
unsafe impl Send for Vst2EditorWindow {}

impl Vst2EditorWindow {
    pub fn open(instance: Arc<Vst2Instance>) -> Result<Self, String> {
        if !instance.has_editor() {
            return Err("plug-in has no editor".to_string());
        }
        register_window_class();
        let (w, h) = instance.editor_rect_size().unwrap_or((480, 320));
        let (mut w, mut h) = (w.max(120), h.max(80));
        let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
        let title = wide(&format!("{} - VST2", instance.info().name));
        let class = class_name_wide();
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        unsafe {
            AdjustWindowRectEx(&mut rect, WS_OVERLAPPEDWINDOW, 0, 0);
        }
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_CLIPCHILDREN,
                120,
                120,
                rect.right - rect.left,
                rect.bottom - rect.top,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                std::ptr::null(),
            )
        };
        if hwnd.is_null() {
            return Err("CreateWindowEx failed for VST2 editor".to_string());
        }
        let closed = Arc::new(AtomicBool::new(false));
        if let Ok(mut m) = window_flags().lock() {
            m.insert(hwnd as isize, closed.clone());
        }
        let opened = instance.with_core(|core| {
            core.host.editor_open.store(true, Ordering::Release);
            unsafe {
                (*core.effect).dispatcher.map_or(0, |d| {
                    d(
                        core.effect,
                        OP_EDIT_OPEN,
                        0,
                        0,
                        hwnd as *mut std::ffi::c_void,
                        0.0,
                    )
                })
            }
        })?;
        if opened == 0 {
            // Older VST2 plug-ins (e.g. Pianissimo) return 0 from effEditOpen
            // even though they successfully embedded their editor as a child
            // window of the parent we supplied. Accept those as open; only
            // treat it as a refusal when no child window was created.
            let child = unsafe {
                FindWindowExW(
                    hwnd,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null(),
                )
            };
            if child.is_null() {
                instance.with_core(|core| {
                    core.host.editor_open.store(false, Ordering::Release);
                })?;
                unsafe {
                    DestroyWindow(hwnd);
                }
                remove_flag(hwnd);
                return Err("plug-in refused to open its editor".to_string());
            }
        }
        // Some plug-ins only report their real editor size once the editor
        // exists (effEditGetRect after effEditOpen), or create an oversized
        // child window without reporting a rect at all (e.g. Pianissimo:
        // returns 0 from effEditOpen and makes an 800x576 child). Prefer the
        // reported rect, then fall back to the actual child window size.
        let actual_size = instance
            .editor_rect_size()
            .or_else(|| child_window_size(hwnd));
        if let Some((rw, rh)) = actual_size {
            let (rw, rh) = (rw.max(120), rh.max(80));
            if rw != w || rh != h {
                w = rw;
                h = rh;
                let mut rect = RECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                };
                unsafe {
                    AdjustWindowRectEx(&mut rect, WS_OVERLAPPEDWINDOW, 0, 0);
                    SetWindowPos(
                        hwnd,
                        std::ptr::null_mut(),
                        0,
                        0,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOMOVE | SWP_NOZORDER,
                    );
                }
            }
        }
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
        }
        Ok(Self {
            hwnd,
            instance,
            closed,
            last_idle: Instant::now(),
            width: w,
            height: h,
        })
    }

    pub fn hwnd(&self) -> isize {
        self.hwnd as isize
    }

    pub fn is_open(&self) -> bool {
        !self.closed.load(Ordering::Acquire)
            && self.hwnd != std::ptr::null_mut()
            && unsafe { IsWindow(self.hwnd) != 0 }
    }

    pub fn closed_by_user(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// Per-frame upkeep: effEditIdle every ~30 ms and honor sizeWindow requests.
    pub fn tick(&mut self) {
        if !self.is_open() {
            return;
        }
        if self.last_idle.elapsed() >= Duration::from_millis(30) {
            self.last_idle = Instant::now();
            let _ = self.instance.with_core(|core| unsafe {
                (*core.effect)
                    .dispatcher
                    .map(|d| d(core.effect, OP_EDIT_IDLE, 0, 0, std::ptr::null_mut(), 0.0));
            });
        }
        let req = self.instance.with_core(|core| {
            let w = core.host.req_width.swap(0, Ordering::AcqRel);
            let h = core.host.req_height.swap(0, Ordering::AcqRel);
            (w, h)
        });
        if let Ok((w, h)) = req {
            if w > 0 && h > 0 && (w as i32 != self.width || h as i32 != self.height) {
                self.width = w as i32;
                self.height = h as i32;
                let mut rect = RECT {
                    left: 0,
                    top: 0,
                    right: self.width,
                    bottom: self.height,
                };
                unsafe {
                    AdjustWindowRectEx(&mut rect, WS_OVERLAPPEDWINDOW, 0, 0);
                    SetWindowPos(
                        self.hwnd,
                        std::ptr::null_mut(),
                        0,
                        0,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOMOVE | SWP_NOZORDER,
                    );
                }
            }
        }
    }

    pub fn close(&mut self) {
        if self.hwnd == std::ptr::null_mut() {
            return;
        }
        let hwnd = self.hwnd;
        self.hwnd = std::ptr::null_mut();
        let _ = self.instance.with_core(|core| {
            core.host.editor_open.store(false, Ordering::Release);
            unsafe {
                (*core.effect)
                    .dispatcher
                    .map(|d| d(core.effect, OP_EDIT_CLOSE, 0, 0, std::ptr::null_mut(), 0.0));
            }
        });
        remove_flag(hwnd);
        unsafe {
            if IsWindow(hwnd) != 0 {
                DestroyWindow(hwnd);
            }
        }
    }
}

fn remove_flag(hwnd: HWND) {
    if let Ok(mut m) = window_flags().lock() {
        m.remove(&(hwnd as isize));
    }
}

impl Drop for Vst2EditorWindow {
    fn drop(&mut self) {
        self.close();
    }
}

/// Pump all pending Win32 messages for this thread (worker process main loop).
pub fn pump_messages() {
    let mut msg = MSG::default();
    unsafe {
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
