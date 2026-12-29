//! Lightweight, optional probe/observer hooks for measuring the UI without
//! coupling the application flow to MCP (or any other consumer).
//!
//! The UI only calls the generic `probe::*` functions below. When no observer
//! is registered they are cheap no-ops; MCP registers its observer from
//! `register_observers()` (compiled only with the `mcp` Cargo feature).

#![allow(dead_code)]

use std::sync::{Arc, OnceLock};

use eframe::egui::{Context, Rect};

pub(crate) const RESTART_CHILD_ENV: &str = "KWPIANO_RESTART_CHILD";

/// Secondary window that an observer may ask the app to open or close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowKind {
    Settings,
    Log,
    Vst,
    Prelude,
    Nocturne,
    MidiInfo,
}

impl WindowKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "settings" => Some(Self::Settings),
            "log" | "terminal" => Some(Self::Log),
            "vst" => Some(Self::Vst),
            "prelude" => Some(Self::Prelude),
            "nocturne" => Some(Self::Nocturne),
            "midi-info" | "midi" => Some(Self::MidiInfo),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Settings => "settings",
            Self::Log => "log",
            Self::Vst => "vst",
            Self::Prelude => "prelude",
            Self::Nocturne => "nocturne",
            Self::MidiInfo => "midi-info",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Window { window: WindowKind, open: bool },
    NoteOn { note: u8, vel: u8 },
    NoteOff { note: u8 },
    Sustain(bool),
    AllNotesOff,
    AllSoundOff,
    KeyDown(u16),
    KeyUp(u16),
    SongOpen { path: String, autoplay: bool },
    DropFiles { paths: Vec<String> },
    SongPlay,
    SongPause,
    SongStop,
    SongSeek { position_ms: u64 },
    SongClose,
    ThemeSet { dark: bool },
    ThemeToggle,
    MidiRefresh,
    SettingsApply { patch: String },
    KeyboardApply { patch: String },
    RuntimeApply { patch: String },
    CardSizesApply { patch: String },
    MidiControl { cc: u8, val: u8 },
    MidiPitchBend { value: u16 },
}

#[derive(Clone, Copy, Debug)]
pub struct FrameInfo {
    pub window_w: f32,
    pub window_h: f32,
    pub ppp: f32,
    pub scale_factor: f32,
    pub ui_scale: f32,
}

pub trait Observer: Send + Sync + 'static {
    fn begin_frame(&self) {}
    fn section(&self, _name: &'static str, _rect: Rect) {}
    fn scalar(&self, _name: &'static str, _value: f32) {}
    fn finish_frame(&self, _info: FrameInfo) {}
    fn logic_tick(&self) {}
    fn window_tick(&self, _name: &'static str) {}
    fn take_actions(&self) -> Vec<Action> {
        Vec::new()
    }
}

static OBSERVER: OnceLock<Arc<dyn Observer>> = OnceLock::new();

pub fn register(observer: Arc<dyn Observer>) {
    let _ = OBSERVER.set(observer);
}

/// Called once during UI construction. With the `mcp` feature enabled this
/// lets the MCP module register itself as an observer and start its server.
pub fn register_observers(ctx: &Context) {
    #[cfg(feature = "mcp")]
    crate::mcp::register(ctx);
    #[cfg(not(feature = "mcp"))]
    let _ = ctx;
}

#[inline]
pub fn begin_frame() {
    if let Some(o) = OBSERVER.get() {
        o.begin_frame();
    }
}

#[inline]
pub fn section(name: &'static str, rect: Rect) {
    if let Some(o) = OBSERVER.get() {
        o.section(name, rect);
    }
}

#[inline]
pub fn scalar(name: &'static str, value: f32) {
    if let Some(o) = OBSERVER.get() {
        o.scalar(name, value);
    }
}

#[inline]
pub fn finish_frame(ctx: &Context, ui_scale: f32) {
    let Some(o) = OBSERVER.get() else {
        return;
    };
    let (rect, native_ppp) = ctx.input(|i| {
        let v = i.viewport();
        // `inner_rect` is None on some platforms (Wayland): fall back to the
        // visible viewport rect so the measurements are not 0x0 there.
        let rect = v
            .inner_rect
            .filter(|r| r.width() > 0.0 && r.height() > 0.0)
            .unwrap_or_else(|| i.viewport_rect());
        (rect, v.native_pixels_per_point)
    });
    let (window_w, window_h) = (rect.width(), rect.height());
    let ppp = ctx.pixels_per_point();
    o.finish_frame(FrameInfo {
        window_w,
        window_h,
        ppp,
        scale_factor: native_ppp.unwrap_or(ppp),
        ui_scale,
    });
}

#[inline]
pub fn logic_tick() {
    if let Some(o) = OBSERVER.get() {
        o.logic_tick();
    }
}

#[inline]
pub fn window_tick(name: &'static str) {
    if let Some(o) = OBSERVER.get() {
        o.window_tick(name);
    }
}

pub fn take_actions() -> Vec<Action> {
    OBSERVER.get().map(|o| o.take_actions()).unwrap_or_default()
}
