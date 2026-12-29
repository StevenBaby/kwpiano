use super::super::*;

use serde_json::Value;

impl kwp {
    pub(crate) fn apply_probe_settings_json(&mut self, ctx: &egui::Context, patch_json: &str) {
        let patch: Value = match serde_json::from_str(patch_json) {
            Ok(v) => v,
            Err(e) => {
                crate::log::log(format!("settings: bad MCP patch JSON: {e}"));
                return;
            }
        };
        if !patch.is_object() {
            crate::log::log("settings: MCP patch must be a JSON object");
            return;
        }
        self.apply_probe_settings(ctx, &patch);
        ctx.request_repaint();
    }

    fn probe_select_midi_input(&mut self, target: &str) {
        let t = target.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("none") {
            self.midi.select_none();
            return;
        }
        let mut found = None;
        if let Ok(idx) = t.parse::<usize>()
            && idx < self.midi.ports.len()
        {
            found = Some(idx);
        }
        if found.is_none() {
            found = self
                .midi
                .ports
                .iter()
                .position(|p| p.name.eq_ignore_ascii_case(t) || p.id.eq_ignore_ascii_case(t));
        }
        if found.is_none() {
            let needle = t.to_lowercase();
            found = self.midi.ports.iter().position(|p| {
                p.name.to_lowercase().contains(&needle) || p.id.to_lowercase().contains(&needle)
            });
        }
        if let Some(idx) = found {
            self.midi.select(idx);
        } else {
            crate::config::update(|c| c.midi_input = Some(t.to_string()));
            self.midi.rescan_async(Some(t));
            crate::log::log(format!("MIDI input: selecting {t} (MCP, async)"));
        }
    }

    fn probe_select_midi_output(&mut self, target: &str) {
        let t = target.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("none") {
            self.midi.select_output_none();
            return;
        }
        let mut found = None;
        if let Ok(idx) = t.parse::<usize>()
            && idx < self.midi.output_ports.len()
        {
            found = Some(idx);
        }
        if found.is_none() {
            found = self
                .midi
                .output_ports
                .iter()
                .position(|p| p.name.eq_ignore_ascii_case(t) || p.id.eq_ignore_ascii_case(t));
        }
        if found.is_none() {
            let needle = t.to_lowercase();
            found = self.midi.output_ports.iter().position(|p| {
                p.name.to_lowercase().contains(&needle) || p.id.to_lowercase().contains(&needle)
            });
        }
        if let Some(idx) = found {
            self.midi.select_output(idx);
        } else {
            crate::config::update(|c| c.midi_output = Some(t.to_string()));
            self.midi.out.set_device(Some(t.to_string()));
            crate::log::log(format!("MIDI output: selecting {t} (MCP)"));
        }
    }

