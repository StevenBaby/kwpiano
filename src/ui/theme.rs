use super::*;

// ----- music helpers --------------------------------------------------------

pub(super) fn note_name(n: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let octave = n as i32 / 12 - 1;
    format!("{}{}", NAMES[(n % 12) as usize], octave)
}

pub(super) fn note_freq(n: u8) -> f32 {
    440.0 * 2f32.powf((n as f32 - 69.0) / 12.0)
}

/// Current chord symbol from the sounding notes in the status snapshot, e.g.
/// "C", "Am", "F#m7", "G/B". Returns "—" when the notes do not form a chord
/// (and a bare pitch-class name for a single-note chord).
#[cfg(test)]
pub(super) fn chord_symbol(snap: &StatusSnapshot) -> String {
    chord_symbol_where(|n| snap.is_on(n))
}

/// Like [`chord_symbol`] but only considers notes selected by `visible`;
/// the info card passes the same visibility rule as the piano glow / ACTIVE
/// NOTES chips so the chord clears together with them.
pub(super) fn chord_symbol_where(visible: impl Fn(u8) -> bool) -> String {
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
    let bass = notes[0] % 12;
    let bass_name = KEY_NAMES[bass as usize];
    let distinct = pcs.iter().filter(|&&b| b).count();
    if distinct == 1 {
        return bass_name.to_string();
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
                let root_name = KEY_NAMES[root as usize];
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

pub(super) fn is_white(n: u8) -> bool {
    matches!(n % 12, 0 | 2 | 4 | 5 | 7 | 9 | 11)
}

/// Build egui font definitions; the 19 MB CJK system font is only read when
/// needed (Chinese UI) so English startup stays fast; English mode loads it
/// lazily after the first frame for fallback glyphs.
pub(super) fn build_fonts(include_cjk: bool) -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    if include_cjk {
        for path in [
            "C:/Windows/Fonts/msyh.ttc",
            "C:/Windows/Fonts/simhei.ttf",
            "C:/Windows/Fonts/Deng.ttf",
        ] {
            let t_read = std::time::Instant::now();
            if let Ok(bytes) = std::fs::read(path) {
                crate::log::log(format!(
                    "fonts: read {path} ({:.1} MB) in {:.1} ms",
                    bytes.len() as f64 / (1024.0 * 1024.0),
                    t_read.elapsed().as_secs_f64() * 1000.0
                ));
                fonts.font_data.insert(
                    "cjk".to_owned(),
                    Arc::new(egui::FontData::from_owned(bytes)),
                );
                for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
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
