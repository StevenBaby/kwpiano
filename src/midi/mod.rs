//! MIDI input: WinMM (via midir) port enumeration, connection and message decoding.
//!
//! Incoming bytes are decoded into `SynthMsg` on the MIDI thread and pushed into
//! the lock-free queue; the egui context is asked to repaint so the on-screen
//! keyboard lights up even when the app was idle.

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use eframe::egui;
use midir::{Ignore, MidiInput, MidiInputConnection};

use crate::log;
use crate::synth::{SynthMsg, SynthShared};

mod output;
mod parse;
mod target;
#[cfg(test)]
mod tests;

pub use output::{
    MidiOutEngine, clear_midi_in_log, clear_midi_out_log, midi_in_log_snapshot,
    midi_out_log_snapshot, set_midi_log_enabled, set_midi_output_channel,
};
pub(crate) use output::{
    cc_event_label, log_input_msg, log_input_raw, log_row, midi_log_in_enabled,
    midi_log_out_enabled, note_name, send_and_log,
};
pub use parse::parse_midi;
use target::*;

/// Sentinel stored in `config.midi_input` for the explicit "None" option.
pub const MIDI_NONE_VALUE: &str = "none";

/// MIDI input channel filter: 0 = accept all channels, 1..=16 = only that
/// MIDI channel (1-based as shown in the UI).
static MIDI_INPUT_CHANNEL: AtomicU8 = AtomicU8::new(0);

pub fn set_midi_input_channel(ch: u8) {
    MIDI_INPUT_CHANNEL.store(ch.min(16), Ordering::Relaxed);
}

/// Enumerate MIDI input ports (WinMM) for UI / MCP selectors.
pub fn list_input_ports() -> Result<Vec<PortInfo>, String> {
    target::list_ports()
}

/// Enumerate MIDI output ports (WinMM) for UI / MCP selectors.
pub fn list_output_ports() -> Result<Vec<PortInfo>, String> {
    output::list_output_ports()
}

