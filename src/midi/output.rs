//! MIDI output: forward played note events to a user-selected MIDI output
//! port (default None = disabled). Runs on a dedicated worker thread so sending
//! never blocks the audio/UI threads.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use midir::{MidiOutput, MidiOutputConnection};

use super::PortInfo;
use crate::log;
use crate::synth::{SynthMsg, SynthShared};

/// MIDI output wire channel 0..=15 (UI shows 1..=16).
static MIDI_OUT_CHANNEL: AtomicU8 = AtomicU8::new(0);

pub fn set_midi_output_channel(ch: u8) {
    MIDI_OUT_CHANNEL.store(ch.min(15), Ordering::Relaxed);
}

fn out_ch() -> u8 {
    MIDI_OUT_CHANNEL.load(Ordering::Relaxed) & 0x0F
}
const MIDI_LOG_MAX: usize = 600;

static MIDI_IN_LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
static MIDI_OUT_LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
static MIDI_IN_LOG_ENABLED: AtomicBool = AtomicBool::new(false);
static MIDI_OUT_LOG_ENABLED: AtomicBool = AtomicBool::new(false);

/// Enable/disable MIDI logging for performance; disabled buffers are cleared.
pub fn set_midi_log_enabled(in_log: bool, out_log: bool) {
    MIDI_IN_LOG_ENABLED.store(in_log, Ordering::Relaxed);
    MIDI_OUT_LOG_ENABLED.store(out_log, Ordering::Relaxed);
    if !in_log {
        clear_midi_in_log();
    }
    if !out_log {
        clear_midi_out_log();
    }
}

pub(crate) fn midi_log_in_enabled() -> bool {
    MIDI_IN_LOG_ENABLED.load(Ordering::Relaxed)
}

pub(crate) fn midi_log_out_enabled() -> bool {
    MIDI_OUT_LOG_ENABLED.load(Ordering::Relaxed)
}

/// Append one already column-formatted row to the IN or OUT buffer.
fn log_midi_line(dir: &str, line: String) {
    let buf = if dir == "IN" {
        &MIDI_IN_LOG
    } else {
        &MIDI_OUT_LOG
    };
    if let Ok(mut g) = buf.lock() {
        g.push(line);
        if g.len() > MIDI_LOG_MAX {
            let extra = g.len() - MIDI_LOG_MAX;
            g.drain(..extra);
        }
    }
}

/// Aligned columns: time | DIR | target/source | bytes | event | note/CC | tail.
pub(crate) fn log_row(dir: &str, target: &str, event: &str, note: &str, bytes: &[u8], tail: &str) {
    let enabled = if dir == "IN" {
        midi_log_in_enabled()
    } else {
        midi_log_out_enabled()
    };
    if !enabled {
        return;
    }
    let ms = crate::log::elapsed_ms();
    let hex = if bytes.is_empty() {
        String::new()
    } else {
        format!("[{}]", hex_bytes(bytes))
    };
    let line = format!("{ms:8.1} ms  {dir:<3} {target:<20} {hex:<13} {event:<10} {note:<5} {tail}");
    log_midi_line(dir, line.trim_end().to_string());
}

/// Snapshot of outgoing MIDI messages for the MIDI OUT tab.
pub fn midi_out_log_snapshot() -> Vec<String> {
    MIDI_OUT_LOG.lock().map(|g| g.clone()).unwrap_or_default()
}

pub fn clear_midi_out_log() {
    if let Ok(mut g) = MIDI_OUT_LOG.lock() {
        g.clear();
    }
}

/// Snapshot of incoming MIDI/computer-keyboard signals for the MIDI IN tab.
pub fn midi_in_log_snapshot() -> Vec<String> {
    MIDI_IN_LOG.lock().map(|g| g.clone()).unwrap_or_default()
}

pub fn clear_midi_in_log() {
    if let Ok(mut g) = MIDI_IN_LOG.lock() {
        g.clear();
    }
}

