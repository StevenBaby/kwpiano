use std::ffi::c_void;

#[link(name = "user32")]
unsafe extern "system" {
    pub fn GetAsyncKeyState(vk: i32) -> i16;
    pub fn GetForegroundWindow() -> *mut c_void;
    pub fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetCurrentProcessId() -> u32;
}

#[link(name = "winmm")]
unsafe extern "system" {
    pub fn timeBeginPeriod(period: u32) -> u32;
}

/// True if the foreground window belongs to this process.
pub fn app_is_foreground(pid: u32) -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return false;
        }
        let mut fg = 0u32;
        GetWindowThreadProcessId(hwnd, &mut fg);
        fg == pid
    }
}

pub fn key_down(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
}