pub fn midi_input_channel_filter() -> u8 {
    MIDI_INPUT_CHANNEL.load(Ordering::Relaxed)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortInfo {
    pub id: String,
    pub name: String,
}

/// Result of an off-thread WinMM MIDI port scan + connection attempt.
struct ConnectOutcome {
    ports: Vec<PortInfo>,
    out_ports: Vec<PortInfo>,
    connected: Option<usize>,
    input_disabled: bool,
    conn: Option<MidiInputConnection<()>>,
    error: Option<String>,
    message: String,
}

pub struct MidiEngine {
    pub ports: Vec<PortInfo>,
    /// Available MIDI output ports (for the Settings picker).
    pub output_ports: Vec<PortInfo>,
    /// Optional MIDI output mirror worker.
    pub out: MidiOutEngine,
    /// Index into `ports` of the connected input.
    pub connected: Option<usize>,
    /// True when the user explicitly chose "None" for MIDI input.
    pub input_disabled: bool,
    pub error: Option<String>,
    conn: Option<MidiInputConnection<()>>,
    shared: Arc<SynthShared>,
    ctx: Arc<OnceLock<egui::Context>>,
    last_scan: Instant,
    scan_interval: Duration,
    last_state: String,
    connect_rx: Option<std::sync::mpsc::Receiver<ConnectOutcome>>,
}

impl MidiEngine {
    /// Construct without touching WinMM/MIDI (deferred IO: `rescan` is called
    /// after the first frame is on screen).
    pub fn new_deferred(shared: Arc<SynthShared>) -> Self {
        let cfg = crate::config::load();
        let input_disabled = cfg.midi_input.as_deref() == Some(MIDI_NONE_VALUE);
        set_midi_input_channel(cfg.midi_input_channel.unwrap_or(0));
        let out = MidiOutEngine::new(shared.clone());
        Self {
            ports: Vec::new(),
            output_ports: Vec::new(),
            out,
            connected: None,
            input_disabled,
            error: None,
            conn: None,
            shared,
            ctx: Arc::new(OnceLock::new()),
            last_scan: Instant::now(),
            scan_interval: Duration::from_millis(1500),
            last_state: String::new(),
            connect_rx: None,
        }
    }

    /// Bind the eframe egui context once the UI exists; MIDI scanning and
    /// connecting can already be running in the background before this.
    pub fn attach_ctx(&self, ctx: egui::Context) {
        let _ = self.ctx.set(ctx);
    }

    pub fn connected_name(&self) -> Option<&str> {
        self.connected
            .and_then(|i| self.ports.get(i))
            .map(|p| p.name.as_str())
    }

    /// Called once per UI frame: detects hot-plug / unplug and retries when idle.
    pub fn poll(&mut self) {
        let _ = self.poll_connect();
        if self.connect_rx.is_some() {
            if let Some(ctx) = self.ctx.get() {
                ctx.request_repaint_after(Duration::from_millis(20));
            }
        }
        if self.last_scan.elapsed() < self.scan_interval {
            return;
        }
        self.last_scan = Instant::now();
        match list_ports() {
            Ok(now) => {
                let same = now.len() == self.ports.len()
                    && now
                        .iter()
                        .zip(self.ports.iter())
                        .all(|(a, b)| a.id == b.id && a.name == b.name);
                if !same {
                    log::log(format!("MIDI ports changed ({} input ports)", now.len()));
                    let prefer = self.connected_name().map(str::to_string);
                    self.rescan(prefer.as_deref());
                } else if self.connected.is_none()
                    && !self.input_disabled
                    && self.connect_rx.is_none()
                {
                    self.rescan(None);
                }
            }
            Err(e) => {
                // No MIDI support on this machine (e.g. no ALSA sequencer):
                // behave as "no device selected" instead of a scan failure.
                self.state_log(&format!("MIDI input: None (no MIDI support: {e})"));
            }
        }
    }

    /// Re-enumerate ports and connect to `prefer` (name or id), else the saved
    /// device, else the best automatic pick (synchronous).
    pub fn rescan(&mut self, prefer: Option<&str>) {
        self.conn = None;
        self.connected = None;
        let saved = crate::config::load().midi_input;
        let disabled = saved.as_deref() == Some(MIDI_NONE_VALUE) && prefer.is_none();
        let outcome = connect_outcome(
            self.shared.clone(),
            self.ctx.clone(),
            prefer.map(str::to_string),
            saved,
            disabled,
        );
        self.apply_outcome(outcome);
    }

    /// Start the same scan/connect on a background thread so MIDI is ready
    /// while the window is still opening. Polled from [`Self::poll`].
    pub fn rescan_async(&mut self, prefer: Option<&str>) {
        self.conn = None;
        self.connected = None;
        let saved = crate::config::load().midi_input;
        let disabled = saved.as_deref() == Some(MIDI_NONE_VALUE) && prefer.is_none();
        let shared = self.shared.clone();
        let ctx = self.ctx.clone();
        let prefer = prefer.map(str::to_string);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let t = Instant::now();
            let outcome = connect_outcome(shared, ctx, prefer, saved, disabled);
            log::log(format!(
                "MIDI: background scan/connect worker finished in {:.1} ms ({})",
                t.elapsed().as_secs_f64() * 1000.0,
                outcome.message
            ));
            let _ = tx.send(outcome);
        });
        self.connect_rx = Some(rx);
        log::log("MIDI: background port scan + connect started");
    }

    fn poll_connect(&mut self) -> bool {
        let Some(rx) = self.connect_rx.as_ref() else {
            return false;
        };
        match rx.try_recv() {
            Ok(outcome) => {
                self.connect_rx = None;
                self.apply_outcome(outcome);
                true
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => false,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.connect_rx = None;
                self.state_log("MIDI background connect thread exited");
                true
            }
        }
    }

    fn apply_outcome(&mut self, o: ConnectOutcome) {
        self.ports = o.ports;
        self.output_ports = o.out_ports;
        self.connected = o.connected;
        self.input_disabled = o.input_disabled;
        self.conn = o.conn;
        self.error = o.error;
        self.state_log(&o.message);
    }

    /// User picked port `idx`: connect (and remember it).
    pub fn select(&mut self, idx: usize) {
        let Some(p) = self.ports.get(idx).cloned() else {
            return;
        };
        crate::config::update(|c| c.midi_input = Some(p.name.clone()));
        self.input_disabled = false;
        self.rescan(Some(&p.name));
    }

    /// User picked "None" for MIDI input: disconnect and stay disconnected.
    pub fn select_none(&mut self) {
        crate::config::update(|c| c.midi_input = Some(MIDI_NONE_VALUE.to_string()));
        self.conn = None;
        self.connected = None;
        self.error = None;
        self.input_disabled = true;
        self.connect_rx = None;
        self.state_log("MIDI input: None (disabled)");
    }

    /// User picked a MIDI output device (index into `output_ports`).
    pub fn select_output(&mut self, idx: usize) {
        let Some(p) = self.output_ports.get(idx).cloned() else {
            return;
        };
        crate::config::update(|c| c.midi_output = Some(p.name.clone()));
        self.out.set_device(Some(p.name));
    }

    /// User picked "None" for MIDI output: disable and forget the device.
    pub fn select_output_none(&mut self) {
        crate::config::update(|c| c.midi_output = None);
        self.out.set_device(None);
    }

    pub fn refresh(&mut self) {
        let prefer = self.connected_name().map(str::to_string);
        self.rescan(prefer.as_deref());
    }

    fn state_log(&mut self, msg: &str) {
        if self.last_state != msg {
            self.last_state = msg.to_string();
            log::log(msg);
        }
    }
}

