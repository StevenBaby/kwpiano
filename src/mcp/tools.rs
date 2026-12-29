//! MCP tool registry, JSON-RPC tools/call dispatch and protocol handling.

use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};

use crate::probe::Action;

static PLAY_GEN: AtomicU64 = AtomicU64::new(0);
static KEY_PLAY_GEN: AtomicU64 = AtomicU64::new(0);
static KEY_PLAY_HELD: std::sync::Mutex<Vec<u16>> = std::sync::Mutex::new(Vec::new());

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
    let mut defs = json!([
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
            "name": "plugin_log_get",
            "description": "Read the captured third-party plug-in (VST) stdout/stderr buffer (Terminal → Plugin tab). clear=true empties it first.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "lines": {"type": "integer", "default": 200},
                    "clear": {"type": "boolean", "default": false}
                },
                "additionalProperties": false
            }
        },
        {
            "name": "ui_open",
            "description": "Open (or raise) one of the app's secondary windows: settings | log | vst | prelude | nocturne | song-meta | midi-info.",
            "inputSchema": {
                "type": "object",
                "properties": {"window": {"type": "string"}},
                "required": ["window"]
            }
        },
        {
            "name": "ui_close",
            "description": "Close one of the app's secondary windows: settings | log | vst | prelude | nocturne | song-meta | midi-info.",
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
            "name": "file_drop",
            "description": "Simulate dropping files onto the main window using the drag/drop open flow: .fpm/.mid/.midi songs open like File → Open, .map loads a keymap. For multiple files the first supported file is opened; others are ignored/logged. Relative paths resolve in the song/keymap/data folders.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "paths": {"type": "array", "items": {"type": "string"}},
                    "path": {"type": "string"}
                },
                "additionalProperties": false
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
    ]);
    let tail = json!([
        {
            "name": "theme_set",
            "description": "Set kwpiano UI theme to dark or light.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "theme": {"type": "string", "enum": ["dark", "light"]}
                },
                "required": ["theme"]
            }
        },
        {
            "name": "theme_toggle",
            "description": "Toggle kwpiano UI theme between dark and light.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "theme_status",
            "description": "Show the current kwpiano UI theme (dark or light).",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "screenshot",
            "description": "Capture an in-app window (egui viewport) to a PNG file and return its path/size. Works in the background without focusing or activating the window (hidden/occluded windows are rendered on demand). `window`: main (default), settings, log, export, vst, song, midi-info, prelude, nocturne. Optional `path` (absolute, or relative to the screenshots folder).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "window": {"type": "string", "default": "main"},
                    "path": {"type": "string"}
                }
            }
        },
        {
            "name": "fullscreen",
            "description": "Control fullscreen for an app window (default main). Pass `on: true` to enter fullscreen, `on: false` to exit, or omit `on` to toggle.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "window": {"type": "string", "default": "main"},
                    "on": {"type": "boolean"}
                }
            }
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
    ]);
    let extra3 = json!([
        {
            "name": "keyboard_get",
            "description": "Complete live keyboard state: keygroups (current/count/list/clipboard), layout (layout kind/panel visibility/keymap/keymap list/piano view/label styles), and keyboard properties (qwerty/background/hotkeys/hand channels/sustain/decay/key signature/octaves/velocities).",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "keyboard_groups_list",
            "description": "List keyboard setting groups (1-based indices), current active group, count, max, and clipboard presence.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "keyboard_group_select",
            "description": "Switch the active keyboard setting group (1-based index).",
            "inputSchema": {
                "type": "object",
                "properties": {"group": {"type": "integer", "minimum": 1, "maximum": 16}},
                "required": ["group"]
            }
        },
        {
            "name": "keyboard_group_update",
            "description": "Update a keyboard setting group (default: current). Fields: octaves [left,right], velocities [left,right], key_signature (e.g. C, F#, Bb), or key_sig (0-14).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "group": {"type": "integer", "minimum": 1, "maximum": 16},
                    "octaves": {"type": "array", "items": {"type": "integer"}, "minItems": 2, "maxItems": 2},
                    "velocities": {"type": "array", "items": {"type": "integer", "minimum": 0, "maximum": 127}, "minItems": 2, "maxItems": 2},
                    "key_signature": {"type": "string"},
                    "key_sig": {"type": "integer", "minimum": 0, "maximum": 14}
                }
            }
        },
        {
            "name": "keyboard_group_op",
            "description": "Keygroup operation on the current group: add, insert, delete, clear, reset (restore defaults), copy, paste.",
            "inputSchema": {
                "type": "object",
                "properties": {"op": {"type": "string", "enum": ["add", "insert", "delete", "clear", "reset", "copy", "paste"]}},
                "required": ["op"]
            }
        },
        {
            "name": "keyboard_layout_set",
            "description": "Change keyboard layout settings live: layout (full104/compact61/none), show_panel (bool), keymap (name), reload_keymaps (bool), show_piano (bool), piano_view (flat/3d/none), key_label_style, active_note_style, chord_display_style.",
            "inputSchema": {"type": "object", "additionalProperties": true}
        },
        {
            "name": "keyboard_props_set",
            "description": "Change keyboard properties live: qwerty, background_play, block_system_hotkeys, sustain_latch, sustain_blink, hand_channels [left,right] (0/1), octave_left/octave_right, velocity_left/velocity_right, active_note_decay, active_chord_decay, key_signature, key_label_style, active_note_style, chord_display_style.",
            "inputSchema": {"type": "object", "additionalProperties": true}
        }
    ]);
    if let (Some(list), Some(more)) = (defs.as_array_mut(), extra3.as_array()) {
        list.extend(more.iter().cloned());
    }
    let extra4 = json!([
        {
            "name": "song_record_start",
            "description": "Start capturing played notes/MIDI into a recording (stops playback first if needed).",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "song_record_stop",
            "description": "Stop recording and save it as a .fpm file. Optional path (relative to the song folder); without path saves to kwpiano-<timestamp>.fpm in the song folder.",
            "inputSchema": {
                "type": "object",
                "properties": {"path": {"type": "string"}, "title": {"type": "string"}}
            }
        },
        {
            "name": "song_record_status",
            "description": "Recording state: active, elapsed_ms, event count.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "song_meta_get",
            "description": "Get the loaded .fpm file path and editable metadata (title, author, instrument, comment).",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "song_meta_set",
            "description": "Update the loaded .fpm metadata in memory (title, author, instrument, comment).",
            "inputSchema": {"type": "object", "properties": {"title": {"type": "string"}, "author": {"type": "string"}, "instrument": {"type": "string"}, "comment": {"type": "string"}}}
        },
        {
            "name": "song_meta_save",
            "description": "Save the current song metadata back to its file (.fpm header or .mid/.midi meta events + tempo map).",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "song_meta_save_as",
            "description": "Save the current song metadata to a new path (.fpm or .mid/.midi) and keep using it.",
            "inputSchema": {
                "type": "object",
                "properties": {"path": {"type": "string"}},
                "required": ["path"]
            }
        },
        {
            "name": "midi_info_get",
            "description": "Get the loaded MIDI file's info: title, tempo_bpm, time_signature (\"4/4\"), key_signature (e.g. \"G major\"), key_fifths, key_minor, tracks, ppqn, dirty.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "midi_info_set",
            "description": "Update the loaded MIDI file's info in memory (not saved yet; call song_meta_save to write the .mid file). Fields: title, tempo_bpm (10-999), time_signature (e.g. \"4/4\"), key_signature (e.g. \"G major\", \"E minor\", \"none\"/null to clear). Tempo edits also apply to live playback immediately.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": {"type": "string"},
                    "tempo_bpm": {"type": "number"},
                    "time_signature": {"type": "string"},
                    "key_signature": {"type": ["string", "null"]}
                },
                "additionalProperties": false
            }
        }
    ]);
    let extra5 = json!([
        {
            "name": "export_get",
            "description": "Export dialog state: format/output/options/running/progress/status/error/done.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "export_open",
            "description": "Open the export dialog for the currently loaded song.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "export_close",
            "description": "Close the export dialog (only when no export is running).",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "export_cancel",
            "description": "Cancel the running export.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "export_set",
            "description": "Set export options: format (mp3/wav/mp4/midi), output, sample_rate, wav_bits, mp3_kbps, mp4_res_idx/width+height, fps or mp4_fps_num/den, mp4_video_mbps, mp4_audio_kbps, mp4_export_audio, playback_speed, overwrite_existing, encoder (builtin/ffmpeg), gpu (auto/off/nvenc/qsv/amf), render_gpu (main/dx12/adapter name), midi_ppqn.",
            "inputSchema": {"type": "object", "additionalProperties": true}
        },
        {
            "name": "export_start",
            "description": "Start export (applies optional options first). Fails cleanly if output exists and overwrite_existing is false.",
            "inputSchema": {"type": "object", "additionalProperties": true}
        }
    ]);
    let extra6 = json!([
        {
            "name": "runtime_get",
            "description": "Full runtime snapshot: audio hosts/devices/status, export dialog, VST manager, engine params/user models, channel colours, settings/log tabs, current keymap bindings, config.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "audio_get",
            "description": "Audio subsystem snapshot: current API/device/sample rate/buffer/running/error and all hosts/devices.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "audio_control",
            "description": "Audio action: asio_panel (open ASIO control panel) or restart (rebuild output stream).",
            "inputSchema": {
                "type": "object",
                "properties": {"action": {"type": "string", "enum": ["asio_panel", "restart"]}},
                "required": ["action"]
            }
        },
        {
            "name": "vst_get",
            "description": "VST manager snapshot: loaded plugin/instance/editor state, scanned plugin list, favourites, recent, scan folders, loading/scanning/error.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "vst_scan",
            "description": "Rescan VST plugins asynchronously.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "vst_load",
            "description": "Load a VST instrument by path, scanned name, or favourite id/name. fresh=true skips restoring saved UI/parameter state.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "name": {"type": "string"},
                    "favorite": {"type": "string"},
                    "fresh": {"type": "boolean"}
                }
            }
        },
        {
            "name": "vst_editor",
            "description": "Control the loaded VST editor: action open/close/toggle (or on: true/false).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["open", "close", "toggle"]},
                    "on": {"type": "boolean"}
                }
            }
        },
        {
            "name": "vst_reset",
            "description": "Reset the loaded VST instrument: clear saved state and reload factory defaults.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "vst_save_state",
            "description": "Save the loaded VST instrument's current state to its saved slot.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "vst_favorite",
            "description": "Manage VST favourite state slots: op add/remove/rename/copy/move/clear; args path?, id?, name?, target?, after?.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "op": {"type": "string", "enum": ["add", "remove", "rename", "copy", "move", "clear"]},
                    "path": {"type": "string"},
                    "id": {"type": "string"},
                    "name": {"type": "string"},
                    "target": {"type": "string"},
                    "after": {"type": "boolean"}
                },
                "required": ["op"]
            }
        },
        {
            "name": "vst_recent",
            "description": "Manage VST recent list: op remove/clear; args path? or index?.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "op": {"type": "string", "enum": ["remove", "clear"]},
                    "path": {"type": "string"},
                    "index": {"type": "integer", "minimum": 0}
                },
                "required": ["op"]
            }
        },
        {
            "name": "vst_scan_paths",
            "description": "Add or remove a VST scan folder.",
            "inputSchema": {
                "type": "object",
                "properties": {"add": {"type": "string"}, "remove": {"type": "string"}}
            }
        },
        {
            "name": "vst_set",
            "description": "Set VST manager tab (instruments/effects/settings) and/or grouping (flat/folder/vendor/type/recent/favorites).",
            "inputSchema": {
                "type": "object",
                "properties": {"tab": {"type": "string"}, "group": {"type": "string"}}
            }
        }
    ]);
    let extra7 = json!([
        {
            "name": "engine_get",
            "description": "Engine snapshot: built-in engine/preset, Prelude params + current patch, user models/dirty, Nocturne preset/user models/dirty and full Nocturne model JSON.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "engine_set",
            "description": "Patch engine parameters: prelude_params {tune_cents,width,sustain_voices}, prelude_patch {any PreludePatch fields}, prelude_reset_patch: true, nocturne_model {deep-merged into current PianoModel}.",
            "inputSchema": {"type": "object", "additionalProperties": true}
        },
        {
            "name": "engine_user",
            "description": "Manage user engine models: kind=prelude|nocturne, op=select|save|save_as|remove|import; name for select/save_as/remove, path for import.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "kind": {"type": "string", "enum": ["prelude", "nocturne"]},
                    "op": {"type": "string", "enum": ["select", "save", "save_as", "remove", "import"]},
                    "name": {"type": "string"},
                    "path": {"type": "string"}
                },
                "required": ["kind", "op"]
            }
        },
        {
            "name": "keymap_get",
            "description": "Current keymap snapshot: name/user/base_vel, note bindings (vk/offset/hand), function bindings, edit_mode.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "keymap_bind",
            "description": "Bind a physical computer key to a note. key: key name or VK; note: note name like c4/c#4 or MIDI number; or offset; hand: 0/1.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "key": {"type": ["string", "integer"]},
                    "note": {"type": ["string", "integer"]},
                    "offset": {"type": "integer"},
                    "hand": {"type": "integer", "minimum": 0, "maximum": 1}
                },
                "required": ["key"]
            }
        },
        {
            "name": "keymap_unbind",
            "description": "Remove a key binding (note or function) from the current keymap.",
            "inputSchema": {
                "type": "object",
                "properties": {"key": {"type": ["string", "integer"]}},
                "required": ["key"]
            }
        },
        {
            "name": "keymap_func",
            "description": "Bind a physical key to a keymap function: kind key_up/key_down/oct_up/oct_down/vel_up/vel_down/sustain/sustain_switch/group_up/group_down/group_set/play/pause/record/stop/play_pause/record_stop, hand, step.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "key": {"type": ["string", "integer"]},
                    "kind": {"type": "string"},
                    "hand": {"type": "integer", "minimum": 0, "maximum": 1},
                    "step": {"type": "integer"}
                },
                "required": ["key", "kind"]
            }
        },
        {
            "name": "keymap_base_vel",
            "description": "Set keymap default per-hand velocities [left, right] (0-127).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "left": {"type": "integer", "minimum": 0, "maximum": 127},
                    "right": {"type": "integer", "minimum": 0, "maximum": 127}
                },
                "required": ["left", "right"]
            }
        },
        {
            "name": "keymap_save_as",
            "description": "Save the current keymap as a user map (name) and make it active.",
            "inputSchema": {
                "type": "object",
                "properties": {"name": {"type": "string"}},
                "required": ["name"]
            }
        },
        {
            "name": "keymap_delete",
            "description": "Delete a user keymap by name.",
            "inputSchema": {
                "type": "object",
                "properties": {"name": {"type": "string"}},
                "required": ["name"]
            }
        },
        {
            "name": "keymap_edit_mode",
            "description": "Enable or disable keyboard layout edit mode.",
            "inputSchema": {
                "type": "object",
                "properties": {"on": {"type": "boolean"}},
                "required": ["on"]
            }
        },
        {
            "name": "keymap_reset",
            "description": "Restore the default keyboard mapping (kwpiano) and key signature C. Unavailable when a user custom keymap is active.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        }
    ]);
    let extra8 = json!([
        {
            "name": "channels_get",
            "description": "Channel colours for slots -2/-1/0/1 (rgb + hex).",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "channels_set",
            "description": "Set channel colours: colors object keyed by -2/-1/0/1 or array of 4 RGB arrays / #rrggbb strings.",
            "inputSchema": {
                "type": "object",
                "properties": {"colors": {}},
                "required": ["colors"]
            }
        },
        {
            "name": "settings_tab",
            "description": "Switch the Settings window active tab: audio/midi/sound/engine/file/channels/interface/advanced/about.",
            "inputSchema": {
                "type": "object",
                "properties": {"tab": {"type": "string"}},
                "required": ["tab"]
            }
        },
        {
            "name": "terminal",
            "description": "Terminal controls: tab=output|midi_in|midi_out|mcp|plugin, clear=output|midi_in|midi_out|plugin|all.",
            "inputSchema": {
                "type": "object",
                "properties": {"tab": {"type": "string"}, "clear": {"type": "string"}}
            }
        },
        {
            "name": "midi_cc",
            "description": "Send a MIDI Control Change (0-127) through the synth/GS/VST/MIDI-out path.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "cc": {"type": "integer", "minimum": 0, "maximum": 127},
                    "value": {"type": "integer", "minimum": 0, "maximum": 127}
                },
                "required": ["cc", "value"]
            }
        },
        {
            "name": "midi_pitch_bend",
            "description": "Send pitch bend: raw 14-bit value (0-16383, 8192 center) or semitones (-2..2).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "value": {"type": "integer", "minimum": 0, "maximum": 16383},
                    "semitones": {"type": "number", "minimum": -2, "maximum": 2}
                }
            }
        },
        {
            "name": "midi_log_get",
            "description": "Read MIDI IN / MIDI OUT log buffers (dir=in|out|both, lines default 200).",
            "inputSchema": {
                "type": "object",
                "properties": {"dir": {"type": "string"}, "lines": {"type": "integer"}}
            }
        },
        {
            "name": "midi_log_clear",
            "description": "Clear MIDI IN / MIDI OUT log buffers (dir=in|out|both).",
            "inputSchema": {
                "type": "object",
                "properties": {"dir": {"type": "string"}}
            }
        },
        {
            "name": "keyboard_play",
            "description": "Play a sequence through the computer-keyboard keymap (keys light up on the on-screen layout). events: [{key|vk, time_ms, duration_ms}]; loop=true repeats until keyboard_play_stop.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "events": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "key": {"type": ["string", "integer"]},
                                "vk": {"type": "integer"},
                                "time_ms": {"type": "integer", "default": 0},
                                "duration_ms": {"type": "integer", "default": 120}
                            }
                        }
                    },
                    "loop": {"type": "boolean", "default": false},
                    "gap_ms": {"type": "integer", "default": 80}
                },
                "required": ["events"]
            }
        },
        {
            "name": "keyboard_play_stop",
            "description": "Stop keyboard_play playback and release all held simulated keys.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        }
    ]);
    let extra9 = json!([
        {
            "name": "window_set",
            "description": "Set app window geometry: window (default main), x+y, width+height, maximized.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "window": {"type": "string", "default": "main"},
                    "x": {"type": "number"},
                    "y": {"type": "number"},
                    "width": {"type": "number"},
                    "height": {"type": "number"},
                    "maximized": {"type": "boolean"}
                }
            }
        },
        {
            "name": "app_info",
            "description": "App/build info: version, window title, pid, config/data/song dirs, MCP port/endpoint.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        }
    ]);
    if let (Some(list), Some(more)) = (defs.as_array_mut(), tail.as_array()) {
        list.extend(more.iter().cloned());
    }
    for extra in [&extra4, &extra5, &extra6, &extra7, &extra8, &extra9] {
        if let Some(more) = extra.as_array() {
            if let Some(list) = defs.as_array_mut() {
                list.extend(more.iter().cloned());
            }
        }
    }
    let extra = json!([
        {
            "name": "settings_get",
            "description": "Full settings snapshot: persisted config, effective language, MIDI ports/current selection, GPU adapters (async), sound/MIDI/UI option lists, and supported settings_set keys.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "settings_set",
            "description": "Apply one or more settings live (applies to the UI/main thread and is persisted). Flat object or {\"patch\": {...}}. Keys: language, theme, dark, volume, reverb, sound_source, builtin_engine, preset, nocturne_preset, vst_path, vst_favorite, midi_input, midi_output, midi_input_channel, midi_output_channel, log_midi_in, log_midi_out, context_menu_terminal, auto_play_on_open, show_save_button, show_save_as_button, qwerty, block_system_hotkeys, background_play, show_splash, close_to_tray, show_tray_icon, allow_multiple_instances, sustain_blink, active_note_decay, active_chord_decay, show_log, graphics_quality, ui_scale, render_gpu, keyboard_layout, show_layout, keymap, piano_view, show_piano, show_stage, show_staff, stage_aspect_lock, layout_aspect_lock, piano_aspect_lock, staff_aspect_lock, key_label_style, active_note_style, chord_display_style, key_signature, octave_left, octave_right, velocity_left, velocity_right, sustain_latch, engine_a4, engine_temperament, loop_playback, playback_speed, last_song_dir, audio_api, wasapi_mode, audio_device. See settings_get.options for allowed values.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": true
            }
        },
        {
            "name": "language_set",
            "description": "Set UI language preference (system / zh / en) and apply it immediately.",
            "inputSchema": {
                "type": "object",
                "properties": {"language": {"type": "string", "enum": ["system", "zh", "en"]}},
                "required": ["language"]
            }
        },
        {
            "name": "language_status",
            "description": "Show current UI language preference and effective language.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        }
    ]);
    let extra2 = json!([
        {
            "name": "midi_list",
            "description": "List available MIDI input/output devices plus the current input/output selection and channel filters.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "midi_select",
            "description": "Select MIDI input and/or output device by name, id, index, or \"none\". Use midi_list to discover ports.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": {"type": ["string", "null"]},
                    "output": {"type": ["string", "null"]}
                }
            }
        },
        {
            "name": "midi_channel",
            "description": "Set MIDI channel filters. input: 0 = all, 1-16; output: 1-16 (display numbering).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": {"type": "integer", "minimum": 0, "maximum": 16},
                    "output": {"type": "integer", "minimum": 1, "maximum": 16}
                }
            }
        },
        {
            "name": "midi_refresh",
            "description": "Rescan MIDI devices asynchronously (does not block the UI).",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "sound_list",
            "description": "List sound sources, built-in engines, Prelude/Nocturne presets, and current/configured VST plus VST favourites/recent entries.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "sound_set",
            "description": "Choose the sound/timbre live: source (synth/gs/vst), builtin engine (prelude/nocturne), Prelude preset, Nocturne preset, VST path or VST favourite id/name, and optional volume/reverb.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "source": {"type": "string", "enum": ["synth", "gs", "vst"]},
                    "engine": {"type": "string", "enum": ["prelude", "nocturne"]},
                    "preset": {"type": "string"},
                    "nocturne_preset": {"type": "string"},
                    "vst_path": {"type": "string"},
                    "vst_favorite": {"type": "string"},
                    "volume": {"type": "number", "minimum": 0, "maximum": 1},
                    "reverb": {"type": "number", "minimum": 0, "maximum": 2}
                }
            }
        }
    ]);
    if let (Some(list), Some(more)) = (defs.as_array_mut(), extra.as_array()) {
        list.extend(more.iter().cloned());
    }
    if let (Some(list), Some(more)) = (defs.as_array_mut(), extra2.as_array()) {
        list.extend(more.iter().cloned());
    }
    if let Some(list) = defs.as_array_mut() {
        list.push(json!({
            "name": "cards_get",
            "description": "Get main-window card overrides (base UI units, multiplied by UI scale), docking/aspect-lock flags and current effective card sizes in points: stage, layout, piano. Undocked cards are separate OS windows.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        }));
    }
    if let Some(list) = defs.as_array_mut() {
        list.push(json!({
            "name": "cards_set",
            "description": "Move, resize, add/close, dock/undock or toggle aspect lock per main card (stage, layout, piano, staff). Fields: {card}_{w,h,x,y} (base UI units; x/y relative to main canvas; null resets that value), {card}_docked (bool), {card}_visible (bool), {card}_aspect_lock (bool), or reset:true to reset sizes/positions. Width null = full width; height null = default/automatic. Queued to the UI thread and persisted.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "stage_w": {"type": ["number", "null"]}, "stage_h": {"type": ["number", "null"]},
                    "stage_x": {"type": ["number", "null"]}, "stage_y": {"type": ["number", "null"]},
                    "stage_docked": {"type": "boolean"}, "stage_aspect_lock": {"type": "boolean"}, "stage_visible": {"type": "boolean"},
                    "layout_w": {"type": ["number", "null"]}, "layout_h": {"type": ["number", "null"]},
                    "layout_x": {"type": ["number", "null"]}, "layout_y": {"type": ["number", "null"]},
                    "layout_docked": {"type": "boolean"}, "layout_aspect_lock": {"type": "boolean"}, "layout_visible": {"type": "boolean"},
                    "piano_w": {"type": ["number", "null"]}, "piano_h": {"type": ["number", "null"]},
                    "piano_x": {"type": ["number", "null"]}, "piano_y": {"type": ["number", "null"]},
                    "piano_docked": {"type": "boolean"}, "piano_aspect_lock": {"type": "boolean"}, "piano_visible": {"type": "boolean"},
                    "staff_w": {"type": ["number", "null"]}, "staff_h": {"type": ["number", "null"]},
                    "staff_x": {"type": ["number", "null"]}, "staff_y": {"type": ["number", "null"]},
                    "staff_docked": {"type": "boolean"}, "staff_aspect_lock": {"type": "boolean"}, "staff_visible": {"type": "boolean"},
                    "reset": {"type": "boolean"}
                }
            }
        }));
    }
    if let Some(list) = defs.as_array_mut() {
        list.push(json!({
            "name": "docs_get",
            "description": "Get the LLM-facing kwpiano MCP guide (Markdown) in English or Chinese. Omit section for the full guide, or pass a section key such as overview/playback/keyboard/midi_synth/settings_ui/export/vst/keymap_channels_logs/examples. lang defaults to zh; pass lang=en for English.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "section": {"type": "string", "description": "Optional section key or title substring"},
                    "lang": {"type": "string", "enum": ["en", "zh"], "default": "zh", "description": "Documentation language (en or zh)"}
                },
                "additionalProperties": false
            }
        }));
    }
    defs
}

