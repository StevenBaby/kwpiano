use super::*;

/// Static description of one keycap: its printed computer key, virtual-key
/// code (which determines the note / function through FreePiano's keymap),
/// width in key units and height in rows (2.0 for the tall numpad + / Enter).
#[derive(Clone, Copy)]
pub(super) struct KeyDef {
    pub(super) label: &'static str,
    pub(super) vk: u16,
    pub(super) w: f32,
    pub(super) h: f32,
}

pub(super) const fn kkey(label: &'static str, vk: u16) -> KeyDef {
    kkey_w(label, vk, 1.0)
}
pub(super) const fn kkey_w(label: &'static str, vk: u16, w: f32) -> KeyDef {
    KeyDef {
        label,
        vk,
        w,
        h: 1.0,
    }
}
pub(super) const fn kkey_h(label: &'static str, vk: u16, w: f32, h: f32) -> KeyDef {
    KeyDef { label, vk, w, h }
}

/// Main block rows of an ANSI keyboard, 15 units wide × 5 rows (shared by the
/// 104-key and 61-key layouts). Notes come from FreePiano's keymap: each row
/// is a diatonic octave, stacked in octaves from the Z row up to the number row.
pub(super) const KEY_ROWS: &[&[KeyDef]] = &[
    &[
        kkey("`", VK_OEM_3),
        kkey("1", VK_1),
        kkey("2", VK_2),
        kkey("3", VK_3),
        kkey("4", VK_4),
        kkey("5", VK_5),
        kkey("6", VK_6),
        kkey("7", VK_7),
        kkey("8", VK_8),
        kkey("9", VK_9),
        kkey("0", VK_0),
        kkey("-", VK_OEM_MINUS),
        kkey("=", VK_OEM_PLUS),
        kkey_w("Back", VK_BACK, 2.0),
    ],
    &[
        kkey_w("Tab", VK_TAB, 1.5),
        kkey("Q", VK_Q),
        kkey("W", VK_W),
        kkey("E", VK_E),
        kkey("R", VK_R),
        kkey("T", VK_T),
        kkey("Y", VK_Y),
        kkey("U", VK_U),
        kkey("I", VK_I),
        kkey("O", VK_O),
        kkey("P", VK_P),
        kkey("[", VK_OEM_4),
        kkey("]", VK_OEM_6),
        kkey_w("\\", VK_OEM_5, 1.5),
    ],
    &[
        kkey_w("Caps", VK_CAPITAL, 1.75),
        kkey("A", VK_A),
        kkey("S", VK_S),
        kkey("D", VK_D),
        kkey("F", VK_F),
        kkey("G", VK_G),
        kkey("H", VK_H),
        kkey("J", VK_J),
        kkey("K", VK_K),
        kkey("L", VK_L),
        kkey(";", VK_OEM_1),
        kkey("'", VK_OEM_7),
        kkey_w("Enter", VK_RETURN, 2.25),
    ],
    &[
        kkey_w("Shift", VK_LSHIFT, 2.25),
        kkey("Z", VK_Z),
        kkey("X", VK_X),
        kkey("C", VK_C),
        kkey("V", VK_V),
        kkey("B", VK_B),
        kkey("N", VK_N),
        kkey("M", VK_M),
        kkey(",", VK_OEM_COMMA),
        kkey(".", VK_OEM_PERIOD),
        kkey("/", VK_OEM_2),
        kkey_w("Shift", VK_RSHIFT, 2.75),
    ],
    &[
        kkey_w("Ctrl", VK_LCONTROL, 1.25),
        kkey_w("Win", VK_LWIN, 1.25),
        kkey_w("Alt", VK_LMENU, 1.25),
        kkey_w("Space", VK_SPACE, 6.25),
        kkey_w("Alt", VK_RMENU, 1.25),
        kkey_w("Win", VK_RWIN, 1.25),
        kkey_w("Menu", VK_APPS, 1.25),
        kkey_w("Ctrl", VK_RCONTROL, 1.25),
    ],
];

pub(super) const KEY_ROW_H: f32 = 0.86;
pub(super) const KEY_ROW_GAP: f32 = 0.10;
/// Extra gap between the function row and the number row on the 104-key layout.
pub(super) const KEY_F_GAP: f32 = 0.14;
pub(super) const COMPACT_UNITS: f32 = 15.0;
pub(super) const FULL_UNITS: f32 = 22.4;
pub(super) const NAV_X: f32 = 15.2;
pub(super) const NUM_X: f32 = 18.4;

