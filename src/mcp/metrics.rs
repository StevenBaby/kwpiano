//! MCP metrics snapshot, diagnostics counters and probe observer.

use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{Value, json};

use crate::probe::{Action, FrameInfo, Observer};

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
        super::viewport::begin_frame();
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
        super::viewport::publish();
    }

    fn logic_tick(&self) {
        LOGIC_TICKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    fn window_tick(&self, name: &'static str) {
        super::viewport::mark(name);
        if let Ok(mut g) = WIN_UI_TICKS.lock() {
            if let Some(e) = g.iter_mut().find(|(n, _)| n == name) {
                e.1 += 1;
            } else {
                g.push((name.to_string(), 1));
            }
        }
    }

    fn take_actions(&self) -> Vec<Action> {
        super::viewport::take_actions()
    }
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

/// Create the shared metrics slot and return MCP's probe observer.
pub(super) fn init_observer() -> Arc<dyn Observer> {
    let _ = METRICS.set(Arc::new(Mutex::new(Metrics::default())));
    Arc::new(McpObserver)
}

/// MCP `ui_metrics` tool / `/api/metrics` payload.
pub(super) fn api_metrics_json() -> Value {
    match metrics() {
        Some(m) => match m.lock() {
            Ok(g) => metrics_json(&g),
            Err(_) => json!({"error": "metrics lock poisoned"}),
        },
        None => json!({"error": "metrics not initialised"}),
    }
}

/// Append a scalar to the current metrics snapshot (metrics_push tool).
pub(super) fn push_scalar(name: &str, value: f32) -> bool {
    if let Some(m) = metrics()
        && let Ok(mut g) = m.lock()
    {
        g.scalars.retain(|(k, _)| k != name);
        g.scalars.push((name.to_string(), value));
        return true;
    }
    false
}
