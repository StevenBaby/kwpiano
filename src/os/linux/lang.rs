//! System UI language detection: read the POSIX locale environment.

pub fn system_ui_is_chinese() -> bool {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Some(v) = std::env::var_os(key)
            && let Some(s) = v.to_str()
        {
            let s = s.to_ascii_lowercase();
            return s.starts_with("zh_") || s.starts_with("zh.") || s == "zh";
        }
    }
    false
}
