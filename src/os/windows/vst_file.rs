//! Read vendor metadata from a (VST) DLL's Win32 version resource.

#![cfg(windows)]

use std::ffi::c_void;
use std::path::Path;

/// Read the CompanyName (fallback ProductName) from a DLL's version resource
/// without loading the DLL. Empty when the file has no version info.
pub fn file_vendor(path: &Path) -> String {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "version")]
    unsafe extern "system" {
        fn GetFileVersionInfoSizeW(filename: *const u16, handle: *mut u32) -> u32;
        fn GetFileVersionInfoW(
            filename: *const u16,
            handle: u32,
            len: u32,
            data: *mut c_void,
        ) -> i32;
        fn VerQueryValueW(
            block: *const c_void,
            sub_block: *const u16,
            out: *mut *mut c_void,
            len: *mut u32,
        ) -> i32;
    }
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mut handle = 0u32;
        let size = GetFileVersionInfoSizeW(wide.as_ptr(), &mut handle);
        if size == 0 {
            return String::new();
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(wide.as_ptr(), 0, size, data.as_mut_ptr() as *mut c_void) == 0 {
            return String::new();
        }
        let translation: Vec<u16> = "\\VarFileInfo\\Translation\0".encode_utf16().collect();
        let mut ptr: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        if VerQueryValueW(
            data.as_ptr() as *const c_void,
            translation.as_ptr(),
            &mut ptr,
            &mut len,
        ) == 0
            || ptr.is_null()
            || len < 4
        {
            return String::new();
        }
        let lang = *(ptr as *const u16);
        let cp = *(ptr as *const u16).add(1);
        for field in ["CompanyName", "ProductName"] {
            let sub = format!("\\StringFileInfo\\{lang:04x}{cp:04x}\\{field}\0");
            let sub_w: Vec<u16> = sub.encode_utf16().collect();
            let mut p: *mut c_void = std::ptr::null_mut();
            let mut l = 0u32;
            if VerQueryValueW(
                data.as_ptr() as *const c_void,
                sub_w.as_ptr(),
                &mut p,
                &mut l,
            ) != 0
                && !p.is_null()
                && l > 0
            {
                let slice = std::slice::from_raw_parts(p as *const u16, l as usize);
                let text = String::from_utf16_lossy(slice);
                let text = text.trim_matches('\0').trim().to_string();
                if !text.is_empty() {
                    return text;
                }
            }
        }
        String::new()
    }
}
