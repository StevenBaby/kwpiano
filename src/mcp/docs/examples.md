## Workflows & request examples (`examples`)

常见工作流：
1. 发现能力：`tools/list` → 需要文档时 `docs_get {}` 或 `docs_get {"section":"keyboard"}`；标准 MCP 客户端读 `initialize.instructions` / `resources/read kwpiano://docs/guide`。
2. 播放歌曲：`song_open {"path":"Nocturne in A minor.fpm"}` → `song_status` 确认 `playing:true,is_fpm:true`；调整 `song_loop {"on":true}`、`song_speed {"rate":1.0}`；停止 `song_stop`。
3. 电脑键盘演奏：
   `keyboard_play {"events":[{"key":"q","time_ms":0,"duration_ms":300},{"key":"e","time_ms":0,"duration_ms":300},{"key":"t","time_ms":300,"duration_ms":300}],"loop":true}` → `keyboard_play_stop`。
   单键测试：`keyboard_press {"key":"a","duration_ms":150}`；Sustain 用 `midi_sustain {"on":true}` 或 keymap 的 Sustain 键（标准布局 `esc`）。
4. 改设置：`settings_get` 查看 current/options → `settings_set {"chord_display_style":"degree"}` 或 `{"patch":{"volume":0.7,"theme":"dark"}}`；用 `settings_get`/`keyboard_get`/`theme_status` 验证。
5. FPM 元数据：`song_meta_get` → `song_meta_set {"comment":"..."}` → `song_meta_save`；`song_status.meta` 或 `song_meta_get` 验证。
6. 录制/导出：`song_record_start` → 演奏 → `song_record_stop {"path":"take.fpm"}`；`export_set` → `export_start` → 轮询 `export_get`。
7. UI/调试：`ui_metrics`、`viewport_info`、`log_tail`、`runtime_get`、`screenshot` 排查界面与状态。

原始 JSON-RPC 示例（Python）：

```python
import json, urllib.request
def mcp(name, args=None):
    body = json.dumps({"jsonrpc":"2.0","id":1,"method":"tools/call",
                       "params":{"name":name,"arguments":args or {}}}).encode()
    req = urllib.request.Request("http://127.0.0.1:47650/mcp", data=body,
                                 headers={"Content-Type":"application/json"})
    r = json.loads(urllib.request.urlopen(req).read())
    return json.loads(r["result"]["content"][0]["text"])

print(mcp("song_status"))
print(mcp("song_meta_get"))
```

读文档资源：

```json
{"jsonrpc":"2.0","id":1,"method":"resources/read","params":{"uri":"kwpiano://docs/guide"}}
```

注意事项：
- 长事件列表尽量控制在合理大小；`keyboard_play` 按毫秒时间线精确调度，`loop` 会循环直到停止。
- 不要盲目改用户全局设置；测试功能后恢复到原值，并说明改动。
- 出界面/状态问题时先取 `ui_metrics`、`viewport_info`、`log_tail`、`runtime_get`，少猜。
