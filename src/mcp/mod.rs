//! A tiny MCP (Model Context Protocol) server so an agent can inspect the UI.
//!
//! Serves JSON-RPC 2.0 over HTTP on 127.0.0.1:<port> (`POST /mcp`), the
//! "streamable HTTP" MCP transport: `initialize`, `tools/list`, `tools/call`.
//!
//! The tools read the same measurement snapshot the UI writes every frame
//! ([`Metrics`]) plus `config.json` and the in-memory log buffer. The server
//! runs on its own thread and never touches egui state: it only looks at the
//! `Arc<Mutex<Metrics>>` handle installed by the UI.
//!
//! Port: `KWPIANO_MCP_PORT` env var, else config `mcp_port`, else 47650.
//! Set `KWPIANO_MCP_PORT=0` (or config `mcp_port: 0`) to disable.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex, OnceLock};

use eframe::egui;
use serde_json::{Value, json};

use crate::probe::{Action, FrameInfo, Observer, WindowKind};

/// One measured rectangle (logical px, window coordinates).
#[derive(Clone, Debug)]
pub struct Section {
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// What the UI measured on its last frame.
#[derive(Clone, Debug, Default)]
pub struct Metrics {
    pub frame: u64,
    /// Window inner size in egui logical points.
    pub window_w: f32,
    pub window_h: f32,
    /// egui's pixels-per-point (OS display scale factor).
    pub ppp: f32,
    /// The UI's own content scale `s` (window width / BASE_W).
    pub ui_scale: f32,
    /// OS scale factor reported by winit (device pixels per point).
    pub scale_factor: f32,
    pub sections: Vec<Section>,
    /// Named scalar measurements: base font size, etc.
    pub scalars: Vec<(String, f32)>,
}

/// The egui Context (set once at startup) so MCP tools can send viewport
/// commands / read viewport info.
static EGUI_CTX: OnceLock<eframe::egui::Context> = OnceLock::new();

fn egui_ctx() -> Option<&'static eframe::egui::Context> {
    EGUI_CTX.get()
}

/// Map a friendly window name to its egui viewport id.
fn viewport_id_for(window: &str) -> Option<eframe::egui::ViewportId> {
    use eframe::egui::ViewportId;
    match window {
        "main" | "root" => Some(ViewportId::ROOT),
        "settings" => Some(ViewportId::from_hash_of("kwpiano-settings")),
        "log" | "terminal" => Some(ViewportId::from_hash_of("kwpiano-log")),
        "export" => Some(ViewportId::from_hash_of("kwpiano-export-dialog")),
        "vst" => Some(ViewportId::from_hash_of("kwpiano-vst")),
        "song" | "song-meta" => Some(ViewportId::from_hash_of("kwpiano-song-meta")),
        "prelude" => Some(ViewportId::from_hash_of("Prelude")),
        "nocturne" => Some(ViewportId::from_hash_of("Nocturne")),
        _ => None,
    }
}

fn viewport_cmd(window: &str, cmd: &str) -> Value {
    use eframe::egui::ViewportCommand;
    let Some(ctx) = egui_ctx() else {
        return json!({"error": "egui context not set"});
    };
    let Some(id) = viewport_id_for(window) else {
        return json!({"error": format!("unknown window: {window}")});
    };
    let c = match cmd {
        "maximize" => ViewportCommand::Maximized(true),
        "restore" | "unmaximize" => ViewportCommand::Maximized(false),
        "minimize" => ViewportCommand::Minimized(true),
        "close" => ViewportCommand::Close,
        "fullscreen" => ViewportCommand::Fullscreen(true),
        "unfullscreen" => ViewportCommand::Fullscreen(false),
        "focus" => ViewportCommand::Focus,
        "paint_while_hidden" => ViewportCommand::RequestPaintWhileHidden,
        "repaint" => {
            ctx.request_repaint_of(id);
            return json!({"ok": true, "window": window, "cmd": "repaint"});
        }
        other => return json!({"error": format!("unknown cmd: {other}")}),
    };
    ctx.send_viewport_cmd_to(id, c);
    // Wake the UI so the command is processed (and that window's own pass).
    ctx.request_repaint();
    ctx.request_repaint_of(id);
    json!({"ok": true, "window": window, "cmd": cmd})
}

