# kwpiano MCP guide

面向大模型 / AI agent 的 kwpiano 本地 MCP 使用说明。
- 文档索引（JSON）：`GET /api/docs/index` 或 MCP resource `kwpiano://docs/index`
- 文档指南（Markdown）：`GET /api/docs` 或 resource `kwpiano://docs/guide`；分节 resource：`kwpiano://docs/section/<key>`
- Endpoint: `http://127.0.0.1:47650/mcp`（JSON-RPC 2.0；`initialize`、`tools/list`、`tools/call`、`resources/list`、`resources/read`）
- Dashboard: `http://127.0.0.1:47650/`
- 精确工具 schema 以 `tools/list` 为准；工具结果在 `result.content[0].text`（JSON 字符串）。
