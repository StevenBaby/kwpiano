//! Local MCP (Model Context Protocol) server for measuring and controlling the UI.
//!
//! Serves JSON-RPC 2.0 over HTTP on `host:port` (`POST /mcp`, streamable HTTP MCP
//! transport: `initialize`, `tools/list`, `tools/call`) plus a browser dashboard
//! and read-only JSON endpoints on `GET /`.
//!
//! Host: `KWPIANO_MCP_HOST` env var, else config `mcp_host`, else 127.0.0.1.
//! Port: `KWPIANO_MCP_PORT` env var, else config `mcp_port`, else 0 (disabled by default).
//! Set `KWPIANO_MCP_PORT=47650` / enable in Settings → Advanced → MCP to start it.
//! Bind 0.0.0.0 (or a LAN IP) to allow remote debugging; there is no auth.

mod api;
mod dashboard;
mod docs;
mod log;
mod metrics;
mod screenshot;
mod server;
mod settings;
mod tools;
mod viewport;

pub(crate) use log::{clear_log, log_snapshot};
pub(crate) use settings::settings_section_ui;

/// Register MCP as a probe observer and start the local HTTP server.
pub fn register(ctx: &eframe::egui::Context) {
    viewport::set_ctx(ctx);
    crate::probe::register(metrics::init_observer());
    crate::log::log("mcp: observer registered");
    server::spawn_server();
}