const SETTINGS_KEYS: &[&str] = &[
    "language",
    "theme",
    "dark",
    "volume",
    "reverb",
    "sound_source",
    "builtin_engine",
    "preset",
    "nocturne_preset",
    "vst_path",
    "vst_favorite",
    "midi_input",
    "midi_output",
    "midi_input_channel",
    "midi_output_channel",
    "log_midi_in",
    "log_midi_out",
    "context_menu_terminal",
    "auto_play_on_open",
    "show_save_button",
    "show_save_as_button",
    "qwerty",
    "block_system_hotkeys",
    "background_play",
    "show_splash",
    "close_to_tray",
    "show_tray_icon",
    "allow_multiple_instances",
    "sustain_blink",
    "active_note_decay",
    "active_chord_decay",
    "show_log",
    "graphics_quality",
    "ui_scale",
    "render_gpu",
    "keyboard_layout",
    "show_stage",
    "show_layout",
    "show_piano",
    "show_staff",
    "keymap",
    "piano_view",
    "stage_aspect_lock",
    "layout_aspect_lock",
    "piano_aspect_lock",
    "staff_aspect_lock",
    "key_label_style",
    "active_note_style",
    "chord_display_style",
    "key_signature",
    "octave_left",
    "octave_right",
    "velocity_left",
    "velocity_right",
    "hand_channels",
    "sustain_latch",
    "reload_keymaps",
    "engine_a4",
    "engine_temperament",
    "loop_playback",
    "playback_speed",
    "last_song_dir",
    "audio_api",
    "wasapi_mode",
    "audio_device",
    "mcp_host",
    "mcp_port",
];

