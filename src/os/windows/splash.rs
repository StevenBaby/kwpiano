//! Lightweight native Win32 pre-window shown as early as possible at startup.
//!
//! eframe/winit takes ~150-200 ms to create its OpenGL window and paint the
//! first frame, and keeps its window hidden until that frame is ready. To make
//! the app feel instant, this module creates a normal top-level window on a
//! small worker thread (with its own message loop + animated spinner) while
//! eframe initializes. It is intentionally small (380x200 logical) and cheap
//! to composite so it does not compete with eframe's GL init / VST / audio
//! startup; it is centred near the saved main window with the same title and
//! theme background. Once eframe has painted its first frame, [`close`]
//! destroys the pre-window and the real UI takes over.

#![allow(non_snake_case)]

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::Instant;

type HWND = *mut c_void;
type HINSTANCE = *mut c_void;
type HMODULE = *mut c_void;
type HICON = *mut c_void;
type HCURSOR = *mut c_void;
type HGDIOBJ = *mut c_void;
type HBRUSH = *mut c_void;
type HFONT = *mut c_void;
type HDC = *mut c_void;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;
type WNDPROC = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

#[repr(C)]
struct WndClassExW {
    cbSize: u32,
    style: u32,
    lpfnWndProc: WNDPROC,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: HINSTANCE,
    hIcon: HICON,
    hCursor: HCURSOR,
    hbrBackground: HBRUSH,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
    hIconSm: HICON,
}

#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct Msg {
    hwnd: HWND,
    message: u32,
    wParam: WPARAM,
    lParam: LPARAM,
    time: u32,
    ptX: i32,
    ptY: i32,
    lPrivate: u32,
}

#[repr(C)]
struct PaintStruct {
    hdc: HDC,
    fErase: i32,
    rcPaint: Rect,
    fRestore: i32,
    fIncUpdate: i32,
    rgbReserved: [u8; 32],
}

#[repr(C)]
struct BitmapInfoHeader {
    biSize: u32,
    biWidth: i32,
    biHeight: i32,
    biPlanes: u16,
    biBitCount: u16,
    biCompression: u32,
    biSizeImage: u32,
    biXPelsPerMeter: i32,
    biYPelsPerMeter: i32,
    biClrUsed: u32,
    biClrImportant: u32,
}

#[repr(C)]
struct BitmapInfo {
    bmiHeader: BitmapInfoHeader,
    bmiColors: [u32; 1],
}

unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> HMODULE;
    fn RegisterClassExW(class: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        exstyle: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: HWND,
        menu: *mut c_void,
        instance: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    fn DefWindowProcW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT;
    fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
    fn UpdateWindow(hwnd: HWND) -> i32;
    fn GetMessageW(msg: *mut Msg, hwnd: HWND, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> LRESULT;
    fn PostQuitMessage(code: i32);
    fn PostMessageW(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> i32;
    fn DestroyWindow(hwnd: HWND) -> i32;
    fn SetTimer(hwnd: HWND, id: usize, ms: u32, proc: *const c_void) -> usize;
    fn KillTimer(hwnd: HWND, id: usize) -> i32;
    fn InvalidateRect(hwnd: HWND, rect: *const Rect, erase: i32) -> i32;
    fn BeginPaint(hwnd: HWND, ps: *mut PaintStruct) -> HDC;
    fn EndPaint(hwnd: HWND, ps: *const PaintStruct) -> i32;
    fn GetClientRect(hwnd: HWND, rect: *mut Rect) -> i32;
    fn GetWindowRect(hwnd: HWND, rect: *mut Rect) -> i32;
    fn LoadCursorW(instance: HINSTANCE, name: *const u16) -> HCURSOR;
    fn LoadIconW(instance: HINSTANCE, name: *const u16) -> HICON;
    fn CreateSolidBrush(color: u32) -> HBRUSH;
    fn AdjustWindowRectEx(rect: *mut Rect, style: u32, menu: i32, exstyle: u32) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, win_ini: u32) -> i32;
    fn GetDpiForWindow(hwnd: HWND) -> u32;
    fn GetDpiForSystem() -> u32;
    fn SetProcessDpiAwarenessContext(ctx: isize) -> i32;
    fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    fn SetTextColor(hdc: HDC, color: u32) -> u32;
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strikeout: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> HFONT;
    fn SelectObject(hdc: HDC, obj: HGDIOBJ) -> HGDIOBJ;
    fn DeleteObject(obj: HGDIOBJ) -> i32;
    fn DrawTextW(hdc: HDC, text: *const u16, len: i32, rect: *mut Rect, format: u32) -> i32;
    fn StretchDIBits(
        hdc: HDC,
        dst_x: i32,
        dst_y: i32,
        dst_w: i32,
        dst_h: i32,
        src_x: i32,
        src_y: i32,
        src_w: i32,
        src_h: i32,
        bits: *const c_void,
        bmi: *const BitmapInfo,
        usage: u32,
        rop: u32,
    ) -> i32;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(hwnd: HWND, attr: u32, value: *const c_void, size: u32) -> i32;
}

const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
const WS_POPUP: u32 = 0x8000_0000;
const SW_SHOWNOACTIVATE: i32 = 4;
const WS_VISIBLE: u32 = 0x1000_0000;
const CS_HREDRAW: u32 = 0x0002;
const CS_VREDRAW: u32 = 0x0001;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_DESTROY: u32 = 0x0002;
const WM_TIMER: u32 = 0x0113;
const DT_CENTER: u32 = 0x0001;
const DT_TOP: u32 = 0x0000;
const DT_SINGLELINE: u32 = 0x0020;
const DIB_RGB_COLORS: u32 = 0;
const SRCCOPY: u32 = 0x00CC_0020;
const SPI_GETWORKAREA: u32 = 0x0030;

static SPLASH_HWND: AtomicIsize = AtomicIsize::new(0);
static CLOSE_REQUESTED: AtomicBool = AtomicBool::new(false);
static SPLASH_STARTED: AtomicBool = AtomicBool::new(false);

struct PaintState {
    dark: bool,
    angle: f32,
    title: String,
}

static PAINT: Mutex<PaintState> = Mutex::new(PaintState {
    dark: true,
    angle: 0.0,
    title: String::new(),
});

/// Options for the native pre-window.
pub struct Options {
    pub title: String,
    pub dark: bool,
    /// Saved main-window (outer x, outer y, inner width, inner height) physical pixels; used only to centre the splash near it.
    pub saved: Option<(i32, i32, u32, u32)>,
    pub maximized: bool,
    /// Timestamp for logging.
    pub started: Instant,
}

/// Ensure the process uses per-monitor v2 DPI awareness before any window is
/// created, so the pre-window and eframe agree on physical coordinates.
pub fn init_process_dpi() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(-4); // PER_MONITOR_AWARE_V2
    }
}

/// Spawn the native pre-window thread. Returns immediately.
pub fn show(opts: Options) {
    SPLASH_STARTED.store(true, Ordering::SeqCst);
    crate::log::log(format!(
        "splash: spawning native pre-window (title=\"{}\" · theme={} · saved={:?} · maximized={})",
        opts.title,
        if opts.dark { "dark" } else { "light" },
        opts.saved,
        opts.maximized
    ));
    if let Err(e) = std::thread::Builder::new()
        .name("kwpiano-splash".to_string())
        .spawn(move || run(opts))
    {
        crate::log::log(format!("splash: failed to spawn pre-window thread: {e}"));
    }
}

