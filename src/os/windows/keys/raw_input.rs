//! Raw Input keyboard tracking: maps each physical key-down to the keyboard
//! device that produced it, so MIDI IN logs can show the real keyboard name
//! when multiple keyboards are connected.

use std::collections::HashMap;
use std::ptr;

use winapi::ctypes::c_void;
use winapi::shared::minwindef::{BOOL, HINSTANCE, UINT};
use winapi::shared::ntdef::HANDLE;
use winapi::shared::windef::HWND;
use winapi::um::libloaderapi::GetModuleHandleW;
use winapi::um::winuser::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetRawInputData, GetRawInputDeviceInfoW,
    HRAWINPUT, MSG, PeekMessageW, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RI_KEY_BREAK,
    RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE, RIDI_DEVICENAME, RIM_TYPEKEYBOARD, RegisterClassW,
    RegisterRawInputDevices, UnregisterClassW, WM_INPUT, WNDCLASSW,
};

type HDEVINFO = *mut c_void;
const PM_REMOVE: UINT = 0x0001;

#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const GUID_DEVINTERFACE_KEYBOARD: Guid = Guid {
    data1: 0x884b96c3,
    data2: 0x56ef,
    data3: 0x11d1,
    data4: [0xbc, 0x8c, 0x00, 0xa0, 0xc9, 0x14, 0x05, 0xdd],
};

#[repr(C)]
struct SpDeviceInterfaceData {
    cb_size: u32,
    interface_class_guid: Guid,
    flags: u32,
    reserved: usize,
}

#[repr(C)]
struct SpDeviceInfoData {
    cb_size: u32,
    class_guid: Guid,
    dev_inst: u32,
    reserved: usize,
}

#[repr(C)]
struct SpDeviceInterfaceDetailDataW {
    cb_size: u32,
    device_path: [u16; 1],
}

#[link(name = "setupapi")]
unsafe extern "system" {
    fn SetupDiGetClassDevsW(
        class_guid: *const Guid,
        enumerator: *const u16,
        hwnd_parent: HWND,
        flags: u32,
    ) -> HDEVINFO;
    fn SetupDiEnumDeviceInterfaces(
        dev_info_set: HDEVINFO,
        dev_info: *const c_void,
        interface_class_guid: *const Guid,
        member_index: u32,
        dev_interface_data: *mut SpDeviceInterfaceData,
    ) -> BOOL;
    fn SetupDiGetDeviceInterfaceDetailW(
        dev_info_set: HDEVINFO,
        dev_interface_data: *const SpDeviceInterfaceData,
        dev_interface_detail_data: *mut SpDeviceInterfaceDetailDataW,
        dev_interface_detail_data_size: u32,
        required_size: *mut u32,
        dev_info_data: *mut SpDeviceInfoData,
    ) -> BOOL;
    fn SetupDiGetDeviceRegistryPropertyW(
        dev_info_set: HDEVINFO,
        dev_info_data: *const SpDeviceInfoData,
        property: u32,
        property_reg_data_type: *mut u32,
        property_buffer: *mut u8,
        property_buffer_size: u32,
        required_size: *mut u32,
    ) -> BOOL;
    fn SetupDiDestroyDeviceInfoList(dev_info_set: HDEVINFO) -> BOOL;
}

const DIGCF_PRESENT: u32 = 0x0000_0002;
const DIGCF_DEVICEINTERFACE: u32 = 0x0000_0010;
const SPDRP_DEVICEDESC: u32 = 0x0000_0000;
const SPDRP_FRIENDLYNAME: u32 = 0x0000_000C;

pub(crate) struct RawKeyboards {
    hwnd: HWND,
    class_name: Vec<u16>,
    hinst: HINSTANCE,
    devices: HashMap<isize, String>,
    last_vk: HashMap<u16, String>,
}

