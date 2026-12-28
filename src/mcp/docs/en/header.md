# kwpiano MCP guide (English)

LLM / AI-agent usage guide for the local kwpiano MCP server.
- Documentation index (JSON): `GET /api/docs/en/index` or MCP resource `kwpiano://docs/en/index`
- Full guide (Markdown): `GET /api/docs/en` or resource `kwpiano://docs/en/guide`; per-section resource: `kwpiano://docs/en/section/<key>`
- Endpoint: `http://127.0.0.1:47650/mcp?token=<token>` (JSON-RPC 2.0: `initialize`, `tools/list`, `tools/call`, `resources/list`, `resources/read`)
- Auth: Dashboard, `/api/*` and `/mcp` all require the token (query `?token=`, header `X-KWPIANO-Token: <token>`, or `Authorization: Bearer <token>`). Missing or wrong token returns HTTP 403. Dashboard / prompt / endpoint links in Settings include the token.
- Dashboard: `http://127.0.0.1:47650/?token=<token>`
- Exact tool schemas are defined by `tools/list`; tool results are JSON text in `result.content[0].text`.

Chinese documentation is also available at `GET /api/docs/index` and `kwpiano://docs/index`.
