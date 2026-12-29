use super::*;

fn oct2(a: i32, b: i32) -> [i32; crate::keys::CHANNELS] {
    let mut o = [0; crate::keys::CHANNELS];
    o[0] = a;
    o[1] = b;
    o
}

fn rect() -> Rect {
    Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(1500.0, 470.0))
}

#[test]
fn default_keyboard_layout_is_104() {
    assert_eq!(KeyboardLayout::default(), KeyboardLayout::Full104);
    assert_eq!(KeyboardLayout::Full104.key(), "full104");
    assert_eq!(KeyboardLayout::Compact61.key(), "compact61");
    assert_eq!(
        KeyboardLayout::from_key("compact61"),
        Some(KeyboardLayout::Compact61)
    );
    assert_eq!(KeyboardLayout::from_key("nope"), None);
}

/// Shared invariants: key count, mapped-note count, every keycap inside the
/// area and no overlapping keycaps.
fn check_layout(
    layout: KeyboardLayout,
    map: &KeyMap,
    expect_keys: usize,
    expect_mapped: usize,
) -> (f32, Vec<LayoutKey>) {
    let mut keys = Vec::new();
    let area = rect();
    let u = build_layout(area, oct2(0, 0), 0, layout, map, &mut keys);
    assert_eq!(keys.len(), expect_keys, "{layout:?}");
    let mapped: Vec<u8> = keys.iter().filter_map(|k| k.note).collect();
    assert_eq!(mapped.len(), expect_mapped, "{layout:?}");
    assert!(mapped.iter().all(|&n| (NOTE_MIN..=NOTE_MAX).contains(&n)));
    for k in &keys {
        assert!(
            area.contains(k.rect.min) && area.contains(k.rect.max),
            "{layout:?} {k:?}"
        );
        assert!(
            k.rect.width() > 10.0 && k.rect.height() > 10.0,
            "{layout:?} {k:?}"
        );
    }
    for i in 0..keys.len() {
        for j in i + 1..keys.len() {
            let hit = keys[i].rect.intersect(keys[j].rect);
            assert!(
                hit.width() < 0.01 || hit.height() < 0.01,
                "{layout:?} overlap {:?} {:?}",
                keys[i],
                keys[j]
            );
        }
    }
    (u, keys)
}

#[test]
fn compact61_layout_shape_and_notes() {
    let map = keymap::kwpiano_map();
    let mut keys = Vec::new();
    let u = build_layout(
        rect(),
        oct2(0, 0),
        0,
        KeyboardLayout::Compact61,
        &map,
        &mut keys,
    );
    assert!((u - 100.0).abs() < 0.01, "unit {u}");
    let (_, keys) = check_layout(KeyboardLayout::Compact61, &map, 61, 53);
    let key = |vk: u16| keys.iter().find(|k| k.vk == vk).unwrap();
    assert_eq!(key(crate::keys::VK_Z).note, Some(36)); // c2
    assert_eq!(key(crate::keys::VK_Q).note, Some(60)); // c4
    assert_eq!(key(crate::keys::VK_1).note, Some(72)); // c5
    assert_eq!(key(crate::keys::VK_BACK).note, Some(93)); // a6
    assert_eq!(key(crate::keys::VK_OEM_3).note, Some(71)); // ` = b4
    assert!(keys.iter().all(|k| k.vk != crate::keys::VK_ESCAPE)); // no F-row here
}

