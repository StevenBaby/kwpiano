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
//! Address: `KWPIANO_MCP_HOST` env var, else config `mcp_host`, else 127.0.0.1.
//! Port: `KWPIANO_MCP_PORT` env var, else config `mcp_port`, else 47650.
//! Set `KWPIANO_MCP_PORT=0` (or config `mcp_port: 0`) to disable.
//! Bind 0.0.0.0 (or a LAN IP) to allow remote debugging; there is no auth.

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

/// Viewports rendered in the last completed UI frame (published by McpObserver).
static CURRENT_VIEWPORTS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static PUBLISHED_VIEWPORTS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn viewport_is_open(name: &str) -> bool {
    let key = match name {
        "terminal" => "log",
        "song" => "song-meta",
        other => other,
    };
    PUBLISHED_VIEWPORTS
        .lock()
        .map(|g| g.iter().any(|n| n == key))
        .unwrap_or(false)
}

fn viewport_cmd(window: &str, cmd: &str) -> Value {
    use eframe::egui::ViewportCommand;
    let Some(ctx) = egui_ctx() else {
        return json!({"error": "egui context not set"});
    };
    let Some(id) = viewport_id_for(window) else {
        return json!({"error": format!("unknown window: {window}")});
    };
    if !matches!(window, "main" | "root") && !viewport_is_open(window) {
        return json!({"error": format!("window not open: {window}")});
    }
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
        // Calling Context::viewport_for() on a closed viewport inserts a fresh
        // default ViewportState into egui; eframe then creates/flashes native
        // windows for those phantom viewports. Only query currently open ones.
        if name != "main" && !viewport_is_open(name) {
            out.insert(name.to_string(), Value::Null);
            continue;
        }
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
        if let Ok(mut g) = CURRENT_VIEWPORTS.lock() {
            g.clear();
        }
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
        if let (Ok(cur), Ok(mut pubv)) = (CURRENT_VIEWPORTS.lock(), PUBLISHED_VIEWPORTS.lock()) {
            *pubv = cur.clone();
        }
    }

    fn logic_tick(&self) {
        LOGIC_TICKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    fn window_tick(&self, name: &'static str) {
        if let Ok(mut g) = CURRENT_VIEWPORTS.lock()
            && !g.iter().any(|n| n == name)
        {
            g.push(name.to_string());
        }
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

/// Settings → Advanced → MCP section (enable checkbox, bind host/port, links).
pub(crate) fn settings_section_ui(ui: &mut eframe::egui::Ui, zh: bool, dim: eframe::egui::Color32) {
    let cfg = crate::config::load();
    let cur = cfg.mcp_port.unwrap_or(47650);
    let mut enabled = cur != 0;
    let mut port = if cur == 0 { 47650 } else { cur };
    let mut host = cfg
        .mcp_host
        .filter(|h| !h.trim().is_empty())
        .unwrap_or_else(|| "127.0.0.1".to_string());
    let pick = |zh_txt: &'static str, en_txt: &'static str| if zh { zh_txt } else { en_txt };

    ui.add_space(10.0);
    ui.label(egui::RichText::new("MCP").strong());
    if ui
        .checkbox(&mut enabled, pick("启用 MCP 服务", "Enable MCP server"))
        .on_hover_text(pick(
            "在本地提供 MCP（JSON-RPC over HTTP）服务，供 agent 读取界面测量与控制（修改后需重启生效）",
            "Serve a local MCP (JSON-RPC over HTTP) endpoint so an agent can read UI measurements and drive the app (restart to apply)",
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
    ui.add_space(4.0);
    ui.add_enabled_ui(enabled, |ui| {
        egui::Grid::new("settings-mcp-grid")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                ui.label(egui::RichText::new(pick("监听地址", "Bind host")).size(11.0));
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut host)
                        .desired_width(160.0)
                        .hint_text("127.0.0.1"),
                );
                if resp.changed() {
                    let h = host.trim().to_string();
                    crate::config::update(|c| c.mcp_host = Some(h.clone()));
                    crate::log::log(format!("mcp: host = {h} (restart to apply)"));
                }
                resp.on_hover_text(pick(
                    "默认 127.0.0.1 仅本机可访问；设为 0.0.0.0 或局域网 IP 可远程调试（无鉴权，请仅在可信网络使用；修改后需重启生效）",
                    "Default 127.0.0.1 is local-only; 0.0.0.0 or a LAN IP allows remote debugging (no authentication; trusted networks only; restart to apply)",
                ));
                ui.end_row();

                ui.label(egui::RichText::new(pick("端口", "Port")).size(11.0));
                let resp = ui.add(
                    egui::DragValue::new(&mut port)
                        .range(1024..=65535)
                        .speed(1.0),
                );
                if resp.changed() {
                    crate::config::update(|c| c.mcp_port = Some(port));
                    crate::log::log(format!("mcp: port = {port} (restart to apply)"));
                }
                resp.on_hover_text(pick(
                    "监听端口（默认 47650）；修改后需重启生效",
                    "Listen port (default 47650); restart to apply",
                ));
                ui.end_row();
            });
    });

    // Browser links (wildcard bind addresses are opened via localhost).
    let raw_host = host.trim();
    let link_host = match raw_host {
        "" | "0.0.0.0" | "::" | "[::]" => "127.0.0.1",
        other => other,
    };
    let link_host = if link_host.contains(':') && !link_host.starts_with('[') {
        format!("[{link_host}]")
    } else {
        link_host.to_string()
    };
    let dashboard_url = format!("http://{link_host}:{port}/");
    let endpoint_url = format!("http://{link_host}:{port}/mcp");
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(pick("浏览器打开", "Open in browser"))
                .size(11.0)
                .color(dim),
        );
        if enabled {
            ui.hyperlink_to(
                egui::RichText::new(pick("MCP 控制台 Dashboard", "MCP Dashboard")).size(11.5),
                dashboard_url.clone(),
            );
        } else {
            ui.label(
                egui::RichText::new(pick("启用 MCP 后可用", "Enable MCP to open"))
                    .size(11.0)
                    .color(dim),
            );
        }
    });
    ui.label(
        egui::RichText::new(endpoint_url)
            .size(10.5)
            .monospace()
            .color(dim),
    );
    ui.label(
        egui::RichText::new(pick(
            "修改监听地址 / 端口后需重启生效；MCP 无鉴权，远程调试请仅在可信网络使用。",
            "Restart to apply host/port changes. MCP has no authentication — use remote debugging on trusted networks only.",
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

/// Resolve the listen host: env > config > 127.0.0.1.
fn host_from_config() -> String {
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

fn http_response(
    w: &mut impl Write,
    code: u16,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    let reason = match code {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Error",
    };
    write!(
        w,
        "HTTP/1.1 {code} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn http_line(w: &mut impl Write, code: u16, body: &str) -> std::io::Result<()> {
    http_response(w, code, "application/json", body)
}

fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|part| {
        let (k, v) = part.split_once('=')?;
        (k == key).then_some(v)
    })
}

fn api_metrics_json() -> Value {
    match metrics() {
        Some(m) => match m.lock() {
            Ok(g) => metrics_json(&g),
            Err(_) => json!({"error": "metrics lock poisoned"}),
        },
        None => json!({"error": "metrics not initialised"}),
    }
}

fn api_log_json(query: &str) -> Value {
    let n = query_param(query, "lines")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(120)
        .clamp(1, 2000);
    let lines = crate::log::snapshot();
    let start = lines.len().saturating_sub(n);
    json!({"lines": lines[start..]})
}

fn api_mcp_log_json(query: &str) -> Value {
    let n = query_param(query, "lines")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(120)
        .clamp(1, 500);
    let lines = log_snapshot();
    let start = lines.len().saturating_sub(n);
    json!({"lines": lines[start..]})
}

fn api_info_json() -> Value {
    json!({
        "name": "kwpiano",
        "version": env!("CARGO_PKG_VERSION"),
        "pid": std::process::id(),
        "mcp_host": host_from_config(),
        "mcp_port": port_from_config(),
        "endpoint": "/mcp",
    })
}

fn dashboard_html() -> String {
    let html = r##"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="color-scheme" content="dark light">
<title>kwpiano MCP Dashboard</title>
<style>
:root{
  color-scheme:dark;
  --bg:#0e131a; --panel:#161d27; --panel2:#1b2430; --line:#2a3545; --line-soft:#222d3c;
  --text:#dbe4f0; --strong:#ffffff; --dim:#8b99ad; --accent:#7eb6ff; --accent2:#3d7bd9;
  --ok:#6ee7a8; --bad:#ff8d8d;
  --top-bg:rgba(17,23,32,.96);
  --table-bg:#0f151d; --th-bg:#141b25; --log-bg:#0b1016; --log-text:#c8d4e4;
  --input-border:#38465a; --hover-bg:#273445; --hover-border:#55739c; --active-bg:#1d2938;
  --primary-bg:#24518c; --primary-border:#3e70b8; --primary-hover:#2c5fa3;
  --danger-bg:#5d252c; --danger-border:#873943; --danger-hover:#732c35;
  --dot-glow:rgba(110,231,168,.7);
  --switch-bg:rgba(126,182,255,.30);
  --switch-border:rgba(126,182,255,.82);
  --switch-knob:#7eb6ff;
}
html[data-theme="light"]{
  color-scheme:light;
  --bg:#f2f5f9; --panel:#ffffff; --panel2:#f4f7fb; --line:#d7e0ec; --line-soft:#e6ecf4;
  --text:#1e2937; --strong:#0f172a; --dim:#64748b; --accent:#2563eb; --accent2:#1d4ed8;
  --ok:#059669; --bad:#dc2626;
  --top-bg:rgba(255,255,255,.96);
  --table-bg:#ffffff; --th-bg:#f1f5fa; --log-bg:#f8fafc; --log-text:#1e2937;
  --input-border:#c4d0e0; --hover-bg:#e8eef7; --hover-border:#7ea3d8; --active-bg:#dbe6f5;
  --primary-bg:#2563eb; --primary-border:#1d4ed8; --primary-hover:#1d4ed8;
  --danger-bg:#dc2626; --danger-border:#b91c1c; --danger-hover:#b91c1c;
  --dot-glow:rgba(5,150,105,.45);
  --switch-bg:rgba(100,116,139,.18);
  --switch-border:rgba(100,116,139,.70);
  --switch-knob:#1e2937;
}
*{box-sizing:border-box}
html,body{height:100%}
body{
  margin:0;background:var(--bg);color:var(--text);
  font:13px/1.5 system-ui,"Segoe UI","Microsoft YaHei",sans-serif;
  font-variant-numeric:tabular-nums;
}
.top{
  position:sticky;top:0;z-index:10;display:flex;align-items:center;gap:12px;
  padding:10px 20px;background:var(--top-bg);border-bottom:1px solid var(--line);
  flex-wrap:wrap;
}
.brand{display:flex;align-items:center;gap:9px;min-width:0}
.brand h1{font-size:16px;font-weight:650;margin:0;letter-spacing:.01em}
.dot{width:8px;height:8px;border-radius:50%;background:var(--ok);box-shadow:0 0 8px var(--dot-glow)}
.pill{
  font-size:11px;color:var(--dim);border:1px solid var(--line);background:var(--panel);
  border-radius:999px;padding:2px 9px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;max-width:46vw;
}
.top .spacer{flex:1}
.top-right{display:flex;align-items:center;gap:8px;font-size:12px}
label.chk{display:inline-flex;align-items:center;gap:5px;color:var(--dim);cursor:pointer;user-select:none}
.theme-toggle{position:relative;display:inline-block;width:36px;height:18px;flex:none;cursor:pointer}
.theme-toggle input{position:absolute;opacity:0;width:0;height:0}
.theme-toggle .slider{
  position:absolute;inset:0;border-radius:999px;background:var(--switch-bg);
  border:1px solid var(--switch-border);transition:background .18s,border-color .18s;
}
.theme-toggle .slider::after{
  content:"";position:absolute;top:2px;left:2px;width:12px;height:12px;border-radius:50%;
  background:var(--switch-knob);transition:transform .18s,background .18s;
}
.theme-toggle input:checked + .slider::after{transform:translateX(18px)}
.theme-toggle:hover .slider{border-color:var(--accent)}
.lang-switch{display:inline-flex;border:1px solid var(--line);border-radius:6px;overflow:hidden;background:var(--panel2)}
.lang-switch button{border:0;border-radius:0;background:transparent;color:var(--dim);padding:4px 8px;font-size:11.5px;line-height:1.1}
.lang-switch button:hover{background:var(--hover-bg);border:0}
.lang-switch button.active{background:var(--primary-bg);color:#fff}
button,select,input[type=number],input[type=text]{
  background:var(--panel2);color:var(--text);border:1px solid var(--input-border);border-radius:6px;
  padding:5px 10px;font:inherit;
}
button{cursor:pointer;white-space:nowrap}
button:hover{background:var(--hover-bg);border-color:var(--hover-border)}
button:active{background:var(--active-bg)}
button.primary{background:var(--primary-bg);border-color:var(--primary-border)}
button.primary:hover{background:var(--primary-hover)}
button.ghost{background:transparent;color:var(--dim);padding:3px 7px;font-size:11px}
button.danger{background:var(--danger-bg);border-color:var(--danger-border)}
button.danger:hover{background:var(--danger-hover)}
button:disabled{opacity:.45;cursor:default}
#toast{font-size:12px;min-height:18px;white-space:nowrap}
.ok{color:var(--ok)}.bad{color:var(--bad)}
main{
  padding:14px 20px 36px;display:grid;gap:14px;
  grid-template-columns:minmax(0,1fr) minmax(0,1fr);
  max-width:1500px;margin:0 auto;
}
.card{
  background:var(--panel);border:1px solid var(--line);border-radius:10px;
  padding:12px 14px;min-width:0;overflow:hidden;
}
.wide{grid-column:1/-1}
.card-head{display:flex;align-items:center;gap:8px;margin-bottom:9px}
.card-head h2{font-size:12px;letter-spacing:.06em;text-transform:uppercase;color:var(--accent);margin:0;font-weight:650}
.card-head .right{margin-left:auto;font-size:11px;color:var(--dim);white-space:nowrap}
h3{font-size:11px;color:var(--dim);margin:0 0 5px;font-weight:500}
.control-grid{display:grid;grid-template-columns:1.1fr 1.1fr .8fr;gap:14px}
.group{min-width:0}
.group h2{font-size:11px;text-transform:uppercase;letter-spacing:.06em;color:var(--dim);margin:0 0 7px;font-weight:600}
.win-row{display:flex;align-items:center;gap:6px;padding:3px 0}
.win-row .name{width:88px;font-size:12px}
.view-row{display:flex;gap:6px;flex-wrap:wrap;margin-bottom:6px}
.view-row select{min-width:0;flex:1}
.stats{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:7px}
.stat{background:var(--panel2);border:1px solid var(--line);border-radius:7px;padding:6px 8px;min-width:0}
.stat b{display:block;font-size:14px;color:var(--strong);font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.stat span{font-size:10.5px;color:var(--dim)}
.split{display:grid;grid-template-columns:1fr 1fr;gap:12px;margin-top:10px}
.table-wrap{overflow:auto;max-height:220px;border:1px solid var(--line);border-radius:7px;background:var(--table-bg)}
table{width:100%;border-collapse:collapse;font-size:11.5px}
th,td{text-align:left;padding:4px 7px;border-bottom:1px solid var(--line-soft);white-space:nowrap}
tr:last-child td{border-bottom:0}
th{position:sticky;top:0;background:var(--th-bg);color:var(--dim);font-weight:500;z-index:1}
td.mono{font-family:ui-monospace,Consolas,"Cascadia Mono",monospace}
td.num{text-align:right;font-family:ui-monospace,Consolas,"Cascadia Mono",monospace}
td.title{max-width:220px;overflow:hidden;text-overflow:ellipsis}
.empty{color:var(--dim);padding:8px}
.tabs{display:flex;align-items:center;gap:6px;flex-wrap:wrap;margin-bottom:8px}
.tab-btn{background:transparent;border:1px solid transparent;color:var(--dim);padding:4px 9px}
.tab-btn.active{background:var(--panel2);border-color:var(--line);color:var(--text)}
.log{
  margin:0;height:230px;overflow:auto;background:var(--log-bg);border:1px solid var(--line);
  border-radius:7px;padding:8px 10px;font:11.5px/1.55 ui-monospace,Consolas,"Cascadia Mono",monospace;
  white-space:pre-wrap;word-break:break-word;color:var(--log-text);
}
details summary{cursor:pointer;color:var(--dim);font-size:12px;user-select:none}
details[open] summary{margin-bottom:8px}
#config{height:190px}
#viewportMsg{font-size:11px;color:var(--dim);margin-top:4px;min-height:15px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
@media (max-width:980px){
  main{grid-template-columns:1fr}
  .control-grid{grid-template-columns:1fr}
  .stats{grid-template-columns:repeat(2,minmax(0,1fr))}
  .split{grid-template-columns:1fr}
}
</style>
</head>
<body>
<header class="top">
  <div class="brand"><span class="dot"></span><h1>kwpiano MCP</h1><span class="pill" id="info" data-i18n="connecting">连接中…</span></div>
  <div class="spacer"></div>
  <div class="top-right">
    <div class="lang-switch">
      <button id="langZh" onclick="setLang('zh')">中</button>
      <button id="langEn" onclick="setLang('en')">EN</button>
    </div>
    <label class="chk"><input type="checkbox" id="auto"> <span data-i18n="autoRefresh">自动刷新</span></label>
    <button onclick="refreshAll(true)" data-i18n="refresh">刷新</button>
    <span id="toast"></span>
    <label class="theme-toggle" id="themeToggle" title="切换亮色/暗色主题" data-i18n-title="themeToggle">
      <input type="checkbox" id="themeSwitch" onchange="onThemeSwitch()" aria-label="Theme">
      <span class="slider"></span>
    </label>
  </div>
</header>
<main>
  <section class="card wide">
    <div class="card-head"><h2 data-i18n="controls">控制台</h2><span class="right" id="viewportMsg"></span></div>
    <div class="control-grid">
      <div class="group">
        <h2 data-i18n="secondaryWindows">二级窗口</h2>
        <div id="winRows"></div>
      </div>
      <div class="group">
        <h2 data-i18n="viewportCommands">Viewport 命令</h2>
        <div class="view-row">
          <select id="vpwin">
            <option value="main">main</option><option value="settings">settings</option>
            <option value="log">log</option><option value="export">export</option>
            <option value="vst">vst</option><option value="prelude">prelude</option>
            <option value="nocturne">nocturne</option>
          </select>
          <select id="vpcmd">
            <option value="maximize">maximize</option><option value="restore">restore</option>
            <option value="minimize">minimize</option><option value="fullscreen">fullscreen</option>
            <option value="unfullscreen">unfullscreen</option><option value="focus">focus</option>
            <option value="close">close</option><option value="repaint">repaint</option>
          </select>
        </div>
        <button class="primary" onclick="execViewport()" data-i18n="runViewportCmd">执行 viewport_cmd</button>
      </div>
      <div class="group">
        <h2 data-i18n="appGroup">应用</h2>
        <div class="view-row">
          <button onclick="restartApp()" data-i18n="restartApp">重启应用</button>
          <button class="danger" onclick="quitApp()" data-i18n="quitApp">退出应用</button>
        </div>
        <div style="font-size:11px;color:var(--dim)" data-i18n="noAuthNote">MCP 无鉴权，仅用于本机/可信网络调试</div>
      </div>
    </div>
  </section>

  <section class="card">
    <div class="card-head"><h2 data-i18n="uiMetrics">UI 指标</h2><span class="right" id="metricTime"></span></div>
    <div class="stats" id="stats">
      <div class="stat"><b id="st-window">—</b><span data-i18n="statWindow">window logical</span></div>
      <div class="stat"><b id="st-content_width">—</b><span>content_width</span></div>
      <div class="stat"><b id="st-ui_scale">—</b><span>ui_scale</span></div>
      <div class="stat"><b id="st-pixels_per_point">—</b><span>pixels_per_point</span></div>
      <div class="stat"><b id="st-scale_factor">—</b><span>scale_factor</span></div>
      <div class="stat"><b id="st-frame">—</b><span>frame</span></div>
      <div class="stat"><b id="st-logic_tick">—</b><span>logic_tick</span></div>
      <div class="stat"><b id="st-window_ui_ticks">—</b><span>window_ui_ticks</span></div>
    </div>
    <div class="split">
      <div class="table-wrap"><table id="sections"></table></div>
      <div class="table-wrap"><table id="scalars"></table></div>
    </div>
  </section>

  <section class="card">
    <div class="card-head"><h2 data-i18n="windowState">窗口状态</h2></div>
    <div class="table-wrap" style="max-height:330px"><table id="viewports"></table></div>
  </section>

  <section class="card wide">
    <div class="card-head"><h2 data-i18n="logs">日志</h2></div>
    <div class="tabs">
      <button id="tab-main" class="tab-btn active" onclick="showLog('main')" data-i18n="mainLog">主日志</button>
      <button id="tab-mcp" class="tab-btn" onclick="showLog('mcp')" data-i18n="mcpLog">MCP 日志</button>
      <span style="flex:1"></span>
      <label class="chk"><span data-i18n="lines">行数</span> <input id="logLines" type="number" min="10" max="2000" value="120" style="width:72px"></label>
      <button onclick="refreshLog(true)" data-i18n="refresh">刷新</button>
    </div>
    <pre class="log" id="log"></pre>
  </section>

  <section class="card wide">
    <details id="configDetails">
      <summary data-i18n="configPreview">config.json 预览</summary>
      <div class="table-wrap" style="border:0;background:transparent;max-height:none;margin-bottom:8px"><button onclick="refreshConfig(true)" data-i18n="refreshConfig">刷新配置</button></div>
      <pre class="log" id="config"></pre>
    </details>
  </section>
</main>
<script>
const $ = s => document.querySelector(s);
const fmt = n => (typeof n === 'number' && isFinite(n)) ? (Math.round(n * 100) / 100).toLocaleString() : String(n ?? '—');
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const rect = r => r ? `${fmt(r.x)},${fmt(r.y)} ${fmt(r.w)}×${fmt(r.h)}` : '—';

const I18N = {
  zh: {
    pageTitle:'kwpiano MCP Dashboard',
    connecting:'连接中…', connectionFailed:'连接失败: ',
    autoRefresh:'自动刷新', refresh:'刷新', themeToggle:'切换亮色/暗色主题',
    controls:'控制台', secondaryWindows:'二级窗口', viewportCommands:'Viewport 命令', appGroup:'应用',
    settings:'设置', terminal:'终端', vstPlugins:'VST 插件', prelude:'Prelude', nocturne:'Nocturne',
    open:'打开', close:'关闭', runViewportCmd:'执行 viewport_cmd',
    restartApp:'重启应用', quitApp:'退出应用',
    noAuthNote:'MCP 无鉴权，仅用于本机/可信网络调试',
    uiMetrics:'UI 指标', statWindow:'窗口逻辑尺寸',
    windowState:'窗口状态', logs:'日志', mainLog:'主日志', mcpLog:'MCP 日志', lines:'行数',
    configPreview:'config.json 预览', refreshConfig:'刷新配置',
    sectionCol:'section', scalarCol:'scalar', valueCol:'value',
    noSections:'暂无 sections', noScalars:'暂无 scalars', notOpen:'未打开 / 不可用',
    updatedAt:'更新于 ', refreshed:'已刷新',
    logFetchFailed:'日志获取失败: ',
    opened:'已打开 ', closed:'已关闭 ',
    openFailed:'打开失败: ', closeFailed:'关闭失败: ',
    vpSent:'viewport_cmd 已发送', vpFailed:'viewport_cmd 失败: ',
    restartConfirm:'确定重启 kwpiano？（当前窗口会关闭，新进程会自动启动）',
    restarting:'重启中，新 PID ', restartFailed:'重启失败: ',
    quitConfirm:'确定退出 kwpiano？', quitSent:'已发送退出请求', quitFailed:'退出失败: ',
    noMetrics:'暂无指标', unknownError:'错误'
  },
  en: {
    pageTitle:'kwpiano MCP Dashboard',
    connecting:'Connecting…', connectionFailed:'Connection failed: ',
    autoRefresh:'Auto refresh', refresh:'Refresh', themeToggle:'Toggle light/dark theme',
    controls:'Controls', secondaryWindows:'Secondary windows', viewportCommands:'Viewport commands', appGroup:'App',
    settings:'Settings', terminal:'Terminal', vstPlugins:'VST Plugins', prelude:'Prelude', nocturne:'Nocturne',
    open:'Open', close:'Close', runViewportCmd:'Run viewport_cmd',
    restartApp:'Restart app', quitApp:'Quit app',
    noAuthNote:'MCP has no authentication — use only on trusted local networks',
    uiMetrics:'UI metrics', statWindow:'window logical',
    windowState:'Window state', logs:'Logs', mainLog:'Main log', mcpLog:'MCP log', lines:'Lines',
    configPreview:'config.json preview', refreshConfig:'Refresh config',
    sectionCol:'section', scalarCol:'scalar', valueCol:'value',
    noSections:'No sections', noScalars:'No scalars', notOpen:'Not open / unavailable',
    updatedAt:'Updated ', refreshed:'Refreshed',
    logFetchFailed:'Failed to fetch log: ',
    opened:'Opened ', closed:'Closed ',
    openFailed:'Open failed: ', closeFailed:'Close failed: ',
    vpSent:'viewport_cmd sent', vpFailed:'viewport_cmd failed: ',
    restartConfirm:'Restart kwpiano? The current window will close and a new process will start.',
    restarting:'Restarting, new PID ', restartFailed:'Restart failed: ',
    quitConfirm:'Quit kwpiano?', quitSent:'Quit request sent', quitFailed:'Quit failed: ',
    noMetrics:'No metrics', unknownError:'error'
  }
};
let lang = 'zh';
const T = key => (I18N[lang] && I18N[lang][key]) || I18N.en[key] || key;

const cache = {info:'', sections:'', scalars:'', viewports:'', log:'', config:'', stats:{}};
let logKind = 'main';
let busy = false;
let toastTimer = 0;
let lastMetrics = null;
let lastViewports = null;

const THEME_KEY = 'kwpiano_dashboard_theme';
const LANG_KEY = 'kwpiano_dashboard_lang';

function applyTheme(theme) {
  document.documentElement.dataset.theme = theme;
  const sw = $('#themeSwitch');
  if (sw) sw.checked = theme === 'dark';
}
function onThemeSwitch() {
  const sw = $('#themeSwitch');
  const next = sw && sw.checked ? 'dark' : 'light';
  applyTheme(next);
  try { localStorage.setItem(THEME_KEY, next); } catch {}
}
function initTheme() {
  let saved = null;
  try { saved = localStorage.getItem(THEME_KEY); } catch {}
  if (saved === 'light' || saved === 'dark') { applyTheme(saved); return; }
  const prefersLight = window.matchMedia && window.matchMedia('(prefers-color-scheme: light)').matches;
  applyTheme(prefersLight ? 'light' : 'dark');
}

function applyStaticLang() {
  document.documentElement.lang = lang === 'zh' ? 'zh-CN' : 'en';
  document.title = T('pageTitle');
  document.querySelectorAll('[data-i18n]').forEach(el => { el.textContent = T(el.dataset.i18n); });
  document.querySelectorAll('[data-i18n-title]').forEach(el => { el.title = T(el.dataset.i18nTitle); });
  const zh = $('#langZh'), en = $('#langEn');
  if (zh) zh.classList.toggle('active', lang === 'zh');
  if (en) en.classList.toggle('active', lang === 'en');
}
function applyLang() {
  applyStaticLang();
  cache.info = ''; cache.sections = ''; cache.scalars = ''; cache.viewports = '';
  cache.log = ''; cache.config = ''; cache.stats = {};
  initWinRows();
  if (lastMetrics) renderMetrics(lastMetrics);
  if (lastViewports) renderViewports(lastViewports);
  refreshLog(true);
  refreshConfig(true);
  refreshAll();
}
function setLang(next) {
  if (next === lang) return;
  lang = next;
  try { localStorage.setItem(LANG_KEY, next); } catch {}
  applyLang();
}
function initLang() {
  let saved = null;
  try { saved = localStorage.getItem(LANG_KEY); } catch {}
  if (saved === 'zh' || saved === 'en') { lang = saved; }
  else {
    const nav = (navigator.language || 'zh').toLowerCase();
    lang = nav.startsWith('zh') ? 'zh' : 'en';
  }
  applyStaticLang();
}

function winDefs() {
  return [
    ['settings', T('settings')], ['log', T('terminal')], ['vst', T('vstPlugins')],
    ['prelude', T('prelude')], ['nocturne', T('nocturne')]
  ];
}
function initWinRows() {
  $('#winRows').innerHTML = winDefs().map(([key, label]) => `
    <div class="win-row">
      <span class="name">${esc(label)}</span>
      <button class="primary" onclick="openWin('${key}')">${esc(T('open'))}</button>
      <button class="ghost" onclick="closeWin('${key}')">${esc(T('close'))}</button>
    </div>`).join('');
}

function setText(id, text) {
  if (cache.stats[id] === text) return;
  cache.stats[id] = text;
  const el = document.getElementById(id);
  if (el) el.textContent = text;
}
function setHTML(id, key, html) {
  if (cache[key] === html) return;
  cache[key] = html;
  $(id).innerHTML = html;
}
function toast(msg, bad) {
  const el = $('#toast');
  el.textContent = msg;
  el.className = bad ? 'bad' : 'ok';
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { el.textContent = ''; }, 4000);
}
async function api(path) {
  const r = await fetch(path + (path.includes('?') ? '&' : '?') + 't=' + Date.now(), {cache: 'no-store'});
  if (!r.ok) throw new Error(r.status + ' ' + await r.text());
  return await r.json();
}
async function tool(name, args = {}) {
  const r = await fetch('/mcp', {
    method: 'POST', headers: {'Content-Type': 'application/json'},
    body: JSON.stringify({jsonrpc: '2.0', id: Date.now(), method: 'tools/call', params: {name, arguments: args}})
  });
  const j = await r.json();
  const txt = j?.result?.content?.[0]?.text ?? JSON.stringify(j);
  let obj;
  try { obj = JSON.parse(txt); } catch { obj = txt; }
  if (obj && typeof obj === 'object' && obj.error) throw new Error(obj.error);
  return obj;
}

function renderMetrics(m) {
  lastMetrics = m;
  if (!m || m.error) {
    setText('st-window', m?.error || T('noMetrics'));
    return;
  }
  setText('st-window', `${fmt(m.window_logical?.w)} × ${fmt(m.window_logical?.h)}`);
  setText('st-content_width', fmt(m.content_width));
  setText('st-ui_scale', fmt(m.ui_scale));
  setText('st-pixels_per_point', fmt(m.pixels_per_point));
  setText('st-scale_factor', fmt(m.scale_factor));
  setText('st-frame', fmt(m.frame));
  setText('st-logic_tick', fmt(m.logic_tick));
  setText('st-window_ui_ticks', (m.window_ui_ticks || []).map(x => `${x.name}:${x.ui_tick}`).join(' ') || '—');

  const secHtml = `<tr><th>${esc(T('sectionCol'))}</th><th>x</th><th>y</th><th>w</th><th>h</th></tr>` +
    ((m.sections || []).map(s => `<tr><td>${esc(s.name)}</td><td class="num">${fmt(s.x)}</td><td class="num">${fmt(s.y)}</td><td class="num">${fmt(s.w)}</td><td class="num">${fmt(s.h)}</td></tr>`).join('') || `<tr><td colspan="5" class="empty">${esc(T('noSections'))}</td></tr>`);
  setHTML('#sections', 'sections', secHtml);
  const scHtml = `<tr><th>${esc(T('scalarCol'))}</th><th>${esc(T('valueCol'))}</th></tr>` +
    (Object.entries(m.scalars || {}).map(([k, v]) => `<tr><td>${esc(k)}</td><td class="num">${fmt(v)}</td></tr>`).join('') || `<tr><td colspan="2" class="empty">${esc(T('noScalars'))}</td></tr>`);
  setHTML('#scalars', 'scalars', scHtml);
}

function renderViewports(vps) {
  lastViewports = vps;
  if (!vps || vps.error) {
    setHTML('#viewports', 'viewports', `<tr><td class="bad">${esc(vps?.error || T('unknownError'))}</td></tr>`);
    return;
  }
  let html = `<tr><th>window</th><th>inner rect</th><th>outer rect</th><th>state</th><th>title</th></tr>`;
  for (const [name, v] of Object.entries(vps)) {
    if (!v) {
      html += `<tr><td>${esc(name)}</td><td colspan="4" class="empty">${esc(T('notOpen'))}</td></tr>`;
      continue;
    }
    const state = [
      v.maximized ? 'max' : '', v.minimized ? 'min' : '', v.fullscreen ? 'fullscreen' : '',
      v.focused ? 'focused' : '', v.visible ? 'visible' : 'hidden', v.occluded ? 'occluded' : ''
    ].filter(Boolean).join(' ');
    html += `<tr><td>${esc(name)}</td><td class="mono">${esc(rect(v.inner_rect))}</td><td class="mono">${esc(rect(v.outer_rect))}</td><td>${esc(state || '—')}</td><td class="title" title="${esc(v.title || '')}">${esc(v.title || '')}</td></tr>`;
  }
  setHTML('#viewports', 'viewports', html);
}

async function refreshLog(force = false) {
  if (!force && document.hidden) return;
  const n = Math.max(1, Math.min(2000, parseInt($('#logLines').value || '120', 10)));
  try {
    const path = logKind === 'mcp' ? `/api/mcp-log?lines=${n}` : `/api/log?lines=${n}`;
    const j = await api(path);
    const text = (j.lines || []).join('\n');
    if (text === cache.log) return;
    cache.log = text;
    const el = $('#log');
    const atBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
    el.textContent = text;
    if (atBottom || force) el.scrollTop = el.scrollHeight;
  } catch (e) { toast(T('logFetchFailed') + e.message, true); }
}
function showLog(kind) {
  logKind = kind;
  $('#tab-main').classList.toggle('active', kind === 'main');
  $('#tab-mcp').classList.toggle('active', kind === 'mcp');
  cache.log = '';
  refreshLog(true);
}

async function refreshConfig(force = false) {
  if (!force && !$('#configDetails').open) return;
  try {
    const c = await api('/api/config');
    const text = JSON.stringify(c, null, 2);
    if (text !== cache.config) {
      cache.config = text;
      $('#config').textContent = text;
    }
  } catch (e) { $('#config').textContent = T('unknownError') + ': ' + e.message; }
}

async function refreshAll(manual = false) {
  if (busy) return;
  busy = true;
  try {
    const [info, m, vp] = await Promise.all([api('/api/info'), api('/api/metrics'), api('/api/viewports')]);
    const infoTxt = `${info.name} v${info.version} · pid ${info.pid} · ${info.mcp_host}:${info.mcp_port}`;
    if (infoTxt !== cache.info) {
      cache.info = infoTxt;
      $('#info').textContent = infoTxt;
    }
    renderMetrics(m);
    renderViewports(vp);
    if (manual) {
      $('#metricTime').textContent = T('updatedAt') + new Date().toLocaleTimeString();
      toast(T('refreshed'));
    }
    await refreshLog(manual);
  } catch (e) {
    $('#info').textContent = T('connectionFailed') + e.message;
  } finally {
    busy = false;
  }
}

async function openWin(w) {
  try { await tool('ui_open', {window: w}); toast(T('opened') + w); setTimeout(() => refreshAll(), 300); }
  catch (e) { toast(T('openFailed') + e.message, true); }
}
async function closeWin(w) {
  try { await tool('ui_close', {window: w}); toast(T('closed') + w); setTimeout(() => refreshAll(), 300); }
  catch (e) { toast(T('closeFailed') + e.message, true); }
}
async function execViewport() {
  const window = $('#vpwin').value, cmd = $('#vpcmd').value;
  try {
    const r = await tool('viewport_cmd', {window, cmd});
    $('#viewportMsg').textContent = `${window} ${cmd}: ${JSON.stringify(r)}`;
    toast(T('vpSent'));
    setTimeout(() => refreshAll(), 300);
  } catch (e) { toast(T('vpFailed') + e.message, true); }
}
async function restartApp() {
  if (!confirm(T('restartConfirm'))) return;
  try { const r = await tool('app_restart', {}); toast(T('restarting') + r.new_pid); }
  catch (e) { toast(T('restartFailed') + e.message, true); }
}
async function quitApp() {
  if (!confirm(T('quitConfirm'))) return;
  try { await tool('app_quit', {}); toast(T('quitSent')); }
  catch (e) { toast(T('quitFailed') + e.message, true); }
}

initTheme();
initLang();
initWinRows();
$('#configDetails').addEventListener('toggle', () => { if ($('#configDetails').open) refreshConfig(true); });
document.addEventListener('visibilitychange', () => { if (!document.hidden && $('#auto').checked) refreshAll(); });
refreshAll();
setInterval(() => { if ($('#auto').checked && !document.hidden) refreshAll(); }, 1500);
setInterval(() => { if ($('#auto').checked && !document.hidden) refreshConfig(); }, 4000);
</script>
</body>
</html>"##;
    html.to_string()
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
    // "POST /mcp HTTP/1.1" / "GET / HTTP/1.1"
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");
    let (route, query) = path.split_once('?').unwrap_or((path, ""));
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
    if method == "GET" {
        let (code, ctype, body) = match route {
            "/" | "/index.html" => (200, "text/html; charset=utf-8", dashboard_html()),
            "/api/info" => (200, "application/json", api_info_json().to_string()),
            "/api/metrics" => (200, "application/json", api_metrics_json().to_string()),
            "/api/viewports" => (200, "application/json", viewport_info().to_string()),
            "/api/config" => {
                match std::fs::read_to_string(crate::paths::data_dir().join("config.json")) {
                    Ok(s) => (200, "application/json", s),
                    Err(e) => (
                        200,
                        "application/json",
                        json!({"error": e.to_string()}).to_string(),
                    ),
                }
            }
            "/api/log" => (200, "application/json", api_log_json(query).to_string()),
            "/api/mcp-log" => (200, "application/json", api_mcp_log_json(query).to_string()),
            "/favicon.ico" => (204, "text/plain", String::new()),
            _ => (
                404,
                "application/json",
                r#"{"error":"not found"}"#.to_string(),
            ),
        };
        let _ = http_response(&mut out, code, ctype, &body);
        return;
    }
    if route != "/mcp" && route != "/" {
        let _ = http_line(&mut out, 404, r#"{"error":"not found"}"#);
        return;
    }
    if method != "POST" {
        let _ = http_line(
            &mut out,
            405,
            r#"{"error":"use POST /mcp or GET / for the dashboard"}"#,
        );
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
    // Never create a console window for the restarted process, even when this
    // build or the parent terminal is console-attached.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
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
    let host = host_from_config();
    let addr = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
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
