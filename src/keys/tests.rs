use super::*;

#[test]
fn tables_follow_keymap() {
    let m = crate::keymap::kwpiano_map();
    let t = Tables::build(&m);
    assert_eq!(t.note[VK_Z as usize], Some((-24, 0)));
    assert_eq!(t.note[VK_NUMPAD1 as usize], Some((0, 1)));
    assert_eq!(t.note[VK_RETURN as usize], Some((7, 0)));
    assert_eq!(t.note[VK_NUMENTER as usize], Some((-1, 1)));
    assert_eq!(
        t.func[VK_ESCAPE as usize],
        Some(KeyFunc {
            kind: FuncKind::Sustain,
            ch: 0,
            step: 0
        })
    );
    assert_eq!(
        t.func[VK_F3 as usize],
        Some(KeyFunc {
            kind: FuncKind::KeyUp,
            ch: 0,
            step: 1
        })
    );
    assert_eq!(
        t.func[VK_F4 as usize],
        Some(KeyFunc {
            kind: FuncKind::KeyDown,
            ch: 0,
            step: 1
        })
    );
    assert_eq!(
        t.func[VK_F5 as usize],
        Some(KeyFunc {
            kind: FuncKind::OctUp,
            ch: 0,
            step: 1
        })
    );
    assert_eq!(
        t.func[VK_F8 as usize],
        Some(KeyFunc {
            kind: FuncKind::OctDown,
            ch: 1,
            step: 1
        })
    );
    assert_eq!(
        t.func[VK_F9 as usize],
        Some(KeyFunc {
            kind: FuncKind::VelUp,
            ch: 0,
            step: 1
        })
    );
    assert_eq!(
        t.func[VK_F12 as usize],
        Some(KeyFunc {
            kind: FuncKind::VelDown,
            ch: 1,
            step: 1
        })
    );
    assert!(t.watch.contains(&VK_Q));
    assert!(t.watch.contains(&VK_ESCAPE));
    // Unmapped keys stay dark.
    assert!(t.note[VK_SPACE as usize].is_none());
    assert!(t.func[VK_SPACE as usize].is_none());
}

#[test]
fn play_state_adjusts_per_hand() {
    let st = PlayState::new([0, 0], [80, 100], 0);
    assert!(st.adjust_octave(0, 1));
    assert_eq!(st.octave(0), 1);
    assert_eq!(st.octave(1), 0);
    assert!(st.adjust_velocity(1, -10));
    assert_eq!(st.velocity(1), 90);
    assert_eq!(st.velocity(0), 80);
    // Clamped, and no-op adjustments report false.
    for _ in 0..20 {
        st.adjust_velocity(0, 10);
    }
    assert_eq!(st.velocity(0), 127);
    assert!(!st.adjust_velocity(0, 1));
    // Key signature wraps around the 12 keys and can be set directly.
    assert!(st.adjust_key(1));
    assert_eq!(st.key_sig(), 1);
    assert!(st.adjust_key(-2));
    assert_eq!(st.key_sig(), 11);
    assert!(st.adjust_key(1));
    assert_eq!(st.key_sig(), 0);
    assert!(st.set_key(5));
    assert_eq!(st.key_sig(), 5);
    assert!(!st.set_key(20)); // 20 mod 15 == 5 → unchanged
    // Footer Sustain latch + mouse pedal flags.
    assert!(!st.sustain_latched());
    assert!(st.set_sustain_latch(true));
    assert!(st.sustain_latched());
    assert!(!st.set_sustain_latch(true));
    assert!(st.set_sustain_latch(false));
    st.set_mouse_sustain(true);
    assert!(st.mouse_sustain());
    st.set_mouse_sustain(false);
    assert!(!st.mouse_sustain());
}

