//! Linux CJK system font candidates for the egui UI.

/// Face index inside a font collection. Noto Sans CJK `.ttc` ships faces
/// JP, KR, SC, TC, HK: face 0 is Japanese and lacks some Simplified glyphs
/// (e.g. 「关」 U+5173 — the About tab label rendered wrong); face 2 is SC.
pub fn cjk_face_index(path: &str) -> u32 {
    if path.ends_with(".ttc") && path.contains("NotoSansCJK") {
        2
    } else {
        0
    }
}

pub fn cjk_font_candidates() -> Vec<String> {
    [
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/wenquanyi/wqy-zenhei/wqy-zenhei.ttc",
        "/usr/share/fonts/opentype/wqy/wqy-zenhei.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// On Linux use the CJK font as the primary UI font (the bundle's fallback
/// fonts only carry a few CJK glyphs; this is what the Linux branch expects).
pub fn cjk_font_primary() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noto_cjk_ttc_uses_the_simplified_chinese_face() {
        // face 0 is Japanese (missing 「关」); face 2 is SC.
        assert_eq!(
            cjk_face_index("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc"),
            2
        );
        assert_eq!(
            cjk_face_index("/usr/share/fonts/wenquanyi/wqy-zenhei/wqy-zenhei.ttc"),
            0
        );
        assert_eq!(
            cjk_face_index("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
            0
        );
    }
}
