## VST manager & plugins (`vst`)

The VST manager is hosted in its own window/thread; scanning is asynchronous.
- `vst_get`: loaded plugin/instance/editor state, scanned list, favorites, recent, paths, etc.
- `vst_scan`: rescan asynchronously; `vst_scan_paths` adds/removes scan folders.
- `vst_load {path?|name?|favorite?|id?, fresh?}`, `vst_editor {action:"open"|"close"|"toggle"}`, `vst_reset`, `vst_save_state`.
- `vst_favorite {op:"add"|"remove"|"rename"|"copy"|"move"|"clear", ...}`, `vst_recent {op:"remove"|"clear", ...}`.
- `vst_set {tab?, group?}`: switch manager tab (instruments/effects/settings) and grouping (flat/folder/vendor/type/recent/favorites).
- Scan/GUI state changes arrive asynchronously; poll `vst_get` after actions and do not assume scanning is synchronous.