#[test]
fn play_groups_are_independent_and_wrap() {
    let st = PlayState::new([0, 0], [80, 100], 0);
    assert_eq!(st.group_count(), 3);
    assert_eq!(st.group_index(), 0);
    assert!(st.adjust_octave(0, 1));
    assert!(st.adjust_velocity(1, 5));
    assert!(st.adjust_key(2));
    assert!(st.adjust_group(1));
    assert_eq!(st.group_index(), 1);
    assert_eq!(st.octave(0), 0);
    assert_eq!(st.velocity(1), 100);
    assert_eq!(st.key_sig(), 0);
    assert!(st.adjust_octave(1, -1));
    assert!(st.adjust_group(1));
    assert_eq!(st.group_index(), 2);
    assert!(st.adjust_group(1));
    assert_eq!(st.group_index(), 0); // wraps back to the first group
    assert_eq!(st.octave(0), 1);
    assert_eq!(st.velocity(1), 105);
    assert_eq!(st.key_sig(), 2);
    assert_eq!(st.octave(1), 0); // group 2 untouched
    assert!(st.adjust_group(-1));
    assert_eq!(st.group_index(), 2); // F2 wraps backwards
    assert!(st.adjust_group(-1));
    assert_eq!(st.group_index(), 1); // group 1 kept its own octave
    assert_eq!(st.octave(1), -1);
}

#[test]
fn keygroups_can_set_add_insert_delete() {
    let st = PlayState::new([0, 0], [80, 100], 1);
    assert_eq!(st.group_count(), 3);
    assert!(st.set_group(1));
    assert!(st.set_group_state(1, PlayGroupState::from_hands([1, 0], [55, 66], 4)));
    // Add group appends a cleared group and switches to it.
    let added = st.add_group();
    assert_eq!(added, 3);
    assert_eq!(st.group_count(), 4);
    assert_eq!(st.group_index(), 3);
    assert_eq!(st.current_group_state(), PlayGroupState::cleared());
    // Insert group puts a cleared group at the current index and shifts.
    assert!(st.set_group_state(3, PlayGroupState::from_hands([-1, 0], [70, 80], 2)));
    let inserted = st.insert_group();
    assert_eq!(inserted, 3);
    assert_eq!(st.group_count(), 5);
    assert_eq!(st.group_index(), 3);
    assert_eq!(st.current_group_state(), PlayGroupState::cleared());
    assert!(st.set_group(4));
    assert_eq!(&st.current_group_state().octaves[..2], &[-1, 0]);
    // Delete current group removes it and clamps the active index.
    assert!(st.delete_group());
    assert_eq!(st.group_count(), 4);
    assert_eq!(st.group_index(), 3);
    assert_eq!(&st.groups()[1].octaves[..2], &[1, 0]);
    assert!(!st.set_group(99));
}

#[test]
fn hand_channels_map_to_input_channels() {
    let st = PlayState::new([0, 0], [80, 100], 0);
    assert_eq!(st.hand_channels(), [0, 1]);
    assert_eq!(st.map_channel(0), 0);
    assert_eq!(st.map_channel(1), 1);
    assert!(st.set_hand_channel(0, 1));
    assert_eq!(st.hand_channels(), [1, 1]);
    assert_eq!(st.map_channel(0), 1);
    assert_eq!(st.velocity(st.map_channel(0)), 100);
    assert!(!st.set_hand_channel(0, 4)); // clamped to 2 channels (already 1)
    assert_eq!(st.hand_channels()[0], 1);
}

#[test]
fn octave_bounds_fit_88_keys() {
    let m = crate::keymap::kwpiano_map();
    // At the default octave 0 every mapped note is inside the 88 keys.
    for &(off, _) in m.notes.values() {
        let n = 60 + off;
        assert!((NOTE_MIN as i32..=NOTE_MAX as i32).contains(&n));
    }
    assert_eq!(OCTAVE_MIN, -3);
    assert_eq!(OCTAVE_MAX, 3);
}

#[test]
fn pressed_keys_set_and_clear_one_key() {
    let p = PressedKeys::new();
    assert!(!p.is_down(VK_A));
    p.set(VK_A, true);
    assert!(p.is_down(VK_A));
    assert!(!p.is_down(VK_S));
    p.set(VK_A, false);
    assert!(!p.is_down(VK_A));
    // High vk codes (numpad enter synthetic 0xFE) land in the last word.
    p.set(VK_NUMENTER, true);
    assert!(p.is_down(VK_NUMENTER));
    assert!(p.mask()[3] != 0);
    p.set(VK_NUMENTER, false);
    assert_eq!(p.mask(), [0u64; 4]);
}