fn viewport_info() -> Value {
    use eframe::egui::ViewportId;
    let Some(ctx) = egui_ctx() else {
        return json!({"error": "egui context not set"});
    };
    let names = [
        ("main", ViewportId::ROOT),
        ("settings", ViewportId::from_hash_of("kwpiano-settings")),
        ("log", ViewportId::from_hash_of("kwpiano-log")),
        ("export", ViewportId::from_hash_of("kwpiano-export-dialog")),
        ("vst", ViewportId::from_hash_of("kwpiano-vst")),
        ("prelude", ViewportId::from_hash_of("Prelude")),
        ("nocturne", ViewportId::from_hash_of("Nocturne")),
    ];
    let mut out = serde_json::Map::new();
    for (name, id) in names {
        let info = ctx.viewport_for(id, |v| {
            let vi = v.input.viewport();
            json!({
                "inner_rect": vi.inner_rect.map(|r| json!({"x": r.left(), "y": r.top(), "w": r.width(), "h": r.height()})),
                "outer_rect": vi.outer_rect.map(|r| json!({"x": r.left(), "y": r.top(), "w": r.width(), "h": r.height()})),
                "maximized": vi.maximized,
                "minimized": vi.minimized,
                "fullscreen": vi.fullscreen,
                "focused": vi.focused,
                "visible": vi.visible(),
                "occluded": vi.occluded,
                "title": vi.title,
                "native_pixels_per_point": vi.native_pixels_per_point,
            })
        });
        out.insert(name.to_string(), info);
    }
    Value::Object(out)
}

/// How many times `App::logic` ran (diagnostics: a stalled frame counter with a
/// growing logic_tick means eframe is running PassMode::LogicOnly).
static LOGIC_TICKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Counts UI passes of each secondary window — diagnostics.
static WIN_UI_TICKS: Mutex<Vec<(String, u64)>> = Mutex::new(Vec::new());

fn window_ui_ticks() -> Vec<(String, u64)> {
    WIN_UI_TICKS.lock().map(|g| g.clone()).unwrap_or_default()
}

static METRICS: OnceLock<Arc<Mutex<Metrics>>> = OnceLock::new();

fn metrics() -> Option<Arc<Mutex<Metrics>>> {
    METRICS.get().cloned()
}

/// MCP's probe observer: translates the generic probe hooks into the metrics
/// snapshot and diagnostics read by the MCP tools.
struct McpObserver;

impl Observer for McpObserver {
    fn begin_frame(&self) {
        if let Some(m) = metrics()
            && let Ok(mut g) = m.lock()
        {
            g.frame += 1;
            g.sections.clear();
            g.scalars.clear();
        }
    }

    fn section(&self, name: &'static str, rect: eframe::egui::Rect) {
        if let Some(m) = metrics()
            && let Ok(mut g) = m.lock()
        {
            g.sections.retain(|s| s.name != name);
            g.sections.push(Section {
                name: name.to_string(),
                x: rect.left(),
                y: rect.top(),
                w: rect.width(),
                h: rect.height(),
            });
        }
    }

    fn scalar(&self, name: &'static str, value: f32) {
        if let Some(m) = metrics()
            && let Ok(mut g) = m.lock()
        {
            g.scalars.retain(|(k, _)| k != name);
            g.scalars.push((name.to_string(), value));
        }
    }

    fn finish_frame(&self, info: FrameInfo) {
        if let Some(m) = metrics()
            && let Ok(mut g) = m.lock()
        {
            g.window_w = info.window_w;
            g.window_h = info.window_h;
            g.ppp = info.ppp;
            g.ui_scale = info.ui_scale;
            if info.scale_factor > 0.0 {
                g.scale_factor = info.scale_factor;
            }
        }
    }

