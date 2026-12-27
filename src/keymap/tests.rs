use super::*;

fn bundled(name: &str) -> &'static str {
    BUNDLED_MAPS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, text)| *text)
        .expect("bundled map exists")
}

#[test]
fn kwpiano_map_parses_like_the_file() {
    let m = kwpiano_map();
    assert_eq!(m.notes.len(), 80); // numenter and enter are separate keys now
    assert_eq!(m.base_vel, [80, 100]);
    assert_eq!(m.base_offset(VK_Z), Some(-24)); // c2, hand 0
    assert_eq!(m.note_info(VK_Z), Some((-24, 0)));
    assert_eq!(m.base_offset(VK_Q), Some(0)); // c4, hand 0
    assert_eq!(m.base_offset(VK_1), Some(12)); // c5, hand 0
    assert_eq!(m.base_offset(VK_BACK), Some(33)); // a6, hand 0
    assert_eq!(m.base_offset(VK_LSHIFT), Some(-25)); // b1
    assert_eq!(m.base_offset(VK_RSHIFT), Some(-7)); // f3
    assert_eq!(m.note_info(VK_NUMPAD1), Some((0, 1))); // num1=c4, hand 1
    assert_eq!(m.note_info(VK_LEFT), Some((-12, 1))); // c3, hand 1
    assert_eq!(m.note_info(VK_RETURN), Some((7, 0))); // main enter g4
    assert_eq!(m.note_info(VK_NUMENTER), Some((-1, 1))); // numpad enter b3
    let f = |vk: u16| m.func(vk).unwrap();
    assert_eq!(
        f(VK_ESCAPE),
        KeyFunc {
            kind: FuncKind::Sustain,
            ch: 0,
            step: 0
        }
    );
    assert_eq!(
        f(VK_F1),
        KeyFunc {
            kind: FuncKind::GroupUp,
            ch: 0,
            step: 1
        }
    );
    assert_eq!(
        f(VK_F2),
        KeyFunc {
            kind: FuncKind::GroupDown,
            ch: 0,
            step: 1
        }
    );
    assert_eq!(
        f(VK_F3),
        KeyFunc {
            kind: FuncKind::KeyUp,
            ch: 0,
            step: 1
        }
    );
    assert_eq!(
        f(VK_F4),
        KeyFunc {
            kind: FuncKind::KeyDown,
            ch: 0,
            step: 1
        }
    );
    assert_eq!(
        f(VK_F5),
        KeyFunc {
            kind: FuncKind::OctUp,
            ch: 0,
            step: 1
        }
    );
    assert_eq!(
        f(VK_F6),
        KeyFunc {
            kind: FuncKind::OctDown,
            ch: 0,
            step: 1
        }
    );
    assert_eq!(
        f(VK_F7),
        KeyFunc {
            kind: FuncKind::OctUp,
            ch: 1,
            step: 1
        }
    );
    assert_eq!(
        f(VK_F8),
        KeyFunc {
            kind: FuncKind::OctDown,
            ch: 1,
            step: 1
        }
    );
    assert_eq!(
        f(VK_F9),
        KeyFunc {
            kind: FuncKind::VelUp,
            ch: 0,
            step: 1
        }
    );
    assert_eq!(
        f(VK_F10),
        KeyFunc {
            kind: FuncKind::VelDown,
            ch: 0,
            step: 1
        }
    );
    assert_eq!(
        f(VK_F11),
        KeyFunc {
            kind: FuncKind::VelUp,
            ch: 1,
            step: 1
        }
    );
    assert_eq!(
        f(VK_F12),
        KeyFunc {
            kind: FuncKind::VelDown,
            ch: 1,
            step: 1
        }
    );
    assert_eq!(m.func(VK_SPACE), None);
    assert_eq!(m.note_info(VK_SPACE), None);
}