fn queue_runtime_patch(patch: serde_json::Map<String, Value>) -> Value {
    let keys: Vec<String> = patch.keys().cloned().collect();
    let patch_val = Value::Object(patch);
    super::viewport::push_action(Action::RuntimeApply {
        patch: patch_val.to_string(),
    });
    json!({"ok": true, "queued": true, "keys": keys})
}

fn resolve_song_output_path(raw: &str, ext: &str) -> std::path::PathBuf {
    let mut p = std::path::PathBuf::from(raw);
    if !p.is_absolute() {
        p = crate::paths::song_dir().join(p);
    }
    if p.extension().is_none() {
        p.set_extension(ext);
    }
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    p
}

fn queue_settings_patch(patch: serde_json::Map<String, Value>) -> Value {
    let keys: Vec<String> = patch.keys().cloned().collect();
    let patch_val = Value::Object(patch);
    super::viewport::push_action(Action::SettingsApply {
        patch: patch_val.to_string(),
    });
    json!({"ok": true, "queued": true, "keys": keys})
}

fn midi_ports_json() -> Value {
    let cfg = crate::config::load();
    let inputs = match crate::midi::list_input_ports() {
        Ok(list) => Value::Array(
            list.iter()
                .enumerate()
                .map(|(i, p)| json!({"index": i, "name": p.name, "id": p.id}))
                .collect(),
        ),
        Err(e) => json!({"error": e}),
    };
    let outputs = match crate::midi::list_output_ports() {
        Ok(list) => Value::Array(
            list.iter()
                .enumerate()
                .map(|(i, p)| json!({"index": i, "name": p.name, "id": p.id}))
                .collect(),
        ),
        Err(e) => json!({"error": e}),
    };
    json!({
        "inputs": inputs,
        "outputs": outputs,
        "input_configured": cfg.midi_input,
        "output_configured": cfg.midi_output,
        "input_channel": cfg.midi_input_channel.unwrap_or(0),
        "output_channel": cfg.midi_output_channel.unwrap_or(0) + 1,
    })
}

fn sound_options_json() -> Value {
    let prelude: Vec<Value> = crate::synth::Preset::ALL
        .iter()
        .map(|p| json!({"key": p.key(), "label": p.label()}))
        .collect();
    let nocturne: Vec<Value> = crate::synth::NocturnePreset::ALL
        .iter()
        .map(|p| json!({"key": p.key()}))
        .collect();
    let temperaments: Vec<Value> = crate::synth::Temperament::ALL
        .iter()
        .map(|t| json!({"key": t.key()}))
        .collect();
    json!({
        "sources": ["synth", "gs", "vst"],
        "builtin_engines": ["prelude", "nocturne"],
        "prelude_presets": prelude,
        "nocturne_presets": nocturne,
        "temperaments": temperaments,
    })
}

fn settings_get_json() -> Value {
    let cfg = crate::config::load();
    let config_val = serde_json::to_value(&cfg).unwrap_or_else(|_| json!({}));
    let gpu: Vec<Value> = crate::ui::gpu_adapters()
        .iter()
        .map(|(name, discrete)| json!({"name": name, "discrete": discrete}))
        .collect();
    json!({
        "effective_language": crate::ui::effective_language_key(cfg.language.as_deref()),
        "config": config_val,
        "midi": midi_ports_json(),
        "gpu": {
            "adapters": gpu,
            "detecting": crate::ui::gpu_probe_active(),
        },
        "options": {
            "languages": ["system", "zh", "en"],
            "themes": ["dark", "light"],
            "sound_sources": ["synth", "gs", "vst"],
            "builtin_engines": ["prelude", "nocturne"],
            "prelude_presets": crate::synth::Preset::ALL.iter().map(|p| json!({"key": p.key(), "label": p.label()})).collect::<Vec<_>>(),
            "nocturne_presets": crate::synth::NocturnePreset::ALL.iter().map(|p| json!({"key": p.key()})).collect::<Vec<_>>(),
            "temperaments": crate::synth::Temperament::ALL.iter().map(|t| json!({"key": t.key()})).collect::<Vec<_>>(),
            "key_signatures": ["C#", "F#", "B", "E", "A", "D", "G", "C", "F", "Bb", "Eb", "Ab", "Db", "Gb", "Cb"],
            "graphics_quality": ["high", "medium", "low"],
            "keyboard_layout": ["full104", "compact61", "none"],
            "piano_view": ["flat", "3d", "none"],
            "key_label_style": ["name", "number", "fixed_number", "syllable", "fixed_syllable"],
            "chord_display_style": ["name", "degree"],
            "audio_api": ["WASAPI", "ASIO"],
            "wasapi_mode": ["shared", "exclusive"],
        },
        "supported_settings_keys": SETTINGS_KEYS,
    })
}

fn language_status_json() -> Value {
    let cfg = crate::config::load();
    let pref = cfg.language.clone().unwrap_or_else(|| "system".to_string());
    json!({
        "preference": pref,
        "effective": crate::ui::effective_language_key(cfg.language.as_deref()),
        "options": ["system", "zh", "en"],
    })
}

