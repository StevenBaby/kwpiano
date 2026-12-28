//! MCP tool registry, JSON-RPC tools/call dispatch and protocol handling.

use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};

use crate::probe::Action;

static PLAY_GEN: AtomicU64 = AtomicU64::new(0);

fn next_generation() -> u64 {
    PLAY_GEN.fetch_add(1, Ordering::Relaxed) + 1
}

fn parse_note_value(v: &Value) -> Option<u8> {
    match v {
        Value::Number(n) => n.as_u64().filter(|&x| x <= 127).map(|x| x as u8),
        Value::String(s) => parse_note_name(s),
        _ => None,
    }
}

fn parse_note_name(s: &str) -> Option<u8> {
    let s = s.trim();
    if let Ok(n) = s.parse::<u8>() {
        return (n <= 127).then_some(n);
    }
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let pc = match bytes[0].to_ascii_uppercase() {
        b'C' => 0i32,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return None,
    };
    let mut i = 1usize;
    let mut acc = 0i32;
    while i < bytes.len() {
        match bytes[i] {
            b'#' => {
                acc += 1;
                i += 1;
            }
            b'b' => {
                acc -= 1;
                i += 1;
            }
            _ => break,
        }
    }
    let oct = s[i..].trim().parse::<i32>().ok()?;
    let n = (oct + 1) * 12 + pc + acc;
    (0..=127).contains(&n).then_some(n as u8)
}

fn velocity_arg(args: &Value) -> u8 {
    args.get("velocity")
        .and_then(|v| v.as_u64())
        .unwrap_or(100)
        .clamp(1, 127) as u8
}

fn duration_arg(args: &Value, default: u64) -> u64 {
    args.get("duration_ms")
        .and_then(|v| v.as_u64())
        .unwrap_or(default)
        .clamp(10, 60_000)
}

fn note_arg(args: &Value) -> Option<u8> {
    args.get("note").and_then(parse_note_value)
}

fn parse_note_list(v: &Value) -> Option<Vec<u8>> {
    let arr = v.as_array()?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        out.push(parse_note_value(item)?);
    }
    Some(out)
}

