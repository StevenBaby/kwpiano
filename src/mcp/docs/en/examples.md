## Workflows & request examples (`examples`)

Common workflows:
1. Discover capabilities: `tools/list`; fetch docs with `docs_get {}` or `docs_get {"section":"keyboard","lang":"en"}`; standard MCP clients read `initialize.instructions` / `resources/read kwpiano://docs/en/guide`.
2. Play a song: `song_open {"path":"Nocturne in A minor.fpm"}` → `song_status` confirms `playing:true,is_fpm:true`; adjust `song_loop {"on":true}`, `song_speed {"rate":1.0}`; stop with `song_stop`.
3. Computer-keyboard performance:
   `keyboard_play {"events":[{"key":"q","time_ms":0,"duration_ms":300},{"key":"e","time_ms":0,"duration_ms":300},{"key":"t","time_ms":300,"duration_ms":300}],"loop":true}` → `keyboard_play_stop`.
   Single key: `keyboard_press {"key":"a","duration_ms":150}`; Sustain: `midi_sustain {"on":true}` or the keymap Sustain key (standard layout `esc`).
4. Change settings: `settings_get` to inspect current/options → `settings_set {"chord_display_style":"degree"}` or `{"patch":{"volume":0.7,"theme":"dark"}}`; verify with `settings_get`/`keyboard_get`/`theme_status`.
5. FPM metadata: `song_meta_get` → `song_meta_set {"comment":"..."}` → `song_meta_save`; verify with `song_status.meta` or `song_meta_get`.
6. Record/export: `song_record_start` → perform → `song_record_stop {"path":"take.fpm"}`; `export_set` → `export_start` → poll `export_get`.
7. UI/debug: `ui_metrics`, `viewport_info`, `log_tail`, `runtime_get`, `screenshot` to inspect UI/state.

Raw JSON-RPC example (Python):

```python
import json, urllib.request
TOKEN = "YOUR_MCP_TOKEN"
def mcp(name, args=None):
    body = json.dumps({"jsonrpc":"2.0","id":1,"method":"tools/call",
                       "params":{"name":name,"arguments":args or {}}}).encode()
    req = urllib.request.Request("http://127.0.0.1:47650/mcp?token=" + TOKEN, data=body,
                                 headers={"Content-Type":"application/json"})
    r = json.loads(urllib.request.urlopen(req).read())
    return json.loads(r["result"]["content"][0]["text"])

print(mcp("song_status"))
print(mcp("song_meta_get"))
```

Read a docs resource (MCP request still needs the token on the connection/query):

```json
{"jsonrpc":"2.0","id":1,"method":"resources/read","params":{"uri":"kwpiano://docs/en/guide"}}
```

Notes:
- Keep large event lists reasonable; `keyboard_play` schedules by millisecond timeline and `loop` repeats until stopped.
- Do not blindly overwrite global user settings; restore them after testing and describe changes.
- For UI/state issues, inspect `ui_metrics`, `viewport_info`, `log_tail`, `runtime_get` before guessing.