#[test]
fn flashpiano_map_has_sharps_and_velocity_keys() {
    let m = KeyMap::parse("flashpiano", bundled("flashpiano")).unwrap();
    assert_eq!(m.base_offset(VK_OEM_MINUS), Some(-23)); // c#2 on '-'
    assert_eq!(m.base_offset(VK_A), Some(-24)); // a = c2
    assert_eq!(m.base_offset(VK_G), Some(-13)); // g = b2
    assert!(m.notes.len() > 40);
    assert_eq!(m.base_vel, [100, 100]);
    // right/left arrows tweak hand-0 velocity by 10 (FreePiano's typo
    // "KeyboardVeolcity" is accepted); up/down change the key signature.
    assert_eq!(
        m.func(VK_RIGHT),
        Some(KeyFunc {
            kind: FuncKind::VelUp,
            ch: 0,
            step: 10
        })
    );
    assert_eq!(
        m.func(VK_LEFT),
        Some(KeyFunc {
            kind: FuncKind::VelDown,
            ch: 0,
            step: 10
        })
    );
    assert_eq!(
        m.func(VK_UP),
        Some(KeyFunc {
            kind: FuncKind::KeyUp,
            ch: 0,
            step: 1
        })
    );
    assert_eq!(
        m.func(VK_DOWN),
        Some(KeyFunc {
            kind: FuncKind::KeyDown,
            ch: 0,
            step: 1
        })
    );
}

#[test]
fn idreampiano_map_parses() {
    let m = KeyMap::parse("idreampiano", bundled("idreampiano")).unwrap();
    assert_eq!(m.note_info(VK_LEFT), Some((-12, 1))); // c3 hand 1
    assert_eq!(m.note_info(VK_Q), Some((0, 0))); // q = c4 hand 0
    assert_eq!(m.base_vel, [80, 100]);
    assert!(m.notes.len() >= 70);
}

#[test]
fn custom_map_syntax_variants() {
    let text = "\
Custom 1.0
Velocity 0 64
Velocity 1 Set 120
key a NoteOn 0 c#5
key b NoteOn 1 A#2
keydown F1 Octshift 0 Dec 1
keydown F2 Velocity In_1 Inc 5
keydown ESC Sustain In_0 Release 0
keydown F3 Group Inc 1
keydown F4 KeySignature Dec 1
label space test
";
    let m = KeyMap::parse("custom", text).unwrap();
    assert_eq!(m.note_info(VK_A), Some((13, 0))); // c#5 = MIDI 73, hand 0
    assert_eq!(m.note_info(VK_B), Some((-14, 1))); // A#2 = MIDI 46, hand 1
    assert_eq!(m.base_vel, [64, 120]);
    assert_eq!(
        m.func(VK_F1),
        Some(KeyFunc {
            kind: FuncKind::OctDown,
            ch: 0,
            step: 1
        })
    );
    assert_eq!(
        m.func(VK_F2),
        Some(KeyFunc {
            kind: FuncKind::VelUp,
            ch: 1,
            step: 5
        })
    );
    assert_eq!(
        m.func(VK_ESCAPE),
        Some(KeyFunc {
            kind: FuncKind::Sustain,
            ch: 0,
            step: 0
        })
    );
    assert_eq!(
        m.func(VK_F3),
        Some(KeyFunc {
            kind: FuncKind::GroupUp,
            ch: 0,
            step: 1
        })
    );
    assert_eq!(
        m.func(VK_F4),
        Some(KeyFunc {
            kind: FuncKind::KeyDown,
            ch: 0,
            step: 1
        })
    );
}

#[test]
fn note_names_convert_correctly() {
    assert_eq!(note_offset("c4"), Some(0));
    assert_eq!(note_offset("c2"), Some(-24));
    assert_eq!(note_offset("c#2"), Some(-23));
    assert_eq!(note_offset("a6"), Some(33));
    assert_eq!(note_offset("b1"), Some(-25));
    assert_eq!(note_offset("A#5"), Some(22));
    assert_eq!(note_offset("h4"), None);
}

