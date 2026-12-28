kwpiano is a local Windows piano performance/audio app controlled through this MCP server.
- Documentation index: read MCP resource kwpiano://docs/index (over authenticated MCP) or GET /api/docs/index?token=<token> (JSON). The index links the full guide, sections, tokenized MCP endpoint and fetch URLs.
- MCP endpoint: JSON-RPC 2.0 over HTTP (initialize, tools/list, tools/call, resources/list, resources/read). All HTTP routes (dashboard, /api/*, /mcp) require the token (query ?token=, X-KWPIANO-Token, or Authorization: Bearer) and return 403 without it; settings-issued links include ?token=.
- tools/list gives exact JSON Schemas for every tool; tools/call results put JSON text in content[0].text.
- Workflow: read docs index/guide -> tools/list -> tools/call -> verify with state tools (song_status, keyboard_get, settings_get, ui_metrics, log_tail).
- Common tools: song_open/song_status for .fpm/.mid transport; keyboard_key/keyboard_press/keyboard_play for direct computer-keyboard performance; midi_* for direct synth notes; settings_get/settings_set for live settings.
