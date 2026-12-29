//! egui viewport info/commands and pending UI action queue.

use std::sync::{Mutex, OnceLock};

use serde_json::{Value, json};

use crate::probe::{Action, WindowKind};

/// The egui Context (set once at startup) so MCP tools can send viewport
/// commands / read viewport info.
static EGUI_CTX: OnceLock<eframe::egui::Context> = OnceLock::new();

pub(super) fn set_ctx(ctx: &eframe::egui::Context) {
    let _ = EGUI_CTX.set(ctx.clone());
}

pub(super) fn egui_ctx() -> Option<&'static eframe::egui::Context> {
    EGUI_CTX.get()
}

/// Map a friendly window name to its egui viewport id.
pub(super) fn viewport_id_for(window: &str) -> Option<eframe::egui::ViewportId> {
    use eframe::egui::ViewportId;
    match window {
        "main" | "root" => Some(ViewportId::ROOT),
        "settings" => Some(ViewportId::from_hash_of("kwpiano-settings")),
        "log" | "terminal" => Some(ViewportId::from_hash_of("kwpiano-log")),
        "export" => Some(ViewportId::from_hash_of("kwpiano-export-dialog")),
        "vst" => Some(ViewportId::from_hash_of("kwpiano-vst")),
        "song" | "song-meta" => Some(ViewportId::from_hash_of("kwpiano-song-meta")),
        "midi-info" | "midi" => Some(ViewportId::from_hash_of("kwpiano-midi-info")),
        "prelude" => Some(ViewportId::from_hash_of("Prelude")),
        "nocturne" => Some(ViewportId::from_hash_of("Nocturne")),
        _ => None,
    }
}

/// Viewports rendered in the last completed UI frame (published by McpObserver).
static CURRENT_VIEWPORTS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static PUBLISHED_VIEWPORTS: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub(super) fn viewport_is_open(name: &str) -> bool {
    let key = match name {
        "terminal" => "log",
        "song" => "song-meta",
        "midi" => "midi-info",
        other => other,
    };
    PUBLISHED_VIEWPORTS
        .lock()
        .map(|g| g.iter().any(|n| n == key))
        .unwrap_or(false)
}

pub(super) fn viewport_cmd(window: &str, cmd: &str) -> Value {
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

pub(super) fn fullscreen(window: &str, on: Option<bool>) -> Value {
    use eframe::egui::ViewportCommand;
    let Some(ctx) = egui_ctx() else {
        return json!({"error": "egui context not set"});
    };
    let Some(id) = viewport_id_for(window) else {
        return json!({"error": format!("unknown window: {window} (main|settings|log|export|vst|song|prelude|nocturne)")});
    };
    if !matches!(window, "main" | "root") && !viewport_is_open(window) {
        return json!({"error": format!("window not open: {window}")});
    }
    let current = ctx
        .viewport_for(id, |v| v.input.viewport().fullscreen)
        .unwrap_or(false);
    let target = on.unwrap_or(!current);
    ctx.send_viewport_cmd_to(
        id,
        if target {
            ViewportCommand::Fullscreen(true)
        } else {
            ViewportCommand::Fullscreen(false)
        },
    );
    ctx.request_repaint_of(id);
    ctx.request_repaint();
    json!({"ok": true, "window": window, "fullscreen": target})
}

pub(super) fn window_set(args: &Value) -> Value {
    use eframe::egui::{Pos2, Vec2, ViewportCommand};
    let Some(ctx) = egui_ctx() else {
        return json!({"error": "egui context not set"});
    };
    let window = args
        .get("window")
        .and_then(|v| v.as_str())
        .unwrap_or("main");
    let Some(id) = viewport_id_for(window) else {
        return json!({"error": format!("unknown window: {window}")});
    };
    if !matches!(window, "main" | "root") && !viewport_is_open(window) {
        return json!({"error": format!("window not open: {window}")});
    }
    let mut applied = Vec::new();
    if let (Some(x), Some(y)) = (
        args.get("x").and_then(|v| v.as_f64()),
        args.get("y").and_then(|v| v.as_f64()),
    ) {
        ctx.send_viewport_cmd_to(
            id,
            ViewportCommand::OuterPosition(Pos2::new(x as f32, y as f32)),
        );
        applied.push("position");
    }
    if let (Some(w), Some(h)) = (
        args.get("width").and_then(|v| v.as_f64()),
        args.get("height").and_then(|v| v.as_f64()),
    ) {
        ctx.send_viewport_cmd_to(
            id,
            ViewportCommand::InnerSize(Vec2::new(w as f32, h as f32)),
        );
        applied.push("size");
    }
    if let Some(m) = args.get("maximized").and_then(|v| v.as_bool()) {
        ctx.send_viewport_cmd_to(id, ViewportCommand::Maximized(m));
        applied.push("maximized");
    }
    if applied.is_empty() {
        return json!({"error": "provide x+y, width+height, and/or maximized"});
    }
    ctx.request_repaint_of(id);
    ctx.request_repaint();
    json!({"ok": true, "window": window, "applied": applied})
}

pub(super) fn viewport_info() -> Value {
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
        ("midi-info", ViewportId::from_hash_of("kwpiano-midi-info")),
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

/// Pending "open/close window" requests from MCP tools, drained by the UI
/// thread on the next logic() pass.
static PENDING_UI: Mutex<Vec<Action>> = Mutex::new(Vec::new());

pub(super) fn push_action(action: Action) {
    if let Ok(mut g) = PENDING_UI.lock() {
        g.push(action);
    }
    if let Some(ctx) = egui_ctx() {
        ctx.request_repaint();
    }
}

pub(super) fn push_ui_request(window: &str, open: bool) -> Value {
    if egui_ctx().is_none() {
        return json!({"error": "egui context not set"});
    }
    let Some(kind) = WindowKind::parse(window) else {
        return json!({"error": format!("unknown window: {window} (settings|log|vst|prelude|nocturne|midi-info)")});
    };
    push_action(Action::Window { window: kind, open });
    json!({"ok": true, "window": kind.key(), "open": open})
}

pub(super) fn take_actions() -> Vec<Action> {
    PENDING_UI
        .lock()
        .map(|mut g| std::mem::take(&mut *g))
        .unwrap_or_default()
}

pub(super) fn begin_frame() {
    if let Ok(mut g) = CURRENT_VIEWPORTS.lock() {
        g.clear();
    }
}

pub(super) fn mark(name: &str) {
    if let Ok(mut g) = CURRENT_VIEWPORTS.lock()
        && !g.iter().any(|n| n == name)
    {
        g.push(name.to_string());
    }
}

pub(super) fn publish() {
    if let (Ok(cur), Ok(mut pubv)) = (CURRENT_VIEWPORTS.lock(), PUBLISHED_VIEWPORTS.lock()) {
        *pubv = cur.clone();
    }
}