pub(super) fn tool_defs() -> Value {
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
            "name": "midi_note_on",
            "description": "Play a piano note. `note` may be a MIDI number (0-127) or a name like C4 / F#4 / Bb3.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "note": {"type": ["string", "integer"]},
                    "velocity": {"type": "integer", "minimum": 1, "maximum": 127, "default": 100}
                },
                "required": ["note"]
            }
        },
        {
            "name": "midi_note_off",
            "description": "Release a piano note started with midi_note_on.",
            "inputSchema": {
                "type": "object",
                "properties": {"note": {"type": ["string", "integer"]}},
                "required": ["note"]
            }
        },
        {
            "name": "midi_sustain",
            "description": "Press or release the sustain pedal (MIDI CC64 equivalent).",
            "inputSchema": {
                "type": "object",
                "properties": {"on": {"type": "boolean"}},
                "required": ["on"]
            }
        },
        {
            "name": "midi_chord",
            "description": "Play several notes together for duration_ms, then release them.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "notes": {"type": "array", "items": {"type": ["string", "integer"]}},
                    "velocity": {"type": "integer", "minimum": 1, "maximum": 127, "default": 100},
                    "duration_ms": {"type": "integer", "default": 800}
                },
                "required": ["notes"]
            }
        },
        {
            "name": "midi_play",
            "description": "Schedule a sequence of notes. Each item: {note, time_ms, duration_ms, velocity?}; time_ms is offset from now. Replaces any previous scheduled sequence.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "notes": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "note": {"type": ["string", "integer"]},
                                "time_ms": {"type": "integer", "default": 0},
                                "duration_ms": {"type": "integer", "default": 400},
                                "velocity": {"type": "integer", "minimum": 1, "maximum": 127, "default": 100}
                            },
                            "required": ["note"]
                        }
                    }
                },
                "required": ["notes"]
            }
        },
        {
            "name": "midi_stop",
            "description": "Cancel scheduled notes and silence all notes (including sustained notes).",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "keyboard_key",
            "description": "Press or release a computer-keyboard key through the active keymap (e.g. \"a\", \"w\", \"f3\", \"space\", \"num1\").",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "key": {"type": "string"},
                    "down": {"type": "boolean", "default": true}
                },
                "required": ["key"]
            }
        },
        {
            "name": "keyboard_press",
            "description": "Tap a computer-keyboard key through the active keymap for duration_ms (default 120 ms).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "key": {"type": "string"},
                    "duration_ms": {"type": "integer", "default": 120}
                },
                "required": ["key"]
            }
        },
        {
            "name": "song_open",
            "description": "Open a song (.fpm / .mid / .midi) through the normal Open flow and play it. Relative names resolve in the kwpiano song folder.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "autoplay": {"type": "boolean", "default": true}
                },
                "required": ["path"]
            }
        },
        {
            "name": "song_play",
            "description": "Start/resume song playback. Without path, resumes paused playback or replays the last opened song; with path, opens and plays it.",
            "inputSchema": {
                "type": "object",
                "properties": {"path": {"type": "string"}}
            }
        },
        {
            "name": "song_pause",
            "description": "Pause the current song playback.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "song_stop",
            "description": "Stop song playback.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "song_seek",
            "description": "Seek song playback to position_ms.",
            "inputSchema": {
                "type": "object",
                "properties": {"position_ms": {"type": "number", "minimum": 0}},
                "required": ["position_ms"]
            }
        },
        {
            "name": "song_loop",
            "description": "Enable or disable loop playback.",
            "inputSchema": {
                "type": "object",
                "properties": {"on": {"type": "boolean"}},
                "required": ["on"]
            }
        },
        {
            "name": "song_speed",
            "description": "Set playback speed multiplier (0.25–4.0).",
            "inputSchema": {
                "type": "object",
                "properties": {"rate": {"type": "number", "minimum": 0.25, "maximum": 4.0}},
                "required": ["rate"]
            }
        },
        {
            "name": "song_status",
            "description": "Current transport state: playing/paused/recording, title, position_ms, duration_ms, path, loop, speed.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "song_close",
            "description": "Stop and close the current song.",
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

fn resolve_song_path(raw: &str) -> std::path::PathBuf {
    let p = std::path::PathBuf::from(raw);
    if p.is_absolute() {
        return p;
    }
    if p.exists() {
        return p;
    }
    let song = crate::paths::song_dir().join(&p);
    if song.exists() {
        return song;
    }
    let data = crate::paths::data_dir().join(&p);
    if data.exists() {
        return data;
    }
    song
}

fn song_status_json() -> Value {
    let progress = crate::song::song_progress();
    let last = crate::song::last_song();
    json!({
        "playing": crate::song::is_playing(),
        "paused": crate::song::is_paused(),
        "recording": crate::song::is_recording(),
        "title": progress.as_ref().map(|p| p.title.clone()),
        "position_ms": progress.as_ref().map(|p| p.position_ms),
        "duration_ms": progress.as_ref().map(|p| p.duration_ms),
        "is_fpm": progress.as_ref().map(|p| p.is_fpm),
        "path": last.as_ref().map(|(p, _, _)| p.display().to_string()),
        "loop": crate::song::loop_enabled(),
        "speed": crate::song::playback_speed(),
    })
}

fn schedule_events(mut events: Vec<(u64, u8, u32, Action)>, gen_id: u64) {
    events.sort_by_key(|(at, order, seq, _)| (*at, *order, *seq));
    std::thread::spawn(move || {
        let start = std::time::Instant::now();
        for (at, _, _, action) in events {
            if PLAY_GEN.load(Ordering::Relaxed) != gen_id {
                return;
            }
            let due = std::time::Duration::from_millis(at);
            if let Some(rem) = due.checked_sub(start.elapsed()) {
                std::thread::sleep(rem);
            }
            if PLAY_GEN.load(Ordering::Relaxed) != gen_id {
                return;
            }
            super::viewport::push_action(action);
        }
    });
}

pub(super) fn call_tool(name: &str, args: &Value) -> Value {
    match name {
        "ui_metrics" => super::metrics::api_metrics_json(),
        "config_get" => super::api::config_json(),
        "config_set" => {
            let key = args.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let value = args.get("value").cloned().unwrap_or(Value::Null);
            if key.is_empty() {
                return json!({"error": "missing key"});
            }
            let ok = super::api::set_json_field(key, value);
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
            super::viewport::push_ui_request(w, true)
        }
        "ui_close" => {
            let w = args.get("window").and_then(|v| v.as_str()).unwrap_or("");
            super::viewport::push_ui_request(w, false)
        }
        "viewport_info" => super::viewport::viewport_info(),
        "viewport_cmd" => {
            let window = args
                .get("window")
                .and_then(|v| v.as_str())
                .unwrap_or("main");
            let cmd = args.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
            super::viewport::viewport_cmd(window, cmd)
        }
        "app_restart" => match super::server::restart_self() {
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
        "midi_note_on" => {
            let Some(note) = note_arg(args) else {
                return json!({"error": "invalid or missing note (use MIDI number 0-127 or name like C4)"});
            };
            let velocity = velocity_arg(args);
            super::viewport::push_action(Action::NoteOn {
                note,
                vel: velocity,
            });
            json!({"ok": true, "note": note, "velocity": velocity})
        }
        "midi_note_off" => {
            let Some(note) = note_arg(args) else {
                return json!({"error": "invalid or missing note"});
            };
            super::viewport::push_action(Action::NoteOff { note });
            json!({"ok": true, "note": note})
        }
        "midi_sustain" => {
            let on = args.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
            super::viewport::push_action(Action::Sustain(on));
            json!({"ok": true, "on": on})
        }
        "midi_chord" => {
            let Some(notes) = args.get("notes").and_then(parse_note_list) else {
                return json!({"error": "notes must be an array of note numbers/names"});
            };
            if notes.is_empty() {
                return json!({"error": "notes is empty"});
            }
            let velocity = velocity_arg(args);
            let duration_ms = duration_arg(args, 800);
            let gen_id = next_generation();
            super::viewport::push_action(Action::AllNotesOff);
            let mut events: Vec<(u64, u8, u32, Action)> = Vec::new();
            for (i, &note) in notes.iter().enumerate() {
                events.push((
                    0,
                    0,
                    i as u32,
                    Action::NoteOn {
                        note,
                        vel: velocity,
                    },
                ));
                events.push((duration_ms, 1, i as u32, Action::NoteOff { note }));
            }
            schedule_events(events, gen_id);
            json!({"ok": true, "notes": notes, "duration_ms": duration_ms})
        }
        "midi_play" => {
            let Some(arr) = args.get("notes").and_then(|v| v.as_array()) else {
                return json!({"error": "notes must be an array of {note, time_ms, duration_ms, velocity?}"});
            };
            if arr.is_empty() {
                return json!({"error": "notes is empty"});
            }
            let mut events: Vec<(u64, u8, u32, Action)> = Vec::new();
            let mut seq = 0u32;
            for item in arr {
                let Some(note) = item.get("note").and_then(parse_note_value) else {
                    return json!({"error": "each item needs a valid note"});
                };
                let time_ms = item
                    .get("time_ms")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0)
                    .min(3_600_000);
                let duration_ms = item
                    .get("duration_ms")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(400)
                    .clamp(10, 60_000);
                let vel = item
                    .get("velocity")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(100)
                    .clamp(1, 127) as u8;
                events.push((time_ms, 0, seq, Action::NoteOn { note, vel }));
                seq += 1;
                events.push((time_ms + duration_ms, 1, seq, Action::NoteOff { note }));
                seq += 1;
            }
            let gen_id = next_generation();
            super::viewport::push_action(Action::AllNotesOff);
            schedule_events(events, gen_id);
            json!({"ok": true, "events": arr.len()})
        }
        "midi_stop" => {
            next_generation();
            super::viewport::push_action(Action::AllSoundOff);
            json!({"ok": true})
        }
        "keyboard_key" => {
            let Some(key) = args.get("key").and_then(|v| v.as_str()) else {
                return json!({"error": "missing key"});
            };
            let Some(vk) = crate::keymap::vk_from_name(key) else {
                return json!({"error": format!("unknown key: {key}")});
            };
            let down = args.get("down").and_then(|v| v.as_bool()).unwrap_or(true);
            super::viewport::push_action(if down {
                Action::KeyDown(vk)
            } else {
                Action::KeyUp(vk)
            });
            json!({"ok": true, "key": key, "vk": vk, "down": down})
        }
        "keyboard_press" => {
            let Some(key) = args.get("key").and_then(|v| v.as_str()) else {
                return json!({"error": "missing key"});
            };
            let Some(vk) = crate::keymap::vk_from_name(key) else {
                return json!({"error": format!("unknown key: {key}")});
            };
            let duration_ms = duration_arg(args, 120);
            super::viewport::push_action(Action::KeyDown(vk));
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(duration_ms));
                super::viewport::push_action(Action::KeyUp(vk));
            });
            json!({"ok": true, "key": key, "vk": vk, "duration_ms": duration_ms})
        }
        "song_open" => {
            let Some(raw) = args.get("path").and_then(|v| v.as_str()) else {
                return json!({"error": "missing path"});
            };
            let path = resolve_song_path(raw);
            if !path.is_file() {
                return json!({"error": format!("song not found: {}", path.display())});
            }
            let autoplay = args
                .get("autoplay")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let p = path.to_string_lossy().to_string();
            super::viewport::push_action(Action::SongOpen {
                path: p.clone(),
                autoplay,
            });
            json!({"ok": true, "path": p, "autoplay": autoplay})
        }
        "song_play" => {
            if let Some(raw) = args.get("path").and_then(|v| v.as_str()) {
                let path = resolve_song_path(raw);
                if !path.is_file() {
                    return json!({"error": format!("song not found: {}", path.display())});
                }
                let p = path.to_string_lossy().to_string();
                super::viewport::push_action(Action::SongOpen {
                    path: p.clone(),
                    autoplay: true,
                });
                return json!({"ok": true, "path": p, "autoplay": true});
            }
            if !crate::song::is_playing()
                && !crate::song::is_paused()
                && crate::song::last_song().is_none()
            {
                return json!({"error": "no song loaded; pass path to open and play"});
            }
            super::viewport::push_action(Action::SongPlay);
            json!({"ok": true})
        }
        "song_pause" => {
            super::viewport::push_action(Action::SongPause);
            json!({"ok": true})
        }
        "song_stop" => {
            super::viewport::push_action(Action::SongStop);
            json!({"ok": true})
        }
        "song_seek" => {
            let Some(ms) = args.get("position_ms").and_then(|v| v.as_f64()) else {
                return json!({"error": "missing position_ms"});
            };
            let position_ms = ms.max(0.0).round() as u64;
            super::viewport::push_action(Action::SongSeek { position_ms });
            json!({"ok": true, "position_ms": position_ms})
        }
        "song_loop" => {
            let Some(on) = args.get("on").and_then(|v| v.as_bool()) else {
                return json!({"error": "missing on"});
            };
            crate::song::set_loop_enabled(on);
            crate::config::update(|c| c.loop_playback = Some(on));
            crate::log::log(format!("song: loop playback {on} (MCP)"));
            json!({"ok": true, "loop": on})
        }
        "song_speed" => {
            let Some(rate) = args.get("rate").and_then(|v| v.as_f64()) else {
                return json!({"error": "missing rate"});
            };
            let rate = (rate as f32).clamp(0.25, 4.0);
            crate::song::set_playback_speed(rate);
            crate::config::update(|c| c.playback_speed = Some(rate));
            crate::log::log(format!("song: playback rate {rate:.2}x (MCP)"));
            json!({"ok": true, "speed": rate})
        }
        "song_status" => song_status_json(),
        "song_close" => {
            super::viewport::push_action(Action::SongClose);
            json!({"ok": true})
        }
        "metrics_push" => {
            let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let value = args.get("value").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            if name.is_empty() {
                return json!({"error": "missing name"});
            }
            if super::metrics::push_scalar(name, value) {
                return json!({"ok": true});
            }
            json!({"error": "metrics not initialised"})
        }
        other => json!({"error": format!("unknown tool: {other}")}),
    }
}

pub(super) fn handle_request(req: &Value) -> Option<Value> {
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
        super::log::mcp_log(format!("→ {method} {detail}"));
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
    super::log::mcp_log(format!(
        "← {method} ok ({} bytes)",
        result.to_string().len()
    ));
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}
