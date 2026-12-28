## Computer-keyboard performance & layout (`keyboard`)

Computer-keyboard performance converts physical keys through the active keymap into notes on left/right hand channels. The on-screen 104/61-key computer keyboard and piano keyboard both light up.

Direct performance tools:
- `keyboard_key {key, down?}`: press or release a physical key (`down:false` releases). Example key names: `a`, `q`, `z`, `tab`, `space`, `lctrl`, `lalt`, `rctrl`, `esc`, `num1`, `num+`, `numlock`, `left`, `up`, etc.
- `keyboard_press {key, duration_ms?}`: tap once (default 120 ms).
- `keyboard_play {events:[{key|vk, time_ms?, duration_ms?}], loop?, gap_ms?}`: schedule a timeline of computer-keyboard key events; multiple keys can overlap at the same timestamp; `loop:true` repeats until `keyboard_play_stop`.
- `keyboard_play_stop`: stop immediately and release all simulated keys (returns generation and released_keys).
- Simulated keys use the same keymap as real keyboard input, including left/right channels and velocities, Sustain function keys (e.g. `esc`), and can be layered while a song is playing.

Keymap & layout control:
- `keyboard_get`: full live state (layout, keymap, groups, properties, active keys/sustain, etc.).
- `keyboard_props_set`: live-edit qwerty, key_signature, hand_channels, octave_left/right, velocity_left/right, sustain_latch, sustain_blink, active_note_decay, chord_display_style, etc.
- `keyboard_layout_set`: layout=`full104|compact61|none`, show_panel, keymap name, reload_keymaps, show_piano, piano_view, key_label_style, active_note_style, chord_display_style.
- `keymap_get` / `keymap_bind {key, note, hand?}` / `keymap_unbind` / `keymap_func {key, kind, ...}` / `keymap_base_vel [l,r]` / `keymap_save_as {name}` / `keymap_delete` / `keymap_edit_mode`.
- `keyboard_groups_list` / `keyboard_group_select {index}` / `keyboard_group_update {octaves?, velocities?, key_signature?, ...}` / `keyboard_group_op {op}`: multiple keymap setting groups (1-based indices).

Key naming conventions:
- The standard `kwpiano` layout is a white-key map: main keyboard z/x/c/v/b/n/m…, a/s/d/f/g/h/j…, q/w/e/r/t/y…, digits 1..; numpad/arrow keys use the right-hand channel (num5.., num+, numlock, num/, num*, num-, etc.). It has no black keys; bind accidentals to spare keys with `keymap_bind` or use a custom keymap.
- Supported key names include `;` `'` `,` `.` `/` `\` `[` `]` `-` `=` `back` `tab` `caps` `shift` `rshift` `enter` `lctrl` `rctrl` `lalt` `ralt` `space` `menu` `esc` `up/down/left/right` `insert/delete/home/end/pgup/pgdn` `num0..num9` `num.` `numenter` `num+` `num-` `num*` `num/` `numlock`.
- Notes accept `C4`, `F#4`, `Bb3`, or MIDI numbers; hand/channel comes from keymap hand 0/1.
- While playing an FPM with an embedded keymap, the UI uses the embedded map; stopping/exiting restores the base keymap.
