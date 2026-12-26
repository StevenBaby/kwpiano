use std::cell::Cell;
use std::ffi::c_void;

use super::{VK_NUMENTER, VK_RETURN};

const WH_KEYBOARD_LL: i32 = 13;
const WM_KEYUP: usize = 0x0101;
const WM_SYSKEYUP: usize = 0x0105;
const LLKHF_EXTENDED: u32 = 0x01;
const PM_REMOVE: u32 = 0x0001;

#[repr(C)]
struct KbdLlHookStruct {
    vk_code: u32,
    scan_code: u32,
    flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
struct Msg {
    hwnd: *mut c_void,
    message: u32,
    w_param: usize,
    l_param: isize,
    time: u32,
    pt_x: i32,
    pt_y: i32,
    private: u32,
}

type HookProc = unsafe extern "system" fn(i32, usize, isize) -> isize;

#[link(name = "user32")]
unsafe extern "system" {
    fn SetWindowsHookExW(
        id_hook: i32,
        lpfn: Option<HookProc>,
        hmod: *mut c_void,
        thread_id: u32,
    ) -> *mut c_void;
    fn UnhookWindowsHookEx(hook: *mut c_void) -> i32;
    fn CallNextHookEx(hook: *mut c_void, code: i32, w: usize, l: isize) -> isize;
    fn PeekMessageW(msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32, remove: u32) -> i32;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
}

thread_local! {
    static ENTER_MAIN: Cell<bool> = const { Cell::new(false) };
    static ENTER_NUM: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "system" fn hook_proc(code: i32, wparam: usize, lparam: isize) -> isize {
    if code >= 0 && lparam != 0 {
        let k = unsafe { &*(lparam as *const KbdLlHookStruct) };
        if k.vk_code == VK_RETURN as u32 {
            let is_up = wparam == WM_KEYUP || wparam == WM_SYSKEYUP;
            let extended = k.flags & LLKHF_EXTENDED != 0;
            if extended {
                ENTER_NUM.with(|c| c.set(!is_up));
            } else {
                ENTER_MAIN.with(|c| c.set(!is_up));
            }
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

pub struct Hook(*mut c_void);

impl Hook {
    pub fn install() -> Option<Hook> {
        unsafe {
            let h = SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(hook_proc),
                GetModuleHandleW(std::ptr::null()),
                0,
            );
            if h.is_null() { None } else { Some(Hook(h)) }
        }
    }

    /// Pump this thread's message queue so the hook callback is invoked.
    pub fn pump(&self) {
        unsafe {
            let mut msg: Msg = std::mem::zeroed();
            // PeekMessage is enough to service the low-level hook callback;
            // translating/dispatching synthetic thread messages here is not
            // needed (and could emit stray character messages).
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {}
        }
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            UnhookWindowsHookEx(self.0);
        }
    }
}

/// Down state of main Enter (VK_RETURN) / numpad Enter (VK_NUMENTER).
pub fn enter_state(vk: u16) -> Option<bool> {
    if vk == VK_RETURN {
        Some(ENTER_MAIN.with(|c| c.get()))
    } else if vk == VK_NUMENTER {
        Some(ENTER_NUM.with(|c| c.get()))
    } else {
        None
    }
}
