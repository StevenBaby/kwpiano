//! Read-only JSON API helpers and config helpers for MCP.

use serde_json::{Value, json};

use super::server::query_param;

/// Resolve the listen host: env > config > 127.0.0.1.
pub(super) fn host_from_config() -> String {
    if let Ok(v) = std::env::var("KWPIANO_MCP_HOST") {
        let v = v.trim();
        if !v.is_empty() {
            return v.to_string();
        }
    }
    crate::config::load()
        .mcp_host
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "127.0.0.1".to_string())
}

/// Resolve the port: env > config > default. 0 = disabled.
pub(super) fn port_from_config() -> u16 {
    if let Ok(v) = std::env::var("KWPIANO_MCP_PORT")
        && let Ok(p) = v.trim().parse::<u16>()
    {
        return p;
    }
    crate::config::load().mcp_port.unwrap_or(47650)
}
pub(super) fn api_log_json(query: &str) -> Value {
    let n = query_param(query, "lines")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(120)
        .clamp(1, 2000);
    let lines = crate::log::snapshot();
    let start = lines.len().saturating_sub(n);
    json!({"lines": lines[start..]})
}

pub(super) fn api_mcp_log_json(query: &str) -> Value {
    let n = query_param(query, "lines")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(120)
        .clamp(1, 500);
    let lines = super::log::log_snapshot();
    let start = lines.len().saturating_sub(n);
    json!({"lines": lines[start..]})
}

pub(super) fn api_info_json() -> Value {
    json!({
        "name": "kwpiano",
        "version": env!("CARGO_PKG_VERSION"),
        "pid": std::process::id(),
        "mcp_host": host_from_config(),
        "mcp_port": port_from_config(),
        "endpoint": "/mcp",
    })
}

/// Current config as a JSON value.
pub(super) fn config_json() -> Value {
    serde_json::to_value(crate::config::load()).unwrap_or_else(|e| json!({"error": e.to_string()}))
}

/// Set one top-level config field by name from a JSON value (MCP tools).
/// Unknown keys or values that do not fit the field type are rejected.
pub(super) fn set_json_field(key: &str, value: Value) -> bool {
    let mut ok = false;
    crate::config::update(|cfg| {
        let mut jv = match serde_json::to_value(&*cfg) {
            Ok(v) => v,
            Err(_) => return,
        };
        let Some(obj) = jv.as_object_mut() else {
            return;
        };
        // `skip_serializing_if = "Option::is_none"` fields are absent from the
        // serialized object until they are Some, so insert rather than require.
        obj.insert(key.to_string(), value);
        if let Ok(new_cfg) = serde_json::from_value::<crate::config::Config>(jv) {
            *cfg = new_cfg;
            ok = true;
        }
    });
    ok
}