/// Keys of the standard 104-key ANSI keyboard that are not part of the 15-unit
/// main block: function row, navigation cluster and numeric keypad. `x` is in
/// key units from the left edge, `row` is the main-block row (0 = number row,
/// -1 = function row).
pub(super) const FULL_EXTRA: &[(f32, f32, KeyDef)] = &[
    // Function row: Esc | F1-F4 | F5-F8 | F9-F12 | PrtSc ScrLk Pause
    (0.0, -1.0, kkey("Esc", VK_ESCAPE)),
    (2.0, -1.0, kkey("F1", VK_F1)),
    (3.0, -1.0, kkey("F2", VK_F2)),
    (4.0, -1.0, kkey("F3", VK_F3)),
    (5.0, -1.0, kkey("F4", VK_F4)),
    (6.5, -1.0, kkey("F5", VK_F5)),
    (7.5, -1.0, kkey("F6", VK_F6)),
    (8.5, -1.0, kkey("F7", VK_F7)),
    (9.5, -1.0, kkey("F8", VK_F8)),
    (11.0, -1.0, kkey("F9", VK_F9)),
    (12.0, -1.0, kkey("F10", VK_F10)),
    (13.0, -1.0, kkey("F11", VK_F11)),
    (14.0, -1.0, kkey("F12", VK_F12)),
    (NAV_X, -1.0, kkey("PrtSc", VK_SNAPSHOT)),
    (NAV_X + 1.0, -1.0, kkey("ScrLk", VK_SCROLL)),
    (NAV_X + 2.0, -1.0, kkey("Pause", VK_PAUSE)),
    // Navigation cluster
    (NAV_X, 0.0, kkey("Ins", VK_INSERT)),
    (NAV_X + 1.0, 0.0, kkey("Home", VK_HOME)),
    (NAV_X + 2.0, 0.0, kkey("PgUp", VK_PRIOR)),
    (NAV_X, 1.0, kkey("Del", VK_DELETE)),
    (NAV_X + 1.0, 1.0, kkey("End", VK_END)),
    (NAV_X + 2.0, 1.0, kkey("PgDn", VK_NEXT)),
    (NAV_X + 1.0, 3.0, kkey("↑", VK_UP)),
    (NAV_X, 4.0, kkey("←", VK_LEFT)),
    (NAV_X + 1.0, 4.0, kkey("↓", VK_DOWN)),
    (NAV_X + 2.0, 4.0, kkey("→", VK_RIGHT)),
    // Numeric keypad
    (NUM_X, 0.0, kkey("Num", VK_NUMLOCK)),
    (NUM_X + 1.0, 0.0, kkey("/", VK_DIVIDE)),
    (NUM_X + 2.0, 0.0, kkey("*", VK_MULTIPLY)),
    (NUM_X + 3.0, 0.0, kkey("-", VK_SUBTRACT)),
    (NUM_X, 1.0, kkey("7", VK_NUMPAD7)),
    (NUM_X + 1.0, 1.0, kkey("8", VK_NUMPAD8)),
    (NUM_X + 2.0, 1.0, kkey("9", VK_NUMPAD9)),
    (NUM_X + 3.0, 1.0, kkey_h("+", VK_ADD, 1.0, 2.0)),
    (NUM_X, 2.0, kkey("4", VK_NUMPAD4)),
    (NUM_X + 1.0, 2.0, kkey("5", VK_NUMPAD5)),
    (NUM_X + 2.0, 2.0, kkey("6", VK_NUMPAD6)),
    (NUM_X, 3.0, kkey("1", VK_NUMPAD1)),
    (NUM_X + 1.0, 3.0, kkey("2", VK_NUMPAD2)),
    (NUM_X + 2.0, 3.0, kkey("3", VK_NUMPAD3)),
    (NUM_X + 3.0, 3.0, kkey_h("Enter", VK_NUMENTER, 1.0, 2.0)),
    (NUM_X, 4.0, kkey_w("0", VK_NUMPAD0, 2.0)),
    (NUM_X + 2.0, 4.0, kkey(".", VK_DECIMAL)),
];