/// Human-readable name for common control-change numbers (used in logs).
pub(crate) fn cc_event_label(cc: u8) -> (&'static str, String) {
    match cc & 0x7F {
        1 => ("Modulation", "CC1".to_string()),
        7 => ("Volume", "CC7".to_string()),
        10 => ("Pan", "CC10".to_string()),
        11 => ("Expression", "CC11".to_string()),
        64 => ("Sustain", "CC64".to_string()),
        c => ("Control", format!("CC{c}")),
    }
}

fn log_input_cc(source: &str, raw: &[u8], tag: Option<&str>) {
    let cc = raw[1] & 0x7F;
    let val = raw[2] & 0x7F;
    let (event, note) = cc_event_label(cc);
    let tail = if let Some(t) = tag {
        t.to_string()
    } else if cc == 64 {
        if val >= 64 { "on" } else { "off" }.to_string()
    } else {
        val.to_string()
    };
    log_row("IN", source, event, &note, raw, &tail);
}

/// Log a parsed input signal from `source` (e.g. "Piano keyboard" / "PC keyboard").
pub(crate) fn log_input_msg(source: &str, msg: SynthMsg, raw: Option<&[u8]>, tag: Option<&str>) {
    if !midi_log_in_enabled() {
        return;
    }
    // For raw MIDI CC bytes, describe the CC actually received.
    if let Some(raw) = raw
        && raw.len() >= 3
        && (raw[0] & 0xF0) == 0xB0
    {
        log_input_cc(source, raw, tag);
        return;
    }
    let (event, note, mut bytes, tail) = match msg {
        SynthMsg::NoteOn { note, vel } => {
            let n = note & 0x7F;
            let v = (vel & 0x7F).max(1);
            (
                "NoteOn",
                note_name(n),
                vec![0x90 | out_ch(), n, v],
                format!("vel={v}"),
            )
        }
        SynthMsg::NoteOff { note } => {
            let n = note & 0x7F;
            (
                "NoteOff",
                note_name(n),
                vec![0x80 | out_ch(), n, 0],
                "vel=0".to_string(),
            )
        }
        SynthMsg::Sustain(on) => (
            "Sustain",
            "CC64".to_string(),
            vec![0xB0 | out_ch(), 64, if on { 127 } else { 0 }],
            if on { "on" } else { "off" }.to_string(),
        ),
        SynthMsg::SustainLevel(level) => {
            let lv = (level.clamp(0.0, 1.0) * 127.0).round() as u8;
            (
                "Sustain",
                "CC64".to_string(),
                vec![0xB0 | out_ch(), 64, lv],
                format!("{:.0}%", level.clamp(0.0, 1.0) * 100.0),
            )
        }
        SynthMsg::PitchBend(semis) => {
            let v = (8192.0 + (semis.clamp(-2.0, 2.0) / 2.0) * 8191.0)
                .round()
                .clamp(0.0, 16383.0) as u16;
            (
                "PitchBend",
                String::new(),
                vec![0xE0 | out_ch(), (v & 0x7F) as u8, (v >> 7) as u8],
                format!("{semis:+.2} st"),
            )
        }
        SynthMsg::ControlChange { cc, val } => {
            let (event, note) = cc_event_label(cc);
            (
                event,
                note,
                vec![0xB0 | out_ch(), cc & 0x7F, val & 0x7F],
                (val & 0x7F).to_string(),
            )
        }
        SynthMsg::ProgramChange(p) => (
            "Program",
            String::new(),
            vec![0xC0 | out_ch(), p & 0x7F],
            format!("prog={}", p & 0x7F),
        ),
        SynthMsg::ChannelAftertouch(p) => (
            "Aftertouch",
            String::new(),
            vec![0xD0 | out_ch(), p & 0x7F],
            (p & 0x7F).to_string(),
        ),
        SynthMsg::PolyAftertouch { note, pressure } => (
            "PolyAfter",
            note_name(note & 0x7F),
            vec![0xA0 | out_ch(), note & 0x7F, pressure & 0x7F],
            (pressure & 0x7F).to_string(),
        ),
        SynthMsg::AllSoundOff => (
            "Control",
            "CC120".to_string(),
            vec![0xB0 | out_ch(), 120, 0],
            "0".to_string(),
        ),
        SynthMsg::AllNotesOff => (
            "Control",
            "CC123".to_string(),
            vec![0xB0 | out_ch(), 123, 0],
            "0".to_string(),
        ),
        SynthMsg::SetPreset(_) => return,
    };
    if let Some(raw) = raw {
        bytes = raw.to_vec();
    }
    log_row(
        "IN",
        source,
        event,
        &note,
        &bytes,
        tag.unwrap_or(tail.as_str()),
    );
}

