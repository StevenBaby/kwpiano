use super::*;

// ----- music helpers --------------------------------------------------------

/// Notes with a sharp key signature use sharp spellings for the black keys
/// belonging to that key; other chromatic notes fall back to flats, except
/// F# which always stays F# (same convention as `KEY_NAMES`).
pub(super) fn accidental_names(key_fifths: i32) -> [&'static str; 12] {
    const SHARP_BASE: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    // Flat keys spell pitch class 6 as Gb; neutral/unknown uses F# (key
    // selector convention: flats except F#).
    const FLAT_BASE: [&str; 12] = [
        "C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B",
    ];
    const NEUTRAL_BASE: [&str; 12] = [
        "C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
    ];
    let f = key_fifths.clamp(-7, 7);
    let mut out = if f > 0 {
        SHARP_BASE
    } else if f < 0 {
        FLAT_BASE
    } else {
        NEUTRAL_BASE
    };
    // Extreme sharp keys: F# major has E#, C# major also has B#.
    if f >= 6 {
        out[5] = "E#";
    }
    if f >= 7 {
        out[0] = "B#";
    }
    // Extreme flat keys: Gb major has Cb, Cb major also has Fb.
    if f <= -6 {
        out[11] = "Cb";
    }
    if f <= -7 {
        out[4] = "Fb";
    }
    out
}

#[cfg(test)]
pub(super) fn note_name(n: u8) -> String {
    note_name_in_key(n, 0)
}

pub(super) fn note_name_in_key(n: u8, key_fifths: i32) -> String {
    let names = accidental_names(key_fifths);
    let name = names[(n % 12) as usize];
    let nat_pc: i32 = match name.as_bytes().first().copied().unwrap_or(b'C') {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        _ => 11,
    };
    let acc: i32 = match name.as_bytes().get(1).copied() {
        Some(b'#') => 1,
        Some(b'b') => -1,
        _ => 0,
    };
    // Octave follows the written letter (e.g. C4 = B#3, B4 = Cb5).
    let octave = (n as i32 - nat_pc - acc).div_euclid(12) - 1;
    format!("{name}{octave}")
}

/// Current chord symbol from the sounding notes in the status snapshot, e.g.
/// "C", "Am", "F#m7", "G/B". Returns "—" when the notes do not form a chord
/// (and a bare pitch-class name for a single-note chord).
#[cfg(test)]
pub(super) fn chord_symbol(snap: &StatusSnapshot) -> String {
    chord_symbol_where(|n| snap.is_on(n), 0)
}

/// Like [`chord_symbol`] but only considers notes selected by `visible`;
/// the info card passes the same visibility rule as the piano glow / ACTIVE
/// NOTES chips so the chord clears together with them. Chord root/bass names
/// follow the current key signature spelling.
pub(super) fn chord_symbol_where(visible: impl Fn(u8) -> bool, key_fifths: i32) -> String {
    let mut notes: Vec<u8> = Vec::new();
    for n in NOTE_MIN..=NOTE_MAX {
        if visible(n) {
            notes.push(n);
        }
    }
    if notes.is_empty() {
        return "—".to_string();
    }
    let mut pcs = [false; 12];
    for &n in &notes {
        pcs[(n % 12) as usize] = true;
    }
    let names = accidental_names(key_fifths);
    let bass = notes[0] % 12;
    let bass_name = names[bass as usize];
    let distinct = pcs.iter().filter(|&&b| b).count();
    if distinct == 1 {
        // A single pitch is not a chord.
        return "—".to_string();
    }
    // (suffix, intervals relative to root) — exact pitch-class-set matches.
    const TEMPLATES: [(&str, &[u8]); 13] = [
        ("", &[0, 4, 7]),
        ("m", &[0, 3, 7]),
        ("dim", &[0, 3, 6]),
        ("aug", &[0, 4, 8]),
        ("sus2", &[0, 2, 7]),
        ("sus4", &[0, 5, 7]),
        ("5", &[0, 7]),
        ("maj7", &[0, 4, 7, 11]),
        ("7", &[0, 4, 7, 10]),
        ("m7", &[0, 3, 7, 10]),
        ("m7b5", &[0, 3, 6, 10]),
        ("dim7", &[0, 3, 6, 9]),
        ("6", &[0, 4, 7, 9]),
    ];
    // Try the bass note as root first, then the other sounding pitch classes.
    let mut roots = vec![bass];
    for pc in 0..12u8 {
        if pc != bass && pcs[pc as usize] {
            roots.push(pc);
        }
    }
    for root in roots {
        let mut rel: Vec<u8> = Vec::new();
        for i in 0..12u8 {
            if pcs[((root + i) % 12) as usize] {
                rel.push(i);
            }
        }
        for (suffix, tpl) in TEMPLATES.iter() {
            if rel.len() == tpl.len() && tpl.iter().all(|i| rel.contains(i)) {
                let root_name = names[root as usize];
                return if root == bass {
                    format!("{root_name}{suffix}")
                } else {
                    format!("{root_name}{suffix}/{bass_name}")
                };
            }
        }
    }
    "—".to_string()
}

