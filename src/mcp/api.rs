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

/// Resolve the port: env > config > default. 0 = disabled (default).
pub(super) fn port_from_config() -> u16 {
    if let Ok(v) = std::env::var("KWPIANO_MCP_PORT")
        && let Ok(p) = v.trim().parse::<u16>()
    {
        return p;
    }
    crate::config::load().mcp_port.unwrap_or(0)
}

fn generate_token() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static COUNTER: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let local = 0u8;
    let addr = std::ptr::addr_of!(local) as u64;
    let mut state = now
        ^ ((std::process::id() as u64) << 32)
        ^ addr.rotate_left(17)
        ^ COUNTER.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    let mut out = String::with_capacity(32);
    for _ in 0..2 {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        let v = state.wrapping_mul(0x2545_F491_4F6C_DD1D);
        out.push_str(&format!("{v:016x}"));
    }
    out
}

/// Token for dashboard / `/api/*` access: env `KWPIANO_MCP_TOKEN` > config;
/// generated and persisted in `config.json` when missing.
static MCP_TOKEN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub(super) fn token_from_config() -> String {
    let mut guard = MCP_TOKEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(token) = guard.as_ref() {
        return token.clone();
    }
    let initial = if let Ok(v) = std::env::var("KWPIANO_MCP_TOKEN") {
        let v = v.trim().to_string();
        if v.is_empty() { None } else { Some(v) }
    } else {
        None
    }
    .or_else(|| {
        crate::config::load()
            .mcp_token
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
    })
    .unwrap_or_else(|| {
        let token = generate_token();
        crate::config::update(|c| c.mcp_token = Some(token.clone()));
        token
    });
    *guard = Some(initial.clone());
    initial
}

pub(super) fn validate_token(raw: &str) -> Result<String, String> {
    let token = raw.trim();
    if !(4..=128).contains(&token.len()) {
        return Err("token must be 4-128 characters".to_string());
    }
    if !token
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '~' | '-'))
    {
        return Err("token may only contain A-Z a-z 0-9 . _ ~ -".to_string());
    }
    Ok(token.to_string())
}

/// Update the dashboard/API/MCP access token at runtime and persist it.
pub(super) fn set_token(raw: &str) -> Result<String, String> {
    let token = validate_token(raw)?;
    {
        let mut guard = MCP_TOKEN.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(token.clone());
    }
    crate::config::update(|c| c.mcp_token = Some(token.clone()));
    crate::log::log("mcp: access token updated");
    Ok(token)
}

/// Generate a fresh random token, apply it immediately and persist it.
pub(super) fn regenerate_token() -> String {
    let token = generate_token();
    {
        let mut guard = MCP_TOKEN.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(token.clone());
    }
    crate::config::update(|c| c.mcp_token = Some(token.clone()));
    crate::log::log("mcp: access token regenerated");
    token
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
        "version": crate::version_full(),
        "build": crate::build_info_json(),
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

#[cfg(test)]
mod token_tests {
    use super::*;

    #[test]
    fn token_validation_rules() {
        assert_eq!(validate_token(" abcd_12-Z.~ ").unwrap(), "abcd_12-Z.~");
        assert!(validate_token("abc").is_err());
        assert!(validate_token("bad token").is_err());
        assert!(validate_token("bad&token").is_err());
        assert!(validate_token(&generate_token()).is_ok());
    }
}
