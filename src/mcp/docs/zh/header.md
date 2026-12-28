# kwpiano MCP guide

面向大模型 / AI agent 的 kwpiano 本地 MCP 使用说明。
- 文档索引（JSON）：`GET /api/docs/index` 或 MCP resource `kwpiano://docs/index`
- 文档指南（Markdown）：`GET /api/docs` 或 resource `kwpiano://docs/guide`；分节 resource：`kwpiano://docs/section/<key>`
- English docs: `GET /api/docs/en` / `GET /api/docs/en/index` / `kwpiano://docs/en/guide` / `kwpiano://docs/en/index`
- Endpoint: `http://127.0.0.1:47650/mcp?token=<token>`（JSON-RPC 2.0；`initialize`、`tools/list`、`tools/call`、`resources/list`、`resources/read`）
- 鉴权：Dashboard、`/api/*` 与 `/mcp` 都需要 `token`（查询参数 `?token=`、请求头 `X-KWPIANO-Token` 或 `Authorization: Bearer`，浏览器用 Cookie `kwpiano_token`）；不带 token 直接返回 HTTP 403。设置页的 Dashboard / 提示词 / MCP 地址已自带 token。
- Dashboard: `http://127.0.0.1:47650/?token=<token>`
- 精确工具 schema 以 `tools/list` 为准；工具结果在 `result.content[0].text`（JSON 字符串）。