fn pitch_class_of(letter: u8, accidental: Option<u8>) -> Option<i32> {
    let base = match letter {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return None,
    };
    Some(match accidental {
        Some(b'#') => (base + 1) % 12,
        Some(b'b') => (base + 11) % 12,
        _ => base,
    })
}

fn parse_pitch_prefix(s: &str) -> Option<(i32, &str)> {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let pc = pitch_class_of(
        bytes[0],
        bytes.get(1).copied().filter(|b| *b == b'#' || *b == b'b'),
    )?;
    let used = if bytes.get(1).is_some_and(|b| *b == b'#' || *b == b'b') {
        2
    } else {
        1
    };
    Some((pc, &s[used..]))
}

fn roman_base(offset: i32) -> &'static str {
    match offset.rem_euclid(12) {
        0 => "I",
        1 => "bII",
        2 => "II",
        3 => "bIII",
        4 => "III",
        5 => "IV",
        6 => "#IV",
        7 => "V",
        8 => "bVI",
        9 => "VI",
        10 => "bVII",
        _ => "VII",
    }
}

fn lower_roman(s: &str) -> String {
    let cut = s
        .char_indices()
        .find(|(_, c)| *c != '#' && *c != 'b')
        .map(|(i, _)| i)
        .unwrap_or(s.len());
    format!("{}{}", &s[..cut], &s[cut..].to_ascii_lowercase())
}

/// Convert a chord symbol ("C", "Am7", "G/B", "F#dim") to a Roman-numeral
/// degree relative to the selected key (C major: I, vi7, V/iii, #iv° ...).
pub(super) fn chord_degree(symbol: &str, key_sig: i32) -> String {
    let (slash_rest, bass) = match symbol.split_once('/') {
        Some((a, b)) => (a, Some(b)),
        None => (symbol, None),
    };
    let Some((root_pc, suffix)) = parse_pitch_prefix(slash_rest) else {
        return symbol.to_string();
    };
    // key_sig follows KEY_NAMES order (0 = C, 1 = Db, 2 = D ... 11 = B).
    let key_pc = match key_sig.rem_euclid(12) {
        0 => 0,
        1 => 1,
        2 => 2,
        3 => 3,
        4 => 4,
        5 => 5,
        6 => 6,
        7 => 7,
        8 => 8,
        9 => 9,
        10 => 10,
        _ => 11,
    };
    let offset = (root_pc - key_pc).rem_euclid(12);
    let base = roman_base(offset);
    let minor = (suffix.starts_with('m') && !suffix.starts_with("maj"))
        || suffix.starts_with("dim")
        || suffix == "m7b5";
    let roman = if minor {
        lower_roman(base)
    } else {
        base.to_string()
    };
    let suffix_out = match suffix {
        "" | "m" => "",
        "m7" | "7" => "7",
        "maj7" => "maj7",
        "m7b5" => "ø7",
        "dim" => "°",
        "dim7" => "°7",
        "aug" => "+",
        "6" => "6",
        "sus2" => "sus2",
        "sus4" => "sus4",
        "5" => "5",
        other => other,
    };
    let mut out = format!("{roman}{suffix_out}");
    if let Some(bass_str) = bass
        && let Some((bass_pc, _)) = parse_pitch_prefix(bass_str)
    {
        let boff = (bass_pc - key_pc).rem_euclid(12);
        let bbase = roman_base(boff);
        // Diatonic bass quality in a major key: ii, iii, vi minor; vii dim.
        let bass_roman = match boff {
            2 | 4 | 9 => lower_roman(bbase),
            11 => format!("{}°", lower_roman(bbase)),
            _ => bbase.to_string(),
        };
        out.push('/');
        out.push_str(&bass_roman);
    }
    out
}

pub(super) fn is_white(n: u8) -> bool {
    matches!(n % 12, 0 | 2 | 4 | 5 | 7 | 9 | 11)
}

