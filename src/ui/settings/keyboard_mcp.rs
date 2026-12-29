use super::super::*;

use serde_json::{Value, json};

static KEYBOARD_SNAPSHOT: std::sync::Mutex<Option<Value>> = std::sync::Mutex::new(None);

pub(crate) fn keyboard_snapshot() -> Value {
    KEYBOARD_SNAPSHOT
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_else(|| json!({"error": "keyboard state not ready yet"}))
}

impl kwp {
    pub(crate) fn publish_keyboard_snapshot(&self) {
        let cur_idx = self.kbd.group();
        let groups: Vec<Value> = self
            .kbd
            .groups()
            .iter()
            .enumerate()
            .map(|(i, g)| {
                json!({
                    "index": i + 1,
                    "active": i == cur_idx,
                    "octaves": [g.octaves[0], g.octaves[1]],
                    "velocities": [g.velocities[0], g.velocities[1]],
                    "key_signature": key_name(g.key_sig),
                    "key_sig": g.key_sig,
                })
            })
            .collect();
        let keymaps: Vec<Value> = self
            .keymaps
            .iter()
            .map(|m| json!({"name": m.name, "user": m.user}))
            .collect();
        let snap = json!({
            "groups": {
                "current": cur_idx + 1,
                "count": self.kbd.group_count(),
                "max": crate::keys::MAX_GROUPS,
                "groups": groups,
                "clipboard_present": self.keygroup_clipboard.is_some(),
            },
            "layout": {
                "keyboard_layout": if self.show_layout { self.layout_kind.key() } else { "none" },
                "layout_kind": self.layout_kind.key(),
                "show_stage": self.show_stage,
                "show_layout": self.show_layout,
                "keymap": self.keymap.name,
                "keymaps": keymaps,
                "show_piano": self.show_piano,
                "show_staff": self.show_staff,
                "stage_aspect_lock": self.stage_card.aspect_lock,
                "layout_aspect_lock": self.layout_card.aspect_lock,
                "piano_aspect_lock": self.piano_card.aspect_lock,
                "staff_aspect_lock": self.staff_card.aspect_lock,
                "piano_view": self.piano_view.key(),
                "key_label_style": self.label_style.key(),
                "active_note_style": self.active_note_style.key(),
                "chord_display_style": if self.chord_display_degree { "degree" } else { "name" },
            },
            "properties": {
                "qwerty": self.qwerty_enabled,
                "background_play": self.background_play,
                "block_system_hotkeys": self.block_system_hotkeys,
                "hand_channels": self.kbd.hand_channels(),
                "sustain_latched": self.kbd.sustain_latched(),
                "sustain_blink": self.sustain_blink,
                "active_note_decay": self.active_note_decay,
                "active_chord_decay": self.active_chord_decay,
                "key_signature": key_name(self.kbd.key_sig()),
                "key_sig": self.kbd.key_sig(),
                "octaves": [self.kbd.octave(0), self.kbd.octave(1)],
                "velocities": [self.kbd.velocity(0), self.kbd.velocity(1)],
            },
        });
        if let Ok(mut g) = KEYBOARD_SNAPSHOT.lock() {
            *g = Some(snap);
        }
    }