fn connect_outcome(
    shared: Arc<SynthShared>,
    ctx: Arc<OnceLock<egui::Context>>,
    prefer: Option<String>,
    saved: Option<String>,
    disabled: bool,
) -> ConnectOutcome {
    let out_ports = output::list_output_ports().unwrap_or_default();
    // No MIDI backend on this system (e.g. an ALSA sequencer-less container):
    // treat it like "no device present" -> select None silently instead of
    // surfacing an error chip that can never be resolved by the user.
    let mut input = match MidiInput::new("kwpiano") {
        Ok(i) => i,
        Err(e) => {
            return ConnectOutcome {
                ports: Vec::new(),
                out_ports,
                connected: None,
                input_disabled: true,
                conn: None,
                error: None,
                message: format!("MIDI input: None (no MIDI support: {e})"),
            };
        }
    };
    input.ignore(Ignore::SysexAndTime);

    let port_list = input.ports();
    let mut ports = Vec::with_capacity(port_list.len());
    for p in &port_list {
        let name = input
            .port_name(p)
            .unwrap_or_else(|_| "Unknown MIDI device".to_string());
        ports.push(PortInfo { id: p.id(), name });
    }

    if disabled {
        return ConnectOutcome {
            ports,
            out_ports,
            connected: None,
            input_disabled: true,
            conn: None,
            error: None,
            message: "MIDI input: None (disabled)".to_string(),
        };
    }

    let Some(idx) = choose_target(&ports, prefer.as_deref(), saved.as_deref()) else {
        return ConnectOutcome {
            ports,
            out_ports,
            connected: None,
            input_disabled: false,
            conn: None,
            error: None,
            message: "no MIDI input port found".to_string(),
        };
    };
    let name = ports[idx].name.clone();
    let name_for_log = name.clone();
    let first_msg = Arc::new(AtomicBool::new(true));
    let last_wake_ms = Arc::new(AtomicI64::new(-1));
    let epoch = Instant::now();
    let conn = input.connect(
        &port_list[idx],
        "kwpiano-input",
        move |_timestamp, bytes, _| {
            if crate::song::input_locked() {
                return;
            }
            crate::audio::ensure_pro_audio_thread();
            if let Some(status) = bytes.first().copied()
                && status >= 0x80
                && status < 0xF0
            {
                let filter = midi_input_channel_filter();
                if filter != 0 && (status & 0x0F) + 1 != filter {
                    return;
                }
            }
            if let Some(msg) = parse_midi(bytes) {
                let ch = crate::synth::channel_notes::MIDI_INPUT_CHANNEL;
                match msg {
                    SynthMsg::NoteOn { note, vel } if vel > 0 => {
                        crate::synth::channel_notes::note_on(ch, note);
                    }
                    SynthMsg::NoteOn { note, .. } | SynthMsg::NoteOff { note } => {
                        crate::synth::channel_notes::note_off(ch, note);
                    }
                    _ => {}
                }
                log_input_msg(&name_for_log, msg, Some(bytes), None);
                if first_msg.swap(false, Ordering::Relaxed) {
                    log::log(format!("MIDI activity from {name_for_log}: {msg:?}"));
                }
                shared.send(msg);
                if let Some(ctx) = ctx.get() {
                    let now = epoch.elapsed().as_millis() as i64;
                    if now - last_wake_ms.load(Ordering::Relaxed) >= 4 {
                        last_wake_ms.store(now, Ordering::Relaxed);
                        ctx.request_repaint();
                        ctx.request_repaint_after(Duration::from_millis(16));
                    }
                }
            } else if !bytes.is_empty() && !(bytes.len() == 1 && (bytes[0] & 0xF8) == 0xF8) {
                log_input_raw(&name_for_log, bytes);
            }
        },
        (),
    );
    match conn {
        Ok(c) => ConnectOutcome {
            ports,
            out_ports,
            connected: Some(idx),
            input_disabled: false,
            conn: Some(c),
            error: None,
            message: format!("MIDI input: {name}"),
        },
        Err(e) => ConnectOutcome {
            ports,
            out_ports,
            connected: None,
            input_disabled: false,
            conn: None,
            error: Some(e.to_string()),
            message: format!("MIDI connect failed ({name}): {e}"),
        },
    }
}
