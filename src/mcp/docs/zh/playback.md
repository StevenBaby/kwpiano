## Song playback (FPM / MIDI) & transport (`playback`)

歌曲走 kwpiano 自身走带流程，支持 `.fpm`（FreePiano）和 `.mid/.midi`。相对路径相对歌曲目录解析（通常是 `dist/song/`），也接受绝对路径。

工具：
- `song_open {path, autoplay?: true}`：打开并默认播放；FPM 会加载内嵌 keymap、设置组、左右手通道、Sustain 等。
- `file_drop {paths:[...]} / {path}`：模拟把文件拖到主窗口走拖拽打开流程；`.fpm/.mid/.midi` 等同 `song_open`，`.map` 加载键盘映射；多个文件只打开第一个支持的。
- `song_play` / `song_pause` / `song_stop`：播放、暂停、停止。
- `song_seek {position_ms}`、`song_loop {on}`、`song_speed {rate}`（0.25–4.0）。
- `song_status`：返回 `playing/paused/title/position_ms/duration_ms/path/loop/speed/is_fpm/meta`；`meta` 为 FPM 的 title/author/instrument/comment。
- `song_close`：停止并关闭当前歌曲。
- `song_record_start` / `song_record_stop {path?, title?}` / `song_record_status`：采集演奏并保存为 `.fpm`。
- `song_meta_get` / `song_meta_set {title?, author?, instrument?, comment?}` / `song_meta_save` / `song_meta_save_as {path}`：读取/修改/保存 FPM 元数据；`song_meta_set` 只改内存，需 `song_meta_save` 落盘（或 `save_as`）。

注意：
- MIDI 多轨歌曲按音符轨顺序分配左右手通道：第一条有音符的轨 → 左手 channel 0，第二条 → 右手 channel 1；多轨文件可据此调整轨顺序。
- FPM 可内嵌键位/Sustain/设置组/左右手颜色，播放时电脑键盘键帽和钢琴键同步点亮。
- 打开/重新打开 FPM 时会把文件内嵌的键盘映射和初始设置组（曲调、力度、左右手八度）覆盖到当前实时键盘设置；播放途中修改曲调/力度/键盘映射会立即作用于实时演奏，同时 FPM 演奏仍按原记录的物理按键位置、通过当前实时映射/设置发声（音符/移调/力度实时生效）；重新打开文件会再次用文件内嵌映射覆盖。
- `song_open` 默认 `autoplay:true`，会在 UI 线程执行并开始播放。
