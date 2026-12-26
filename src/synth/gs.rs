//! Microsoft GS Wavetable Synth sound source.
//!
//! When enabled, every note event (MIDI keyboard, computer keyboard, mouse)
//! is mirrored by `SynthShared::send` into `gs_queue`; this module's worker
//! thread drains it and sends MIDI messages to the Windows MIDI output port
//! "Microsoft GS Wavetable Synth". The built-in synth is muted while active
//! (it still tracks notes for the on-screen display). The master volume slider
//! is mirrored as MIDI CC7 (channel volume).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use midir::{MidiOutput, MidiOutputConnection};

use crate::log;
use crate::synth::{SynthMsg, SynthShared};

/// MIDI channel used for the GS synth (0-based; channel 1 on the wire).
const GS_CH: u8 = 0;

pub struct GsEngine {
    enabled: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<String>>,
    wake: Sender<()>,
    join: Option<JoinHandle<()>>,
}

impl GsEngine {
    pub fn new(shared: Arc<SynthShared>, enabled: bool) -> Self {
        let enabled = Arc::new(AtomicBool::new(enabled));
        let stop = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(String::new()));
        let (wake, wake_rx) = channel::<()>();
        let e = enabled.clone();
        let st = stop.clone();
        let stat = status.clone();
        let join = thread::spawn(move || run(shared, e, st, stat, wake_rx));
        Self {
            enabled,
            stop,
            status,
            wake,
            join: Some(join),
        }
    }

    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
        let _ = self.wake.send(());
    }

    /// Human readable state of the GS output (for hints / logs).
    pub fn status(&self) -> String {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

impl Drop for GsEngine {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.wake.send(());
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn set_status(slot: &Arc<Mutex<String>>, text: &str) {
    if let Ok(mut g) = slot.lock() {
        *g = text.to_string();
    }
}

fn open_gs() -> Result<(String, MidiOutputConnection), String> {
    let out = MidiOutput::new("kwpiano-gs").map_err(|e| e.to_string())?;
    let ports = out.ports();
    let mut chosen = None;
    for p in &ports {
        if let Ok(name) = out.port_name(p) {
            let lower = name.to_ascii_lowercase();
            if lower.contains("gs wavetable") {
                chosen = Some((name, p.clone()));
                break;
            }
        }
    }
    if chosen.is_none() {
        for p in &ports {
            if let Ok(name) = out.port_name(p) {
                if name.to_ascii_lowercase().contains("wavetable") {
                    chosen = Some((name, p.clone()));
                    break;
                }
            }
        }
    }
    let Some((name, port)) = chosen else {
        return Err("GS Wavetable Synth output port not found".to_string());
    };
    let conn = out
        .connect(&port, "kwpiano-gs-out")
        .map_err(|e| e.to_string())?;
    Ok((name, conn))
}

fn send_msg(conn: &mut MidiOutputConnection, msg: SynthMsg) {
    const GS: &str = "GS Wavetable";
    if !crate::midi::midi_log_out_enabled() {
        match msg {
            SynthMsg::NoteOn { note, vel } => {
                let _ = conn.send(&[0x90 | GS_CH, note & 0x7F, (vel & 0x7F).max(1)]);
            }
            SynthMsg::NoteOff { note } => {
                let _ = conn.send(&[0x80 | GS_CH, note & 0x7F, 0]);
            }
            SynthMsg::Sustain(on) => {
                let _ = conn.send(&[0xB0 | GS_CH, 64, if on { 127 } else { 0 }]);
            }
            SynthMsg::SustainLevel(level) => {
                let lv = (level.clamp(0.0, 1.0) * 127.0).round() as u8;
                let _ = conn.send(&[0xB0 | GS_CH, 64, lv]);
            }
            SynthMsg::PitchBend(semis) => {
                let v = (8192.0 + (semis.clamp(-2.0, 2.0) / 2.0) * 8191.0)
                    .round()
                    .clamp(0.0, 16383.0) as u16;
                let _ = conn.send(&[0xE0 | GS_CH, (v & 0x7F) as u8, (v >> 7) as u8]);
            }
            SynthMsg::ControlChange { cc, val } => {
                let _ = conn.send(&[0xB0 | GS_CH, cc & 0x7F, val & 0x7F]);
            }
            SynthMsg::ProgramChange(p) => {
                let _ = conn.send(&[0xC0 | GS_CH, p & 0x7F]);
            }
            SynthMsg::ChannelAftertouch(p) => {
                let _ = conn.send(&[0xD0 | GS_CH, p & 0x7F]);
            }
            SynthMsg::PolyAftertouch { note, pressure } => {
                let _ = conn.send(&[0xA0 | GS_CH, note & 0x7F, pressure & 0x7F]);
            }
            SynthMsg::AllSoundOff => {
                let _ = conn.send(&[0xB0 | GS_CH, 120, 0]);
                let _ = conn.send(&[0xB0 | GS_CH, 123, 0]);
            }
            SynthMsg::AllNotesOff => {
                let _ = conn.send(&[0xB0 | GS_CH, 123, 0]);
            }
            SynthMsg::SetPreset(_) => {}
        }
        return;
    }
    match msg {
        SynthMsg::NoteOn { note, vel } => {
            let n = note & 0x7F;
            let v = (vel & 0x7F).max(1);
            crate::midi::send_and_log(
                conn,
                GS,
                "NoteOn",
                &crate::midi::note_name(n),
                &[0x90 | GS_CH, n, v],
                &format!("vel={v}"),
            );
        }
        SynthMsg::NoteOff { note } => {
            let n = note & 0x7F;
            crate::midi::send_and_log(
                conn,
                GS,
                "NoteOff",
                &crate::midi::note_name(n),
                &[0x80 | GS_CH, n, 0],
                "vel=0",
            );
        }
        SynthMsg::Sustain(on) => {
            crate::midi::send_and_log(
                conn,
                GS,
                "Sustain",
                "CC64",
                &[0xB0 | GS_CH, 64, if on { 127 } else { 0 }],
                if on { "on" } else { "off" },
            );
        }
        SynthMsg::SustainLevel(level) => {
            let lv = (level.clamp(0.0, 1.0) * 127.0).round() as u8;
            let pct = format!("{:.0}%", level.clamp(0.0, 1.0) * 100.0);
            crate::midi::send_and_log(conn, GS, "Sustain", "CC64", &[0xB0 | GS_CH, 64, lv], &pct);
        }
        SynthMsg::PitchBend(semis) => {
            let v = (8192.0 + (semis.clamp(-2.0, 2.0) / 2.0) * 8191.0)
                .round()
                .clamp(0.0, 16383.0) as u16;
            crate::midi::send_and_log(
                conn,
                GS,
                "PitchBend",
                "",
                &[0xE0 | GS_CH, (v & 0x7F) as u8, (v >> 7) as u8],
                &format!("{semis:+.2} st"),
            );
        }
        SynthMsg::ControlChange { cc, val } => {
            let (event, note) = crate::midi::cc_event_label(cc);
            crate::midi::send_and_log(
                conn,
                GS,
                event,
                &note,
                &[0xB0 | GS_CH, cc & 0x7F, val & 0x7F],
                &(val & 0x7F).to_string(),
            );
        }
        SynthMsg::ProgramChange(p) => {
            crate::midi::send_and_log(
                conn,
                GS,
                "Program",
                "",
                &[0xC0 | GS_CH, p & 0x7F],
                &format!("prog={}", p & 0x7F),
            );
        }
        SynthMsg::ChannelAftertouch(p) => {
            crate::midi::send_and_log(
                conn,
                GS,
                "Aftertouch",
                "",
                &[0xD0 | GS_CH, p & 0x7F],
                &(p & 0x7F).to_string(),
            );
        }
        SynthMsg::PolyAftertouch { note, pressure } => {
            crate::midi::send_and_log(
                conn,
                GS,
                "PolyAfter",
                &crate::midi::note_name(note & 0x7F),
                &[0xA0 | GS_CH, note & 0x7F, pressure & 0x7F],
                &(pressure & 0x7F).to_string(),
            );
        }
        SynthMsg::AllSoundOff => {
            crate::midi::send_and_log(conn, GS, "Control", "CC120", &[0xB0 | GS_CH, 120, 0], "0");
            crate::midi::send_and_log(conn, GS, "Control", "CC123", &[0xB0 | GS_CH, 123, 0], "0");
        }
        SynthMsg::AllNotesOff => {
            crate::midi::send_and_log(conn, GS, "Control", "CC123", &[0xB0 | GS_CH, 123, 0], "0");
        }
        SynthMsg::SetPreset(_) => {}
    }
}

fn run(
    shared: Arc<SynthShared>,
    enabled: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<String>>,
    wake_rx: Receiver<()>,
) {
    let mut conn: Option<MidiOutputConnection> = None;
    let mut active = false;
    let mut last_vol: Option<u8> = None;
    let mut fail_logged = false;
    let mut next_retry = Instant::now();

    while !stop.load(Ordering::Relaxed) {
        let want = enabled.load(Ordering::Relaxed);

        if want && conn.is_none() && Instant::now() >= next_retry {
            match open_gs() {
                Ok((name, mut c)) => {
                    // Clean state: all sound off, all notes off, reset controllers,
                    // reset pitch bend, then set the volume from the master slider.
                    for (event, note, bytes, tail) in [
                        ("Control", "CC120", vec![0xB0 | GS_CH, 120, 0], "0"),
                        ("Control", "CC123", vec![0xB0 | GS_CH, 123, 0], "0"),
                        ("Control", "CC121", vec![0xB0 | GS_CH, 121, 0], "0"),
                        ("PitchBend", "", vec![0xE0 | GS_CH, 0x00, 0x40], "0.00 st"),
                    ] {
                        crate::midi::send_and_log(
                            &mut c,
                            "GS Wavetable",
                            event,
                            note,
                            &bytes,
                            tail,
                        );
                    }
                    crate::midi::log_row("OUT", "GS Wavetable", "Status", "", &[], "connected");
                    conn = Some(c);
                    fail_logged = false;
                    shared.set_gs(true);
                    active = true;
                    last_vol = None;
                    set_status(&status, "Connected");
                    log::log(format!(
                        "GS Wavetable Synth: connected to {name}, mirroring notes"
                    ));
                }
                Err(e) => {
                    next_retry = Instant::now() + Duration::from_secs(2);
                    set_status(&status, &e);
                    if !fail_logged {
                        fail_logged = true;
                        crate::midi::log_row(
                            "OUT",
                            "GS Wavetable",
                            "Status",
                            "",
                            &[],
                            &format!("connect failed: {e}"),
                        );
                        log::log(format!("GS Wavetable Synth unavailable: {e}"));
                    }
                }
            }
        }

        if !want && active {
            // Flush mirrored events, silence the GS channel, stop mirroring.
            if let Some(c) = conn.as_mut() {
                while let Some(msg) = shared.gs_queue.pop() {
                    send_msg(c, msg);
                }
                crate::midi::send_and_log(
                    c,
                    "GS Wavetable",
                    "Control",
                    "CC123",
                    &[0xB0 | GS_CH, 123, 0],
                    "0",
                );
                crate::midi::send_and_log(
                    c,
                    "GS Wavetable",
                    "Control",
                    "CC120",
                    &[0xB0 | GS_CH, 120, 0],
                    "0",
                );
            }
            crate::midi::log_row("OUT", "GS Wavetable", "Status", "", &[], "disconnected");
            shared.set_gs(false);
            while shared.gs_queue.pop().is_some() {}
            active = false;
            conn = None;
            set_status(&status, "Disabled");
            log::log("GS Wavetable Synth: disconnected (back to built-in synth)");
        }

        if active {
            if let Some(c) = conn.as_mut() {
                // Master volume → channel volume CC7.
                let v = (shared.master().clamp(0.0, 1.0) * 127.0).round() as u8;
                if last_vol != Some(v) {
                    last_vol = Some(v);
                    crate::midi::send_and_log(
                        c,
                        "GS Wavetable",
                        "Volume",
                        "CC7",
                        &[0xB0 | GS_CH, 7, v],
                        &v.to_string(),
                    );
                }
                while let Some(msg) = shared.gs_queue.pop() {
                    send_msg(c, msg);
                }
            }
        } else {
            while shared.gs_queue.pop().is_some() {}
        }

        let _ = wake_rx.recv_timeout(Duration::from_millis(1));
    }

    if active {
        shared.set_gs(false);
    }
}
