## Overview, transport & discovery (`overview`)

kwpiano's MCP server is a local JSON-RPC 2.0 over HTTP service. It is **disabled by default**; enable it in Settings → Advanced → MCP. Once enabled it listens on `http://127.0.0.1:47650/mcp` by default (confirm host/port and PID with `/api/info` or `app_info`).

- Protocol methods: `initialize`, `ping`, `tools/list`, `tools/call`, `resources/list`, `resources/read`.
- `initialize` returns `instructions` and capability declarations; standard MCP clients inject the instructions into context automatically.
- `resources/list` exposes guide/index/section resources in English and Chinese; `resources/read` returns the Markdown/JSON text.
- Tool `docs_get`: `{}` returns the full guide, `{"section":"keyboard"}` returns one section; pass `"lang":"en"` for English or `"lang":"zh"` for Chinese (default `zh` for legacy endpoints; English resources/HTTP `/api/docs/en*` are always English). Section keys are listed in `sections`.
- HTTP read-only endpoints: `GET /api/info` (endpoint/PID), `/api/metrics` (UI metrics), `/api/viewports`, `/api/config`, `/api/log?lines=N`, `/api/mcp-log?lines=N`, `/api/docs` (guide Markdown), `/api/docs/index` (JSON index); English variants: `/api/docs/en`, `/api/docs/en/index`, `/api/docs/en/section/<key>`.
- Dashboard: `GET /` (browser UI with status, config, play panel, zh/en and dark/light themes).

Conventions:
- `tools/call` returns `result.content[0].text` as a JSON string; parse it once more.
- Many write operations queue work onto the UI thread and return `{"ok":true,"queued":true}` or `{"ok":true}`; verify with read tools (`song_status`, `keyboard_get`, `settings_get`, etc.).
- Always use `tools/list` for exact parameter schemas.
- Snapshot user settings before testing and restore them afterwards.