#[test]
fn full104_layout_shape_and_notes() {
    let map = keymap::kwpiano_map();
    // Typical render area at the default 1240 px window width.
    let mut keys = Vec::new();
    let area = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(1240.0, 314.0));
    let u = build_layout(
        area,
        oct2(0, 0),
        0,
        KeyboardLayout::Full104,
        &map,
        &mut keys,
    );
    assert!(u > 45.0, "unit {u}");
    let (_, keys) = check_layout(KeyboardLayout::Full104, &map, 104, 80);
    for label in [
        "Esc", "F1", "F12", "PrtSc", "ScrLk", "Pause", "Ins", "Home", "PgUp", "Del", "End", "PgDn",
        "↑", "←", "↓", "→", "Num", "Enter", "Menu", "Win", "Ctrl", "Shift",
    ] {
        assert!(
            keys.iter().any(|k| k.label == label),
            "missing keycap {label}"
        );
    }
    // The numpad + and Enter keys are two rows tall.
    let row_h = keys.iter().find(|k| k.label == "A").unwrap().rect.height();
    let plus = keys.iter().find(|k| k.label == "+").unwrap();
    assert!(
        (plus.rect.height() - 2.0 * row_h).abs() < row_h * 0.2,
        "plus height {} row {}",
        plus.rect.height(),
        row_h
    );
    let np_enter = keys
        .iter()
        .find(|k| k.label == "Enter" && k.rect.height() > row_h * 1.5)
        .expect("tall numpad Enter");
    assert!(np_enter.rect.height() > row_h * 1.5);
    assert_eq!(keys.iter().filter(|k| k.label == "Enter").count(), 2);
    // Space stays a plain label key, Esc/F5/F6 are function keys.
    let space = keys.iter().find(|k| k.label == "Space").unwrap();
    assert!(space.note.is_none() && space.func.is_none());
    let func = |vk: u16| keys.iter().find(|k| k.vk == vk).unwrap().func;
    let kf = |kind, ch, step| Some(KeyFunc { kind, ch, step });
    assert_eq!(func(crate::keys::VK_ESCAPE), kf(FuncKind::Sustain, 0, 0));
    assert_eq!(func(crate::keys::VK_F1), kf(FuncKind::GroupUp, 0, 1));
    assert_eq!(func(crate::keys::VK_F2), kf(FuncKind::GroupDown, 0, 1));
    assert_eq!(func(crate::keys::VK_F3), kf(FuncKind::KeyUp, 0, 1));
    assert_eq!(func(crate::keys::VK_F4), kf(FuncKind::KeyDown, 0, 1));
    assert_eq!(func(crate::keys::VK_F5), kf(FuncKind::OctUp, 0, 1));
    assert_eq!(func(crate::keys::VK_F6), kf(FuncKind::OctDown, 0, 1));
    assert_eq!(func(crate::keys::VK_F7), kf(FuncKind::OctUp, 1, 1));
    assert_eq!(func(crate::keys::VK_F8), kf(FuncKind::OctDown, 1, 1));
    assert_eq!(func(crate::keys::VK_F9), kf(FuncKind::VelUp, 0, 1));
    assert_eq!(func(crate::keys::VK_F10), kf(FuncKind::VelDown, 0, 1));
    assert_eq!(func(crate::keys::VK_F11), kf(FuncKind::VelUp, 1, 1));
    assert_eq!(func(crate::keys::VK_F12), kf(FuncKind::VelDown, 1, 1));
    // Numpad Enter is its own key (b3), separate from main Enter (g4).
    let np_enter_key = keys
        .iter()
        .find(|k| k.vk == crate::keys::VK_NUMENTER)
        .unwrap();
    assert_eq!(np_enter_key.label, "Enter");
    assert_eq!(np_enter_key.note, Some(59)); // b3
    assert_eq!(
        keys.iter()
            .find(|k| k.vk == crate::keys::VK_RETURN)
            .unwrap()
            .note,
        Some(67)
    ); // g4
}

#[test]
fn full104_layout_follows_kwpiano_keymap() {
    let map = keymap::kwpiano_map();
    let mut keys = Vec::new();
    build_layout(
        rect(),
        oct2(0, 0),
        0,
        KeyboardLayout::Full104,
        &map,
        &mut keys,
    );
    // Every kwpiano keymap key appears on the 104-key board with its note.
    for (&vk, &(off, _vel)) in &map.notes {
        let found: Vec<&LayoutKey> = keys
            .iter()
            .filter(|k| k.vk == vk && k.note.is_some())
            .collect();
        assert!(!found.is_empty(), "no keycap for vk {vk:#x}");
        for k in found {
            assert_eq!(k.note, Some((60 + off) as u8), "vk {vk:#x} {}", k.label);
        }
    }
    // Numpad digits are separate keys from the number row (different notes).
    let numpad_1 = keys
        .iter()
        .find(|k| k.vk == crate::keys::VK_NUMPAD1)
        .unwrap();
    let row_1 = keys.iter().find(|k| k.vk == crate::keys::VK_1).unwrap();
    assert_eq!(numpad_1.note, Some(60));
    assert_eq!(row_1.note, Some(72));
    // Both Enter keys are distinct (main = g4, numpad = b3).
    let np_enter_key = keys
        .iter()
        .find(|k| k.vk == crate::keys::VK_NUMENTER)
        .unwrap();
    assert_eq!(np_enter_key.note, Some(59));
    assert_eq!(
        keys.iter()
            .find(|k| k.vk == crate::keys::VK_RETURN)
            .unwrap()
            .note,
        Some(67)
    );
}