fn sound_list_json() -> Value {
    let cfg = crate::config::load();
    json!({
        "current": {
            "source": cfg.sound_source.clone().unwrap_or_else(|| "synth".to_string()),
            "builtin_engine": cfg.builtin_engine.clone().unwrap_or_else(|| "nocturne".to_string()),
            "preset": cfg.preset,
            "nocturne_preset": cfg.nocturne_preset,
            "vst_plugin": cfg.vst_plugin,
            "volume": cfg.volume.unwrap_or(0.82),
            "reverb": cfg.reverb.unwrap_or(1.0),
        },
        "options": sound_options_json(),
        "vst_favorites": serde_json::to_value(&cfg.vst_favorites).unwrap_or_else(|_| json!([])),
        "vst_recent": serde_json::to_value(&cfg.vst_recent).unwrap_or_else(|_| json!([])),
    })
}

fn settings_set_patch(args: &Value) -> Result<serde_json::Map<String, Value>, String> {
    let obj = if let Some(inner) = args.get("patch") {
        if !args.as_object().is_some_and(|o| o.len() == 1) {
            return Err("when using \"patch\", pass only {\"patch\": {...}}".to_string());
        }
        inner.as_object().ok_or("patch must be an object")?
    } else {
        args.as_object()
            .ok_or("arguments must be a settings object")?
    };
    if obj.is_empty() {
        return Err("empty settings patch".to_string());
    }
    let mut patch = serde_json::Map::new();
    for (k, v) in obj {
        if !SETTINGS_KEYS.contains(&k.as_str()) {
            return Err(format!(
                "unknown setting key: {k} (see settings_get.supported_settings_keys)"
            ));
        }
        patch.insert(k.clone(), v.clone());
    }
    Ok(patch)
}

fn queue_keyboard_patch(patch: serde_json::Map<String, Value>) -> Value {
    let keys: Vec<String> = patch.keys().cloned().collect();
    let patch_val = Value::Object(patch);
    super::viewport::push_action(Action::KeyboardApply {
        patch: patch_val.to_string(),
    });
    json!({"ok": true, "queued": true, "keys": keys})
}

fn empty_or_error(patch: &serde_json::Map<String, Value>, what: &str) -> Option<Value> {
    patch
        .is_empty()
        .then(|| json!({"error": format!("provide at least one {what} option")}))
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
    if let Some(km_dir) = crate::keymap::user_keymap_dir() {
        let km = km_dir.join(&p);
        if km.exists() {
            return km;
        }
    }
    let data = crate::paths::data_dir().join(&p);
    if data.exists() {
        return data;
    }
    song
}

fn midi_info_json(info: &crate::song::MidiInfo) -> Value {
    let time_sig = info.time_sig.map(|(n, d)| json!([n, d]));
    let time_sig_text = info.time_sig.map(|(n, d)| format!("{n}/{d}"));
    json!({
        "time_signature": time_sig_text,
        "time_sig": time_sig,
        "tempo_bpm": info.tempo_bpm,
        "key_signature": info.key_sig,
        "key_fifths": info.key_fifths,
        "key_minor": info.key_minor,
        "tracks": info.tracks,
        "ppqn": info.ppqn,
    })
}

fn midi_info_reply() -> Value {
    match crate::song::midi_info_state() {
        Some((path, meta, info)) => {
            let mut out = midi_info_json(&info);
            if let Some(obj) = out.as_object_mut() {
                obj.insert("loaded".to_string(), json!(true));
                obj.insert("path".to_string(), json!(path.display().to_string()));
                obj.insert("title".to_string(), json!(meta.title));
                let dirty = crate::song::song_progress()
                    .map(|p| p.meta_dirty)
                    .unwrap_or(false);
                obj.insert("dirty".to_string(), json!(dirty));
            }
            out
        }
        None => json!({"loaded": false}),
    }
}

