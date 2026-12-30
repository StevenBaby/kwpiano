## Direct MIDI/synth performance & sound (`midi_synth`)

不经 keymap，直接驱动合成器/VST/GS 音源：
- `midi_note_on {note, velocity?}` / `midi_note_off {note}` / `midi_chord {notes, duration_ms?, velocity?}` / `midi_play {events:[{note, time_ms, duration_ms, velocity?}], loop?}` / `midi_stop`。
- `midi_sustain {on}`、`midi_cc {controller, value}`、`midi_pitch_bend {raw?|semitones?}`。
- `levels_get {duration_ms?, interval_ms?}`：实时输出电平监控——`peak_l` / `peak_r`（0..1 线性值 + dBFS）、`clip`、`voices` / `voice_cap`、`active_notes` / `held_notes`、`sustain`、`bend`；传 `duration_ms`（>0，最大 10000）时按 `interval_ms` 采样返回时间序列及最大峰值。
- `midi_log_get {dir:"in|out|both", lines?}` / `midi_log_clear`：MIDI IN/OUT 日志（含 `MCP keyboard`/song 来源记录）。
- `midi_list`（输入/输出设备与通道过滤）、`midi_select {input?, output?}`、`midi_channel {input?, output?}`、`midi_refresh`。
- `sound_list` / `sound_set {source: "synth"|"gs"|"vst", engine?, preset?, nocturne_preset?, vst_path?, vst_favorite?, volume?, reverb?}`。
- `engine_get` / `engine_set`（Prelude 参数/patch 深度合并、Nocturne 模型等）、`engine_user {kind:"prelude"|"nocturne", op:"select|save|save_as|remove|import", ...}`。

`midi_*` 与 `keyboard_*` 区别：前者直接发声（不经过电脑键帽高亮），后者走当前 keymap、点亮电脑键盘键盘帽并按左右手通道。