/// Build egui font definitions; the 19 MB CJK system font is only read when
/// needed (Chinese UI) so English startup stays fast; English mode loads it
/// lazily after the first frame for fallback glyphs.
pub(super) fn build_fonts(include_cjk: bool) -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    if include_cjk {
        for path in crate::os::fonts::cjk_font_candidates() {
            let t_read = std::time::Instant::now();
            if let Ok(bytes) = std::fs::read(&path) {
                crate::log::log(format!(
                    "fonts: read {path} ({:.1} MB) in {:.1} ms",
                    bytes.len() as f64 / (1024.0 * 1024.0),
                    t_read.elapsed().as_secs_f64() * 1000.0
                ));
                let face = crate::os::fonts::cjk_face_index(&path);
                fonts.font_data.insert(
                    "cjk".to_owned(),
                    Arc::new(egui::FontData::from_blob(Arc::new(bytes), face)),
                );
                for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                    // Keep the bundled Latin fonts primary and use the system
                    // CJK font only as fallback (matches pre-port UI metrics).
                    fonts
                        .families
                        .entry(family)
                        .or_default()
                        .push("cjk".to_owned());
                }
                break;
            }
        }
    }
    fonts
}

#[cfg(test)]
pub(super) fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(build_fonts(true));
}

pub(super) fn install_fonts_for_lang(ctx: &egui::Context, lang: UiLang) {
    ctx.set_fonts(build_fonts(lang == UiLang::Zh));
}

pub(super) fn install_style(ctx: &egui::Context) {
    for (theme, pal) in [
        (egui::Theme::Dark, Palette::dark()),
        (egui::Theme::Light, Palette::light()),
    ] {
        let is_dark = matches!(theme, egui::Theme::Dark);
        let mut visuals = if is_dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.panel_fill = pal.bg;
        visuals.window_fill = pal.panel;
        visuals.override_text_color = Some(pal.text);
        visuals.widgets.noninteractive.bg_fill = pal.panel;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.border);
        visuals.widgets.inactive.bg_fill = if is_dark {
            Color32::from_rgb(0x19, 0x1e, 0x28)
        } else {
            Color32::from_rgb(0xe4, 0xe9, 0xf1)
        };
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.border);
        visuals.widgets.hovered.bg_fill = if is_dark {
            Color32::from_rgb(0x23, 0x29, 0x37)
        } else {
            Color32::from_rgb(0xd8, 0xe0, 0xec)
        };
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, rgba(pal.accent, 200));
        visuals.widgets.active.bg_fill = if is_dark {
            Color32::from_rgb(0x2c, 0x33, 0x44)
        } else {
            Color32::from_rgb(0xcc, 0xd6, 0xe5)
        };
        visuals.selection.bg_fill = rgba(pal.accent, 90);
        ctx.set_visuals_of(theme, visuals);
    }

    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        ctx.style_mut_of(theme, |style| {
            style.spacing.item_spacing = Vec2::new(8.0, 8.0);
            style.spacing.button_padding = Vec2::new(10.0, 6.0);
            style.text_styles.insert(
                egui::TextStyle::Body,
                FontId::new(13.0, egui::FontFamily::Proportional),
            );
            style.text_styles.insert(
                egui::TextStyle::Button,
                FontId::new(12.5, egui::FontFamily::Proportional),
            );
            style.text_styles.insert(
                egui::TextStyle::Small,
                FontId::new(11.0, egui::FontFamily::Proportional),
            );
        });
    }
}

pub(super) fn rgba(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub(super) fn mix_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        l(a.r(), b.r()),
        l(a.g(), b.g()),
        l(a.b(), b.b()),
        l(a.a(), b.a()),
    )
}

pub(super) fn cr_u(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

pub(super) fn cr(v: f32) -> CornerRadius {
    CornerRadius::same(cr_u(v))
}

/// Soft halo made of a few plain rounded rectangles instead of egui's
/// blurred rect shape. Epaint's `blur_width` tessellation is extremely
/// expensive per frame (each glowing key cost milliseconds of CPU at 60 fps);
/// stacked rounded rects with falling alpha look similar and cost almost
/// nothing.
pub(super) fn soft_glow(
    p: &egui::Painter,
    rect: Rect,
    radius: f32,
    color: Color32,
    spread: f32,
    quality: GraphicsQuality,
) {
    if quality == GraphicsQuality::Low {
        return;
    }
    let a = color.a() as f32;
    if a <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let c = |alpha: f32| {
        Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            alpha.round().clamp(0.0, 255.0) as u8,
        )
    };
    if quality == GraphicsQuality::High {
        // Outer faint layer, middle layer, then the core.
        p.rect_filled(rect.expand(spread), cr(radius + spread * 0.6), c(a * 0.20));
        p.rect_filled(
            rect.expand(spread * 0.55),
            cr(radius + spread * 0.35),
            c(a * 0.32),
        );
        p.rect_filled(rect, cr(radius), c(a * 0.55));
    } else {
        // Medium: two layers only.
        p.rect_filled(
            rect.expand(spread * 0.5),
            cr(radius + spread * 0.3),
            c(a * 0.30),
        );
        p.rect_filled(rect, cr(radius), c(a * 0.55));
    }
}

