## Overview, transport & discovery (`overview`)

kwpiano MCP 是本机运行的 JSON-RPC 2.0 服务，**默认关闭**；在 设置 → 高级 → MCP 勾选启用后监听默认 `http://127.0.0.1:47650/mcp`（可在 `/api/info` 或 `app_info` 确认地址与 PID）。

- 协议方法：`initialize`、`ping`、`tools/list`、`tools/call`、`resources/list`、`resources/read`。
- `initialize` 返回 `instructions` 和能力声明；标准 MCP 客户端会自动把说明放进上下文。
- `resources/list` 暴露 `kwpiano://docs/guide`；`resources/read` 返回本 Markdown 文档。
- 工具 `docs_get` 可直接取文档：`{}` 返回全量，`{"section":"keyboard"}` 返回单节；可用节名见 `sections`。
- HTTP 只读接口：`GET /api/info`（端点/PID）、`/api/metrics`（UI 尺寸与区域）、`/api/viewports`、`/api/config`、`/api/log?lines=N`、`/api/mcp-log?lines=N`、`/api/docs`（本 Markdown）。
- Dashboard：`GET /`（浏览器可直接打开，含状态、配置、演奏面板、中英/明暗主题）。

调用约定：
- `tools/call` 的 `result.content[0].text` 是 JSON 字符串，需要再解析一次。
- 很多写操作把动作排入 UI 线程执行，返回 `{"ok":true,"queued":true}` 或 `{"ok":true}`；随后用读接口验证（如 `song_status`、`keyboard_get`、`settings_get`）。
- 精确参数 schema 永远以 `tools/list` 为准。
- 修改设置/播放/键位前可先快照，测试后恢复用户原设置。
