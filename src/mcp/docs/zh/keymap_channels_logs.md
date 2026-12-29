## Keymap editing, channels, MIDI logs & terminal (`keymap_channels_logs`)

keymap 工具允许完整控制当前键位映射：
- `keymap_get` → `{name,user,base_vel,notes:[{vk,offset,hand,sounding}], funcs, edit_mode, ...}`。
- `keymap_bind {key, note, hand?}` / `keymap_unbind {key}`：把物理键绑定到音名/MIDI 数字；`keymap_func {key, kind:"key_up|key_down|oct_up|oct_down|vel_up|vel_down|sustain|group_inc|group_dec|key_sig_inc|key_sig_dec|...", ...}`。
- `keymap_base_vel {velocities:[l,r]}`、`keymap_save_as {name}`（保存为用户 map 并激活）、`keymap_delete {name}`、`keymap_edit_mode {on}`、`keymap_reset`（恢复默认 `kwpiano` 映射并把曲调重置为 C；用户自定义映射时返回错误）。
- 内置 `kwpiano.map` 等为只读；MCP `keymap_bind` 对内置 map 只改内存当前实例，重启或重新加载会恢复；需要持久化用 `keymap_save_as` 生成用户 map。
- `channels_get` / `channels_set`：调整四个槽位（总/合并、MIDI、左手、右手）颜色。
- `terminal {tab:"output|midi_in|midi_out|mcp", clear?}` 切换/清空终端页签；`midi_log_get/clear` 读写 MIDI IN/OUT 环形日志。
