## Direct MIDI/synth performance & sound (`midi_synth`)

Drive the built-in synth / VST / GS sound source directly, bypassing the keymap:
- `midi_note_on {note, velocity?}` / `midi_note_off {note}` / `midi_chord {notes, duration_ms?, velocity?}` / `midi_play {events:[{note, time_ms, duration_ms, velocity?}], loop?}` / `midi_stop`.
- `midi_sustain {on}`, `midi_cc {controller, value}`, `midi_pitch_bend {raw?|semitones?}`.
- `levels_get {duration_ms?, interval_ms?}`: live output level monitoring — `peak_l` / `peak_r` linear (0..1) + dBFS, `clip`, `voices` / `voice_cap`, `active_notes` / `held_notes`, `sustain`, `bend`; with `duration_ms` > 0 (max 10000) returns a sampled time series plus max peaks.
- `midi_log_get {dir:"in|out|both", lines?}` / `midi_log_clear`: MIDI IN/OUT log buffers (including `MCP keyboard` and song sources).
- `midi_list` (input/output devices and channel filters), `midi_select {input?, output?}`, `midi_channel {input?, output?}`, `midi_refresh`.
- `sound_list` / `sound_set {source: "synth"|"gs"|"vst", engine?, preset?, nocturne_preset?, vst_path?, vst_favorite?, volume?, reverb?}`.
- `engine_get` / `engine_set` (Prelude params/patch deep merge, Nocturne model, etc.), `engine_user {kind:"prelude"|"nocturne", op:"select|save|save_as|remove|import", ...}`.

Difference from `keyboard_*`: `midi_*` drives sound output directly (no computer-keyboard keycap highlight), while `keyboard_*` goes through the active keymap, highlights keycaps, and uses left/right hand channels.