/// Destroy the pre-window (called once eframe has painted its first frame).
pub fn close() {
    if !SPLASH_STARTED.load(Ordering::SeqCst) {
        return;
    }
    if !CLOSE_REQUESTED.swap(true, Ordering::SeqCst) {
        crate::log::log("splash: closing native pre-window");
    }
    let h = SPLASH_HWND.load(Ordering::SeqCst);
    if h != 0 {
        unsafe {
            PostMessageW(h as HWND, WM_CLOSE, 0, 0);
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn colorref(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | ((g as u32) << 8) | ((b as u32) << 16)
}

fn run(opts: Options) {
    let t_thread = opts.started.elapsed().as_secs_f64() * 1000.0;
    crate::log::log(format!(
        "splash: pre-window thread started at {t_thread:.1} ms after start"
    ));
    let bg = if opts.dark {
        (0x0a, 0x0c, 0x11)
    } else {
        (0xed, 0xf0, 0xf5)
    };
    if let Ok(mut p) = PAINT.lock() {
        p.dark = opts.dark;
        p.angle = 0.0;
        p.title = opts.title.clone();
    }

    // Keep the splash small and cheap to composite; it only needs to show the
    // theme background, spinner and app name while eframe initializes.
    let dpi = unsafe { GetDpiForSystem() }.max(96) as f32;
    let scale = dpi / 96.0;
    let inner_w = (380.0 * scale).round() as i32;
    let inner_h = (200.0 * scale).round() as i32;
    // Borderless card: no title bar / frame.
    let style = WS_POPUP;
    let exstyle = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let mut outer = Rect {
        left: 0,
        top: 0,
        right: inner_w,
        bottom: inner_h,
    };
    unsafe {
        AdjustWindowRectEx(&mut outer, style, 0, exstyle);
    }
    let outer_w = outer.right - outer.left;
    let outer_h = outer.bottom - outer.top;
    let vx = unsafe { GetSystemMetrics(76) };
    let vy = unsafe { GetSystemMetrics(77) };
    let vw = unsafe { GetSystemMetrics(78) }.max(outer_w + 1);
    let vh = unsafe { GetSystemMetrics(79) }.max(outer_h + 1);
    let (mut x, mut y);
    let saved_ok = opts.saved.filter(|(_, _, sw, sh)| *sw >= 300 && *sh >= 80);
    if let Some((sx, sy, sw, sh)) = saved_ok
        && sx + sw as i32 > vx + 60
        && sx < vx + vw - 60
        && sy + 46 > vy
        && sy < vy + vh - 20
    {
        // Appear on the same monitor / around the saved main-window center.
        x = sx + (sw as i32 - outer_w) / 2;
        y = sy + (sh as i32 - outer_h) / 2;
    } else {
        let mut work = Rect {
            left: vx,
            top: vy,
            right: vx + vw,
            bottom: vy + vh,
        };
        unsafe {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut _ as *mut c_void, 0);
        }
        x = work.left + ((work.right - work.left - outer_w) / 2).max(0);
        y = work.top + ((work.bottom - work.top - outer_h) / 2).max(0);
    }
    x = x.clamp(vx, vx + vw - outer_w);
    y = y.clamp(vy, vy + vh - outer_h);

    let class_name = wide("kwpianoSplashWindow");
    let title = wide(&opts.title);
    let hmodule = unsafe { GetModuleHandleW(std::ptr::null()) };
    let mut icon = unsafe { LoadIconW(hmodule, 1 as *const u16) };
    if icon.is_null() {
        icon = unsafe { LoadIconW(std::ptr::null_mut(), 32512 as *const u16) };
    }
    let cursor = unsafe { LoadCursorW(std::ptr::null_mut(), 32512 as *const u16) };
    let hbrush = unsafe { CreateSolidBrush(colorref(bg.0, bg.1, bg.2)) };
    let class = WndClassExW {
        cbSize: std::mem::size_of::<WndClassExW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: wnd_proc,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hmodule,
        hIcon: icon,
        hCursor: cursor,
        hbrBackground: hbrush,
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: icon,
    };
    unsafe {
        RegisterClassExW(&class);
    }
    let t_cls = opts.started.elapsed().as_secs_f64() * 1000.0;
    let hwnd = unsafe {
        CreateWindowExW(
            exstyle,
            class_name.as_ptr(),
            title.as_ptr(),
            style | WS_VISIBLE,
            x,
            y,
            outer_w,
            outer_h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hmodule,
            std::ptr::null_mut(),
        )
    };
    if hwnd.is_null() {
        crate::log::log("splash: CreateWindowExW failed");
        return;
    }
    SPLASH_HWND.store(hwnd as isize, Ordering::SeqCst);
    let t_hwnd = opts.started.elapsed().as_secs_f64() * 1000.0;
    unsafe {
        // Rounded corners on Win11 (ignored elsewhere); no title bar.
        let round: i32 = 2; // DWMWCP_ROUND
        let _ = DwmSetWindowAttribute(hwnd, 33, &round as *const i32 as *const c_void, 4);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        UpdateWindow(hwnd);
        SetTimer(hwnd, 1, 30, std::ptr::null());
    }
    let mut wr = Rect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let mut cr = Rect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let dpi_win = unsafe { GetDpiForWindow(hwnd) };
    unsafe {
        let _ = GetWindowRect(hwnd, &mut wr);
        let _ = GetClientRect(hwnd, &mut cr);
    }
    crate::log::log(format!(
        "splash: thread started {t_thread:.1} ms · class registered {t_cls:.1} ms · hwnd created {t_hwnd:.1} ms · window shown {:.1} ms · outer {}x{} at ({},{}), client {}x{}, dpi {:.0}%, spinner 30fps, title=\"{}\" · hwnd=0x{:x}",
        opts.started.elapsed().as_secs_f64() * 1000.0,
        wr.right - wr.left,
        wr.bottom - wr.top,
        wr.left,
        wr.top,
        cr.right,
        cr.bottom,
        dpi_win as f32 / 0.96,
        opts.title,
        hwnd as usize
    ));
    if CLOSE_REQUESTED.load(Ordering::SeqCst) {
        unsafe {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
    }

    let mut msg = Msg {
        hwnd: std::ptr::null_mut(),
        message: 0,
        wParam: 0,
        lParam: 0,
        time: 0,
        ptX: 0,
        ptY: 0,
        lPrivate: 0,
    };
    loop {
        let r = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
        if r <= 0 {
            break;
        }
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    SPLASH_HWND.store(0, Ordering::SeqCst);
}

fn spinner_metrics(hwnd: HWND) -> (i32, i32, i32, i32, Rect) {
    let mut rc = Rect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe {
        GetClientRect(hwnd, &mut rc);
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
    let scale = dpi / 96.0;
    let spin = (64.0 * scale).round() as i32;
    let cx = rc.right / 2;
    let cy = rc.bottom / 2 - (18.0 * scale) as i32;
    let px = cx - spin / 2;
    let py = cy - spin / 2;
    let rect = Rect {
        left: px,
        top: py,
        right: px + spin,
        bottom: py + spin,
    };
    (px, py, spin, cx, rect)
}

fn draw_spinner(hdc: HDC, px: i32, py: i32, size: i32, dark: bool, angle: f32) {
    if size <= 0 {
        return;
    }
    let (bg, track, accent) = if dark {
        ((0x0a, 0x0c, 0x11), (0x1b, 0x20, 0x2b), (0x2b, 0x7f, 0xff))
    } else {
        ((0xed, 0xf0, 0xf5), (0xe3, 0xe8, 0xf0), (0x1f, 0x6f, 0xeb))
    };
    let n = size as usize;
    let mut bits = vec![0u8; n * n * 4];
    let c = size as f32 * 0.5;
    let ring_r = size as f32 * 0.34;
    let half_w = (size as f32 * 0.038).max(1.2);
    let arc_len = 4.4f32;
    for yy in 0..n {
        for xx in 0..n {
            let dx = xx as f32 + 0.5 - c;
            let dy = yy as f32 + 0.5 - c;
            let r = (dx * dx + dy * dy).sqrt();
            let cov = ((half_w + 0.6 - (r - ring_r).abs()) / 1.2).clamp(0.0, 1.0);
            let mut cr = bg.0 as f32;
            let mut cg = bg.1 as f32;
            let mut cb = bg.2 as f32;
            if cov > 0.0 {
                let ang = dy.atan2(dx);
                let diff = (angle - ang).rem_euclid(std::f32::consts::TAU);
                let arc = if diff < arc_len {
                    (1.0 - diff / arc_len).powf(1.4)
                } else {
                    0.0
                };
                let base = 0.22 * cov;
                cr = cr * (1.0 - base) + track.0 as f32 * base;
                cg = cg * (1.0 - base) + track.1 as f32 * base;
                cb = cb * (1.0 - base) + track.2 as f32 * base;
                let a2 = arc * 0.95 * cov;
                cr = cr * (1.0 - a2) + accent.0 as f32 * a2;
                cg = cg * (1.0 - a2) + accent.1 as f32 * a2;
                cb = cb * (1.0 - a2) + accent.2 as f32 * a2;
            }
            let i = (yy * n + xx) * 4;
            bits[i] = cb.round().clamp(0.0, 255.0) as u8;
            bits[i + 1] = cg.round().clamp(0.0, 255.0) as u8;
            bits[i + 2] = cr.round().clamp(0.0, 255.0) as u8;
            bits[i + 3] = 255;
        }
    }
    let bmi = BitmapInfo {
        bmiHeader: BitmapInfoHeader {
            biSize: std::mem::size_of::<BitmapInfoHeader>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: 0,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [0],
    };
    unsafe {
        StretchDIBits(
            hdc,
            px,
            py,
            size,
            size,
            0,
            0,
            size,
            size,
            bits.as_ptr() as *const c_void,
            &bmi,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wp == 1 => {
            if let Ok(mut p) = PAINT.lock() {
                p.angle = (p.angle + 0.17).rem_euclid(std::f32::consts::TAU);
            }
            let (_, _, _, _, rect) = spinner_metrics(hwnd);
            unsafe {
                InvalidateRect(hwnd, &rect, 0);
            }
            0
        }
        WM_PAINT => {
            let mut ps: PaintStruct = unsafe { std::mem::zeroed() };
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            if !hdc.is_null() {
                let (dark, angle, title) = match PAINT.lock() {
                    Ok(p) => (p.dark, p.angle, p.title.clone()),
                    Err(_) => (true, 0.0, String::new()),
                };
                let (px, py, size, cx, _) = spinner_metrics(hwnd);
                draw_spinner(hdc, px, py, size, dark, angle);
                let mut client = Rect {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                unsafe {
                    GetClientRect(hwnd, &mut client);
                }
                let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
                let scale = dpi / 96.0;
                let text_color = if dark {
                    colorref(0xe8, 0xec, 0xf4)
                } else {
                    colorref(0x17, 0x1d, 0x2a)
                };
                let face = wide("Segoe UI");
                let font = unsafe {
                    CreateFontW(
                        -(20.0 * scale) as i32,
                        0,
                        0,
                        0,
                        600,
                        0,
                        0,
                        0,
                        1,
                        0,
                        0,
                        5,
                        0,
                        face.as_ptr(),
                    )
                };
                let old = unsafe { SelectObject(hdc, font) };
                let old_mode = unsafe { SetBkMode(hdc, 1) }; // TRANSPARENT
                let old_color = unsafe { SetTextColor(hdc, text_color) };
                let tw = wide(&title);
                let text_top = py + size + (10.0 * scale) as i32;
                let mut tr = Rect {
                    left: 0,
                    top: text_top,
                    right: client.right,
                    bottom: text_top + (34.0 * scale) as i32,
                };
                let _ = cx;
                unsafe {
                    DrawTextW(
                        hdc,
                        tw.as_ptr(),
                        (tw.len() - 1) as i32,
                        &mut tr,
                        DT_CENTER | DT_TOP | DT_SINGLELINE,
                    );
                    SetTextColor(hdc, old_color);
                    SetBkMode(hdc, old_mode);
                    SelectObject(hdc, old);
                    if !font.is_null() {
                        DeleteObject(font);
                    }
                }
                unsafe {
                    EndPaint(hwnd, &ps);
                }
            }
            0
        }
        WM_CLOSE => {
            unsafe {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            crate::log::log(
                "splash: native pre-window destroyed; eframe window is now showing the UI",
            );
            unsafe {
                KillTimer(hwnd, 1);
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}
