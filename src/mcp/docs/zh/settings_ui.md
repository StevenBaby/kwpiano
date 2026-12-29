## Settings, theme, language, windows & UI (`settings_ui`)

设置：
- `settings_get`：返回 persisted `config`、`effective_language`、`gpu.adapters`、`midi`、`options`、`supported_settings_keys`。
- `settings_set`：可传扁平对象或 `{"patch":{...}}`；支持 `language`(system/zh/en)、`theme`(dark/light)、`dark`、`volume`、`reverb`、`sound_source`、`builtin_engine`、`preset`、`nocturne_preset`、`midi_input`、`midi_output`、`midi_input_channel`、`midi_output_channel`、`qwerty`、`graphics_quality`、`ui_scale`（`null`/`0` = 自动，或 `0.75`–`2.0`）、`key_signature`、`loop_playback`、`playback_speed`、`audio_host`、`audio_device`、`wasapi_mode`、`vst_path`、`vst_favorite`、`chord_display_style`(name/degree)、`keymap`、`keyboard_layout`、`show_layout`、`show_piano`、`piano_view`、`key_label_style`、`active_note_style`、`sustain_latch`、`sustain_blink`、`active_note_decay`、`active_chord_decay` 等；未知键报错并附 `supported_settings_keys`。
- `language_set {language}` / `language_status`；`theme_set {theme}` / `theme_toggle` / `theme_status`。
- `config_get` / `config_set {key, value}`：顶层 config.json 字段读写。
- `channels_get` / `channels_set`：-2/-1/0/1 四个显示槽位的颜色（RGB/#hex）。
- MCP 访问令牌：设置 → 高级 → MCP 中可查看/修改 token 并「重新生成」；对应 config 字段 `mcp_token`，保存后立即生效，旧 Dashboard/API/MCP 链接会失效。也可用环境变量 `KWPIANO_MCP_TOKEN` 指定初始令牌。

窗口与调试：
- `ui_open {window}` / `ui_close {window}`（settings/log/vst/prelude/nocturne 等）；`settings_tab {tab}`（audio/midi/sound/engine/file/channels/interface/advanced/about 等）。
- `viewport_info`、`viewport_cmd {window, cmd}`（maximize/restore/minimize/close/fullscreen/unfullscreen/focus/repaint 等）、`fullscreen {window?, on?}`、`window_set {window?, x, y, width, height, maximized?}`。
- `ui_metrics`：最近一帧 UI 尺寸、缩放与区域 rect；`metrics_push` 可写入自定义测量值。
- `cards_get` / `cards_set`：读取或操作主窗口卡片（`stage`、`layout`、`piano`、`staff`）。每张卡片可停靠主界面自由画布或弹出为独立窗口（`{card}_docked`），可添加/关闭（`{card}_visible`）、移动（`{card}_x`、`{card}_y`，相对画布的 UI 基础单位）、缩放（`{card}_w`、`{card}_h`，`null` 恢复默认）及单独开关宽高比锁（`{card}_aspect_lock`）。`{"reset": true}` 重置尺寸和位置；修改会排入 UI 线程并写入 config。主右键菜单的 **卡片** 子菜单（在 **文件** 下方）包含 **添加卡片** 和当前卡片的菜单（宽高比锁、弹出/停靠、重置、关闭）。`staff` 卡片实时显示五线谱（高音/低音大谱表）。
- `stage_aspect_lock` / `layout_aspect_lock` / `piano_aspect_lock` / `staff_aspect_lock`（设置项，默认全部开启）：每张卡片各自的保持宽高比锁。信息卡/布局卡/五线谱卡在首次锁定缩放时捕获当前比例；钢琴卡按真实琴键区比例锁定（52 个白键 × 23.5mm 宽 / 150mm 长，宽高比约 8.15:1）。每张卡片的右键菜单也可单独开关。`show_staff`（设置项，默认开启）控制五线谱卡片显示。
- `screenshot {window?, path?}`：抓取应用内窗口 PNG。
- `runtime_get`、`audio_get`、`audio_control {action:"asio_panel"|"restart"}`、`app_info`、`app_restart`、`app_quit`、`log_tail {lines?}`、`terminal {tab?, clear?}`。
- 注意：`app_restart`/`app_quit` 会关闭当前进程，非必要不要调用。
