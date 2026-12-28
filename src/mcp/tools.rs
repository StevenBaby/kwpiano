//! MCP tool registry, JSON-RPC tools/call dispatch and protocol handling.

use serde_json::{Value, json};

pub(super) fn tool_defs() -> Value {
    json!([
        {
            "name": "ui_metrics",
            "description": "Last frame's UI measurements: window logical size, pixels_per_point, the content scale s (window_w/1240), and the rects of the main sections (header, stage, layout, piano, footer...).",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "config_get",
            "description": "Read the current kwpiano config (config.json) as JSON.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "config_set",
            "description": "Set one top-level config key and save config.json.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "key": {"type": "string"},
                    "value": {}
                },
                "required": ["key", "value"]
            }
        },
        {
            "name": "log_tail",
            "description": "Return the last N lines of the in-memory kwpiano log.",
            "inputSchema": {
                "type": "object",
                "properties": {"lines": {"type": "integer", "default": 50}},
                "additionalProperties": false
            }
        },
        {
            "name": "ui_open",
            "description": "Open (or raise) one of the app's secondary windows: settings | log | vst | prelude | nocturne.",
            "inputSchema": {
                "type": "object",
                "properties": {"window": {"type": "string"}},
                "required": ["window"]
            }
        },
        {
            "name": "ui_close",
            "description": "Close one of the app's secondary windows: settings | log | vst | prelude | nocturne.",
            "inputSchema": {
                "type": "object",
                "properties": {"window": {"type": "string"}},
                "required": ["window"]
            }
        },
        {
            "name": "viewport_info",
            "description": "egui viewport info for the app's windows (inner/outer rect, maximized, minimized, fullscreen, focused, title).",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "viewport_cmd",
            "description": "Send an egui ViewportCommand to a window: maximize / restore / minimize / close / fullscreen / unfullscreen / focus.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "window": {"type": "string", "description": "main | settings | log | export | vst | prelude | nocturne"},
                    "cmd": {"type": "string", "description": "maximize | restore | minimize | close | fullscreen | unfullscreen | focus"}
                },
                "required": ["window", "cmd"]
            }
        },
        {
            "name": "app_restart",
            "description": "Restart kwpiano: spawn a fresh process (same executable and arguments) and exit this one.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "app_quit",
            "description": "Quit kwpiano (this process only; does not start a new one).",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "metrics_push",
            "description": "Agent → UI: record a named measurement the UI should expose (e.g. an expected size) — stored under scalars, for later comparison.",
            "inputSchema": {
                "type": "object",
                "properties": {"name": {"type": "string"}, "value": {"type": "number"}},
                "required": ["name", "value"]
            }
        }
    ])
}

pub(super) fn call_tool(name: &str, args: &Value) -> Value {
    match name {
        "ui_metrics" => super::metrics::api_metrics_json(),
        "config_get" => super::api::config_json(),
        "config_set" => {
            let key = args.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let value = args.get("value").cloned().unwrap_or(Value::Null);
            if key.is_empty() {
                return json!({"error": "missing key"});
            }
            let ok = super::api::set_json_field(key, value);
            json!({"ok": ok, "key": key})
        }
        "log_tail" => {
            let n = args.get("lines").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
            let lines = crate::log::snapshot();
            let start = lines.len().saturating_sub(n);
            json!({"lines": lines[start..]})
        }
        "ui_open" => {
            let w = args.get("window").and_then(|v| v.as_str()).unwrap_or("");
            super::viewport::push_ui_request(w, true)
        }
        "ui_close" => {
            let w = args.get("window").and_then(|v| v.as_str()).unwrap_or("");
            super::viewport::push_ui_request(w, false)
        }
        "viewport_info" => super::viewport::viewport_info(),
        "viewport_cmd" => {
            let window = args
                .get("window")
                .and_then(|v| v.as_str())
                .unwrap_or("main");
            let cmd = args.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
            super::viewport::viewport_cmd(window, cmd)
        }
        "app_restart" => match super::server::restart_self() {
            Ok(pid) => json!({"ok": true, "new_pid": pid}),
            Err(e) => json!({"error": e}),
        },
        "app_quit" => {
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(50));
                std::process::exit(0);
            });
            json!({"ok": true})
        }
        "metrics_push" => {
            let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let value = args.get("value").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            if name.is_empty() {
                return json!({"error": "missing name"});
            }
            if super::metrics::push_scalar(name, value) {
                return json!({"ok": true});
            }
            json!({"error": "metrics not initialised"})
        }
        other => json!({"error": format!("unknown tool: {other}")}),
    }
}

pub(super) fn handle_request(req: &Value) -> Option<Value> {
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let id = req.get("id").cloned();
    {
        // Log the request (tool name + args) into the MCP tab buffer.
        let detail = if method == "tools/call" {
            req.get("params")
                .map(|p| {
                    format!(
                        "{} {}",
                        p.get("name").and_then(|v| v.as_str()).unwrap_or("?"),
                        p.get("arguments")
                            .map(|a| a.to_string())
                            .unwrap_or_default()
                    )
                })
                .unwrap_or_default()
        } else {
            String::new()
        };
        super::log::mcp_log(format!("→ {method} {detail}"));
    }
    // Notifications (no id) get no response.
    let id = id?;
    let result = match method {
        "initialize" => json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "kwpiano", "version": env!("CARGO_PKG_VERSION")}
        }),
        "tools/list" => json!({"tools": tool_defs()}),
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or(Value::Null);
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let out = call_tool(name, &args);
            json!({
                "content": [{"type": "text", "text": out.to_string()}],
                "isError": out.get("error").is_some()
            })
        }
        "ping" => json!({}),
        other => {
            return Some(json!({
                "jsonrpc": "2.0", "id": id,
                "error": {"code": -32601, "message": format!("method not found: {other}")}
            }));
        }
    };
    super::log::mcp_log(format!(
        "← {method} ok ({} bytes)",
        result.to_string().len()
    ));
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}