impl RawKeyboards {
    pub(crate) fn open() -> Option<Self> {
        unsafe {
            let hinst = GetModuleHandleW(ptr::null());
            let class_name: Vec<u16> = "KwpianoRawKeyboard\0".encode_utf16().collect();
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(DefWindowProcW),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: ptr::null_mut(),
                hCursor: ptr::null_mut(),
                hbrBackground: ptr::null_mut(),
                lpszMenuName: ptr::null(),
                lpszClassName: class_name.as_ptr(),
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                (-3isize) as HWND, // HWND_MESSAGE
                ptr::null_mut(),
                hinst,
                ptr::null_mut(),
            );
            if hwnd.is_null() {
                return None;
            }
            let rid = RAWINPUTDEVICE {
                usUsagePage: 0x01,
                usUsage: 0x06,
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: hwnd,
            };
            if RegisterRawInputDevices(&rid, 1, std::mem::size_of::<RAWINPUTDEVICE>() as UINT) == 0
            {
                DestroyWindow(hwnd);
                return None;
            }
            Some(Self {
                hwnd,
                class_name,
                hinst,
                devices: HashMap::new(),
                last_vk: HashMap::new(),
            })
        }
    }

    pub(crate) fn poll(&mut self) {
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, self.hwnd, 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_INPUT {
                    self.handle_input(msg.lParam);
                }
            }
        }
    }

    pub(crate) fn device_for_vk(&self, vk: u16) -> Option<&str> {
        self.last_vk.get(&vk).map(String::as_str)
    }

    unsafe fn handle_input(&mut self, lparam: isize) {
        unsafe {
            let hraw = lparam as HRAWINPUT;
            let mut size: UINT = 0;
            let header_size = std::mem::size_of::<RAWINPUTHEADER>() as UINT;
            let got = GetRawInputData(hraw, RID_INPUT, ptr::null_mut(), &mut size, header_size);
            if got == UINT::MAX || size == 0 {
                return;
            }
            let mut buf = vec![0u8; size as usize];
            let got = GetRawInputData(
                hraw,
                RID_INPUT,
                buf.as_mut_ptr() as *mut c_void,
                &mut size,
                header_size,
            );
            if got == UINT::MAX || got == 0 {
                return;
            }
            let raw = &*(buf.as_ptr() as *const RAWINPUT);
            if raw.header.dwType != RIM_TYPEKEYBOARD {
                return;
            }
            let kb = raw.data.keyboard();
            if kb.VKey == 0 || (kb.Flags as u32 & RI_KEY_BREAK) != 0 {
                return;
            }
            let dev_key = raw.header.hDevice as isize;
            let name = if let Some(n) = self.devices.get(&dev_key) {
                n.clone()
            } else {
                let n = resolve_device_name(raw.header.hDevice);
                self.devices.insert(dev_key, n.clone());
                n
            };
            self.last_vk.insert(kb.VKey, name);
        }
    }
}

impl Drop for RawKeyboards {
    fn drop(&mut self) {
        unsafe {
            let rid = RAWINPUTDEVICE {
                usUsagePage: 0x01,
                usUsage: 0x06,
                dwFlags: RIDEV_REMOVE,
                hwndTarget: ptr::null_mut(),
            };
            RegisterRawInputDevices(&rid, 1, std::mem::size_of::<RAWINPUTDEVICE>() as UINT);
            DestroyWindow(self.hwnd);
            UnregisterClassW(self.class_name.as_ptr(), self.hinst);
        }
    }
}