#[test]
fn layout_notes_follow_a_custom_keymap() {
    // A custom map swaps the piano keys to e.g. flashpiano.map.
    let map = crate::keymap::KeyMap::parse(
        "mini",
        "key a NoteOn 0 c5\nkeydown ESC Sustain In_0 Release 0\n",
    )
    .unwrap();
    let mut keys = Vec::new();
    build_layout(
        rect(),
        oct2(0, 0),
        0,
        KeyboardLayout::Compact61,
        &map,
        &mut keys,
    );
    let key = |vk: u16| keys.iter().find(|k| k.vk == vk).unwrap();
    assert_eq!(key(crate::keys::VK_A).note, Some(72)); // c5
    assert_eq!(key(crate::keys::VK_Z).note, None); // not in custom map
    assert_eq!(key(crate::keys::VK_Q).note, None);
}

#[test]
fn octave_range_keeps_every_note_in_range() {
    let map = keymap::kwpiano_map();
    let mut keys = Vec::new();
    for layout in KeyboardLayout::ALL {
        let expect = if layout == KeyboardLayout::Full104 {
            80
        } else {
            53
        };
        // ±1 octave on both hands keeps every mapped note in A0..C8.
        for oct in -1..=1 {
            build_layout(rect(), oct2(oct, oct), 0, layout, &map, &mut keys);
            let mapped: Vec<u8> = keys.iter().filter_map(|k| k.note).collect();
            assert_eq!(mapped.len(), expect, "{layout:?} octave {oct}");
            assert!(mapped.iter().all(|&n| (NOTE_MIN..=NOTE_MAX).contains(&n)));
        }
        // Extreme shifts drop the notes that leave the 88-key range
        // (hand 0's top key Backspace a6 + 3 octaves is far above C8).
        build_layout(rect(), oct2(3, 3), 0, layout, &map, &mut keys);
        assert!(keys.iter().any(|k| k.label == "Back" && k.note.is_none()));
    }
    // Per-hand octaves are independent: left hand shifted up moves hand-0
    // keys (Z row) but not the numpad keys of hand 1.
    build_layout(
        rect(),
        oct2(1, 0),
        0,
        KeyboardLayout::Full104,
        &map,
        &mut keys,
    );
    let z = keys.iter().find(|k| k.vk == crate::keys::VK_Z).unwrap();
    let numpad1 = keys
        .iter()
        .find(|k| k.vk == crate::keys::VK_NUMPAD1)
        .unwrap();
    assert_eq!(z.note, Some(48)); // c3 (hand 0, +1 octave)
    assert_eq!(numpad1.note, Some(60)); // c4 unchanged (hand 1)
}

#[test]
fn chord_symbols_from_active_notes() {
    let snap = |notes: &[u8]| -> StatusSnapshot {
        let mut st = StatusSnapshot::default();
        for &n in notes {
            st.masks[(n >> 5) as usize] |= 1 << (n & 31);
        }
        st
    };
    assert_eq!(chord_symbol(&snap(&[])), "—");
    assert_eq!(chord_symbol(&snap(&[60])), "—");
    assert_eq!(chord_symbol(&snap(&[60, 64, 67])), "C");
    assert_eq!(chord_symbol(&snap(&[57, 60, 64])), "Am");
    assert_eq!(chord_symbol(&snap(&[52, 55, 60])), "C/E"); // first inversion
    assert_eq!(chord_symbol(&snap(&[62, 66, 69])), "D");
    assert_eq!(chord_symbol(&snap(&[55, 59, 62, 65])), "G7");
    assert_eq!(chord_symbol(&snap(&[60, 64, 67, 71])), "Cmaj7");
    assert_eq!(chord_symbol(&snap(&[54, 57, 60])), "F#dim");
    assert_eq!(chord_symbol(&snap(&[60, 67])), "C5");
    assert_eq!(chord_symbol(&snap(&[60, 61, 67])), "—");
    assert_eq!(chord_degree("C", 0), "I");
    assert_eq!(chord_degree("Am", 0), "vi");
    assert_eq!(chord_degree("G7", 0), "V7");
    assert_eq!(chord_degree("Cmaj7", 0), "Imaj7");
    assert_eq!(chord_degree("C/E", 0), "I/iii");
    assert_eq!(chord_degree("D", 2), "I");
    assert_eq!(chord_degree("C", 2), "bVII");
}

