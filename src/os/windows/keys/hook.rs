use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};

use crate::keys::{VK_NUMENTER, VK_RETURN};

const WH_KEYBOARD_LL: i32 = 13;
const WM_KEYUP: usize = 0x0101;
const WM_SYSKEYUP: usize = 0x0105;
const LLKHF_EXTENDED: u32 = 0x01;

#[repr(C)]
struct KbdLlHookStruct {
    vk_code: u32,
    scan_code: u32,
    flags: u32,
    time: u32,
    dw_extra_info: usize,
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
    fn CallNextHookEx(hook: *mut c_void, code: i32, w: usize, l: isize) -> isize;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
}

/// Enter states are global atomics because the hook is installed on the UI
/// (main) thread where winit's real message loop delivers hook callbacks,
/// while the keyboard polling thread reads the states.
static ENTER_MAIN: AtomicBool = AtomicBool::new(false);
static ENTER_NUM: AtomicBool = AtomicBool::new(false);
static HOOK_HANDLE: AtomicIsize = AtomicIsize::new(0);

/// When true, system shortcut combinations (Alt+Tab, Ctrl+Esc, Alt+F4, …)
/// are swallowed while kwpiano is in the foreground. Normal keys still reach
/// kwpiano and its UI.
static BLOCK_SYSTEM: AtomicBool = AtomicBool::new(false);
/// When true, the Windows keys (and any key held together with Win) are
/// swallowed everywhere while the setting is enabled (so the Start menu and
/// Win+ hotkeys cannot open or steal focus, even in background play).
static BLOCK_WIN: AtomicBool = AtomicBool::new(false);

/// Modifier key state, used to recognise system hotkey combinations.
const MOD_LCTRL: u32 = 1 << 0;
const MOD_RCTRL: u32 = 1 << 1;
const MOD_LALT: u32 = 1 << 2;
const MOD_RALT: u32 = 1 << 3;
const MOD_LSHIFT: u32 = 1 << 4;
const MOD_RSHIFT: u32 = 1 << 5;
const MOD_LWIN: u32 = 1 << 6;
const MOD_RWIN: u32 = 1 << 7;
const MOD_CTRL: u32 = MOD_LCTRL | MOD_RCTRL;
const MOD_ALT: u32 = MOD_LALT | MOD_RALT;
const MOD_WIN: u32 = MOD_LWIN | MOD_RWIN;
static MODS: AtomicU32 = AtomicU32::new(0);

const VK_TAB: u32 = 0x09;
const VK_ESCAPE: u32 = 0x1B;
const VK_F4: u32 = 0x73;
const VK_LWIN: u32 = 0x5B;
const VK_RWIN: u32 = 0x5C;

pub fn set_block(system: bool, win: bool) {
    BLOCK_SYSTEM.store(system, Ordering::Relaxed);
    BLOCK_WIN.store(win, Ordering::Relaxed);
}

fn modifier_bit(vk: u32) -> Option<u32> {
    match vk {
        0xA2 => Some(MOD_LCTRL),
        0xA3 => Some(MOD_RCTRL),
        0xA4 => Some(MOD_LALT),
        0xA5 => Some(MOD_RALT),
        0xA0 => Some(MOD_LSHIFT),
        0xA1 => Some(MOD_RSHIFT),
        VK_LWIN => Some(MOD_LWIN),
        VK_RWIN => Some(MOD_RWIN),
        _ => None,
    }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: usize, lparam: isize) -> isize {
    if code >= 0 && lparam != 0 {
        let k = unsafe { &*(lparam as *const KbdLlHookStruct) };
        let vk = k.vk_code;
        let is_up = wparam == WM_KEYUP || wparam == WM_SYSKEYUP;
        if vk == VK_RETURN as u32 {
            let extended = k.flags & LLKHF_EXTENDED != 0;
            if extended {
                ENTER_NUM.store(!is_up, Ordering::Relaxed);
            } else {
                ENTER_MAIN.store(!is_up, Ordering::Relaxed);
            }
        }
        // Track modifier state for both key-down and key-up.
        if let Some(bit) = modifier_bit(vk) {
            if is_up {
                MODS.fetch_and(!bit, Ordering::Relaxed);
            } else {
                MODS.fetch_or(bit, Ordering::Relaxed);
            }
        }
        let mods = MODS.load(Ordering::Relaxed);
        let win_key = vk == VK_LWIN || vk == VK_RWIN;
        if BLOCK_WIN.load(Ordering::Relaxed)
            && (win_key || (mods & MOD_WIN != 0 && modifier_bit(vk).is_none()))
        {
            return 1;
        }
        if BLOCK_SYSTEM.load(Ordering::Relaxed) {
            // System shortcuts: Win+…, Alt+Tab, Alt+Esc, Alt+F4, Ctrl+Esc
            // (incl. Ctrl+Shift+Esc). Ordinary keys continue to the app.
            let alt = mods & MOD_ALT != 0;
            let ctrl = mods & MOD_CTRL != 0;
            if (alt && matches!(vk, VK_TAB | VK_ESCAPE | VK_F4)) || (ctrl && vk == VK_ESCAPE) {
                return 1;
            }
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

/// Install the keyboard hook on the calling thread (must be a thread with a
/// Windows message loop, i.e. the eframe/winit UI thread).
pub fn install() -> bool {
    let cur = HOOK_HANDLE.load(Ordering::Relaxed);
    if cur != 0 && cur != -1 {
        return true;
    }
    unsafe {
        let h = SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(hook_proc),
            GetModuleHandleW(std::ptr::null()),
            0,
        );
        if h.is_null() {
            HOOK_HANDLE.store(-1, Ordering::Relaxed);
            false
        } else {
            HOOK_HANDLE.store(h as isize, Ordering::Relaxed);
            true
        }
    }
}

pub fn is_installed() -> bool {
    HOOK_HANDLE.load(Ordering::Relaxed) > 0
}

/// Down state of main Enter (VK_RETURN) / numpad Enter (VK_NUMENTER).
pub fn enter_state(vk: u16) -> Option<bool> {
    if vk == VK_RETURN {
        Some(ENTER_MAIN.load(Ordering::Relaxed))
    } else if vk == VK_NUMENTER {
        Some(ENTER_NUM.load(Ordering::Relaxed))
    } else {
        None
    }
}
