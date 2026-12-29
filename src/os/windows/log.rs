//! Windows log helpers: local wall-clock stamp, stderr detection.

/// Local wall-clock timestamp `YYYY-MM-DD HH:MM:SS.mmm` for the log file.
pub fn local_stamp() -> String {
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    unsafe extern "system" {
        fn GetLocalTime(st: *mut SystemTime);
    }
    let mut st = SystemTime {
        year: 0,
        month: 0,
        day_of_week: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        milliseconds: 0,
    };
    unsafe {
        GetLocalTime(&mut st);
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        st.year, st.month, st.day, st.hour, st.minute, st.second, st.milliseconds
    )
}

/// True when stderr points at a real console or a redirected file/pipe.
pub fn stderr_usable() -> bool {
    unsafe extern "system" {
        fn GetStdHandle(std_handle: u32) -> *mut core::ffi::c_void;
    }
    const STD_ERROR_HANDLE: u32 = 0xFFFF_FFF4; // (DWORD)-12
    let h = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
    !h.is_null() && h as isize != -1
}

/// Write a line to stderr.
pub fn write_stderr(line: &str) {
    eprintln!("{line}");
}

/// Windows: plug-in stdio capture is not implemented (no pipe redirection).
pub fn capture_plugin_stdio(_push: impl FnMut(&str) + Send + 'static) {}