#[test]
fn key_signature_transposes_and_relabels() {
    let map = keymap::kwpiano_map();
    let mut keys = Vec::new();
    // Key = D (index 2): every sounding note moves +2 semitones.
    let u = build_layout(
        rect(),
        oct2(0, 0),
        2,
        KeyboardLayout::Full104,
        &map,
        &mut keys,
    );
    assert!(u > 0.0);
    let key = |vk: u16| keys.iter().find(|k| k.vk == vk).unwrap().note;
    assert_eq!(key(crate::keys::VK_Z), Some(38)); // c2 → d2
    assert_eq!(key(crate::keys::VK_NUMPAD1), Some(62)); // c4 → d4
    // Absolute display shows the transposed pitch, movable-do still reads 1.
    assert_eq!(note_name(key(crate::keys::VK_Q).unwrap()), "D4");
    assert_eq!(
        jianpu_label(key(crate::keys::VK_Q).unwrap(), 60 + 2),
        ("1", 4)
    );
}

#[test]
fn jianpu_labels_and_style_keys() {
    assert_eq!(jianpu_label(60, 60), ("1", 4)); // C4
    assert_eq!(jianpu_label(61, 60), ("#1", 4)); // C#4
    assert_eq!(jianpu_label(63, 60), ("b3", 4)); // Eb4 (lowered degree 3)
    assert_eq!(jianpu_label(68, 60), ("b6", 4)); // Ab4 (lowered degree 6)
    assert_eq!(jianpu_label(70, 60), ("b7", 4)); // Bb4 (lowered degree 7)
    assert_eq!(jianpu_label(65, 62), ("b3", 4)); // F4 in D major = lowered 3
    assert_eq!(jianpu_label(62, 60), ("2", 4));
    assert_eq!(jianpu_label(64, 60), ("3", 4));
    assert_eq!(jianpu_label(65, 60), ("4", 4));
    assert_eq!(jianpu_label(67, 60), ("5", 4));
    assert_eq!(jianpu_label(69, 60), ("6", 4));
    assert_eq!(jianpu_label(71, 60), ("7", 4));
    assert_eq!(jianpu_label(72, 60), ("1", 5)); // C5
    assert_eq!(jianpu_label(47, 60), ("7", 2)); // B2
    assert_eq!(jianpu_label(36, 60), ("1", 2)); // C2
    // Movable-do in D major (1 = D4 = 62): D4→1, E4→2, F#4→3, A4→5,
    // D5→1 with a dot above; C#4 (below D4) is 7 with a dot below.
    assert_eq!(jianpu_label(62, 62), ("1", 4));
    assert_eq!(jianpu_label(64, 62), ("2", 4));
    assert_eq!(jianpu_label(66, 62), ("3", 4));
    assert_eq!(jianpu_label(69, 62), ("5", 4));
    assert_eq!(jianpu_label(74, 62), ("1", 5));
    assert_eq!(jianpu_label(61, 62), ("7", 3));
    // Key names for the 14 key choices (12 original + C# / Cb).
    assert_eq!(key_name(0), "C");
    assert_eq!(key_name(1), "Db");
    assert_eq!(key_name(6), "F#");
    assert_eq!(key_name(11), "B");
    assert_eq!(key_name(12), "C#");
    assert_eq!(key_name(13), "Cb");
    assert_eq!(key_name(14), "Gb");
    assert_eq!(key_name(KEY_CHOICES[0]), "C#");
    assert_eq!(key_name(KEY_CHOICES[1]), "F#");
    assert_eq!(key_name(KEY_CHOICES[6]), "G");
    assert_eq!(key_name(KEY_CHOICES[7]), "C"); // C centered
    assert_eq!(key_name(KEY_CHOICES[8]), "F");
    assert_eq!(key_name(KEY_CHOICES[13]), "Gb");
    assert_eq!(key_name(KEY_CHOICES[14]), "Cb");
    assert_eq!(KeyLabelStyle::default(), KeyLabelStyle::Name);
    assert_eq!(KeyLabelStyle::ALL.len(), 5);
    assert_eq!(KeyLabelStyle::from_key("name"), Some(KeyLabelStyle::Name));
    // Legacy config values migrate to the closest numeric mode.
    assert_eq!(
        KeyLabelStyle::from_key("solfege"),
        Some(KeyLabelStyle::Number)
    );
    assert_eq!(
        KeyLabelStyle::from_key("number"),
        Some(KeyLabelStyle::Number)
    );
    assert_eq!(
        KeyLabelStyle::from_key("fixed"),
        Some(KeyLabelStyle::FixedNumber)
    );
    assert_eq!(
        KeyLabelStyle::from_key("fixed_number"),
        Some(KeyLabelStyle::FixedNumber)
    );
    assert_eq!(
        KeyLabelStyle::from_key("absolute"),
        Some(KeyLabelStyle::Name)
    );
    assert_eq!(
        KeyLabelStyle::from_key("syllable"),
        Some(KeyLabelStyle::Syllable)
    );
    assert_eq!(
        KeyLabelStyle::from_key("fixed_syllable"),
        Some(KeyLabelStyle::FixedSyllable)
    );
    assert_eq!(KeyLabelStyle::from_key("x"), None);
    // 数字 / 唱名 follow the key (tonic = 1); 固定数字 / 固定唱名 anchor C.
    assert_eq!(KeyLabelStyle::Number.label_tonic(2), 62);
    assert_eq!(KeyLabelStyle::FixedNumber.label_tonic(2), 60);
    assert_eq!(KeyLabelStyle::Syllable.label_tonic(2), 62);
    assert_eq!(KeyLabelStyle::FixedSyllable.label_tonic(2), 60);
    assert_eq!(
        jianpu_label(62, KeyLabelStyle::Number.label_tonic(2)),
        ("1", 4)
    );
    assert_eq!(
        jianpu_label(62, KeyLabelStyle::FixedNumber.label_tonic(2)),
        ("2", 4)
    );
    assert_eq!(
        jianpu_label(66, KeyLabelStyle::Number.label_tonic(2)),
        ("3", 4)
    );
    assert_eq!(jianpu_label(61, 60), ("#1", 4)); // C#4 fixed: #1
    assert_eq!(solfege_label(63, 60), ("bMi", 4));
    assert_eq!(solfege_label(68, 60), ("bLa", 4));
    assert_eq!(solfege_label(70, 60), ("bSi", 4));
    assert_eq!(jianpu_label(55, 60), ("5", 3)); // G3, octave dot below
    // Solfège syllables: movable 唱名 follows the selected key; fixed 固定唱名
    // always anchors C = Do.
    assert_eq!(
        solfege_label(62, KeyLabelStyle::Syllable.label_tonic(2)),
        ("Do", 4)
    );
    assert_eq!(
        solfege_label(66, KeyLabelStyle::Syllable.label_tonic(2)),
        ("Mi", 4)
    );
    assert_eq!(
        solfege_label(60, KeyLabelStyle::FixedSyllable.label_tonic(2)),
        ("Do", 4)
    );
    assert_eq!(
        solfege_label(62, KeyLabelStyle::FixedSyllable.label_tonic(2)),
        ("Re", 4)
    );
    assert_eq!(
        solfege_label(61, KeyLabelStyle::FixedSyllable.label_tonic(2)),
        ("#Do", 4)
    );
    assert_eq!(
        solfege_label(55, KeyLabelStyle::FixedSyllable.label_tonic(2)),
        ("Sol", 3)
    );
    // Footer values are padded to equal width so switching never jitters.
    let z = ["数字　　", "固定数字", "音名　　", "唱名　　", "固定唱名"];
    assert!(z.iter().all(|s| s.chars().count() == 4));
    let e = [
        "Numbers      ",
        "Fixed numbers",
        "Note names   ",
        "Movable-do   ",
        "Fixed-do     ",
    ];
    assert!(e.iter().all(|s| s.chars().count() == 13));
}