unsafe fn raw_device_path(device: HANDLE) -> Option<String> {
    unsafe {
        let mut chars: UINT = 0;
        let r = GetRawInputDeviceInfoW(device, RIDI_DEVICENAME, ptr::null_mut(), &mut chars);
        if r == UINT::MAX || chars == 0 {
            return None;
        }
        let mut buf: Vec<u16> = vec![0; chars as usize + 1];
        let r = GetRawInputDeviceInfoW(
            device,
            RIDI_DEVICENAME,
            buf.as_mut_ptr() as *mut c_void,
            &mut chars,
        );
        if r == UINT::MAX || chars == 0 {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

unsafe fn device_property_name(
    dev_info_set: HDEVINFO,
    info: &SpDeviceInfoData,
    property: u32,
) -> Option<String> {
    unsafe {
        let mut reg_type = 0u32;
        let mut required = 0u32;
        let mut buf: Vec<u16> = vec![0; 512];
        let ok = SetupDiGetDeviceRegistryPropertyW(
            dev_info_set,
            info,
            property,
            &mut reg_type,
            buf.as_mut_ptr() as *mut u8,
            (buf.len() * 2) as u32,
            &mut required,
        );
        if ok == 0 {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..len]).trim().to_string();
        if s.is_empty() {
            return None;
        }
        // DeviceDesc may be an indirect string "@keyboard.inf,%hid.devicedesc%;...".
        if let Some(rest) = s.strip_prefix('@')
            && let Some((_, label)) = rest.split_once(';')
        {
            let label = label.trim();
            if !label.is_empty() {
                return Some(label.to_string());
            }
        }
        Some(s)
    }
}

unsafe fn friendly_name_for_path(path: &str) -> Option<String> {
    unsafe {
        let set = SetupDiGetClassDevsW(
            &GUID_DEVINTERFACE_KEYBOARD,
            ptr::null(),
            ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        );
        if set.is_null() || set == (-1isize as HDEVINFO) {
            return None;
        }
        let mut found = None;
        let mut index = 0u32;
        loop {
            let mut iface = SpDeviceInterfaceData {
                cb_size: std::mem::size_of::<SpDeviceInterfaceData>() as u32,
                interface_class_guid: GUID_DEVINTERFACE_KEYBOARD,
                flags: 0,
                reserved: 0,
            };
            if SetupDiEnumDeviceInterfaces(
                set,
                ptr::null(),
                &GUID_DEVINTERFACE_KEYBOARD,
                index,
                &mut iface,
            ) == 0
            {
                break;
            }
            index += 1;
            let mut info = SpDeviceInfoData {
                cb_size: std::mem::size_of::<SpDeviceInfoData>() as u32,
                class_guid: GUID_DEVINTERFACE_KEYBOARD,
                dev_inst: 0,
                reserved: 0,
            };
            let mut detail_buf: Vec<u8> = vec![0; 2048];
            let detail = detail_buf.as_mut_ptr() as *mut SpDeviceInterfaceDetailDataW;
            (*detail).cb_size = std::mem::size_of::<SpDeviceInterfaceDetailDataW>() as u32;
            let mut required = 0u32;
            let ok = SetupDiGetDeviceInterfaceDetailW(
                set,
                &iface,
                detail,
                detail_buf.len() as u32,
                &mut required,
                &mut info,
            );
            if ok == 0 {
                continue;
            }
            let p = (*detail).device_path.as_ptr();
            let mut len = 0usize;
            while *p.add(len) != 0 {
                len += 1;
            }
            let candidate = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
            if !candidate.eq_ignore_ascii_case(path) {
                continue;
            }
            found = device_property_name(set, &info, SPDRP_FRIENDLYNAME)
                .or_else(|| device_property_name(set, &info, SPDRP_DEVICEDESC));
            break;
        }
        SetupDiDestroyDeviceInfoList(set);
        found
    }
}

unsafe fn resolve_device_name(device: HANDLE) -> String {
    unsafe {
        let Some(path) = raw_device_path(device) else {
            return "PC keyboard".to_string();
        };
        if let Some(name) = friendly_name_for_path(&path) {
            return name;
        }
        fallback_name(&path)
    }
}

fn fallback_name(path: &str) -> String {
    let up = path.to_ascii_uppercase();
    if let (Some(v), Some(p)) = (up.find("VID_"), up.find("PID_")) {
        let vid = up.get(v + 4..v + 8).unwrap_or("");
        let pid = up.get(p + 4..p + 8).unwrap_or("");
        if !vid.is_empty() && !pid.is_empty() {
            return format!("Keyboard {vid}:{pid}");
        }
    }
    if let Some(rest) = up.strip_prefix("\\\\?\\") {
        let part = rest.split('#').next().unwrap_or(rest);
        if !part.is_empty() {
            return format!("Keyboard {part}");
        }
    }
    "PC keyboard".to_string()
}

/// Remove raw keyboard input registration for the whole process.  Registering
/// a keyboard raw-input target causes Windows to stop delivering low-level
/// keyboard-hook callbacks while our own window is in the foreground, which
/// breaks system-hotkey blocking and the numpad-Enter hook.  (winit registers
/// keyboard raw input at event-loop creation; call this after it.)
pub(crate) fn unregister_raw_keyboard() {
    unsafe {
        let rid = RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x06,
            dwFlags: RIDEV_REMOVE,
            hwndTarget: ptr::null_mut(),
        };
        RegisterRawInputDevices(&rid, 1, std::mem::size_of::<RAWINPUTDEVICE>() as UINT);
    }
}
