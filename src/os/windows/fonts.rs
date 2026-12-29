//! Windows CJK system font candidates for the egui UI.

/// Windows CJK fonts are single-face files (msyh.ttc face 0 is Microsoft YaHei).
pub fn cjk_face_index(_path: &str) -> u32 {
    0
}

pub fn cjk_font_candidates() -> Vec<String> {
    [
        "C:/Windows/Fonts/msyh.ttc",
        "C:/Windows/Fonts/simhei.ttf",
        "C:/Windows/Fonts/Deng.ttf",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Keep the bundled Latin fonts primary on Windows (the UI matches v0.3.0).
pub fn cjk_font_primary() -> bool {
    false
}