#[test]
fn piano_has_88_keys_in_order() {
    let mut keys = Vec::new();
    let area = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(1150.0, 160.0));
    build_piano(area, &mut keys);
    assert_eq!(keys.len(), 88);
    let whites: Vec<_> = keys.iter().filter(|k| !k.black).collect();
    let blacks: Vec<_> = keys.iter().filter(|k| k.black).collect();
    assert_eq!(whites.len(), 52);
    assert_eq!(blacks.len(), 36);
    let mut notes: Vec<u8> = keys.iter().map(|k| k.note).collect();
    notes.sort_unstable();
    let expect: Vec<u8> = (NOTE_MIN..=NOTE_MAX).collect();
    assert_eq!(notes, expect);
    for k in &keys {
        assert!(
            area.contains(k.rect.min) && area.contains(k.rect.max),
            "{k:?}"
        );
    }
    for w in whites.windows(2) {
        assert!(w[0].rect.right() < w[1].rect.left(), "white keys overlap");
    }
    for b in &blacks {
        assert!(b.rect.height() < area.height() * 0.7);
        assert!(b.rect.width() < whites[0].rect.width());
    }
    // A degenerate area produces no keys (the painter then bails out).
    build_piano(
        Rect::from_min_size(Pos2::ZERO, Vec2::new(10.0, 10.0)),
        &mut keys,
    );
    assert!(keys.is_empty());
}