    fn apply_probe_settings(&mut self, ctx: &egui::Context, p: &Value) {
        let s = |k: &str| -> Option<String> {
            p.get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
        };
        let b = |k: &str| -> Option<bool> { p.get(k).and_then(Value::as_bool) };
        let n = |k: &str| -> Option<f64> { p.get(k).and_then(Value::as_f64) };

        if let Some(lang_s) = s("language") {
            match LangPref::from_key(&lang_s) {
                Some(lp) => self.set_lang_pref(lp, ctx),
                None => crate::log::log(format!("settings: unknown language: {lang_s}")),
            }
        }
        if let Some(theme) = s("theme") {
            match theme.to_ascii_lowercase().as_str() {
                "dark" => self.apply_probe_theme(ctx, true),
                "light" => self.apply_probe_theme(ctx, false),
                _ => crate::log::log(format!("settings: unknown theme: {theme} (MCP)")),
            }
        } else if let Some(dark) = b("dark") {
            self.apply_probe_theme(ctx, dark);
        }

        if let Some(v) = n("volume") {
            let v = (v as f32).clamp(0.0, 1.0);
            self.volume = v;
            self.shared.set_master(v);
            crate::config::update(|c| c.volume = Some(v));
            crate::log::log(format!("master volume: {:.1} (MCP)", v * 100.0));
        }
        if let Some(v) = n("reverb") {
            let v = (v as f32).clamp(0.0, 2.0);
            self.reverb = v;
            self.shared.set_reverb_scale(v);
            crate::config::update(|c| c.reverb = Some(v));
            crate::log::log(format!("reverb: {:.1} (MCP)", v * 100.0));
        }

        let mut vst_loading = false;
        if let Some(fav) = s("vst_favorite") {
            let needle = fav.to_lowercase();
            let found = self.vst_favorites.iter().find(|f| {
                f.id.eq_ignore_ascii_case(&fav)
                    || f.name.as_deref().is_some_and(|name| {
                        name.eq_ignore_ascii_case(&fav) || name.to_lowercase().contains(&needle)
                    })
                    || f.path
                        .file_stem()
                        .map(|name| name.to_string_lossy().to_lowercase().contains(&needle))
                        .unwrap_or(false)
            });
            if let Some(f) = found {
                let path = f.path.clone();
                let id = f.id.clone();
                self.load_vst_favorite(&path, &id, true);
                vst_loading = true;
                crate::log::log(format!("vst: loading favourite {} (MCP)", id));
            } else {
                crate::log::log(format!("settings: VST favourite not found: {fav}"));
            }
        }
        if let Some(vp) = s("vst_path") {
            let path = std::path::PathBuf::from(&vp);
            if path.exists() {
                self.load_vst_path(&path, true);
                vst_loading = true;
                crate::log::log(format!("vst: loading {} (MCP)", path.display()));
            } else {
                crate::log::log(format!("settings: VST path not found: {vp}"));
            }
        }
        if let Some(engine) = s("builtin_engine") {
            match BuiltinEngine::from_key(&engine.to_ascii_lowercase()) {
                Some(e) => self.set_builtin_engine(e),
                None => crate::log::log(format!("settings: unknown built-in engine: {engine}")),
            }
        }
        if let Some(preset) = s("preset") {
            match Preset::from_key(&preset.to_ascii_lowercase()) {
                Some(pr) => self.set_preset(pr),
                None => crate::log::log(format!("settings: unknown Prelude preset: {preset}")),
            }
        }
        if let Some(np) = s("nocturne_preset") {
            match NocturnePreset::from_key(&np.to_ascii_lowercase()) {
                Some(pr) => self.set_nocturne_preset(pr),
                None => crate::log::log(format!("settings: unknown Nocturne preset: {np}")),
            }
        }
        if let Some(src) = s("sound_source") {
            match src.to_ascii_lowercase().as_str() {
                "synth" => self.set_source(SoundSource::Synth),
                "gs" => self.set_source(SoundSource::Gs),
                "vst" => {
                    if !vst_loading {
                        if self.shared.vst.has_instance() || self.vst_path.is_some() {
                            self.activate_vst(ctx);
                        } else {
                            crate::log::log("settings: no VST configured (MCP)");
                        }
                    }
                }
                other => crate::log::log(format!("settings: unknown sound source: {other}")),
            }
        }

        if let Some(v) = p.get("midi_input") {
            if let Some(x) = v.as_str() {
                self.probe_select_midi_input(x);
            } else if v.is_null() {
                self.probe_select_midi_input("none");
            }
        }
        if let Some(v) = p.get("midi_output") {
            if let Some(x) = v.as_str() {
                self.probe_select_midi_output(x);
            } else if v.is_null() {
                self.probe_select_midi_output("none");
            }
        }
        if let Some(v) = n("midi_input_channel") {
            let ch = v.round().clamp(0.0, 16.0) as u8;
            self.midi_in_channel = ch;
            crate::midi::set_midi_input_channel(ch);
            crate::config::update(|c| {
                c.midi_input_channel = if ch == 0 { None } else { Some(ch) };
            });
            crate::log::log(format!(
                "MIDI input channel filter: {} (MCP)",
                if ch == 0 {
                    "All".to_string()
                } else {
                    ch.to_string()
                }
            ));
        }
        if let Some(v) = n("midi_output_channel") {
            let shown = v.round().clamp(1.0, 16.0) as u8;
            let wire = shown - 1;
            self.midi_out_channel = wire;
            crate::midi::set_midi_output_channel(wire);
            crate::config::update(|c| c.midi_output_channel = Some(wire));
            crate::log::log(format!("MIDI output channel: {shown} (MCP)"));
        }
        if let Some(on) = b("log_midi_in") {
            self.log_midi_in = on;
            crate::config::update(|c| c.log_midi_in = Some(on));
        }
        if let Some(on) = b("log_midi_out") {
            self.log_midi_out = on;
            crate::config::update(|c| c.log_midi_out = Some(on));
        }
        if b("log_midi_in").is_some() || b("log_midi_out").is_some() {
            crate::midi::set_midi_log_enabled(self.log_midi_in, self.log_midi_out);
            crate::log::log(format!(
                "MIDI logs: in={} out={} (MCP)",
                self.log_midi_in, self.log_midi_out
            ));
        }

        if let Some(on) = b("qwerty") {
            self.qwerty_enabled = on;
            self.kbd.set_enabled(on);
            crate::config::update(|c| c.qwerty = Some(on));
            crate::log::log(format!("computer keyboard input: {on} (MCP)"));
        }
        if let Some(on) = b("block_system_hotkeys") {
            self.block_system_hotkeys = on;
            self.kbd.set_block_system_hotkeys(on);
            crate::config::update(|c| c.block_system_hotkeys = Some(on));
            crate::log::log(format!("block system hotkeys: {on} (MCP)"));
        }
        if let Some(on) = b("background_play") {
            self.background_play = on;
            self.kbd.set_background_play(on);
            crate::config::update(|c| c.background_play = Some(on));
            crate::log::log(format!("background play: {on} (MCP)"));
        }
        if let Some(on) = b("show_splash") {
            self.show_splash = on;
            crate::config::update(|c| c.show_splash = Some(on));
            crate::log::log(format!("splash screen preference: {on} (MCP)"));
        }
        if let Some(on) = b("close_to_tray") {
            self.close_to_tray = on;
            crate::config::update(|c| c.close_to_tray = Some(on));
            crate::log::log(format!("close to tray: {on} (MCP)"));
        }
        if let Some(on) = b("show_tray_icon") {
            self.show_tray_icon = on;
            crate::config::update(|c| c.show_tray_icon = Some(on));
            super::super::tray::set_visible(on);
            crate::log::log(format!("tray icon visible: {on} (MCP)"));
        }
        if let Some(on) = b("allow_multiple_instances") {
            self.allow_multiple_instances = on;
            crate::config::update(|c| c.allow_multiple_instances = Some(on));
            crate::log::log(format!("allow multiple instances: {on} (MCP)"));
        }
        if let Some(on) = b("sustain_blink") {
            self.sustain_blink = on;
            crate::config::update(|c| c.sustain_blink = Some(on));
            crate::log::log(format!("sustain blink: {on} (MCP)"));
        }
        if let Some(v) = n("active_note_decay") {
            let secs = (v as f32).clamp(0.2, 10.0);
            self.active_note_decay = secs;
            crate::config::update(|c| c.active_note_decay = Some(secs));
            crate::log::log(format!("active note decay: {secs:.1}s (MCP)"));
        }
        if let Some(v) = n("active_chord_decay") {
            let secs = (v as f32).clamp(0.2, 10.0);
            self.active_chord_decay = secs;
            crate::config::update(|c| c.active_chord_decay = Some(secs));
            crate::log::log(format!("active chord decay: {secs:.1}s (MCP)"));
        }
        if let Some(on) = b("show_log") {
            self.show_log = on;
            if on {
                self.center_log = true;
            }
        }
        if let Some(on) = b("context_menu_terminal") {
            self.context_menu_terminal = on;
            crate::config::update(|c| c.context_menu_terminal = Some(on));
            crate::log::log(format!("context menu terminal: {on} (MCP)"));
        }
        if let Some(on) = b("show_stage") {
            if on {
                self.show_stage = true;
                crate::config::update(|c| c.show_stage = Some(true));
                crate::log::log("stage card visible (MCP)");
            } else {
                crate::config::update(|c| c.show_stage = Some(false));
                self.show_stage = false;
                crate::log::log("stage card hidden (MCP)");
            }
        }
        if let Some(on) = b("show_layout") {
            self.show_layout = on;
            self.pending_fit = true;
            crate::config::update(|c| c.show_layout = Some(on));
            crate::log::log(format!("keyboard layout visible: {on} (MCP)"));
        }
        if let Some(on) = b("show_piano") {
            self.show_piano = on;
            self.pending_fit = true;
            crate::config::update(|c| c.show_piano = Some(on));
            crate::log::log(format!("piano visible: {on} (MCP)"));
        }
        if let Some(on) = b("show_staff") {
            self.show_staff = on;
            crate::config::update(|c| c.show_staff = Some(on));
            crate::log::log(format!("staff visible: {on} (MCP)"));
        }
        for (key, kind) in [
            ("piano_aspect_lock", CardKind::Piano),
            ("stage_aspect_lock", CardKind::Stage),
            ("layout_aspect_lock", CardKind::Layout),
            ("staff_aspect_lock", CardKind::Staff),
        ] {
            if let Some(on) = b(key) {
                let st = self.card_state_mut(kind);
                st.aspect_lock = on;
                if on {
                    st.aspect = None;
                }
                self.persist_card_sizes();
                crate::log::log(format!("{} aspect lock: {on} (MCP)", kind.key()));
            }
        }
        if let Some(q) = s("graphics_quality") {
            match q.to_ascii_lowercase().as_str() {
                "high" | "medium" | "low" => {
                    let quality = GraphicsQuality::from_key(Some(&q.to_ascii_lowercase()));
                    self.graphics_quality = quality;
                    crate::config::update(|c| c.graphics_quality = Some(quality.key().to_string()));
                    crate::log::log(format!("graphics quality: {} (MCP)", quality.key()));
                }
                _ => crate::log::log(format!("settings: unknown graphics_quality: {q}")),
            }
        }
        if let Some(v) = p.get("ui_scale") {
            let opt = if v.is_null() {
                Some(None)
            } else {
                v.as_f64().map(|x| {
                    if x <= 0.0 {
                        None
                    } else {
                        Some((x as f32).clamp(0.72, 2.6))
                    }
                })
            };
            if let Some(opt) = opt {
                self.ui_scale_pref = opt;
                crate::config::update(|c| c.ui_scale = opt);
                crate::log::log(match opt {
                    Some(v) => format!("ui scale: {:.0}% (MCP)", v * 100.0),
                    None => "ui scale: auto (MCP)".to_string(),
                });
            }
        }
        if let Some(g) = s("render_gpu") {
            let lower = g.to_ascii_lowercase();
            if lower == "auto"
                || lower == "discrete"
                || lower == "wgpu"
                || lower.starts_with("adapter:")
            {
                self.render_gpu = RenderGpu::from_key(Some(&lower));
                let key = self.render_gpu.key();
                crate::config::update(|c| c.render_gpu = Some(key.clone()));
                crate::log::log(format!(
                    "render gpu preference: {key} (MCP, restart to apply)"
                ));
            } else {
                crate::log::log(format!("settings: unknown render_gpu: {g}"));
            }
        }
        if let Some(layout) = s("keyboard_layout") {
            if layout.eq_ignore_ascii_case("none") {
                self.show_layout = false;
                self.pending_fit = true;
                crate::config::update(|c| c.show_layout = Some(false));
                crate::log::log("keyboard layout: None (MCP)");
            } else if let Some(k) = KeyboardLayout::from_key(&layout.to_ascii_lowercase()) {
                self.layout_kind = k;
                self.show_layout = true;
                self.pending_fit = true;
                crate::config::update(|c| {
                    c.keyboard_layout = Some(k.key().to_string());
                    c.show_layout = Some(true);
                });
                crate::log::log(format!("keyboard layout: {} (MCP)", k.key()));
            } else {
                crate::log::log(format!("settings: unknown keyboard_layout: {layout}"));
            }
        }
        if let Some(name) = s("keymap") {
            if self
                .keymaps
                .iter()
                .any(|m| m.name.eq_ignore_ascii_case(&name))
            {
                self.apply_keymap(&name);
                crate::log::log(format!("keymap: {name} (MCP)"));
            } else {
                crate::log::log(format!("settings: keymap not found: {name}"));
            }
        }
        if let Some(view) = s("piano_view") {
            if view.eq_ignore_ascii_case("none") {
                self.show_piano = false;
                self.pending_fit = true;
                crate::config::update(|c| c.show_piano = Some(false));
                crate::log::log("piano view: None (MCP)");
            } else if view.eq_ignore_ascii_case("flat") || view.eq_ignore_ascii_case("3d") {
                let v = PianoView::from_key(Some(&view.to_ascii_lowercase()));
                self.piano_view = v;
                self.show_piano = true;
                self.pending_fit = true;
                crate::config::update(|c| {
                    c.piano_view = Some(v.key().to_string());
                    c.show_piano = Some(true);
                });
                crate::log::log(format!("piano view: {} (MCP)", v.key()));
            } else {
                crate::log::log(format!("settings: unknown piano_view: {view}"));
            }
        }
        if let Some(style) = s("key_label_style") {
            match KeyLabelStyle::from_key(&style.to_ascii_lowercase()) {
                Some(st) => {
                    self.label_style = st;
                    crate::config::update(|c| c.key_label_style = Some(st.key().to_string()));
                    crate::log::log(format!("key label style: {} (MCP)", st.key()));
                }
                None => crate::log::log(format!("settings: unknown key_label_style: {style}")),
            }
        }
        if let Some(style) = s("active_note_style") {
            match KeyLabelStyle::from_key(&style.to_ascii_lowercase()) {
                Some(st) => {
                    self.active_note_style = st;
                    crate::config::update(|c| c.active_note_style = Some(st.key().to_string()));
                    crate::log::log(format!("active note style: {} (MCP)", st.key()));
                }
                None => crate::log::log(format!("settings: unknown active_note_style: {style}")),
            }
        }
        if let Some(style) = s("chord_display_style") {
            match style.to_ascii_lowercase().as_str() {
                "name" => {
                    self.chord_display_degree = false;
                    crate::config::update(|c| c.chord_display_style = Some("name".to_string()));
                    crate::log::log("chord display style: name (MCP)");
                }
                "degree" => {
                    self.chord_display_degree = true;
                    crate::config::update(|c| c.chord_display_style = Some("degree".to_string()));
                    crate::log::log("chord display style: degree (MCP)");
                }
                _ => crate::log::log(format!("settings: unknown chord_display_style: {style}")),
            }
        }
        if let Some(ks) = s("key_signature") {
            if let Some(code) = KEY_CHOICES
                .iter()
                .copied()
                .find(|&c| key_name(c).eq_ignore_ascii_case(&ks))
            {
                if self.kbd.set_key_sig(code) {
                    self.save_play_state();
                }
                crate::log::log(format!("key signature: {} (MCP)", key_name(code)));
            } else {
                crate::log::log(format!("settings: unknown key_signature: {ks}"));
            }
        }
        let mut play_changed = false;
        if let Some(v) = n("octave_left") {
            play_changed |= self.kbd.set_octave(0, v.round() as i32);
        }
        if let Some(v) = n("octave_right") {
            play_changed |= self.kbd.set_octave(1, v.round() as i32);
        }
        if let Some(v) = n("velocity_left") {
            play_changed |= self.kbd.set_velocity(0, v.round() as i32);
        }
        if let Some(v) = n("velocity_right") {
            play_changed |= self.kbd.set_velocity(1, v.round() as i32);
        }
        if play_changed {
            self.save_play_state();
            crate::log::log("play state updated (MCP)");
        }
        if let Some(arr) = p.get("hand_channels").and_then(Value::as_array)
            && arr.len() == 2
        {
            let l = arr[0].as_u64().map(|v| v.min(1) as u8);
            let r = arr[1].as_u64().map(|v| v.min(1) as u8);
            let mut changed = false;
            if let Some(l) = l {
                changed |= self.kbd.set_hand_channel(0, l);
            }
            if let Some(r) = r {
                changed |= self.kbd.set_hand_channel(1, r);
            }
            if changed {
                self.save_play_state();
                crate::log::log(format!(
                    "hand channels: L={} R={} (MCP)",
                    self.kbd.hand_channels()[0],
                    self.kbd.hand_channels()[1]
                ));
            }
        }
        if let Some(on) = b("sustain_latch") {
            self.kbd.set_sustain_latch(on);
            crate::config::update(|c| c.sustain_latch = Some(on));
            crate::log::log(format!("sustain latch: {on} (MCP)"));
        }
        if b("reload_keymaps") == Some(true) {
            self.reload_keymaps();
            crate::log::log("keymaps reloaded (MCP)");
        }

        let mut tuning_a4 = self.engine_a4;
        let mut tuning_temp = self.engine_temperament;
        let mut tuning_touched = false;
        if let Some(v) = n("engine_a4") {
            tuning_a4 = (v as f32).clamp(415.0, 466.0);
            tuning_touched = true;
        }
        if let Some(t) = s("engine_temperament") {
            match Temperament::from_key(&t.to_ascii_lowercase()) {
                Some(temp) => {
                    tuning_temp = temp;
                    tuning_touched = true;
                }
                None => crate::log::log(format!("settings: unknown engine_temperament: {t}")),
            }
        }
        if tuning_touched {
            self.apply_engine_tuning(tuning_a4, tuning_temp, true, true);
        }

        if let Some(on) = b("auto_play_on_open") {
            self.auto_play_on_open = on;
            crate::config::update(|c| c.auto_play_on_open = Some(on));
            crate::log::log(format!("file settings: auto-play on open {on} (MCP)"));
        }
        if let Some(on) = b("show_save_button") {
            self.show_save_button = on;
            crate::config::update(|c| c.show_save_button = Some(on));
            crate::log::log(format!("file settings: show save button {on} (MCP)"));
        }
        if let Some(on) = b("show_save_as_button") {
            self.show_save_as_button = on;
            crate::config::update(|c| c.show_save_as_button = Some(on));
            crate::log::log(format!("file settings: show save as button {on} (MCP)"));
        }
        if let Some(on) = b("loop_playback") {
            crate::song::set_loop_enabled(on);
            crate::config::update(|c| c.loop_playback = Some(on));
            crate::log::log(format!("song: loop playback {on} (MCP)"));
        }
        if let Some(v) = n("playback_speed") {
            let rate = (v as f32).clamp(0.25, 4.0);
            crate::song::set_playback_speed(rate);
            crate::config::update(|c| c.playback_speed = Some(rate));
            crate::log::log(format!("song: playback rate {rate:.2}x (MCP)"));
        }
        if let Some(dir) = s("last_song_dir") {
            crate::config::update(|c| c.last_song_dir = Some(dir));
        }
        if let Some(host) = s("mcp_host") {
            crate::config::update(|c| c.mcp_host = Some(host.clone()));
            crate::log::log(format!("mcp: host = {host} (MCP, restart to apply)"));
        }
        if let Some(port) = n("mcp_port") {
            let port = port.round().clamp(0.0, 65535.0) as u16;
            crate::config::update(|c| c.mcp_port = Some(port));
            crate::log::log(format!("mcp: port = {port} (MCP, restart to apply)"));
        }

        if let Some(api) = s("audio_api") {
            match api.to_ascii_uppercase().as_str() {
                "WASAPI" => {
                    self.audio.switch_wasapi(self.wasapi_exclusive, self.preset);
                    self.save_audio_choice();
                    crate::log::log("audio output: WASAPI (MCP)");
                }
                "ASIO" => {
                    if self
                        .audio
                        .hosts
                        .iter()
                        .any(|h| h.api == crate::audio::API_ASIO)
                    {
                        self.audio.switch_asio(self.preset);
                        self.save_audio_choice();
                        crate::log::log("audio output: ASIO (MCP)");
                    } else {
                        crate::log::log("settings: ASIO output host unavailable (MCP)");
                    }
                }
                other => crate::log::log(format!("settings: unknown audio_api: {other}")),
            }
        }
        if let Some(mode) = s("wasapi_mode") {
            match mode.to_ascii_lowercase().as_str() {
                "shared" => {
                    self.wasapi_exclusive = false;
                    if matches!(
                        self.audio.api(),
                        Some(crate::audio::API_WASAPI | crate::audio::API_WASAPI_EX)
                    ) {
                        self.audio.switch_wasapi(false, self.preset);
                    }
                    self.save_audio_choice();
                    crate::log::log("audio output: WASAPI shared (MCP)");
                }
                "exclusive" => {
                    self.wasapi_exclusive = true;
                    if matches!(
                        self.audio.api(),
                        Some(crate::audio::API_WASAPI | crate::audio::API_WASAPI_EX)
                    ) {
                        self.audio.switch_wasapi(true, self.preset);
                    }
                    self.save_audio_choice();
                    crate::log::log("audio output: WASAPI exclusive (MCP)");
                }
                other => crate::log::log(format!("settings: unknown wasapi_mode: {other}")),
            }
        }
        if let Some(dev) = s("audio_device") {
            let mut found = None;
            if let Some(h) = self.audio.hosts.get(self.audio.host_idx) {
                if let Ok(idx) = dev.parse::<usize>()
                    && idx < h.devices.len()
                {
                    found = Some(idx);
                }
                if found.is_none() {
                    found = h.devices.iter().position(|d| {
                        d.name.eq_ignore_ascii_case(&dev) || d.id.eq_ignore_ascii_case(&dev)
                    });
                }
                if found.is_none() {
                    let needle = dev.to_lowercase();
                    found = h.devices.iter().position(|d| {
                        d.name.to_lowercase().contains(&needle)
                            || d.id.to_lowercase().contains(&needle)
                    });
                }
            }
            if let Some(idx) = found {
                self.audio.switch_device(idx, self.preset);
                self.save_audio_choice();
                crate::log::log(format!("audio output device: {dev} (MCP)"));
            } else {
                crate::log::log(format!("settings: audio device not found: {dev}"));
            }
        }
    }
}