    fn logic_tick(&self) {
        LOGIC_TICKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    fn window_tick(&self, name: &'static str) {
        if let Ok(mut g) = WIN_UI_TICKS.lock() {
            if let Some(e) = g.iter_mut().find(|(n, _)| n == name) {
                e.1 += 1;
            } else {
                g.push((name.to_string(), 1));
            }
        }
    }

    fn take_actions(&self) -> Vec<Action> {
        PENDING_UI
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default()
    }
}

/// Register MCP as a probe observer and start the local HTTP server.
pub fn register(ctx: &eframe::egui::Context) {
    let _ = EGUI_CTX.set(ctx.clone());
    let _ = METRICS.set(Arc::new(Mutex::new(Metrics::default())));
    crate::probe::register(Arc::new(McpObserver));
    crate::log::log("mcp: observer registered");
    spawn_server();
}

/// Settings → Advanced → MCP section (enable checkbox + port).
pub(crate) fn settings_section_ui(ui: &mut eframe::egui::Ui, zh: bool, dim: eframe::egui::Color32) {
    let cur = crate::config::load().mcp_port.unwrap_or(47650);
    let mut enabled = cur != 0;
    let mut port = if cur == 0 { 47650 } else { cur };
    let pick = |zh_txt: &'static str, en_txt: &'static str| if zh { zh_txt } else { en_txt };
    ui.add_space(10.0);
    ui.label(egui::RichText::new("MCP").strong());
    ui.horizontal(|ui| {
        if ui
            .checkbox(&mut enabled, pick("启用 MCP 服务", "Enable MCP server"))
            .on_hover_text(pick(
                "在 127.0.0.1 上提供本地 MCP（JSON-RPC over HTTP）服务，供 agent 读取界面测量与控制（修改后需重启生效）",
                "Serve a local MCP (JSON-RPC over HTTP) endpoint on 127.0.0.1 so an agent can read UI measurements and drive the app (restart to apply)",
            ))
            .changed()
        {
            let cfg_port = if enabled { port } else { 0 };
            crate::config::update(|c| c.mcp_port = Some(cfg_port));
            crate::log::log(format!(
                "mcp: {} (port {}; restart to apply)",
                if enabled { "enabled" } else { "disabled" },
                port
            ));
        }
        ui.add_space(8.0);
        ui.label(pick("端口", "Port"));
        let resp = ui.add_enabled(
            enabled,
            egui::DragValue::new(&mut port)
                .range(1024..=65535)
                .speed(1.0),
        );
        if resp.changed() && enabled {
            crate::config::update(|c| c.mcp_port = Some(port));
            crate::log::log(format!("mcp: port = {port} (restart to apply)"));
        }
    });
    ui.label(
        egui::RichText::new(pick(
            "接口：http://127.0.0.1:<端口>/mcp（终端 → MCP 页签查看日志）",
            "Endpoint: http://127.0.0.1:<port>/mcp (Terminal → MCP tab shows its log)",
        ))
        .size(10.5)
        .color(dim),
    );
    ui.add_space(10.0);
}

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

/// Pending "open/close window" requests from MCP tools, drained by the UI
/// thread on the next logic() pass.
static PENDING_UI: Mutex<Vec<Action>> = Mutex::new(Vec::new());

fn push_ui_request(window: &str, open: bool) -> Value {
    let Some(ctx) = egui_ctx() else {
        return json!({"error": "egui context not set"});
    };
    let Some(kind) = WindowKind::parse(window) else {
        return json!({"error": format!("unknown window: {window} (settings|log|vst|prelude|nocturne)")});
    };
    if let Ok(mut g) = PENDING_UI.lock() {
        g.push(Action { window: kind, open });
    }
    ctx.request_repaint();
    json!({"ok": true, "window": kind.key(), "open": open})
}

/// Resolve the port: env > config > default. 0 = disabled.
fn port_from_config() -> u16 {
    if let Ok(v) = std::env::var("KWPIANO_MCP_PORT")
        && let Ok(p) = v.trim().parse::<u16>()
    {
        return p;
    }
    crate::config::load().mcp_port.unwrap_or(47650)
}

fn sections_json(m: &Metrics) -> Value {
    Value::Array(
        m.sections
            .iter()
            .map(|s| {
                json!({
                    "name": s.name,
                    "x": s.x, "y": s.y, "w": s.w, "h": s.h,
                })
            })
            .collect(),
    )
}

fn metrics_json(m: &Metrics) -> Value {
    let mut scalars = serde_json::Map::new();
    for (k, v) in &m.scalars {
        scalars.insert(k.clone(), json!(v));
    }
    json!({
        "frame": m.frame,
        "logic_tick": LOGIC_TICKS.load(std::sync::atomic::Ordering::Relaxed),
        "window_ui_ticks": window_ui_ticks().into_iter().map(|(n, c)| json!({"name": n, "ui_tick": c})).collect::<Vec<_>>(),
        "window_logical": {"w": m.window_w, "h": m.window_h},
        "pixels_per_point": m.ppp,
        "scale_factor": m.scale_factor,
        "ui_scale": m.ui_scale,
        "content_width": 1240.0 * m.ui_scale,
        "sections": sections_json(m),
        "scalars": scalars,
    })
}

fn tool_defs() -> Value {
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

fn call_tool(name: &str, args: &Value) -> Value {
    match name {
        "ui_metrics" => {
            let Some(m) = metrics() else {
                return json!({"error": "metrics not initialised"});
            };
            let Ok(g) = m.lock() else {
                return json!({"error": "metrics lock poisoned"});
            };
            metrics_json(&g)
        }
        "config_get" => {
            let c = crate::config::load();
            serde_json::to_value(&c).unwrap_or_else(|e| json!({"error": e.to_string()}))
        }
        "config_set" => {
            let key = args.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let value = args.get("value").cloned().unwrap_or(Value::Null);
            if key.is_empty() {
                return json!({"error": "missing key"});
            }
            let ok = set_json_field(key, value);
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
            push_ui_request(w, true)
        }
        "ui_close" => {
            let w = args.get("window").and_then(|v| v.as_str()).unwrap_or("");
            push_ui_request(w, false)
        }
        "viewport_info" => viewport_info(),
        "viewport_cmd" => {
            let window = args
                .get("window")
                .and_then(|v| v.as_str())
                .unwrap_or("main");
            let cmd = args.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
            viewport_cmd(window, cmd)
        }
        "app_restart" => match restart_self() {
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
            if let Some(m) = metrics()
                && let Ok(mut g) = m.lock()
            {
                g.scalars.retain(|(k, _)| k != name);
                g.scalars.push((name.to_string(), value));
                return json!({"ok": true});
            }
            json!({"error": "metrics not initialised"})
        }
        other => json!({"error": format!("unknown tool: {other}")}),
    }
}

fn handle_request(req: &Value) -> Option<Value> {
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
        mcp_log(format!("→ {method} {detail}"));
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
    mcp_log(format!(
        "← {method} ok ({} bytes)",
        result.to_string().len()
    ));
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn http_line(w: &mut impl Write, code: u16, body: &str) -> std::io::Result<()> {
    let reason = match code {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Error",
    };
    write!(
        w,
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn serve_conn(stream: std::net::TcpStream) {
    let Ok(mut out) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    // "POST /mcp HTTP/1.1"
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");
    let mut content_len = 0usize;
    loop {
        let mut h = String::new();
        match reader.read_line(&mut h) {
            Ok(0) => break,
            Ok(_) => {
                if h.trim().is_empty() {
                    break;
                }
                let lower = h.to_ascii_lowercase();
                if let Some(v) = lower.strip_prefix("content-length:") {
                    content_len = v.trim().parse().unwrap_or(0);
                }
            }
            Err(_) => return,
        }
    }
    if path != "/mcp" && path != "/" {
        let _ = http_line(&mut out, 404, r#"{"error":"not found"}"#);
        return;
    }
    if method != "POST" {
        let _ = http_line(&mut out, 405, r#"{"error":"use POST /mcp"}"#);
        return;
    }
    let mut body = vec![0u8; content_len.min(1 << 20)];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    let req: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            let _ = http_line(
                &mut out,
                400,
                &json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":e.to_string()}})
                    .to_string(),
            );
            return;
        }
    };
    let resp = handle_request(&req);
    match resp {
        Some(v) => {
            let _ = http_line(&mut out, 200, &v.to_string());
        }
        None => {
            let _ = http_line(&mut out, 200, "{}");
        }
    }
}

/// Set one top-level config field by name from a JSON value (MCP tools).
/// Unknown keys or values that do not fit the field type are rejected.
fn set_json_field(key: &str, value: Value) -> bool {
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

/// Spawn a fresh kwpiano (same exe, same arguments) and exit this process.
fn restart_self() -> Result<u32, String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    // On Linux, when the binary has been replaced on disk since this process
    // started (e.g. a rebuild), /proc/self/exe resolves to "<path> (deleted)"
    // which cannot be executed: strip the suffix to get the new file.
    let exe = {
        let s = exe.to_string_lossy();
        if let Some(stripped) = s.strip_suffix(" (deleted)") {
            std::path::PathBuf::from(stripped)
        } else {
            exe
        }
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut cmd = std::process::Command::new(&exe);
    cmd.args(&args);
    // The new process must bypass the Windows single-instance guard while this
    // process is still shutting down (it also waits briefly in main before
    // initializing audio).
    cmd.env(crate::probe::RESTART_CHILD_ENV, "1");
    if let Ok(cwd) = std::env::current_dir() {
        cmd.current_dir(cwd);
    }
    let child = cmd
        .stdin(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("spawn {}: {e}", exe.display()))?;
    let pid = child.id();
    // Let the response reach the client before this process goes away.
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(200));
        std::process::exit(0);
    });
    Ok(pid)
}

/// Start the MCP HTTP server on a background thread (no-op if disabled).
pub fn spawn_server() {
    let port = port_from_config();
    if port == 0 {
        return;
    }
    let addr = format!("127.0.0.1:{port}");
    std::thread::Builder::new()
        .name("kwpiano-mcp".to_string())
        .spawn(move || {
            // On `app_restart` the new process may reach this before the old
            // one has exited and released the port: retry for a couple of
            // seconds — on this thread, never blocking startup.
            let mut listener = None;
            let mut last_err = String::new();
            for _ in 0..25 {
                match TcpListener::bind(&addr) {
                    Ok(l) => {
                        listener = Some(l);
                        break;
                    }
                    Err(e) => {
                        last_err = e.to_string();
                        std::thread::sleep(std::time::Duration::from_millis(200));
                    }
                }
            }
            let Some(listener) = listener else {
                crate::log::log(format!("mcp: cannot bind {addr}: {last_err}"));
                return;
            };
            crate::log::log(format!("mcp: server on http://{addr}/mcp"));
            mcp_log(format!("server listening on http://{addr}/mcp"));
            for stream in listener.incoming() {
                if let Ok(s) = stream {
                    std::thread::spawn(move || serve_conn(s));
                }
            }
        })
        .ok();
}
