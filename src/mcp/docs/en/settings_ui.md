## Settings, theme, language, windows & UI (`settings_ui`)

Settings:
- `settings_get`: returns persisted `config`, `effective_language`, `gpu.adapters`, `midi`, `options`, `supported_settings_keys`.
- `settings_set`: pass flat keys or `{"patch":{...}}`; supports `language`(system/zh/en), `theme`(dark/light), `dark`, `volume`, `reverb`, `sound_source`, `builtin_engine`, `preset`, `nocturne_preset`, `midi_input`, `midi_output`, `midi_input_channel`, `midi_output_channel`, `qwerty`, `graphics_quality`, `ui_scale` (`null`/`0` = auto, or `0.75`–`2.0`), `key_signature`, `loop_playback`, `playback_speed`, `audio_host`, `audio_device`, `wasapi_mode`, `vst_path`, `vst_favorite`, `chord_display_style`(name/degree), `keymap`, `keyboard_layout`, `show_layout`, `show_piano`, `piano_view`, `key_label_style`, `active_note_style`, `sustain_latch`, `sustain_blink`, `active_note_decay`, `active_chord_decay`, etc.; unknown keys return an error with `supported_settings_keys`.
- `language_set {language}` / `language_status`; `theme_set {theme}` / `theme_toggle` / `theme_status`.
- `config_get` / `config_set {key, value}`: read/write top-level config.json fields.
- `channels_get` / `channels_set`: colors for slots -2/-1/0/1 (RGB/#hex).
- MCP access token: Settings → Advanced → MCP lets you view/edit `mcp_token` and click "Regenerate"; changes apply immediately and invalidate old Dashboard/API/MCP links. Environment variable `KWPIANO_MCP_TOKEN` can provide the initial token.

Windows & debugging:
- `ui_open {window}` / `ui_close {window}` (settings/log/vst/prelude/nocturne, etc.); `settings_tab {tab}` (audio/midi/sound/engine/file/channels/interface/advanced/about, etc.).
- `viewport_info`, `viewport_cmd {window, cmd}` (maximize/restore/minimize/close/fullscreen/unfullscreen/focus/repaint, etc.), `fullscreen {window?, on?}`, `window_set {window?, x, y, width, height, maximized?}`.
- `ui_metrics`: last frame UI size, scale and section rects; `metrics_push` records custom measurements.
- `cards_get` / `cards_set`: read or manipulate the main cards (`stage`, `layout`, `piano`, `staff`). Each card can be docked in the main free-position canvas or popped out as its own OS window (`{card}_docked`), added/closed (`{card}_visible`), moved (`{card}_x`, `{card}_y` in UI base units relative to the canvas), resized (`{card}_w`, `{card}_h`; `null` resets), and have its per-card aspect lock toggled (`{card}_aspect_lock`). `{"reset": true}` resets sizes/positions; changes are queued to the UI thread and persisted in config. The main right-click menu's **Cards** submenu (below **File**) contains **Add card** and the current card's menu (aspect lock, pop out/dock, reset, close). The `staff` card renders live notes on a treble/bass grand staff.
- `stage_aspect_lock` / `layout_aspect_lock` / `piano_aspect_lock` / `staff_aspect_lock` (settings, all default true): per-card keep-aspect-ratio lock for resizing. Stage/layout/staff capture their current ratio on first locked resize; the piano locks the real keybed ratio (52 white keys × 23.5 mm wide / 150 mm long, ≈ 8.15:1). The same options are in each card's right-click menu. `show_staff` (setting, default true) controls the staff-notation card.
- `screenshot {window?, path?}`: capture an in-app viewport to PNG.
- `runtime_get`, `audio_get`, `audio_control {action:"asio_panel"|"restart"}`, `app_info`, `app_restart`, `app_quit`, `log_tail {lines?}`, `terminal {tab?, clear?}`.
- Note: `app_restart` / `app_quit` terminate the current process; avoid unless needed.