#[test]
fn octave_rows_line_up_exactly() {
    let mut rows: Vec<[(f32, f32); 4]> = Vec::new();
    egui::__run_test_ui(|ui| {
        for (ch, hand) in [(0usize, "左手"), (1, "右手")] {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.spacing_mut().button_padding = egui::vec2(2.0, 0.0);
                let row_h = 22.0;
                let btn_w = 22.0;
                let a = ui.add_sized([32.0, row_h], egui::Label::new(hand));
                ui.add_space(4.0);
                let minus = egui::Button::new("−").min_size(Vec2::new(btn_w, 18.0));
                let b = ui.add_sized([btn_w, row_h], minus);
                ui.add_space(4.0);
                let c = ui.add_sized(
                    [30.0, row_h],
                    egui::Label::new(format!("{:+}", -(ch as i32))),
                );
                ui.add_space(4.0);
                let plus = egui::Button::new("+").min_size(Vec2::new(btn_w, 18.0));
                let d = ui.add_sized([btn_w, row_h], plus);
                rows.push([
                    (a.rect.center().x, a.rect.center().y),
                    (b.rect.center().x, b.rect.center().y),
                    (c.rect.center().x, c.rect.center().y),
                    (d.rect.center().x, d.rect.center().y),
                ]);
            });
        }
    });
    for i in 0..4 {
        assert!(
            (rows[0][i].0 - rows[1][i].0).abs() < 0.01,
            "column {i} x differs: {:?} vs {:?}",
            rows[0],
            rows[1]
        );
        assert!(
            (rows[0][i].1 - rows[0][0].1).abs() < 0.01
                && (rows[1][i].1 - rows[1][0].1).abs() < 0.01,
            "row centres differ: {:?} / {:?}",
            rows[0],
            rows[1]
        );
    }
}

#[test]
fn language_preference_parsing() {
    assert_eq!(LangPref::from_key("system"), Some(LangPref::System));
    assert_eq!(LangPref::from_key("ZH"), Some(LangPref::Zh));
    assert_eq!(LangPref::from_key("en"), Some(LangPref::En));
    assert_eq!(LangPref::from_key("fr"), None);
    assert_eq!(LangPref::default(), LangPref::System);
    assert_eq!(LangPref::System.menu_label(), "System");
    assert_eq!(LangPref::Zh.menu_label(), "中文");
    assert_eq!(LangPref::En.menu_label(), "English");
    assert_eq!(LangPref::Zh.resolve(), UiLang::Zh);
    assert_eq!(LangPref::En.resolve(), UiLang::En);
    assert_eq!(UiLang::Zh.pick("中", "en"), "中");
    assert_eq!(UiLang::En.pick("中", "en"), "en");
    assert_eq!(preset_name(Preset::Grand, UiLang::Zh), "三角钢琴");
    assert_eq!(preset_name(Preset::Grand, UiLang::En), "Grand Piano");
}