pub(crate) fn log_input_raw(source: &str, bytes: &[u8]) {
    if !midi_log_in_enabled() {
        return;
    }
    if bytes.len() >= 3 && (bytes[0] & 0xF0) == 0xB0 {
        log_input_cc(source, bytes, None);
        return;
    }
    log_row("IN", source, "Raw", "", bytes, "");
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MidiOutStatus {
    pub connected: Option<String>,
    pub error: Option<String>,
}

pub struct MidiOutEngine {
    wanted: Arc<Mutex<Option<String>>>,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<MidiOutStatus>>,
    wake: Sender<()>,
    join: Option<JoinHandle<()>>,
}

fn normalize_device(d: Option<String>) -> Option<String> {
    d.map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
}

impl MidiOutEngine {
    pub fn new(shared: Arc<SynthShared>) -> Self {
        let cfg = crate::config::load();
        set_midi_output_channel(cfg.midi_output_channel.unwrap_or(0));
        let wanted = Arc::new(Mutex::new(normalize_device(cfg.midi_output)));
        let stop = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(MidiOutStatus::default()));
        let (wake, wake_rx) = channel::<()>();
        let w = wanted.clone();
        let st = stop.clone();
        let stat = status.clone();
        let join = thread::spawn(move || run(shared, w, st, stat, wake_rx));
        Self {
            wanted,
            stop,
            status,
            wake,
            join: Some(join),
        }
    }

    /// Change the selected output device (None = disabled) and persist it.
    pub fn set_device(&self, device: Option<String>) {
        let norm = normalize_device(device);
        if let Ok(mut g) = self.wanted.lock() {
            *g = norm;
        }
        let _ = self.wake.send(());
    }

    pub fn wanted(&self) -> Option<String> {
        self.wanted
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .filter(|s| !s.is_empty())
    }

    pub fn status(&self) -> MidiOutStatus {
        self.status.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl Drop for MidiOutEngine {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.wake.send(());
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

pub(super) fn list_output_ports() -> Result<Vec<PortInfo>, String> {
    let output = MidiOutput::new("kwpiano-out-scan").map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for p in output.ports() {
        let name = output
            .port_name(&p)
            .unwrap_or_else(|_| "Unknown MIDI output".to_string());
        out.push(PortInfo { id: p.id(), name });
    }
    Ok(out)
}

fn connect_output(want_name: &str) -> Result<(String, MidiOutputConnection), String> {
    let output = MidiOutput::new("kwpiano-out").map_err(|e| e.to_string())?;
    let ports = output.ports();
    let mut chosen = None;
    for p in &ports {
        if let Ok(name) = output.port_name(p) {
            if name == want_name || p.id() == want_name {
                chosen = Some((name, p.clone()));
                break;
            }
        }
    }
    if chosen.is_none() {
        for p in &ports {
            if let Ok(name) = output.port_name(p) {
                if name.eq_ignore_ascii_case(want_name) {
                    chosen = Some((name, p.clone()));
                    break;
                }
            }
        }
    }
    let Some((name, port)) = chosen else {
        return Err(format!("MIDI output port not found: {want_name}"));
    };
    let conn = output
        .connect(&port, "kwpiano-midi-out")
        .map_err(|e| e.to_string())?;
    Ok((name, conn))
}

fn hex_bytes(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn note_name(note: u8) -> String {
    let names = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let n = (note & 0x7F) as usize;
    format!("{}{}", names[n % 12], n / 12 - 1)
}

/// Send bytes to an output device and append an aligned MIDI log row.
pub(crate) fn send_and_log(
    conn: &mut MidiOutputConnection,
    target: &str,
    event: &str,
    note: &str,
    bytes: &[u8],
    tail: &str,
) {
    if !midi_log_out_enabled() {
        let _ = conn.send(bytes);
        return;
    }
    let res = conn.send(bytes);
    let tail = match res {
        Ok(()) => tail.to_string(),
        Err(e) => format!("{tail} ERROR: {e}").trim_start().to_string(),
    };
    log_row("OUT", target, event, note, bytes, &tail);
}

fn send_out_msg(conn: &mut MidiOutputConnection, device: &str, msg: SynthMsg) {
    if !midi_log_out_enabled() {
        // Fast path: no label/hex formatting or log locking when disabled.
        match msg {
            SynthMsg::NoteOn { note, vel } => {
                let n = note & 0x7F;
                let v = (vel & 0x7F).max(1);
                let _ = conn.send(&[0x90 | out_ch(), n, v]);
            }
            SynthMsg::NoteOff { note } => {
                let _ = conn.send(&[0x80 | out_ch(), note & 0x7F, 0]);
            }
            SynthMsg::Sustain(on) => {
                let _ = conn.send(&[0xB0 | out_ch(), 64, if on { 127 } else { 0 }]);
            }
            SynthMsg::SustainLevel(level) => {
                let lv = (level.clamp(0.0, 1.0) * 127.0).round() as u8;
                let _ = conn.send(&[0xB0 | out_ch(), 64, lv]);
            }
            SynthMsg::PitchBend(semis) => {
                let v = (8192.0 + (semis.clamp(-2.0, 2.0) / 2.0) * 8191.0)
                    .round()
                    .clamp(0.0, 16383.0) as u16;
                let _ = conn.send(&[0xE0 | out_ch(), (v & 0x7F) as u8, (v >> 7) as u8]);
            }
            SynthMsg::ControlChange { cc, val } => {
                let _ = conn.send(&[0xB0 | out_ch(), cc & 0x7F, val & 0x7F]);
            }
            SynthMsg::ProgramChange(p) => {
                let _ = conn.send(&[0xC0 | out_ch(), p & 0x7F]);
            }
            SynthMsg::ChannelAftertouch(p) => {
                let _ = conn.send(&[0xD0 | out_ch(), p & 0x7F]);
            }
            SynthMsg::PolyAftertouch { note, pressure } => {
                let _ = conn.send(&[0xA0 | out_ch(), note & 0x7F, pressure & 0x7F]);
            }
            SynthMsg::AllSoundOff => {
                let _ = conn.send(&[0xB0 | out_ch(), 120, 0]);
                let _ = conn.send(&[0xB0 | out_ch(), 123, 0]);
            }
            SynthMsg::AllNotesOff => {
                let _ = conn.send(&[0xB0 | out_ch(), 123, 0]);
            }
            SynthMsg::SetPreset(_) => {}
        }
        return;
    }
    match msg {
        SynthMsg::NoteOn { note, vel } => {
            let n = note & 0x7F;
            let v = (vel & 0x7F).max(1);
            send_and_log(
                conn,
                device,
                "NoteOn",
                &note_name(n),
                &[0x90 | out_ch(), n, v],
                &format!("vel={v}"),
            );
        }
        SynthMsg::NoteOff { note } => {
            let n = note & 0x7F;
            send_and_log(
                conn,
                device,
                "NoteOff",
                &note_name(n),
                &[0x80 | out_ch(), n, 0],
                "vel=0",
            );
        }
        SynthMsg::Sustain(on) => {
            send_and_log(
                conn,
                device,
                "Sustain",
                "CC64",
                &[0xB0 | out_ch(), 64, if on { 127 } else { 0 }],
                if on { "on" } else { "off" },
            );
        }
        SynthMsg::SustainLevel(level) => {
            let lv = (level.clamp(0.0, 1.0) * 127.0).round() as u8;
            let pct = format!("{:.0}%", level.clamp(0.0, 1.0) * 100.0);
            send_and_log(
                conn,
                device,
                "Sustain",
                "CC64",
                &[0xB0 | out_ch(), 64, lv],
                &pct,
            );
        }
        SynthMsg::PitchBend(semis) => {
            let v = (8192.0 + (semis.clamp(-2.0, 2.0) / 2.0) * 8191.0)
                .round()
                .clamp(0.0, 16383.0) as u16;
            send_and_log(
                conn,
                device,
                "PitchBend",
                "",
                &[0xE0 | out_ch(), (v & 0x7F) as u8, (v >> 7) as u8],
                &format!("{semis:+.2} st"),
            );
        }
        SynthMsg::ControlChange { cc, val } => {
            let (event, note) = cc_event_label(cc);
            send_and_log(
                conn,
                device,
                event,
                &note,
                &[0xB0 | out_ch(), cc & 0x7F, val & 0x7F],
                &(val & 0x7F).to_string(),
            );
        }
        SynthMsg::ProgramChange(p) => {
            send_and_log(
                conn,
                device,
                "Program",
                "",
                &[0xC0 | out_ch(), p & 0x7F],
                &format!("prog={}", p & 0x7F),
            );
        }
        SynthMsg::ChannelAftertouch(p) => {
            send_and_log(
                conn,
                device,
                "Aftertouch",
                "",
                &[0xD0 | out_ch(), p & 0x7F],
                &(p & 0x7F).to_string(),
            );
        }
        SynthMsg::PolyAftertouch { note, pressure } => {
            send_and_log(
                conn,
                device,
                "PolyAfter",
                &note_name(note & 0x7F),
                &[0xA0 | out_ch(), note & 0x7F, pressure & 0x7F],
                &(pressure & 0x7F).to_string(),
            );
        }
        SynthMsg::AllSoundOff => {
            send_and_log(
                conn,
                device,
                "Control",
                "CC120",
                &[0xB0 | out_ch(), 120, 0],
                "0",
            );
            send_and_log(
                conn,
                device,
                "Control",
                "CC123",
                &[0xB0 | out_ch(), 123, 0],
                "0",
            );
        }
        SynthMsg::AllNotesOff => {
            send_and_log(
                conn,
                device,
                "Control",
                "CC123",
                &[0xB0 | out_ch(), 123, 0],
                "0",
            );
        }
        SynthMsg::SetPreset(_) => {}
    }
}

fn set_status(slot: &Arc<Mutex<MidiOutStatus>>, connected: Option<String>, error: Option<String>) {
    if let Ok(mut g) = slot.lock() {
        g.connected = connected;
        g.error = error;
    }
}

fn run(
    shared: Arc<SynthShared>,
    wanted: Arc<Mutex<Option<String>>>,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<MidiOutStatus>>,
    wake_rx: Receiver<()>,
) {
    let mut conn: Option<(String, MidiOutputConnection)> = None;
    let mut next_retry = Instant::now();
    let mut fail_logged = false;
    let mut last_vol: Option<u8> = None;

    while !stop.load(Ordering::Relaxed) {
        let want = wanted.lock().ok().and_then(|g| g.clone());

        let conn_matches = match (&conn, &want) {
            (Some((name, _)), Some(w)) => name == w,
            (None, None) => true,
            _ => false,
        };
        if !conn_matches {
            if let Some((old_name, mut c)) = conn.take() {
                send_and_log(
                    &mut c,
                    &old_name,
                    "Control",
                    "CC123",
                    &[0xB0 | out_ch(), 123, 0],
                    "0",
                );
                send_and_log(
                    &mut c,
                    &old_name,
                    "Control",
                    "CC120",
                    &[0xB0 | out_ch(), 120, 0],
                    "0",
                );
                log_row("OUT", &old_name, "Status", "", &[], "disconnected");
                shared.set_midi_out(false);
                while shared.midi_out_queue.pop().is_some() {}
                log::log(format!("MIDI output: disconnected from {old_name}"));
            } else {
                shared.set_midi_out(false);
                while shared.midi_out_queue.pop().is_some() {}
            }
            set_status(&status, None, None);
            next_retry = Instant::now();
            fail_logged = false;
            last_vol = None;
        }

        if let Some(want_name) = want.as_deref()
            && conn.is_none()
            && Instant::now() >= next_retry
        {
            match connect_output(want_name) {
                Ok((name, mut c)) => {
                    send_and_log(
                        &mut c,
                        &name,
                        "Control",
                        "CC120",
                        &[0xB0 | out_ch(), 120, 0],
                        "0",
                    );
                    send_and_log(
                        &mut c,
                        &name,
                        "Control",
                        "CC123",
                        &[0xB0 | out_ch(), 123, 0],
                        "0",
                    );
                    send_and_log(
                        &mut c,
                        &name,
                        "Control",
                        "CC121",
                        &[0xB0 | out_ch(), 121, 0],
                        "0",
                    );
                    send_and_log(
                        &mut c,
                        &name,
                        "PitchBend",
                        "",
                        &[0xE0 | out_ch(), 0x00, 0x40],
                        "0.00 st",
                    );
                    log_row("OUT", &name, "Status", "", &[], "connected");
                    conn = Some((name.clone(), c));
                    shared.set_midi_out(true);
                    set_status(&status, Some(name.clone()), None);
                    log::log(format!(
                        "MIDI output: connected to {name}, mirroring played notes"
                    ));
                }
                Err(e) => {
                    next_retry = Instant::now() + Duration::from_secs(2);
                    shared.set_midi_out(false);
                    set_status(&status, None, Some(e.clone()));
                    if !fail_logged {
                        fail_logged = true;
                        log_row(
                            "OUT",
                            want_name,
                            "Status",
                            "",
                            &[],
                            &format!("connect failed: {e}"),
                        );
                        log::log(format!("MIDI output unavailable: {e}"));
                    }
                }
            }
        }

        if let Some((device, c)) = conn.as_mut() {
            let v = (shared.master().clamp(0.0, 1.0) * 127.0).round() as u8;
            if last_vol != Some(v) {
                last_vol = Some(v);
                send_and_log(
                    c,
                    device,
                    "Volume",
                    "CC7",
                    &[0xB0 | out_ch(), 7, v],
                    &v.to_string(),
                );
            }
            while let Some(msg) = shared.midi_out_queue.pop() {
                send_out_msg(c, device, msg);
            }
        } else {
            while shared.midi_out_queue.pop().is_some() {}
        }

        let wait = if conn.is_some() {
            Duration::from_millis(1)
        } else {
            Duration::from_millis(20)
        };
        let _ = wake_rx.recv_timeout(wait);
    }

    if let Some((device, mut c)) = conn.take() {
        send_and_log(
            &mut c,
            &device,
            "Control",
            "CC123",
            &[0xB0 | out_ch(), 123, 0],
            "0",
        );
        send_and_log(
            &mut c,
            &device,
            "Control",
            "CC120",
            &[0xB0 | out_ch(), 120, 0],
            "0",
        );
        log_row("OUT", &device, "Status", "", &[], "disconnected");
    }
    shared.set_midi_out(false);
}