fn song_status_json() -> Value {
    let progress = crate::song::song_progress();
    let last = crate::song::last_song();
    let meta = crate::song::fpm_meta_state().map(|(_, m)| {
        json!({
            "title": m.title,
            "author": m.author,
            "instrument": m.instrument,
            "comment": m.comment,
        })
    });
    let midi_state = crate::song::midi_info_state().map(|(_, meta, info)| {
        let mut out = midi_info_json(&info);
        if let Some(obj) = out.as_object_mut() {
            obj.insert("title".to_string(), json!(meta.title));
        }
        out
    });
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
        "meta": meta,
        "meta_dirty": progress.as_ref().map(|p| p.meta_dirty),
        "midi_info": midi_state,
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
        "docs_get" => super::docs::docs_get_json(
            args.get("section").and_then(|v| v.as_str()),
            args.get("lang").and_then(|v| v.as_str()),
        ),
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
        "plugin_log_get" => {
            if args.get("clear").and_then(|v| v.as_bool()).unwrap_or(false) {
                crate::log::clear_plugin();
            }
            let n = args.get("lines").and_then(|v| v.as_u64()).unwrap_or(200) as usize;
            let lines = crate::log::plugin_snapshot();
            let start = lines.len().saturating_sub(n);
            json!({"lines": lines[start..], "total": lines.len()})
        }
        "ui_open" => {
            let w = args.get("window").and_then(|v| v.as_str()).unwrap_or("");
            super::viewport::push_ui_request(w, true)
        }
        "ui_close" => {
            let w = args.get("window").and_then(|v| v.as_str()).unwrap_or("");
            super::viewport::push_ui_request(w, false)
        }
        "cards_get" => {
            let cfg = crate::config::load();
            let metrics = super::metrics::api_metrics_json();
            let sc = metrics.get("scalars").cloned().unwrap_or(Value::Null);
            json!({
                "overrides": {
                    "stage": {"x": cfg.stage_card_x, "y": cfg.stage_card_y, "width": cfg.stage_card_w, "height": cfg.stage_card_h, "aspect_lock": cfg.stage_aspect_lock.unwrap_or(true), "docked": cfg.stage_docked.unwrap_or(true), "visible": cfg.show_stage.unwrap_or(true)},
                    "layout": {"x": cfg.layout_card_x, "y": cfg.layout_card_y, "width": cfg.layout_card_w, "height": cfg.layout_card_h, "aspect_lock": cfg.layout_aspect_lock.unwrap_or(true), "docked": cfg.layout_docked.unwrap_or(true), "visible": cfg.show_layout.unwrap_or(true)},
                    "piano": {"x": cfg.piano_card_x, "y": cfg.piano_card_y, "width": cfg.piano_card_w, "height": cfg.piano_card_h, "aspect_lock": cfg.piano_aspect_lock.unwrap_or(true), "docked": cfg.piano_docked.unwrap_or(true), "visible": cfg.show_piano.unwrap_or(true)},
                    "staff": {"x": cfg.staff_card_x, "y": cfg.staff_card_y, "width": cfg.staff_card_w, "height": cfg.staff_card_h, "aspect_lock": cfg.staff_aspect_lock.unwrap_or(true), "docked": cfg.staff_docked.unwrap_or(true), "visible": cfg.show_staff.unwrap_or(true)},
                },
                "current": {
                    "stage": {"width": sc.get("stage_card_w").cloned().unwrap_or(Value::Null), "height": sc.get("stage_h").cloned().unwrap_or(Value::Null)},
                    "layout": {"width": sc.get("layout_card_w").cloned().unwrap_or(Value::Null), "height": sc.get("layout_card_h").cloned().unwrap_or(Value::Null)},
                    "piano": {"width": sc.get("piano_card_w").cloned().unwrap_or(Value::Null), "height": sc.get("piano_card_h").cloned().unwrap_or(Value::Null)},
                    "staff": {"width": sc.get("staff_card_w").cloned().unwrap_or(Value::Null), "height": sc.get("staff_card_h").cloned().unwrap_or(Value::Null)},
                }
            })
        }
        "cards_set" => {
            let mut patch = serde_json::Map::new();
            let num_keys = [
                "stage_w", "stage_h", "stage_x", "stage_y", "layout_w", "layout_h", "layout_x",
                "layout_y", "piano_w", "piano_h", "piano_x", "piano_y", "staff_w", "staff_h",
                "staff_x", "staff_y",
            ];
            let bool_keys = [
                "stage_docked",
                "stage_aspect_lock",
                "stage_visible",
                "layout_docked",
                "layout_aspect_lock",
                "layout_visible",
                "piano_docked",
                "piano_aspect_lock",
                "piano_visible",
                "staff_docked",
                "staff_aspect_lock",
                "staff_visible",
            ];
            for key in num_keys {
                if let Some(v) = args.get(key) {
                    if v.is_null() || v.as_f64().is_some() {
                        patch.insert(key.to_string(), v.clone());
                    } else {
                        return json!({"error": format!("{key} must be a number or null")});
                    }
                }
            }
            for key in bool_keys {
                if let Some(v) = args.get(key) {
                    if v.is_boolean() {
                        patch.insert(key.to_string(), v.clone());
                    } else {
                        return json!({"error": format!("{key} must be a boolean")});
                    }
                }
            }
            if args.get("reset").and_then(|v| v.as_bool()) == Some(true) {
                patch.insert("reset".to_string(), json!(true));
            }
            if patch.is_empty() {
                return json!({"error": "provide a card field (w/h/x/y/docked/aspect_lock) or reset"});
            }
            super::viewport::push_action(Action::CardSizesApply {
                patch: Value::Object(patch).to_string(),
            });
            json!({"ok": true, "queued": true})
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
                crate::exit_now(0);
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
        "file_drop" => {
            let mut raw_paths: Vec<String> = Vec::new();
            if let Some(arr) = args.get("paths").and_then(|v| v.as_array()) {
                for v in arr {
                    if let Some(s) = v.as_str()
                        && !s.trim().is_empty()
                    {
                        raw_paths.push(s.trim().to_string());
                    }
                }
            }
            if let Some(s) = args.get("path").and_then(|v| v.as_str())
                && !s.trim().is_empty()
            {
                raw_paths.push(s.trim().to_string());
            }
            if raw_paths.is_empty() {
                return json!({"error": "missing path or paths"});
            }
            let mut found: Vec<String> = Vec::new();
            let mut missing: Vec<String> = Vec::new();
            for raw in raw_paths {
                let p = resolve_song_path(&raw);
                if p.is_file() {
                    found.push(p.to_string_lossy().to_string());
                } else {
                    missing.push(raw);
                }
            }
            if found.is_empty() {
                return json!({"error": format!("file(s) not found: {}", missing.join(", "))});
            }
            super::viewport::push_action(Action::DropFiles {
                paths: found.clone(),
            });
            json!({"ok": true, "queued": true, "paths": found, "missing": missing})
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
        "theme_set" => {
            let theme = args
                .get("theme")
                .and_then(|v| v.as_str())
                .map(|s| s.to_ascii_lowercase());
            let dark = match theme.as_deref() {
                Some("dark") => true,
                Some("light") => false,
                _ => return json!({"error": "theme must be \"dark\" or \"light\""}),
            };
            super::viewport::push_action(Action::ThemeSet { dark });
            json!({"ok": true, "theme": if dark { "dark" } else { "light" }})
        }
        "theme_toggle" => {
            super::viewport::push_action(Action::ThemeToggle);
            json!({"ok": true})
        }
        "theme_status" => {
            let theme = crate::config::load()
                .theme
                .unwrap_or_else(|| "dark".to_string());
            json!({"theme": theme})
        }
        "screenshot" | "viewport_screenshot" => {
            let window = args
                .get("window")
                .and_then(|v| v.as_str())
                .unwrap_or("main");
            let path = args.get("path").and_then(|v| v.as_str());
            super::screenshot::capture(window, path)
        }
        "fullscreen" => {
            let window = args
                .get("window")
                .and_then(|v| v.as_str())
                .unwrap_or("main");
            let on = args.get("on").and_then(|v| v.as_bool());
            super::viewport::fullscreen(window, on)
        }
        "settings_get" | "settings_state" => settings_get_json(),
        "settings_set" => match settings_set_patch(args) {
            Ok(patch) => queue_settings_patch(patch),
            Err(e) => json!({"error": e}),
        },
        "language_set" => {
            let Some(lang_s) = args
                .get("language")
                .or_else(|| args.get("lang"))
                .and_then(|v| v.as_str())
                .map(|x| x.to_ascii_lowercase())
            else {
                return json!({"error": "missing language (system|zh|en)"});
            };
            if !matches!(lang_s.as_str(), "system" | "zh" | "en") {
                return json!({"error": "language must be system, zh, or en"});
            }
            let mut patch = serde_json::Map::new();
            patch.insert("language".to_string(), json!(lang_s));
            queue_settings_patch(patch)
        }
        "language_status" => language_status_json(),
        "midi_list" => midi_ports_json(),
        "midi_select" => {
            let mut patch = serde_json::Map::new();
            if let Some(v) = args.get("input") {
                let target = if v.is_null() {
                    "none".to_string()
                } else if let Some(x) = v.as_str() {
                    x.to_string()
                } else {
                    return json!({"error": "input must be a string or null"});
                };
                patch.insert("midi_input".to_string(), json!(target));
            }
            if let Some(v) = args.get("output") {
                let target = if v.is_null() {
                    "none".to_string()
                } else if let Some(x) = v.as_str() {
                    x.to_string()
                } else {
                    return json!({"error": "output must be a string or null"});
                };
                patch.insert("midi_output".to_string(), json!(target));
            }
            if patch.is_empty() {
                return json!({"error": "provide input and/or output (\"none\" disables)"});
            }
            queue_settings_patch(patch)
        }
        "midi_channel" => {
            let mut patch = serde_json::Map::new();
            if let Some(v) = args.get("input").or_else(|| args.get("input_channel")) {
                let Some(ch) = v.as_u64().filter(|&c| c <= 16) else {
                    return json!({"error": "input channel must be 0-16 (0 = all)"});
                };
                patch.insert("midi_input_channel".to_string(), json!(ch));
            }
            if let Some(v) = args.get("output").or_else(|| args.get("output_channel")) {
                let Some(ch) = v.as_u64().filter(|&c| (1..=16).contains(&c)) else {
                    return json!({"error": "output channel must be 1-16"});
                };
                patch.insert("midi_output_channel".to_string(), json!(ch));
            }
            if patch.is_empty() {
                return json!({"error": "provide input and/or output channel"});
            }
            queue_settings_patch(patch)
        }
        "midi_refresh" => {
            super::viewport::push_action(Action::MidiRefresh);
            json!({"ok": true, "queued": true})
        }
        "sound_list" => sound_list_json(),
        "sound_set" => {
            let mut patch = serde_json::Map::new();
            if let Some(src) = args.get("source").and_then(|v| v.as_str()) {
                let src = src.to_ascii_lowercase();
                if !matches!(src.as_str(), "synth" | "gs" | "vst") {
                    return json!({"error": "source must be synth, gs, or vst"});
                }
                patch.insert("sound_source".to_string(), json!(src));
            }
            if let Some(engine) = args.get("engine").and_then(|v| v.as_str()) {
                let engine = engine.to_ascii_lowercase();
                if !matches!(engine.as_str(), "prelude" | "nocturne") {
                    return json!({"error": "engine must be prelude or nocturne"});
                }
                patch.insert("builtin_engine".to_string(), json!(engine));
            }
            if let Some(pr) = args.get("preset").and_then(|v| v.as_str()) {
                let lower = pr.to_ascii_lowercase();
                if crate::synth::Preset::from_key(&lower).is_some() {
                    patch.insert("preset".to_string(), json!(lower));
                } else if crate::synth::NocturnePreset::from_key(&lower).is_some() {
                    patch.insert("nocturne_preset".to_string(), json!(lower));
                } else {
                    return json!({"error": format!("unknown preset: {pr}")});
                }
            }
            if let Some(np) = args.get("nocturne_preset").and_then(|v| v.as_str()) {
                let lower = np.to_ascii_lowercase();
                if crate::synth::NocturnePreset::from_key(&lower).is_none() {
                    return json!({"error": format!("unknown nocturne_preset: {np}")});
                }
                patch.insert("nocturne_preset".to_string(), json!(lower));
            }
            if let Some(vp) = args.get("vst_path").and_then(|v| v.as_str()) {
                patch.insert("vst_path".to_string(), json!(vp));
            }
            if let Some(fav) = args.get("vst_favorite").and_then(|v| v.as_str()) {
                patch.insert("vst_favorite".to_string(), json!(fav));
            }
            if let Some(v) = args.get("volume").and_then(|v| v.as_f64()) {
                patch.insert("volume".to_string(), json!(v));
            }
            if let Some(v) = args.get("reverb").and_then(|v| v.as_f64()) {
                patch.insert("reverb".to_string(), json!(v));
            }
            if patch.is_empty() {
                return json!({"error": "provide at least one sound option"});
            }
            queue_settings_patch(patch)
        }
        "keyboard_get" | "keyboard_state" => crate::ui::keyboard_snapshot(),
        "keyboard_groups_list" | "keyboard_groups" => {
            let snap = crate::ui::keyboard_snapshot();
            snap.get("groups").cloned().unwrap_or(snap)
        }
        "keyboard_group_select" => {
            let Some(group) = args.get("group").and_then(|v| v.as_u64()) else {
                return json!({"error": "missing group (1-based)"});
            };
            if !(1..=16).contains(&group) {
                return json!({"error": "group must be 1-16"});
            }
            let mut patch = serde_json::Map::new();
            patch.insert("select".to_string(), json!(group));
            queue_keyboard_patch(patch)
        }
        "keyboard_group_update" => {
            let mut patch = serde_json::Map::new();
            if let Some(g) = args.get("group") {
                let Some(g) = g.as_u64().filter(|&v| (1..=16).contains(&v)) else {
                    return json!({"error": "group must be 1-16"});
                };
                patch.insert("group".to_string(), json!(g));
            }
            if let Some(v) = args.get("octaves") {
                let Some(arr) = v.as_array().filter(|a| a.len() == 2) else {
                    return json!({"error": "octaves must be [left, right]"});
                };
                let Some(l) = arr[0].as_i64() else {
                    return json!({"error": "octaves must be integers"});
                };
                let Some(r) = arr[1].as_i64() else {
                    return json!({"error": "octaves must be integers"});
                };
                patch.insert("octaves".to_string(), json!([l, r]));
            }
            if let Some(v) = args.get("velocities") {
                let Some(arr) = v.as_array().filter(|a| a.len() == 2) else {
                    return json!({"error": "velocities must be [left, right]"});
                };
                let Some(l) = arr[0].as_i64().filter(|&x| (0..=127).contains(&x)) else {
                    return json!({"error": "velocities must be 0-127 integers"});
                };
                let Some(r) = arr[1].as_i64().filter(|&x| (0..=127).contains(&x)) else {
                    return json!({"error": "velocities must be 0-127 integers"});
                };
                patch.insert("velocities".to_string(), json!([l, r]));
            }
            if let Some(ks) = args.get("key_signature").and_then(|v| v.as_str()) {
                if ![
                    "C#", "F#", "B", "E", "A", "D", "G", "C", "F", "Bb", "Eb", "Ab", "Db", "Gb",
                    "Cb",
                ]
                .iter()
                .any(|x| x.eq_ignore_ascii_case(ks))
                {
                    return json!({"error": format!("unknown key_signature: {ks}")});
                }
                patch.insert("key_signature".to_string(), json!(ks));
            }
            if let Some(code) = args.get("key_sig") {
                let Some(code) = code.as_i64().filter(|&c| (0..=14).contains(&c)) else {
                    return json!({"error": "key_sig must be 0-14"});
                };
                patch.insert("key_sig".to_string(), json!(code));
            }
            if patch.keys().all(|k| k == "group") {
                return json!({"error": "provide octaves, velocities, key_signature, or key_sig"});
            }
            queue_keyboard_patch(patch)
        }
        "keyboard_group_op" => {
            let Some(op) = args.get("op").and_then(|v| v.as_str()) else {
                return json!({"error": "missing op"});
            };
            let op = op.to_ascii_lowercase();
            if !matches!(
                op.as_str(),
                "add" | "insert" | "delete" | "clear" | "reset" | "copy" | "paste"
            ) {
                return json!({"error": "op must be add, insert, delete, clear, reset, copy, or paste"});
            }
            let mut patch = serde_json::Map::new();
            patch.insert("op".to_string(), json!(op));
            queue_keyboard_patch(patch)
        }
        "keyboard_layout_set" => {
            let mut patch = serde_json::Map::new();
            let mapping = [
                ("layout", "keyboard_layout"),
                ("show_panel", "show_layout"),
                ("keymap", "keymap"),
                ("reload_keymaps", "reload_keymaps"),
                ("show_piano", "show_piano"),
                ("piano_view", "piano_view"),
                ("key_label_style", "key_label_style"),
                ("active_note_style", "active_note_style"),
                ("chord_display_style", "chord_display_style"),
            ];
            for (arg_name, key) in mapping {
                if let Some(v) = args.get(arg_name) {
                    match v {
                        Value::String(text) => {
                            patch.insert(key.to_string(), json!(text));
                        }
                        Value::Bool(_)
                            if key == "reload_keymaps"
                                || key == "show_layout"
                                || key == "show_piano" =>
                        {
                            patch.insert(key.to_string(), v.clone());
                        }
                        _ => return json!({"error": format!("invalid value for {arg_name}")}),
                    }
                }
            }
            if let Some(err) = empty_or_error(&patch, "layout") {
                return err;
            }
            queue_settings_patch(patch)
        }
        "keyboard_props_set" => {
            let mut patch = serde_json::Map::new();
            let bool_keys = [
                "qwerty",
                "background_play",
                "block_system_hotkeys",
                "sustain_latch",
                "sustain_blink",
            ];
            for key in bool_keys {
                if let Some(v) = args.get(key) {
                    if !v.is_boolean() {
                        return json!({"error": format!("{key} must be boolean")});
                    }
                    patch.insert(key.to_string(), v.clone());
                }
            }
            let num_keys = [
                "octave_left",
                "octave_right",
                "velocity_left",
                "velocity_right",
                "active_note_decay",
                "active_chord_decay",
            ];
            for key in num_keys {
                if let Some(v) = args.get(key) {
                    if !v.is_number() {
                        return json!({"error": format!("{key} must be a number")});
                    }
                    patch.insert(key.to_string(), v.clone());
                }
            }
            for key in [
                "key_signature",
                "key_label_style",
                "active_note_style",
                "chord_display_style",
            ] {
                if let Some(v) = args.get(key) {
                    let Some(text) = v.as_str() else {
                        return json!({"error": format!("{key} must be a string")});
                    };
                    patch.insert(key.to_string(), json!(text));
                }
            }
            if let Some(v) = args.get("hand_channels") {
                let Some(arr) = v.as_array().filter(|a| a.len() == 2) else {
                    return json!({"error": "hand_channels must be [left, right] 0/1"});
                };
                let (Some(l), Some(r)) = (arr[0].as_u64(), arr[1].as_u64()) else {
                    return json!({"error": "hand_channels must be [left, right] 0/1"});
                };
                if l > 1 || r > 1 {
                    return json!({"error": "hand_channels values must be 0 or 1"});
                }
                patch.insert("hand_channels".to_string(), json!([l, r]));
            }
            if let Some(err) = empty_or_error(&patch, "keyboard properties") {
                return err;
            }
            queue_settings_patch(patch)
        }
        "song_record_start" => {
            if crate::song::is_recording() {
                return json!({"ok": true, "recording": true, "already": true});
            }
            if crate::song::is_playing() {
                super::viewport::push_action(Action::SongStop);
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
            crate::song::start_recording();
            crate::log::log("song: recording started (MCP)");
            json!({"ok": true, "recording": true})
        }
        "song_record_stop" => {
            if !crate::song::is_recording() {
                return json!({"error": "not recording"});
            }
            let (_, elapsed_ms, _) = crate::song::recording_stats();
            let events = crate::song::stop_recording();
            let path = match args.get("path").and_then(|v| v.as_str()) {
                Some(p) if !p.trim().is_empty() => resolve_song_output_path(p, "fpm"),
                _ => {
                    let secs = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    crate::paths::song_dir().join(format!("kwpiano-{secs}.fpm"))
                }
            };
            let title = args
                .get("title")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| {
                    path.file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Recording")
                        .to_string()
                });
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
                crate::config::update(|c| {
                    c.last_song_dir = Some(parent.to_string_lossy().to_string());
                });
            }
            match crate::song::save_recording(&path, &title, &events) {
                Ok(()) => {
                    crate::log::log(format!(
                        "song: saved MCP recording ({} events) to {}",
                        events.len(),
                        path.display()
                    ));
                    json!({
                        "ok": true,
                        "path": path.display().to_string(),
                        "title": title,
                        "events": events.len(),
                        "duration_ms": elapsed_ms,
                    })
                }
                Err(e) => json!({"error": e}),
            }
        }
        "song_record_status" => {
            let (active, elapsed_ms, events) = crate::song::recording_stats();
            json!({"recording": active, "elapsed_ms": elapsed_ms, "events": events})
        }
        "song_meta_get" => match crate::song::fpm_meta_state() {
            Some((path, meta)) => json!({
                "loaded": true,
                "path": path.display().to_string(),
                "meta": {"title": meta.title, "author": meta.author, "instrument": meta.instrument, "comment": meta.comment},
            }),
            None => json!({"loaded": false, "meta": null}),
        },
        "song_meta_set" => {
            let mut meta = crate::song::fpm_meta_state()
                .map(|(_, m)| m)
                .unwrap_or_default();
            if let Some(v) = args.get("title").and_then(|v| v.as_str()) {
                meta.title = v.to_string();
            }
            if let Some(v) = args.get("author").and_then(|v| v.as_str()) {
                meta.author = v.to_string();
            }
            if let Some(v) = args.get("instrument").and_then(|v| v.as_str()) {
                meta.instrument = v.to_string();
            }
            if let Some(v) = args.get("comment").and_then(|v| v.as_str()) {
                meta.comment = v.to_string();
            }
            match crate::song::update_song_meta(meta.clone()) {
                Ok(()) => {
                    if let Some(ctx) = super::viewport::egui_ctx() {
                        ctx.request_repaint();
                    }
                    json!({
                        "ok": true,
                        "meta": {"title": meta.title, "author": meta.author, "instrument": meta.instrument, "comment": meta.comment},
                    })
                }
                Err(e) => json!({"error": e}),
            }
        }
        "song_meta_save" => match crate::song::save_song_meta() {
            Ok(()) => {
                if let Some(ctx) = super::viewport::egui_ctx() {
                    ctx.request_repaint();
                }
                json!({"ok": true})
            }
            Err(e) => json!({"error": e}),
        },
        "song_meta_save_as" => {
            let Some(raw) = args.get("path").and_then(|v| v.as_str()) else {
                return json!({"error": "missing path"});
            };
            let default_ext = crate::song::last_song()
                .and_then(|(p, _, _)| p.extension().and_then(|e| e.to_str()).map(str::to_string))
                .filter(|e| e.eq_ignore_ascii_case("mid") || e.eq_ignore_ascii_case("midi"))
                .map(|_| "mid")
                .unwrap_or("fpm");
            let path = resolve_song_output_path(raw, default_ext);
            match crate::song::save_song_meta_as(&path) {
                Ok(()) => {
                    if let Some(parent) = path.parent() {
                        crate::config::update(|c| {
                            c.last_song_dir = Some(parent.to_string_lossy().to_string());
                        });
                    }
                    if let Some(ctx) = super::viewport::egui_ctx() {
                        ctx.request_repaint();
                    }
                    json!({"ok": true, "path": path.display().to_string()})
                }
                Err(e) => json!({"error": e}),
            }
        }
        "midi_info_get" => midi_info_reply(),
        "midi_info_set" => {
            let Some((_, mut meta, mut info)) = crate::song::midi_info_state() else {
                return json!({"error": "no .mid/.midi song loaded"});
            };
            let old_key = info.key_fifths.map(|sf| (sf, info.key_minor));
            if let Some(v) = args.get("title").and_then(|v| v.as_str()) {
                meta.title = v.to_string();
            }
            if let Some(v) = args.get("tempo_bpm") {
                let Some(bpm) = v.as_f64() else {
                    return json!({"error": "tempo_bpm must be a number"});
                };
                if !bpm.is_finite() || !(10.0..=999.0).contains(&bpm) {
                    return json!({"error": "tempo_bpm must be within 10-999"});
                }
                info.tempo_bpm = Some(bpm);
            }
            if let Some(v) = args.get("time_signature") {
                let Some(text) = v.as_str() else {
                    return json!({"error": "time_signature must be a string like \"4/4\""});
                };
                let Some((num_s, den_s)) = text.split_once('/') else {
                    return json!({"error": "time_signature must look like \"4/4\""});
                };
                let (Ok(num), Ok(den)) = (num_s.trim().parse::<u32>(), den_s.trim().parse::<u32>())
                else {
                    return json!({"error": "time_signature must look like \"4/4\""});
                };
                if !(1..=32).contains(&num) || den == 0 || !den.is_power_of_two() || den > 64 {
                    return json!({"error": "time_signature numerator 1-32, denominator power of two <= 64"});
                }
                info.time_sig = Some((num as u8, den));
            }
            if let Some(v) = args.get("key_signature") {
                match v {
                    Value::Null => {
                        info.key_sig = None;
                        info.key_fifths = None;
                        info.key_minor = false;
                    }
                    Value::String(s) => {
                        if s.trim().is_empty() || s.eq_ignore_ascii_case("none") {
                            info.key_sig = None;
                            info.key_fifths = None;
                            info.key_minor = false;
                        } else {
                            let Some((sf, minor)) = crate::song::parse_midi_key_name(s) else {
                                return json!({"error": format!("unknown key_signature: {s} (use e.g. \"G major\", \"E minor\", \"none\")")});
                            };
                            info.key_fifths = Some(sf);
                            info.key_minor = minor;
                            info.key_sig = Some(crate::song::midi_key_name(sf, minor));
                        }
                    }
                    _ => return json!({"error": "key_signature must be a string or null"}),
                }
            }
            let new_key = info.key_fifths.map(|sf| (sf, info.key_minor));
            let old_code = old_key.map(|(sf, m)| crate::song::midi_key_root_key_code(sf, m));
            let new_code = new_key.map(|(sf, m)| crate::song::midi_key_root_key_code(sf, m));
            match crate::song::update_midi_info(meta, info) {
                Ok(()) => {
                    if new_code.is_some() && new_code != old_code {
                        if let Some(code) = new_code {
                            let mut patch = serde_json::Map::new();
                            patch.insert("key_sig".to_string(), json!(code));
                            let _ = queue_keyboard_patch(patch);
                        }
                    }
                    if let Some(ctx) = super::viewport::egui_ctx() {
                        ctx.request_repaint();
                    }
                    midi_info_reply()
                }
                Err(e) => json!({"error": e}),
            }
        }
        "export_get" => {
            let snap = crate::ui::runtime_snapshot();
            snap.get("export")
                .cloned()
                .unwrap_or_else(|| json!({"error": "runtime snapshot not ready"}))
        }
        "export_open" => {
            let mut patch = serde_json::Map::new();
            patch.insert("export".to_string(), json!({"open": true}));
            queue_runtime_patch(patch)
        }
        "export_close" => {
            let mut patch = serde_json::Map::new();
            patch.insert("export".to_string(), json!({"close": true}));
            queue_runtime_patch(patch)
        }
        "export_cancel" => {
            let mut patch = serde_json::Map::new();
            patch.insert("export".to_string(), json!({"cancel": true}));
            queue_runtime_patch(patch)
        }
        "export_set" => {
            let Some(obj) = args.as_object() else {
                return json!({"error": "export_set expects an object"});
            };
            if obj.is_empty() {
                return json!({"error": "empty export options"});
            }
            let mut patch = serde_json::Map::new();
            patch.insert("export".to_string(), Value::Object(obj.clone()));
            queue_runtime_patch(patch)
        }
        "export_start" => {
            let mut ex = args.as_object().cloned().unwrap_or_default();
            ex.insert("start".to_string(), json!(true));
            let mut patch = serde_json::Map::new();
            patch.insert("export".to_string(), Value::Object(ex));
            queue_runtime_patch(patch)
        }
        "runtime_get" => crate::ui::runtime_snapshot(),
        "audio_get" => {
            let snap = crate::ui::runtime_snapshot();
            snap.get("audio")
                .cloned()
                .unwrap_or_else(|| json!({"error": "runtime snapshot not ready"}))
        }
        "audio_control" => {
            let Some(action) = args.get("action").and_then(|v| v.as_str()) else {
                return json!({"error": "missing action (asio_panel|restart)"});
            };
            let mut patch = serde_json::Map::new();
            let mut aud = serde_json::Map::new();
            match action.to_ascii_lowercase().as_str() {
                "asio_panel" => {
                    aud.insert("asio_panel".to_string(), json!(true));
                }
                "restart" => {
                    aud.insert("restart".to_string(), json!(true));
                }
                other => return json!({"error": format!("unknown audio action: {other}")}),
            }
            patch.insert("audio".to_string(), Value::Object(aud));
            queue_runtime_patch(patch)
        }
        "vst_get" => {
            let snap = crate::ui::runtime_snapshot();
            snap.get("vst")
                .cloned()
                .unwrap_or_else(|| json!({"error": "runtime snapshot not ready"}))
        }
        "vst_scan" => {
            let mut patch = serde_json::Map::new();
            patch.insert("vst".to_string(), json!({"scan": true}));
            queue_runtime_patch(patch)
        }
        "vst_load" => {
            let mut v = serde_json::Map::new();
            if let Some(p) = args.get("path").and_then(|v| v.as_str()) {
                v.insert("load_path".to_string(), json!(p));
            }
            if let Some(n) = args.get("name").and_then(|v| v.as_str()) {
                v.insert("load_name".to_string(), json!(n));
            }
            if let Some(f) = args.get("favorite").and_then(|v| v.as_str()) {
                v.insert("load_favorite".to_string(), json!(f));
            }
            if let Some(fresh) = args.get("fresh").and_then(|v| v.as_bool()) {
                v.insert("fresh".to_string(), json!(fresh));
            }
            if v.is_empty() {
                return json!({"error": "provide path, name, or favorite"});
            }
            let mut patch = serde_json::Map::new();
            patch.insert("vst".to_string(), Value::Object(v));
            queue_runtime_patch(patch)
        }
        "vst_editor" => {
            let action = if let Some(on) = args.get("on").and_then(|v| v.as_bool()) {
                if on { "open" } else { "close" }.to_string()
            } else {
                args.get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or("toggle")
                    .to_ascii_lowercase()
            };
            if !matches!(action.as_str(), "open" | "close" | "toggle") {
                return json!({"error": "action must be open, close, or toggle"});
            }
            let mut patch = serde_json::Map::new();
            patch.insert("vst".to_string(), json!({"editor": action}));
            queue_runtime_patch(patch)
        }
        "vst_reset" => {
            let mut patch = serde_json::Map::new();
            patch.insert("vst".to_string(), json!({"reset": true}));
            queue_runtime_patch(patch)
        }
        "vst_save_state" => {
            let mut patch = serde_json::Map::new();
            patch.insert("vst".to_string(), json!({"save_state": true}));
            queue_runtime_patch(patch)
        }
        "vst_favorite" => {
            let Some(op) = args.get("op").and_then(|v| v.as_str()) else {
                return json!({"error": "missing op"});
            };
            if !matches!(op, "add" | "remove" | "rename" | "copy" | "move" | "clear") {
                return json!({"error": "op must be add, remove, rename, copy, move, or clear"});
            }
            let mut fav = args.as_object().cloned().unwrap_or_default();
            fav.insert("op".to_string(), json!(op.to_ascii_lowercase()));
            let mut patch = serde_json::Map::new();
            patch.insert("vst".to_string(), json!({"favorite": Value::Object(fav)}));
            queue_runtime_patch(patch)
        }
        "vst_recent" => {
            let Some(op) = args.get("op").and_then(|v| v.as_str()) else {
                return json!({"error": "missing op"});
            };
            if !matches!(op, "remove" | "clear") {
                return json!({"error": "op must be remove or clear"});
            }
            let mut rec = args.as_object().cloned().unwrap_or_default();
            rec.insert("op".to_string(), json!(op.to_ascii_lowercase()));
            let mut patch = serde_json::Map::new();
            patch.insert("vst".to_string(), json!({"recent": Value::Object(rec)}));
            queue_runtime_patch(patch)
        }
        "vst_scan_paths" => {
            let mut v = serde_json::Map::new();
            if let Some(a) = args.get("add").and_then(|v| v.as_str()) {
                v.insert("scan_path_add".to_string(), json!(a));
            }
            if let Some(r) = args.get("remove").and_then(|v| v.as_str()) {
                v.insert("scan_path_remove".to_string(), json!(r));
            }
            if v.is_empty() {
                return json!({"error": "provide add and/or remove folder"});
            }
            let mut patch = serde_json::Map::new();
            patch.insert("vst".to_string(), Value::Object(v));
            queue_runtime_patch(patch)
        }
        "vst_set" => {
            let mut v = serde_json::Map::new();
            if let Some(t) = args.get("tab").and_then(|v| v.as_str()) {
                if !matches!(t, "instruments" | "effects" | "settings") {
                    return json!({"error": "tab must be instruments, effects, or settings"});
                }
                v.insert("tab".to_string(), json!(t));
            }
            if let Some(g) = args.get("group").and_then(|v| v.as_str()) {
                if !matches!(
                    g,
                    "flat" | "folder" | "vendor" | "type" | "recent" | "favorites"
                ) {
                    return json!({"error": "invalid group"});
                }
                v.insert("group".to_string(), json!(g));
            }
            if v.is_empty() {
                return json!({"error": "provide tab and/or group"});
            }
            let mut patch = serde_json::Map::new();
            patch.insert("vst".to_string(), Value::Object(v));
            queue_runtime_patch(patch)
        }
        "engine_get" => {
            let snap = crate::ui::runtime_snapshot();
            snap.get("engine")
                .cloned()
                .unwrap_or_else(|| json!({"error": "runtime snapshot not ready"}))
        }
        "engine_set" => {
            let mut e = serde_json::Map::new();
            for key in [
                "prelude_params",
                "prelude_patch",
                "prelude_reset_patch",
                "nocturne_model",
            ] {
                if let Some(v) = args.get(key) {
                    e.insert(key.to_string(), v.clone());
                }
            }
            if e.is_empty() {
                return json!({"error": "provide prelude_params, prelude_patch, prelude_reset_patch, or nocturne_model"});
            }
            let mut patch = serde_json::Map::new();
            patch.insert("engine".to_string(), Value::Object(e));
            queue_runtime_patch(patch)
        }
        "engine_user" => {
            let Some(kind) = args.get("kind").and_then(|v| v.as_str()) else {
                return json!({"error": "missing kind (prelude|nocturne)"});
            };
            let Some(op) = args.get("op").and_then(|v| v.as_str()) else {
                return json!({"error": "missing op"});
            };
            let name = args.get("name").and_then(|v| v.as_str());
            let mut e = serde_json::Map::new();
            match (kind, op) {
                ("prelude", "select") | ("nocturne", "select") => {
                    let Some(name) = name else {
                        return json!({"error": "name required"});
                    };
                    let key = if kind == "prelude" {
                        "prelude_user"
                    } else {
                        "nocturne_user"
                    };
                    e.insert(key.to_string(), json!(name));
                }
                ("prelude", "save") | ("nocturne", "save") => {
                    let key = if kind == "prelude" {
                        "prelude_save"
                    } else {
                        "nocturne_save"
                    };
                    e.insert(key.to_string(), json!(true));
                }
                ("prelude", "save_as") | ("nocturne", "save_as") => {
                    let Some(name) = name else {
                        return json!({"error": "name required"});
                    };
                    let key = if kind == "prelude" {
                        "prelude_save_as"
                    } else {
                        "nocturne_save_as"
                    };
                    e.insert(key.to_string(), json!(name));
                }
                ("prelude", "remove") | ("nocturne", "remove") => {
                    let Some(name) = name else {
                        return json!({"error": "name required"});
                    };
                    let key = if kind == "prelude" {
                        "prelude_remove"
                    } else {
                        "nocturne_remove"
                    };
                    e.insert(key.to_string(), json!(name));
                }
                ("prelude", "import") | ("nocturne", "import") => {
                    let Some(path) = args.get("path").and_then(|v| v.as_str()) else {
                        return json!({"error": "path required for import"});
                    };
                    let key = if kind == "prelude" {
                        "prelude_import"
                    } else {
                        "nocturne_import"
                    };
                    e.insert(key.to_string(), json!(path));
                }
                _ => {
                    return json!({"error": "kind must be prelude|nocturne and op select|save|save_as|remove"});
                }
            }
            let mut patch = serde_json::Map::new();
            patch.insert("engine".to_string(), Value::Object(e));
            queue_runtime_patch(patch)
        }
        "keymap_get" => {
            let snap = crate::ui::runtime_snapshot();
            snap.get("keymap")
                .cloned()
                .unwrap_or_else(|| json!({"error": "runtime snapshot not ready"}))
        }
        "keymap_bind" => {
            let Some(key) = args.get("key") else {
                return json!({"error": "missing key"});
            };
            let mut bind = serde_json::Map::new();
            bind.insert("key".to_string(), key.clone());
            for k in ["note", "offset", "hand"] {
                if let Some(v) = args.get(k) {
                    bind.insert(k.to_string(), v.clone());
                }
            }
            if !bind.contains_key("note") && !bind.contains_key("offset") {
                return json!({"error": "provide note (name or MIDI number) or offset"});
            }
            let mut patch = serde_json::Map::new();
            patch.insert("keymap".to_string(), json!({"bind": Value::Object(bind)}));
            queue_runtime_patch(patch)
        }
        "keymap_unbind" => {
            let Some(key) = args.get("key") else {
                return json!({"error": "missing key"});
            };
            let mut patch = serde_json::Map::new();
            patch.insert("keymap".to_string(), json!({"unbind": {"key": key}}));
            queue_runtime_patch(patch)
        }
        "keymap_func" => {
            let Some(key) = args.get("key") else {
                return json!({"error": "missing key"});
            };
            let Some(kind) = args.get("kind").and_then(|v| v.as_str()) else {
                return json!({"error": "missing kind"});
            };
            let mut func = serde_json::Map::new();
            func.insert("key".to_string(), key.clone());
            func.insert("kind".to_string(), json!(kind));
            for k in ["hand", "step"] {
                if let Some(v) = args.get(k) {
                    func.insert(k.to_string(), v.clone());
                }
            }
            let mut patch = serde_json::Map::new();
            patch.insert("keymap".to_string(), json!({"func": Value::Object(func)}));
            queue_runtime_patch(patch)
        }
        "keymap_base_vel" => {
            let (Some(l), Some(r)) = (
                args.get("left").and_then(|v| v.as_u64()),
                args.get("right").and_then(|v| v.as_u64()),
            ) else {
                return json!({"error": "left and right are required"});
            };
            if l > 127 || r > 127 {
                return json!({"error": "velocities must be 0-127"});
            }
            let mut patch = serde_json::Map::new();
            patch.insert("keymap".to_string(), json!({"base_vel": [l, r]}));
            queue_runtime_patch(patch)
        }
        "keymap_save_as" => {
            let Some(name) = args.get("name").and_then(|v| v.as_str()) else {
                return json!({"error": "missing name"});
            };
            if name.trim().is_empty() {
                return json!({"error": "name is empty"});
            }
            let mut patch = serde_json::Map::new();
            patch.insert("keymap".to_string(), json!({"save_as": name}));
            queue_runtime_patch(patch)
        }
        "keymap_delete" => {
            let Some(name) = args.get("name").and_then(|v| v.as_str()) else {
                return json!({"error": "missing name"});
            };
            let mut patch = serde_json::Map::new();
            patch.insert("keymap".to_string(), json!({"delete": name}));
            queue_runtime_patch(patch)
        }
        "keymap_edit_mode" => {
            let Some(on) = args.get("on").and_then(|v| v.as_bool()) else {
                return json!({"error": "missing on"});
            };
            let mut patch = serde_json::Map::new();
            patch.insert("keymap".to_string(), json!({"edit_mode": on}));
            queue_runtime_patch(patch)
        }
        "keymap_reset" => {
            let snap = crate::ui::runtime_snapshot();
            let is_user = snap
                .get("keymap")
                .and_then(|k| k.get("user"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if is_user {
                return json!({"error": "restore default is unavailable for custom keymaps"});
            }
            let mut patch = serde_json::Map::new();
            patch.insert("keymap".to_string(), json!({"reset": true}));
            queue_runtime_patch(patch)
        }
        "channels_get" => {
            let snap = crate::ui::runtime_snapshot();
            json!({"channels": snap.get("channels").cloned().unwrap_or(Value::Null)})
        }
        "channels_set" => {
            let Some(colors) = args.get("colors") else {
                return json!({"error": "missing colors"});
            };
            let mut patch = serde_json::Map::new();
            patch.insert("channels".to_string(), json!({"colors": colors}));
            queue_runtime_patch(patch)
        }
        "settings_tab" => {
            let Some(tab) = args.get("tab").and_then(|v| v.as_str()) else {
                return json!({"error": "missing tab"});
            };
            if !matches!(
                tab.to_ascii_lowercase().as_str(),
                "audio"
                    | "midi"
                    | "sound"
                    | "engine"
                    | "file"
                    | "channels"
                    | "interface"
                    | "advanced"
                    | "about"
            ) {
                return json!({"error": "unknown settings tab"});
            }
            let mut patch = serde_json::Map::new();
            patch.insert(
                "settings".to_string(),
                json!({"tab": tab.to_ascii_lowercase()}),
            );
            queue_runtime_patch(patch)
        }
        "terminal" => {
            let mut t = serde_json::Map::new();
            if let Some(tab) = args.get("tab").and_then(|v| v.as_str()) {
                t.insert("tab".to_string(), json!(tab));
            }
            if let Some(clear) = args.get("clear").and_then(|v| v.as_str()) {
                t.insert("clear".to_string(), json!(clear));
            }
            if t.is_empty() {
                return json!({"error": "provide tab and/or clear"});
            }
            let mut patch = serde_json::Map::new();
            patch.insert("terminal".to_string(), Value::Object(t));
            queue_runtime_patch(patch)
        }
        "midi_cc" => {
            let (Some(cc), Some(val)) = (
                args.get("cc").and_then(|v| v.as_u64()),
                args.get("value").and_then(|v| v.as_u64()),
            ) else {
                return json!({"error": "cc and value are required"});
            };
            if cc > 127 || val > 127 {
                return json!({"error": "cc and value must be 0-127"});
            }
            super::viewport::push_action(Action::MidiControl {
                cc: cc as u8,
                val: val as u8,
            });
            json!({"ok": true, "cc": cc, "value": val})
        }
        "midi_pitch_bend" => {
            let raw = if let Some(v) = args.get("value").and_then(|v| v.as_u64()) {
                v.min(16383) as u16
            } else if let Some(semis) = args.get("semitones").and_then(|v| v.as_f64()) {
                let semis = semis.clamp(-2.0, 2.0);
                ((8192.0 + semis / 2.0 * 8191.0).round().clamp(0.0, 16383.0)) as u16
            } else {
                return json!({"error": "provide value (0-16383) or semitones (-2..2)"});
            };
            super::viewport::push_action(Action::MidiPitchBend { value: raw });
            let semis = (raw as f32 - 8192.0) / 8191.0 * 2.0;
            json!({"ok": true, "value": raw, "semitones": semis})
        }
        "midi_log_get" => {
            let dir = args
                .get("dir")
                .and_then(|v| v.as_str())
                .unwrap_or("both")
                .to_ascii_lowercase();
            let lines = args.get("lines").and_then(|v| v.as_u64()).unwrap_or(200) as usize;
            let tail = |v: Vec<String>| -> Vec<String> {
                let start = v.len().saturating_sub(lines);
                v[start..].to_vec()
            };
            match dir.as_str() {
                "in" => json!({"midi_in": tail(crate::midi::midi_in_log_snapshot())}),
                "out" => json!({"midi_out": tail(crate::midi::midi_out_log_snapshot())}),
                _ => json!({
                    "midi_in": tail(crate::midi::midi_in_log_snapshot()),
                    "midi_out": tail(crate::midi::midi_out_log_snapshot()),
                }),
            }
        }
        "midi_log_clear" => {
            let dir = args
                .get("dir")
                .and_then(|v| v.as_str())
                .unwrap_or("both")
                .to_ascii_lowercase();
            match dir.as_str() {
                "in" => crate::midi::clear_midi_in_log(),
                "out" => crate::midi::clear_midi_out_log(),
                _ => {
                    crate::midi::clear_midi_in_log();
                    crate::midi::clear_midi_out_log();
                }
            }
            json!({"ok": true, "dir": dir})
        }
        "keyboard_play" => {
            let Some(arr) = args.get("events").and_then(|v| v.as_array()) else {
                return json!({"error": "events must be an array of {key|vk, time_ms, duration_ms}"});
            };
            if arr.is_empty() {
                return json!({"error": "events is empty"});
            }
            let mut events: Vec<(u64, u8, u32, Action)> = Vec::with_capacity(arr.len() * 2);
            let mut vks: Vec<u16> = Vec::new();
            let mut seq = 0u32;
            let mut total_ms = 0u64;
            for item in arr {
                let vk = item
                    .get("vk")
                    .and_then(|v| v.as_u64())
                    .and_then(|n| (n <= u16::MAX as u64).then_some(n as u16))
                    .or_else(|| {
                        let key = item.get("key")?;
                        if let Some(n) = key.as_u64() {
                            return (n <= u16::MAX as u64).then_some(n as u16);
                        }
                        key.as_str().and_then(crate::keymap::vk_from_name)
                    });
                let Some(vk) = vk else {
                    return json!({"error": "each event needs a valid key name or vk"});
                };
                let time_ms = item
                    .get("time_ms")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0)
                    .min(3_600_000);
                let dur = item
                    .get("duration_ms")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(120)
                    .clamp(10, 60_000);
                events.push((time_ms, 1, seq, Action::KeyDown(vk)));
                seq += 1;
                events.push((time_ms + dur, 0, seq, Action::KeyUp(vk)));
                seq += 1;
                total_ms = total_ms.max(time_ms + dur);
                if !vks.contains(&vk) {
                    vks.push(vk);
                }
            }
            events.sort_by_key(|(at, order, seq, _)| (*at, *order, *seq));
            let gen_id = KEY_PLAY_GEN.fetch_add(1, Ordering::Relaxed) + 1;
            let prev: Vec<u16> = KEY_PLAY_HELD
                .lock()
                .map(|mut g| std::mem::take(&mut *g))
                .unwrap_or_default();
            for vk in prev {
                super::viewport::push_action(Action::KeyUp(vk));
            }
            if let Ok(mut g) = KEY_PLAY_HELD.lock() {
                g.extend(vks.iter().copied());
            }
            let loop_flag = args.get("loop").and_then(|v| v.as_bool()).unwrap_or(false);
            let gap_ms = args
                .get("gap_ms")
                .and_then(|v| v.as_u64())
                .unwrap_or(80)
                .min(60_000);
            let count = arr.len();
            std::thread::spawn(move || {
                loop {
                    let start = std::time::Instant::now();
                    for (at, _, _, action) in &events {
                        if KEY_PLAY_GEN.load(Ordering::Relaxed) != gen_id {
                            return;
                        }
                        let due = std::time::Duration::from_millis(*at);
                        if let Some(rem) = due.checked_sub(start.elapsed()) {
                            std::thread::sleep(rem);
                        }
                        if KEY_PLAY_GEN.load(Ordering::Relaxed) != gen_id {
                            return;
                        }
                        super::viewport::push_action(action.clone());
                    }
                    if !loop_flag {
                        if let Ok(mut g) = KEY_PLAY_HELD.lock() {
                            g.clear();
                        }
                        return;
                    }
                    if KEY_PLAY_GEN.load(Ordering::Relaxed) != gen_id {
                        return;
                    }
                    if gap_ms > 0 {
                        std::thread::sleep(std::time::Duration::from_millis(gap_ms));
                    }
                }
            });
            json!({"ok": true, "events": count, "total_ms": total_ms, "loop": loop_flag, "gap_ms": gap_ms})
        }
        "keyboard_play_stop" => {
            let gen_id = KEY_PLAY_GEN.fetch_add(1, Ordering::Relaxed) + 1;
            let prev: Vec<u16> = KEY_PLAY_HELD
                .lock()
                .map(|mut g| std::mem::take(&mut *g))
                .unwrap_or_default();
            let count = prev.len();
            for vk in prev {
                super::viewport::push_action(Action::KeyUp(vk));
            }
            json!({"ok": true, "released_keys": count, "gen": gen_id})
        }
        "window_set" => super::viewport::window_set(args),
        "app_info" => {
            let cfg = crate::config::load();
            let data_dir = crate::paths::data_dir();
            json!({
                "version": crate::version_full(),
                "build": crate::build_info_json(),
                "window_title": crate::window_title(),
                "pid": std::process::id(),
                "config_path": crate::config::config_path().map(|p| p.display().to_string()),
                "data_dir": data_dir.display().to_string(),
                "song_dir": crate::paths::song_dir().display().to_string(),
                "mcp_port": cfg.mcp_port,
                "mcp_host": cfg.mcp_host,
            })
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
            "capabilities": {"tools": {}, "resources": {}},
            "serverInfo": {"name": "kwpiano", "version": crate::version_full()},
            "instructions": super::docs::initialize_instructions()
        }),
        "tools/list" => json!({"tools": tool_defs()}),
        "resources/list" => super::docs::resources_json(),
        "resources/read" => {
            let uri = req
                .pointer("/params/uri")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match super::docs::resource_text(uri) {
                Some(text) => json!({
                    "contents": [{
                        "uri": uri,
                        "mimeType": super::docs::resource_mime(uri),
                        "text": text
                    }]
                }),
                None => {
                    return Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": {"code": -32602, "message": format!("unknown resource: {uri}")}
                    }));
                }
            }
        }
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