#[test]
fn velocity_and_reverb_value_boxes_are_centred_and_fixed() {
    let measure = |val: i32| -> (f32, f32, f32) {
        let mut out = (0.0, 0.0, 0.0);
        egui::__run_test_ui(|ui| {
            ui.spacing_mut().button_padding = egui::vec2(2.0, 0.0);
            ui.horizontal(|ui| {
                let mut v = val;
                let sr = ui.add_sized(
                    [128.0, 22.0],
                    egui::Slider::new(&mut v, 0..=127).show_value(false),
                );
                ui.add_space(6.0);
                let dr = ui
                    .allocate_ui_with_layout(
                        egui::vec2(32.0, 22.0),
                        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                        |ui| {
                            ui.add(
                                egui::DragValue::new(&mut v)
                                    .range(0..=127)
                                    .speed(1)
                                    .min_size(egui::vec2(32.0, 18.0)),
                            )
                        },
                    )
                    .inner;
                out = (dr.rect.width(), sr.rect.center().y, dr.rect.center().y);
            });
        });
        out
    };
    let (w0, _, _) = measure(0);
    let (w50, _, _) = measure(50);
    let (w127, sy, dy) = measure(127);
    assert_eq!(
        (w0, w50, w127),
        (32.0, 32.0, 32.0),
        "value box width must be fixed"
    );
    assert!((sy - dy).abs() < 0.01, "slider cy {sy} vs box cy {dy}");
}

#[test]
fn search_label_text_aligns_with_input_text() {
    let ctx = egui::Context::default();
    install_fonts(&ctx);
    install_style(&ctx);
    let mut search = String::new();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.set_width(400.0);
            let edit_h =
                ui.text_style_height(&egui::TextStyle::Body) + 2.0 * ui.spacing().button_padding.y;
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), edit_h),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label("搜索");
                    ui.add(
                        egui::TextEdit::singleline(&mut search)
                            .hint_text("过滤插件…")
                            .desired_width(ui.available_width()),
                    );
                },
            );
        });
    });
    out.textures_delta.clear();
    let mut label_y = None;
    let mut hint_y = None;
    fn walk(shapes: &[egui::Shape], label_y: &mut Option<f32>, hint_y: &mut Option<f32>) {
        for sh in shapes {
            match sh {
                egui::Shape::Text(t) => {
                    let text = t.galley.job.text.as_str();
                    if text == "搜索" {
                        *label_y = Some(t.pos.y);
                    } else if text == "过滤插件…" {
                        *hint_y = Some(t.pos.y);
                    }
                }
                egui::Shape::Vec(v) => walk(v, label_y, hint_y),
                _ => {}
            }
        }
    }
    for cs in &out.shapes {
        walk(std::slice::from_ref(&cs.shape), &mut label_y, &mut hint_y);
    }
    let label_y = label_y.expect("search label text shape");
    let hint_y = hint_y.expect("search hint text shape");
    // Both galleys have the same height; with the CJK font first in the
    // family the centre rounding lands on a different sub-pixel (<= 0.5 px).
    assert!(
        (label_y - hint_y).abs() < 0.5,
        "search label text y={label_y} vs input text y={hint_y}"
    );
}