#[test]
fn key_names_convert_to_vks() {
    assert_eq!(vk_from_name("left"), Some(VK_LEFT));
    assert_eq!(vk_from_name("num7"), Some(VK_NUMPAD7));
    assert_eq!(vk_from_name("Num."), Some(VK_DECIMAL));
    assert_eq!(vk_from_name("numenter"), Some(VK_NUMENTER));
    assert_eq!(vk_from_name("enter"), Some(VK_RETURN));
    assert_eq!(vk_from_name("PrintScreen"), Some(VK_SNAPSHOT));
    assert_eq!(vk_from_name("q"), Some(VK_Q));
    assert_eq!(vk_from_name("ESC"), Some(VK_ESCAPE));
    assert_eq!(vk_from_name("f5"), Some(VK_F5));
    assert_eq!(vk_from_name("5"), Some(VK_5));
    assert_eq!(vk_from_name("\\"), Some(VK_OEM_5));
    assert_eq!(vk_from_name("nope"), None);
}

#[test]
fn keymap_writer_roundtrip_preserves_notes_and_special_functions() {
    let src = "FreePiano 2.0\nVelocity In_0 88\nVelocity In_1 104\n\
key z NoteOn 0 c4\nkey s NoteOn 1 d#4\n\
keydown f1 Group Inc 1\nkeydown f2 Group Dec 2\n\
keydown f3 Play\nkeydown f4 Pause\nkeydown f5 Record\nkeydown f6 Stop\n\
keydown f7 Octshift 1 Inc 2\nkeydown f8 KeySignature Dec 1\n\
keydown f9 Velocity In_0 Inc 5\nkeydown escape Sustain In_0 Release 0\n\
keydown f10 Sustain In_0 Flip 127\nkeydown f11 PlayPause\nkeydown f12 RecordStop\n\
keydown insert Group Set 3\n";
    let a = KeyMap::parse("orig", src).expect("parse original");
    let text = a.to_map_text();
    let b = KeyMap::parse("copy", &text).expect("parse rewritten");
    assert_eq!(a.notes, b.notes);
    assert_eq!(a.funcs, b.funcs);
    assert_eq!(a.base_vel, b.base_vel);
    assert_eq!(b.funcs[&crate::keys::VK_F3].kind, FuncKind::Play);
    assert_eq!(b.funcs[&crate::keys::VK_F4].kind, FuncKind::Pause);
    assert_eq!(b.funcs[&crate::keys::VK_F5].kind, FuncKind::Record);
    assert_eq!(b.funcs[&crate::keys::VK_F6].kind, FuncKind::Stop);
    assert_eq!(b.funcs[&crate::keys::VK_F2].step, 2);
    assert_eq!(b.funcs[&crate::keys::VK_F8].kind, FuncKind::KeyDown);
    assert_eq!(b.funcs[&crate::keys::VK_F9].ch, 0);
    assert_eq!(b.funcs[&crate::keys::VK_F10].kind, FuncKind::SustainSwitch);
    assert_eq!(b.funcs[&crate::keys::VK_ESCAPE].kind, FuncKind::Sustain);
    assert_eq!(b.funcs[&crate::keys::VK_F11].kind, FuncKind::PlayPause);
    assert_eq!(b.funcs[&crate::keys::VK_F12].kind, FuncKind::RecordStop);
    assert_eq!(b.funcs[&crate::keys::VK_INSERT].kind, FuncKind::GroupSet);
    assert_eq!(b.funcs[&crate::keys::VK_INSERT].step, 3);
}

#[test]
fn keymap_channels_are_limited_to_two() {
    let m = KeyMap::parse("ch", "key a NoteOn 2 c4\nkeydown f5 Velocity In_3 Inc 10\n").unwrap();
    assert_eq!(m.notes[&crate::keys::VK_A].1, 1);
    assert_eq!(m.funcs[&crate::keys::VK_F5].ch, 1);
}

#[test]
fn bundled_kwpiano_and_freepiano_maps_are_identical() {
    let a = KeyMap::parse("kwpiano", bundled("kwpiano")).unwrap();
    let b = KeyMap::parse("freepiano", bundled("freepiano")).unwrap();
    assert_eq!(a.notes, b.notes);
    assert_eq!(a.funcs, b.funcs);
    assert_eq!(a.base_vel, b.base_vel);
}