/// Top-left position (monitor space, points) that centers a `w × h` inner-size window
/// (plus an approx. title bar) on the current (main) viewport.
pub(super) fn centered_viewport_pos(ctx: &egui::Context, w: f32, h: f32) -> Option<egui::Pos2> {
    // Calibrated window chrome for Win11 (measured against the real window rects):
    // ~13 px frame borders, and ~60 px total vertical allowance.
    let frame_w = 13.0;
    let title_h = 60.0;
    ctx.input(|i| {
        let v = i.viewport();
        v.outer_rect.or(v.inner_rect).map(|r| {
            let c = r.center();
            egui::Pos2::new(c.x - (w + frame_w) * 0.5, c.y - (h + title_h) * 0.5)
        })
    })
}

/// Shared taskbar/title-bar icon for secondary viewports (settings, log, VST
/// plug-in manager). Built once and reference-counted so per-frame builders do
/// not duplicate the RGBA buffer.
pub(super) fn app_icon() -> std::sync::Arc<egui::IconData> {
    static ICON: std::sync::OnceLock<std::sync::Arc<egui::IconData>> = std::sync::OnceLock::new();
    ICON.get_or_init(|| {
        std::sync::Arc::new(egui::IconData {
            rgba: include_bytes!("../icon.rgba").to_vec(),
            width: 512,
            height: 512,
        })
    })
    .clone()
}

// ----- palettes & keycap colours --------------------------------------------

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub(super) bg: Color32,
    pub(super) panel: Color32,
    pub(super) border: Color32,
    pub(super) grid: Color32,
    pub(super) text: Color32,
    pub(super) dim: Color32,
    pub(super) accent: Color32,
    pub(super) blue: Color32,
    pub(super) green: Color32,
    pub(super) purple: Color32,
    pub(super) red: Color32,
}

impl Palette {
    pub(super) const fn dark() -> Self {
        Self {
            bg: Color32::from_rgb(0x0a, 0x0c, 0x11),
            panel: Color32::from_rgb(0x12, 0x15, 0x1d),
            border: Color32::from_rgb(0x22, 0x27, 0x33),
            grid: Color32::from_rgb(0x1b, 0x20, 0x2b),
            text: Color32::from_rgb(0xe8, 0xec, 0xf4),
            dim: Color32::from_rgb(0x5e, 0x68, 0x7a),
            accent: Color32::from_rgb(0x2b, 0x7f, 0xff),
            blue: Color32::from_rgb(0x21, 0x85, 0xd0),
            green: Color32::from_rgb(0x21, 0xba, 0x45),
            purple: Color32::from_rgb(0xa3, 0x33, 0xc8),
            red: Color32::from_rgb(0xdb, 0x28, 0x28),
        }
    }

    pub(super) const fn light() -> Self {
        Self {
            bg: Color32::from_rgb(0xed, 0xf0, 0xf5),
            panel: Color32::from_rgb(0xff, 0xff, 0xff),
            border: Color32::from_rgb(0xd0, 0xd7, 0xe2),
            grid: Color32::from_rgb(0xe3, 0xe8, 0xf0),
            text: Color32::from_rgb(0x17, 0x1d, 0x2a),
            dim: Color32::from_rgb(0x7b, 0x86, 0x99),
            accent: Color32::from_rgb(0x1f, 0x6f, 0xeb),
            blue: Color32::from_rgb(0x1c, 0x7e, 0xd6),
            green: Color32::from_rgb(0x18, 0x9a, 0x3f),
            purple: Color32::from_rgb(0x8e, 0x44, 0xad),
            red: Color32::from_rgb(0xd9, 0x30, 0x25),
        }
    }

