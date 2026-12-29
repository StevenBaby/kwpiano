//! Windows system UI-language detection.

/// True when the user's Windows UI language is Chinese (zh-CN / zh-TW / zh-HK 鈥?.
pub fn system_ui_is_chinese() -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    let id = unsafe { GetUserDefaultUILanguage() };
    // Primary language id 0x04 = Chinese.
    id & 0x03FF == 0x04
}
