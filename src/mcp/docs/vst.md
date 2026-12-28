## VST manager & plugins (`vst`)

VST 管理器由独立的 VST 宿主窗口/线程承载，异步扫描。
- `vst_get`：已加载插件/实例/编辑器状态、扫描列表、收藏、最近、路径等。
- `vst_scan`：异步重新扫描；`vst_scan_paths` 增删扫描目录。
- `vst_load {path?|name?|favorite?|id?, fresh?}`、`vst_editor {action:"open"|"close"|"toggle"}`、`vst_reset`、`vst_save_state`。
- `vst_favorite {op:"add"|"remove"|"rename"|"copy"|"move"|"clear", ...}`、`vst_recent {op:"remove"|"clear", ...}`。
- `vst_set {tab?, grouping?}`：切换管理器页签（instruments/effects/settings）与分组（flat/folder/vendor/type/recent/favorite 等）。
- 扫描/GUI 状态变化异步到达，操作后用 `vst_get` 轮询确认；不要假设扫描是同步完成的。