    /// Cross-fade between two palettes (t = 0 → a, t = 1 → b).
    pub(super) fn mix(a: &Palette, b: &Palette, t: f32) -> Self {
        Self {
            bg: mix_color(a.bg, b.bg, t),
            panel: mix_color(a.panel, b.panel, t),
            border: mix_color(a.border, b.border, t),
            grid: mix_color(a.grid, b.grid, t),
            text: mix_color(a.text, b.text, t),
            dim: mix_color(a.dim, b.dim, t),
            accent: mix_color(a.accent, b.accent, t),
            blue: mix_color(a.blue, b.blue, t),
            green: mix_color(a.green, b.green, t),
            purple: mix_color(a.purple, b.purple, t),
            red: mix_color(a.red, b.red, t),
        }
    }
}

/// Keycap colours for the layout panel, light and dark theme variants.
pub(super) struct KeyColors {
    pub(super) face_white: Color32,
    pub(super) side_white: Color32,
    pub(super) border_white: Color32,
    pub(super) text_white: Color32,
    pub(super) label_white: Color32,
    pub(super) face_black: Color32,
    pub(super) side_black: Color32,
    pub(super) border_black: Color32,
    pub(super) text_black: Color32,
    pub(super) label_black: Color32,
    pub(super) face_fn: Color32,
    pub(super) side_fn: Color32,
    pub(super) border_fn: Color32,
    pub(super) text_fn: Color32,
    pub(super) face_blank: Color32,
    pub(super) side_blank: Color32,
    pub(super) border_blank: Color32,
    pub(super) label_blank: Color32,
}

impl KeyColors {
    pub(super) fn for_theme(dark: bool) -> Self {
        if dark {
            Self {
                face_white: Color32::from_rgb(0xe9, 0xed, 0xf4),
                side_white: Color32::from_rgb(0xae, 0xb7, 0xc6),
                border_white: Color32::from_rgb(0x98, 0xa3, 0xb5),
                text_white: Color32::from_rgb(0x14, 0x1a, 0x24),
                label_white: Color32::from_rgb(0x6f, 0x7a, 0x8c),
                face_black: Color32::from_rgb(0x23, 0x29, 0x36),
                side_black: Color32::from_rgb(0x06, 0x08, 0x0c),
                border_black: Color32::from_rgb(0x0a, 0x0d, 0x13),
                text_black: Color32::from_rgb(0xe9, 0xed, 0xf4),
                label_black: Color32::from_rgb(0x8b, 0x95, 0xa6),
                face_fn: Color32::from_rgb(0x1b, 0x20, 0x2b),
                side_fn: Color32::from_rgb(0x0b, 0x0e, 0x15),
                border_fn: Color32::from_rgb(0x2c, 0x35, 0x45),
                text_fn: Color32::from_rgb(0xc8, 0xd1, 0xe0),
                face_blank: Color32::from_rgb(0x14, 0x18, 0x21),
                side_blank: Color32::from_rgb(0x0a, 0x0d, 0x13),
                border_blank: Color32::from_rgb(0x1e, 0x24, 0x30),
                label_blank: Color32::from_rgb(0x4c, 0x55, 0x65),
            }
        } else {
            Self {
                face_white: Color32::from_rgb(0xff, 0xff, 0xff),
                side_white: Color32::from_rgb(0xc4, 0xce, 0xdd),
                border_white: Color32::from_rgb(0xc3, 0xcb, 0xd8),
                text_white: Color32::from_rgb(0x1b, 0x22, 0x30),
                label_white: Color32::from_rgb(0x8b, 0x95, 0xa6),
                face_black: Color32::from_rgb(0x23, 0x29, 0x36),
                side_black: Color32::from_rgb(0x0b, 0x0e, 0x15),
                border_black: Color32::from_rgb(0x0a, 0x0c, 0x12),
                text_black: Color32::from_rgb(0xef, 0xf3, 0xf9),
                label_black: Color32::from_rgb(0x9a, 0xa4, 0xb5),
                face_fn: Color32::from_rgb(0xe8, 0xee, 0xf8),
                side_fn: Color32::from_rgb(0xc3, 0xcf, 0xe2),
                border_fn: Color32::from_rgb(0xbb, 0xc9, 0xdf),
                text_fn: Color32::from_rgb(0x2a, 0x36, 0x48),
                face_blank: Color32::from_rgb(0xf1, 0xf4, 0xf9),
                side_blank: Color32::from_rgb(0xd9, 0xe0, 0xea),
                border_blank: Color32::from_rgb(0xdf, 0xe5, 0xee),
                label_blank: Color32::from_rgb(0xa7, 0xb0, 0xbf),
            }
        }
    }
}

