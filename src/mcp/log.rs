//! In-memory MCP request/response log (Terminal MCP tab).

use std::sync::Mutex;

/// Separate buffer for the MCP server (requests/responses), shown in the
/// Terminal window's MCP tab. Not mirrored into the main log file.
static MCP_LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
const MCP_MAX_LINES: usize = 500;

pub(crate) fn mcp_log(msg: impl AsRef<str>) {
    let ms = crate::log::elapsed_ms();
    if let Ok(mut g) = MCP_LINES.lock() {
        g.push(format!("{ms:8.1} ms  {}", msg.as_ref()));
        if g.len() > MCP_MAX_LINES {
            let extra = g.len() - MCP_MAX_LINES;
            g.drain(..extra);
        }
    }
}

pub(crate) fn log_snapshot() -> Vec<String> {
    MCP_LINES.lock().map(|g| g.clone()).unwrap_or_default()
}

pub(crate) fn clear_log() {
    if let Ok(mut g) = MCP_LINES.lock() {
        g.clear();
    }
}
