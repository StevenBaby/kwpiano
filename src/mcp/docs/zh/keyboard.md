## Computer-keyboard performance & layout (`keyboard`)

电脑键盘演奏通过 keymap（键位映射）转成音符并按左右手通道发声，屏幕上的 104/61 键电脑键盘键帽与钢琴键都会点亮。

直接演奏工具：
- `keyboard_key {key, down?}`：按住/松开一个物理键（`down:false` 松开）。key 例子：`a`, `q`, `z`, `tab`, `space`, `lctrl`, `lalt`, `rctrl`, `esc`, `num1`, `num+`, `numlock`, `left`, `up` 等。
- `keyboard_press {key, duration_ms?}`：敲一下（默认 120 ms）。
- `keyboard_play {events:[{key|vk, time_ms?, duration_ms?}], loop?, gap_ms?}`：按时间线自动演奏一串电脑键盘按键；同一时刻多个键可同时按下；`loop:true` 循环直到 `keyboard_play_stop`。
- `keyboard_play_stop`：立即停止并释放所有模拟按键（返回 generation 与 released_keys）。
- 模拟按键与真实键盘走同一 keymap，支持左右手通道与力度、Sustain 功能键（如 `esc`）；也支持在歌曲播放时叠加按键。

键位与布局控制：
- `keyboard_get`：完整实时状态（layout、keymap、groups、properties、当前按键/延音等）。
- `keyboard_props_set`：实时调整 qwerty、key_signature、hand_channels、octave_left/right、velocity_left/right、sustain_latch、sustain_blink、active_note_decay、chord_display_style 等。
- `keyboard_layout_set`：layout=`full104|compact61|none`、show_panel、keymap 名称、reload_keymaps、show_piano、piano_view、key_label_style、active_note_style、chord_display_style。
- `keymap_get` / `keymap_bind {key, note, hand?}` / `keymap_unbind` / `keymap_func {key, kind, ...}` / `keymap_base_vel [l,r]` / `keymap_save_as {name}` / `keymap_delete` / `keymap_edit_mode`。
- `keyboard_groups_list` / `keyboard_group_select {index}` / `keyboard_group_update {octaves?, velocities?, key_signature?, ...}` / `keyboard_group_op {op}`：多组键位预设（1-based 索引）。

键位约定：
- 常规 `kwpiano` 标准布局是白键映射：主键盘 z/x/c/v/b/n/m…、a/s/d/f/g/h/j…、q/w/e/r/t/y…、1..；数字小键盘/方向键是右手通道（num5..、num+、numlock、num/、num*、num- 等）。无黑键，变化音可通过 `keymap_bind` 绑定到空闲键或使用自定义 keymap。
- 标点/功能键名兼容 `;` `'` `,` `.` `/` `\` `[` `]` `-` `=` `back` `tab` `caps` `shift` `rshift` `enter` `lctrl` `rctrl` `lalt` `ralt` `space` `menu` `esc` `up/down/left/right` `insert/delete/home/end/pgup/pgdn` `num0..num9` `num.` `numenter` `num+` `num-` `num*` `num/` `numlock`。
- 音名可用 `C4`、`F#4`、`Bb3` 或 MIDI 数字；通道/左右手通过 keymap 的 hand 0/1 映射。
- 若当前为 FPM 播放时的内嵌 keymap，播放期间界面使用歌曲内嵌映射；停止/退出后恢复基础 keymap。
