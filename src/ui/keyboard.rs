use super::*;

/// Lay out the selected on-screen keyboard inside `area` and fill `out`.
/// Returns the unit size `u` (one keycap column); note text scales with it.
pub(super) fn build_layout(
    area: Rect,
    octaves: [i32; crate::keys::CHANNELS],
    key_sig: i32,
    layout: KeyboardLayout,
    keymap: &KeyMap,
    out: &mut Vec<LayoutKey>,
) -> f32 {
    match layout {
        KeyboardLayout::Compact61 => build_compact61(area, octaves, key_sig, keymap, out),
        KeyboardLayout::Full104 => build_full104(area, octaves, key_sig, keymap, out),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn push_keycap(
    out: &mut Vec<LayoutKey>,
    ox: f32,
    oy: f32,
    u: f32,
    ch: f32,
    gap_x: f32,
    x_u: f32,
    y_u: f32,
    def: &KeyDef,
    octaves: [i32; crate::keys::CHANNELS],
    key_sig: i32,
    keymap: &KeyMap,
) {
    let krect = Rect::from_min_size(
        Pos2::new(ox + x_u * u + gap_x * 0.5, oy + y_u * u),
        Vec2::new(
            def.w * u - gap_x,
            def.h * ch + (def.h - 1.0) * (KEY_ROW_GAP * u),
        ),
    );
    let note = match keymap.note_info(def.vk) {
        Some((off, ch)) => {
            let oct = octaves.get(ch as usize).copied().unwrap_or(0);
            let n = 60 + oct * 12 + off + key_semitones(key_sig);
            if (NOTE_MIN as i32..=NOTE_MAX as i32).contains(&n) {
                Some(n as u8)
            } else {
                None
            }
        }
        None => None,
    };
    out.push(LayoutKey {
        note,
        channel: None,
        func: keymap.func(def.vk),
        rect: krect,
        label: def.label,
        vk: def.vk,
    });
}

/// 60 % ANSI keyboard, 15 units wide, 5 rows.
pub(super) fn build_compact61(
    area: Rect,
    octaves: [i32; crate::keys::CHANNELS],
    key_sig: i32,
    keymap: &KeyMap,
    out: &mut Vec<LayoutKey>,
) -> f32 {
    const ROWS: usize = 5;
    let total_h_u = ROWS as f32 * KEY_ROW_H + (ROWS as f32 - 1.0) * KEY_ROW_GAP;
    let u = (area.width() / COMPACT_UNITS).min(area.height() / total_h_u);
    let gap_x = u * 0.08;
    let ch = u * KEY_ROW_H;
    let row_pitch = KEY_ROW_H + KEY_ROW_GAP;
    let total_w = u * COMPACT_UNITS;
    let total_h = total_h_u * u;
    let ox = area.left() + (area.width() - total_w) * 0.5;
    let oy = area.top() + (area.height() - total_h) * 0.5;

    out.clear();
    for (r, row) in KEY_ROWS.iter().enumerate() {
        let y_u = r as f32 * row_pitch;
        let mut col = 0.0f32;
        for def in row.iter() {
            push_keycap(
                out, ox, oy, u, ch, gap_x, col, y_u, def, octaves, key_sig, keymap,
            );
            col += def.w;
        }
    }
    u
}

/// Standard full-size 104-key ANSI keyboard, 22.4 units wide, 6 rows:
/// function row on top, 15-unit main block, navigation cluster and numpad.
pub(super) fn build_full104(
    area: Rect,
    octaves: [i32; crate::keys::CHANNELS],
    key_sig: i32,
    keymap: &KeyMap,
    out: &mut Vec<LayoutKey>,
) -> f32 {
    let total_h_u = 6.0 * KEY_ROW_H + 4.0 * KEY_ROW_GAP + KEY_F_GAP;
    let u = (area.width() / FULL_UNITS).min(area.height() / total_h_u);
    let gap_x = u * 0.08;
    let ch = u * KEY_ROW_H;
    let row_pitch = KEY_ROW_H + KEY_ROW_GAP;
    let main_y = |r: f32| KEY_ROW_H + KEY_F_GAP + r * row_pitch;
    let total_w = u * FULL_UNITS;
    let total_h = total_h_u * u;
    let ox = area.left() + (area.width() - total_w) * 0.5;
    let oy = area.top() + (area.height() - total_h) * 0.5;

    out.clear();
    for (r, row) in KEY_ROWS.iter().enumerate() {
        let y_u = main_y(r as f32);
        let mut col = 0.0f32;
        for def in row.iter() {
            push_keycap(
                out, ox, oy, u, ch, gap_x, col, y_u, def, octaves, key_sig, keymap,
            );
            col += def.w;
        }
    }
    for &(x_u, row, ref def) in FULL_EXTRA {
        let y_u = if row < 0.0 { 0.0 } else { main_y(row) };
        push_keycap(
            out, ox, oy, u, ch, gap_x, x_u, y_u, def, octaves, key_sig, keymap,
        );
    }
    u
}

/// Lay out the 88 piano keys (A0..C8) inside `area`: 52 white keys first, then the
/// 36 black keys on top (so a hit test can check black keys first).
pub(super) fn build_piano(area: Rect, out: &mut Vec<PianoKey>) {
    out.clear();
    if area.width() < 50.0 || area.height() < 30.0 {
        return;
    }
    let gap = (area.width() / 52.0 * 0.06).max(1.0);
    let ww = area.width() / 52.0;
    let mut wi = 0usize;
    for n in NOTE_MIN..=NOTE_MAX {
        if is_white(n) {
            let x0 = area.left() + wi as f32 * ww + gap * 0.5;
            let x1 = area.left() + (wi + 1) as f32 * ww - gap * 0.5;
            out.push(PianoKey {
                note: n,
                rect: Rect::from_min_max(Pos2::new(x0, area.top()), Pos2::new(x1, area.bottom())),
                black: false,
            });
            wi += 1;
        }
    }
    let bw = ww * (13.7 / 23.5); // real black key width 13.7 mm vs 23.5 mm white pitch
    let bh = area.height() * (95.0 / 150.0); // real black key visible length 95 mm vs 150 mm white key
    let mut whites_before = 0usize;
    for n in NOTE_MIN..=NOTE_MAX {
        if is_white(n) {
            whites_before += 1;
            continue;
        }
        let center = area.left() + whites_before as f32 * ww;
        out.push(PianoKey {
            note: n,
            rect: Rect::from_min_max(
                Pos2::new(center - bw * 0.5, area.top()),
                Pos2::new(center + bw * 0.5, area.top() + bh),
            ),
            black: true,
        });
    }
}

/// Volume slider: a chunky blue knob carrying the numeric value (0..=100) in
/// white inside it, on a track that is inset by the knob radius + halo so the
/// knob and its glow never spill outside the widget at 0 % or 100 %. `value` is
/// the stored 0.0..=1.0 volume; `scale` sizes the widget for the UI scale and
/// `knob_scale` lets the compact header version use a smaller knob.
/// 简谱首调唱名 relative to the chosen key: (degree text with chromatic accidentals, octave
/// number where the tonic in octave 4 = octave 4). With tonic = C4 (60) this is
/// 1 2 3 4 5 6 7 for C major; for e.g. D (62) D4 prints as 1, E4 as 2, F#4
/// as 3, C#4 as 7 with a dot below.
pub(super) fn jianpu_label(note: u8, tonic: i32) -> (&'static str, i32) {
    const DEG: [&str; 12] = [
        "1", "#1", "2", "b3", "3", "4", "#4", "5", "b6", "6", "b7", "7",
    ];
    let r = note as i32 - tonic;
    (DEG[r.rem_euclid(12) as usize], r.div_euclid(12) + 4)
}

/// Solfège syllable relative to `tonic`: movable-do (唱名) uses the selected
/// key tonic, fixed-do (固定唱名) always uses C4 (60) where C = Do.
pub(super) fn solfege_label(note: u8, tonic: i32) -> (&'static str, i32) {
    const SOLFEGE: [&str; 12] = [
        "Do", "#Do", "Re", "bMi", "Mi", "Fa", "#Fa", "Sol", "bLa", "La", "bSi", "Si",
    ];
    let r = note as i32 - tonic;
    (SOLFEGE[r.rem_euclid(12) as usize], r.div_euclid(12) + 4)
}

/// Caption for an on-screen function keycap (F5–F8 octave, F9–F12 velocity on
/// the left / right hand, Esc sustain).
pub(super) fn func_text(f: KeyFunc, lang: UiLang) -> &'static str {
    match (f.kind, f.ch) {
        (FuncKind::KeyUp, _) => lang.pick("调+", "Key+"),
        (FuncKind::KeyDown, _) => lang.pick("调−", "Key−"),
        (FuncKind::OctUp, 0) => lang.pick("左八+", "L Oct+"),
        (FuncKind::OctUp, _) => lang.pick("右八+", "R Oct+"),
        (FuncKind::OctDown, 0) => lang.pick("左八−", "L Oct−"),
        (FuncKind::OctDown, _) => lang.pick("右八−", "R Oct−"),
        (FuncKind::VelUp, 0) => lang.pick("左力+", "L Vel+"),
        (FuncKind::VelUp, _) => lang.pick("右力+", "R Vel+"),
        (FuncKind::VelDown, 0) => lang.pick("左力−", "L Vel−"),
        (FuncKind::VelDown, _) => lang.pick("右力−", "R Vel−"),
        (FuncKind::GroupUp, _) => lang.pick("组+", "Grp+"),
        (FuncKind::GroupDown, _) => lang.pick("组−", "Grp−"),
        (FuncKind::GroupSet, _) => lang.pick("组", "Grp"),
        (FuncKind::Play, _) => lang.pick("播放", "Play"),
        (FuncKind::Pause, _) => lang.pick("暂停", "Pause"),
        (FuncKind::Record, _) => lang.pick("录音", "Rec"),
        (FuncKind::Stop, _) => lang.pick("停止", "Stop"),
        (FuncKind::PlayPause, _) => lang.pick("播/暂", "Ply/Pse"),
        (FuncKind::RecordStop, _) => lang.pick("录/停", "Rec/Stp"),
        (FuncKind::Sustain, _) => lang.pick("踏板", "Pedal"),
        (FuncKind::SustainSwitch, _) => lang.pick("延切", "SusSw"),
    }
}