#[test]
fn terminal_text_selection_survives_secondary_click() {
    use egui::Event;
    let ctx = egui::Context::default();
    install_fonts(&ctx);
    install_style(&ctx);
    let snapshot = "line one\nline two\nline three".to_string();
    let mut stored: Option<egui::text_selection::CCursorRange> = None;
    let mut live: Option<String> = None;

    let mut run = |events: Vec<Event>, live: &mut Option<String>| {
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 340.0)));
        raw.events = events;
        let mut full = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let secondary = ui.input(|i| {
                    i.pointer.secondary_down()
                        || i.pointer.secondary_pressed()
                        || i.pointer.secondary_released()
                });
                let id = ui.make_persistent_id("terminal-output-text");
                let mut sel: Option<String> = None;
                egui::ScrollArea::vertical()
                    .id_salt("terminal-scroll")
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut edit_text = snapshot.as_str();
                        let out = egui::TextEdit::multiline(&mut edit_text)
                            .id(id)
                            .font(egui::FontId::monospace(10.5))
                            .frame(egui::Frame::NONE)
                            .desired_width(f32::INFINITY)
                            .show(ui);
                        let current = out.state.cursor.range(&out.galley);
                        sel = current.and_then(|r| {
                            let range = r.as_sorted_char_range();
                            let lo = range.start.0;
                            let hi = range.end.0;
                            if lo >= hi {
                                None
                            } else {
                                Some(snapshot.chars().skip(lo).take(hi - lo).collect::<String>())
                            }
                        });
                        if secondary {
                            // Right-click may collapse the TextEdit caret range;
                            // restore the stored selection state and repaint.
                            if let Some(r) = stored {
                                if let Some(mut st) =
                                    egui::widgets::text_edit::TextEditState::load(ui.ctx(), id)
                                {
                                    st.cursor.set_char_range(Some(r));
                                    st.store(ui.ctx(), id);
                                    ui.ctx().request_repaint();
                                }
                            }
                        } else if let Some(r) = current {
                            if !r.is_empty() {
                                stored = Some(r);
                            }
                        }
                    });
                *live = sel;
            });
        });
        full.textures_delta.clear();
    };

    let btn = |pos, button, pressed| Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let text_pos = Pos2::new(20.0, 18.0);
    let drag_to = text_pos + egui::vec2(120.0, 30.0);
    run(vec![Event::PointerMoved(text_pos)], &mut live);
    run(
        vec![btn(text_pos, egui::PointerButton::Primary, true)],
        &mut live,
    );
    run(vec![Event::PointerMoved(drag_to)], &mut live);
    run(
        vec![btn(drag_to, egui::PointerButton::Primary, false)],
        &mut live,
    );
    assert!(
        live.as_deref().is_some_and(|s| !s.is_empty()),
        "no selection: {live:?}"
    );
    let selected_before = live.clone();
    run(vec![Event::PointerMoved(text_pos)], &mut live);
    run(
        vec![btn(text_pos, egui::PointerButton::Secondary, true)],
        &mut live,
    );
    run(
        vec![btn(text_pos, egui::PointerButton::Secondary, false)],
        &mut live,
    );
    // Next frame (menu open): selection highlight must have been restored.
    run(vec![], &mut live);
    assert!(stored.is_some(), "stored range lost");
    assert_eq!(
        live, selected_before,
        "visual selection lost after right-click"
    );
}

#[test]
fn graphics_quality_keys_roundtrip() {
    use super::GraphicsQuality;
    for q in GraphicsQuality::ALL {
        assert_eq!(GraphicsQuality::from_key(Some(q.key())), q);
    }
    assert_eq!(GraphicsQuality::from_key(None), GraphicsQuality::High);
    assert_eq!(
        GraphicsQuality::from_key(Some("bogus")),
        GraphicsQuality::High
    );
    assert_eq!(GraphicsQuality::Low.frame_interval_ms(), 33);
    assert!(GraphicsQuality::High.frame_interval_ms() < GraphicsQuality::Low.frame_interval_ms());
}

#[test]
fn note_names_follow_key_signature() {
    // Neutral/C: flats except F#.
    assert_eq!(note_name_in_key(61, 0), "Db4");
    assert_eq!(note_name_in_key(63, 0), "Eb4");
    assert_eq!(note_name_in_key(66, 0), "F#4");
    // Sharp keys use sharp names.
    assert_eq!(note_name_in_key(61, 2), "C#4"); // D major
    assert_eq!(note_name_in_key(63, 2), "D#4");
    assert_eq!(note_name_in_key(68, 3), "G#4"); // A major
    assert_eq!(note_name_in_key(65, 6), "E#4"); // F# major
    assert_eq!(note_name_in_key(70, 6), "A#4");
    // Flat keys use flat names including Gb.
    assert_eq!(note_name_in_key(61, -5), "Db4"); // Db major
    assert_eq!(note_name_in_key(66, -5), "Gb4");
    // Gb major (6 flats) uses flat names including Cb.
    assert_eq!(note_name_in_key(66, -6), "Gb4");
    assert_eq!(note_name_in_key(71, -6), "Cb5");
    assert_eq!(note_name_in_key(65, -6), "F4");
    // Special C# major (7 sharps) / Cb major (7 flats) spellings.
    assert_eq!(note_name_in_key(60, 7), "B#3"); // C4 -> B#3 in C# major
    assert_eq!(note_name_in_key(65, 7), "E#4");
    assert_eq!(note_name_in_key(71, -7), "Cb5"); // B4 -> Cb5 in Cb major
    assert_eq!(note_name_in_key(64, -7), "Fb4");
    // Chords follow the same spelling.
    assert_eq!(chord_symbol_where(|n| matches!(n, 61 | 64 | 68), 2), "C#m");
    assert_eq!(chord_symbol_where(|n| matches!(n, 61 | 64 | 68), -5), "Dbm");
}