pub(super) fn temperament_name(t: Temperament, lang: UiLang) -> &'static str {
    match (t, lang) {
        (Temperament::Equal, UiLang::Zh) => "十二平均律",
        (Temperament::Equal, UiLang::En) => "Equal temperament",
        (Temperament::Pythagorean, UiLang::Zh) => "五度相生律",
        (Temperament::Pythagorean, UiLang::En) => "Pythagorean",
        (Temperament::Just, UiLang::Zh) => "纯律",
        (Temperament::Just, UiLang::En) => "Just intonation",
        (Temperament::QuarterMeantone, UiLang::Zh) => "四分之一音差中庸律",
        (Temperament::QuarterMeantone, UiLang::En) => "Quarter-comma meantone",
        (Temperament::SixthMeantone, UiLang::Zh) => "六分之一音差中庸律",
        (Temperament::SixthMeantone, UiLang::En) => "Sixth-comma meantone",
        (Temperament::Werckmeister3, UiLang::Zh) => "威克迈斯特 III",
        (Temperament::Werckmeister3, UiLang::En) => "Werckmeister III",
        (Temperament::Kirnberger3, UiLang::Zh) => "基恩贝格 III",
        (Temperament::Kirnberger3, UiLang::En) => "Kirnberger III",
        (Temperament::Vallotti, UiLang::Zh) => "瓦洛蒂",
        (Temperament::Vallotti, UiLang::En) => "Vallotti",
        (Temperament::Young2, UiLang::Zh) => "杨氏 II",
        (Temperament::Young2, UiLang::En) => "Young II",
    }
}

fn rgb_to_hsv(c: Color32) -> (f32, f32, f32) {
    let r = c.r() as f32 / 255.0;
    let g = c.g() as f32 / 255.0;
    let b = c.b() as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d <= 1e-6 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        (((b - r) / d) + 2.0) / 6.0
    } else {
        (((r - g) / d) + 4.0) / 6.0
    };
    let s = if max <= 1e-6 { 0.0 } else { d / max };
    (h, s, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Color32 {
    let h = h.rem_euclid(1.0) * 6.0;
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let i = h.floor() as i32;
    let f = h - h.floor();
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    Color32::from_rgb(
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8,
    )
}

/// Treat a configured channel colour as a guide: lift it for dark themes and
/// deepen/saturate it for light themes so it stays legible against the panel.
pub(super) fn adapt_theme_color(c: Color32, dark: bool) -> Color32 {
    let (h, s, v) = rgb_to_hsv(c);
    if dark {
        hsv_to_rgb(h, (s * 1.05).min(1.0), v.max(0.82))
    } else {
        hsv_to_rgb(h, (s * 1.08).min(1.0), (v * 0.80).min(0.82))
    }
}

/// Velocity adaptation of a theme-adapted channel colour: dark themes dim to
/// vivid with velocity; light themes go from pale to deep/saturated.
pub(super) fn adapt_velocity_color(base: Color32, vel_a: f32, dark: bool) -> Color32 {
    let (h, s, v) = rgb_to_hsv(base);
    let t = vel_a.clamp(0.0, 1.0);
    if dark {
        let v2 = v * (0.45 + 0.55 * t);
        let s2 = (s * (0.72 + 0.28 * t)).min(1.0);
        hsv_to_rgb(h, s2, v2)
    } else {
        let v2 = (v * (1.10 - 0.22 * t)).min(1.0);
        let s2 = (s * (0.45 + 0.55 * t)).min(1.0);
        hsv_to_rgb(h, s2, v2)
    }
}

impl kwp {
    /// Guide colour exactly as configured by the user.
    pub(super) fn channel_guide_color(&self, ch: i8) -> Color32 {
        match ch {
            -2 => self.channel_colors[0],
            -1 => self.channel_colors[1],
            0 => self.channel_colors[2],
            _ => self.channel_colors[3],
        }
    }

    /// Theme-adapted colour for a logical channel: -2 all merged, -1 MIDI,
    /// 0 left, 1 right.
    pub(super) fn channel_color(&self, ch: i8) -> Color32 {
        adapt_theme_color(self.channel_guide_color(ch), self.dark)
    }

    /// Velocity/theme-adapted highlight colour for a channel's white keys,
    /// active-note chips, piano strips and glows.
    pub(super) fn velocity_color(&self, base: Color32, vel_a: f32) -> Color32 {
        adapt_velocity_color(base, vel_a, self.dark)
    }
}
