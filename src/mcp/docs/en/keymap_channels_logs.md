## Keymap editing, channels, MIDI logs & terminal (`keymap_channels_logs`)

Keymap tools provide full control over the active computer-keyboard mapping:
- `keymap_get` → `{name,user,base_vel,notes:[{vk,offset,hand,sounding}], funcs, edit_mode, ...}`.
- `keymap_bind {key, note, hand?}` / `keymap_unbind {key}`: bind a physical key to a note name/MIDI number; `keymap_func {key, kind:"key_up|key_down|oct_up|oct_down|vel_up|vel_down|sustain|group_inc|group_dec|key_sig_inc|key_sig_dec|...", ...}`.
- `keymap_base_vel {velocities:[l,r]}`, `keymap_save_as {name}` (save as a user map and activate), `keymap_delete {name}`, `keymap_edit_mode {on}`, `keymap_reset` (restore the default `kwpiano` keymap and reset key signature to C; returns an error when a user custom keymap is active).
- Built-in maps such as `kwpiano.map` are read-only; MCP `keymap_bind` on a built-in map only changes the in-memory instance and is lost on restart/reload. Use `keymap_save_as` to persist a user map.
- `channels_get` / `channels_set`: colors for the four slots (total/merged, MIDI, left hand, right hand).
- `terminal {tab:"output|midi_in|midi_out|mcp", clear?}` switches/clears terminal tabs; `midi_log_get/clear` reads/clears MIDI IN/OUT ring buffers.