    pub(crate) fn apply_probe_keyboard_json(&mut self, patch_json: &str) {
        let p: Value = match serde_json::from_str(patch_json) {
            Ok(v) => v,
            Err(e) => {
                crate::log::log(format!("keyboard: bad MCP patch JSON: {e}"));
                return;
            }
        };
        let Some(obj) = p.as_object() else {
            crate::log::log("keyboard: MCP patch must be a JSON object");
            return;
        };

        // 1) switch group (1-based)
        if let Some(v) = obj.get("select").and_then(Value::as_i64) {
            if v >= 1 && (v as usize) <= self.kbd.group_count() {
                if self.kbd.set_group(v as usize - 1) {
                    self.save_play_state();
                    crate::log::log(format!("keygroup: switched to group {} (MCP)", v));
                }
            } else {
                crate::log::log(format!(
                    "keyboard: group out of range: {v} (1..={})",
                    self.kbd.group_count()
                ));
            }
        }

        // 2) keygroup operation
        if let Some(op) = obj.get("op").and_then(Value::as_str) {
            match op.to_ascii_lowercase().as_str() {
                "add" => {
                    let idx = self.kbd.add_group();
                    self.save_play_state();
                    crate::log::log(format!(
                        "keygroup: added group {} (now {}) (MCP)",
                        idx + 1,
                        self.kbd.group_count()
                    ));
                }
                "insert" => {
                    let idx = self.kbd.insert_group();
                    self.save_play_state();
                    crate::log::log(format!(
                        "keygroup: inserted group at {} (now {}) (MCP)",
                        idx + 1,
                        self.kbd.group_count()
                    ));
                }
                "delete" => {
                    if self.kbd.delete_group() {
                        self.save_play_state();
                        crate::log::log(format!(
                            "keygroup: deleted group (now {}, active {}) (MCP)",
                            self.kbd.group_count(),
                            self.kbd.group() + 1
                        ));
                    }
                }
                "clear" => {
                    self.kbd
                        .set_current_group(crate::keys::PlayGroupState::cleared());
                    self.save_play_state();
                    crate::log::log(format!(
                        "keygroup: cleared group {} settings (MCP)",
                        self.kbd.group() + 1
                    ));
                }
                "reset" => {
                    let base = self.keymap.base_vel;
                    let g = crate::keys::PlayGroupState::from_hands(
                        [0, 0],
                        [base[0] as i32, base[1] as i32],
                        0,
                    );
                    self.kbd.set_current_group(g);
                    self.save_play_state();
                    crate::log::log(format!(
                        "keygroup: restored default settings in group {} (MCP)",
                        self.kbd.group() + 1
                    ));
                }
                "copy" => {
                    self.keygroup_clipboard = Some(self.kbd.current_group());
                    crate::log::log(format!(
                        "keygroup: copied group {} settings (MCP)",
                        self.kbd.group() + 1
                    ));
                }
                "paste" => {
                    if let Some(g) = self.keygroup_clipboard {
                        self.kbd.set_current_group(g);
                        self.save_play_state();
                        crate::log::log(format!(
                            "keygroup: pasted settings into group {} (MCP)",
                            self.kbd.group() + 1
                        ));
                    } else {
                        crate::log::log("keyboard: keygroup clipboard is empty (MCP)");
                    }
                }
                other => crate::log::log(format!("keyboard: unknown group op: {other}")),
            }
        }

        // 3) update a group's keyboard state (defaults to current group)
        let has_update = obj.get("octaves").is_some()
            || obj.get("velocities").is_some()
            || obj.get("key_signature").is_some()
            || obj.get("key_sig").is_some();
        if has_update {
            let target = if let Some(g) = obj.get("group").and_then(Value::as_i64) {
                if g >= 1 && (g as usize) <= self.kbd.group_count() {
                    g as usize - 1
                } else {
                    crate::log::log(format!(
                        "keyboard: update group out of range: {g} (1..={})",
                        self.kbd.group_count()
                    ));
                    return;
                }
            } else {
                self.kbd.group()
            };
            let mut g = self
                .kbd
                .groups()
                .get(target)
                .copied()
                .unwrap_or_else(|| self.kbd.current_group());
            if let Some(arr) = obj.get("octaves").and_then(Value::as_array)
                && arr.len() == 2
            {
                if let (Some(l), Some(r)) = (arr[0].as_i64(), arr[1].as_i64()) {
                    g.octaves[0] = l as i32;
                    g.octaves[1] = r as i32;
                }
            }
            if let Some(arr) = obj.get("velocities").and_then(Value::as_array)
                && arr.len() == 2
            {
                if let (Some(l), Some(r)) = (arr[0].as_i64(), arr[1].as_i64()) {
                    g.velocities[0] = l as i32;
                    g.velocities[1] = r as i32;
                }
            }
            if let Some(ks) = obj.get("key_signature").and_then(Value::as_str) {
                if let Some(code) = KEY_CHOICES
                    .iter()
                    .copied()
                    .find(|&c| key_name(c).eq_ignore_ascii_case(ks))
                {
                    g.key_sig = code;
                } else {
                    crate::log::log(format!("keyboard: unknown key_signature: {ks}"));
                }
            } else if let Some(code) = obj.get("key_sig").and_then(Value::as_i64) {
                g.key_sig = code as i32;
            }
            let g = g.clamped();
            if self.kbd.set_group_state(target, g) {
                self.save_play_state();
                crate::log::log(format!(
                    "keygroup: updated group {} (oct {},{} vel {},{} key {}) (MCP)",
                    target + 1,
                    g.octaves[0],
                    g.octaves[1],
                    g.velocities[0],
                    g.velocities[1],
                    key_name(g.key_sig)
                ));
            }
        }
        // publish immediately so a follow-up keyboard_get sees the result
        self.publish_keyboard_snapshot();
    }
}
