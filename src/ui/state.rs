use super::*;

impl kwp {
    // ----- input -------------------------------------------------------------

    pub(super) fn send(&mut self, msg: SynthMsg) {
        self.shared.send(msg);
        self.last_input = Instant::now();
    }

    pub(super) fn save_audio_choice(&self) {
        let api = self.audio.api().map(str::to_string);
        let dev = self.audio.device().map(|d| d.id.clone());
        let (host, mode) = match api.as_deref() {
            Some(crate::audio::API_WASAPI) => ("WASAPI".to_string(), "shared".to_string()),
            Some(crate::audio::API_WASAPI_EX) => ("WASAPI".to_string(), "exclusive".to_string()),
            Some(other) => (
                other.to_string(),
                if self.wasapi_exclusive {
                    "exclusive"
                } else {
                    "shared"
                }
                .to_string(),
            ),
            None => return,
        };
        crate::config::update(|c| {
            c.audio_host = Some(host);
            c.wasapi_mode = Some(mode);
            c.audio_device = dev;
        });
    }

    /// Switch light/dark theme from an external (MCP) action, remembering it in config.
    pub(super) fn apply_probe_theme(&mut self, ctx: &egui::Context, dark: bool) {
        let changed = self.dark != dark;
        self.dark = dark;
        ctx.set_theme(if dark {
            egui::ThemePreference::Dark
        } else {
            egui::ThemePreference::Light
        });
        crate::config::update(|c| c.theme = Some(if dark { "dark" } else { "light" }.to_string()));
        if changed {
            crate::log::log(format!(
                "theme: set {} (MCP)",
                if dark { "dark" } else { "light" }
            ));
        }
        ctx.request_repaint();
    }

    /// Apply generic probe input actions (MCP MIDI / computer-keyboard control).
    pub(super) fn handle_probe_input(&mut self, action: crate::probe::Action) {
        use crate::probe::Action;
        match action {
            Action::NoteOn { note, vel } => {
                self.ui_note_on_src(note, vel.max(1), "MCP");
            }
            Action::NoteOff { note } => {
                self.ui_note_off_src(note, "MCP");
            }
            Action::Sustain(on) => {
                self.send(SynthMsg::Sustain(on));
            }
            Action::AllNotesOff => {
                let keys: Vec<u16> = self.probe_key_notes.keys().copied().collect();
                for vk in keys {
                    if let Some((n, ch)) = self.probe_key_notes.remove(&vk) {
                        self.ui_note_off_src_ch(n, "MCP keyboard", ch);
                    }
                }
                self.send(SynthMsg::AllNotesOff);
            }
            Action::AllSoundOff => {
                self.probe_key_notes.clear();
                self.send(SynthMsg::AllSoundOff);
            }
            Action::KeyDown(vk) => self.probe_key_down(vk),
            Action::KeyUp(vk) => self.probe_key_up(vk),
            Action::MidiControl { cc, val } => {
                self.send(SynthMsg::ControlChange {
                    cc: cc & 0x7f,
                    val: val & 0x7f,
                });
            }
            Action::MidiPitchBend { value } => {
                let semis = ((value.min(16383) as f32 - 8192.0) / 8191.0) * 2.0;
                self.send(SynthMsg::PitchBend(semis));
            }
            Action::SongOpen { path, autoplay } => {
                let path = std::path::PathBuf::from(&path);
                if let Some(parent) = path.parent() {
                    crate::config::update(|c| {
                        c.last_song_dir = Some(parent.to_string_lossy().to_string());
                    });
                }
                if autoplay {
                    self.song_open_play(&path);
                } else {
                    self.apply_song_initial_keyboard(&path);
                    if let Err(e) = crate::song::load_playback(&path, self.shared.clone()) {
                        crate::log::log(format!("song: load failed: {e}"));
                    }
                }
            }
            Action::DropFiles { paths } => {
                let paths = paths
                    .into_iter()
                    .map(std::path::PathBuf::from)
                    .collect::<Vec<_>>();
                self.handle_dropped_paths(paths);
            }
            Action::SongPlay => {
                if crate::song::is_paused() {
                    let _ = crate::song::toggle_pause(&self.shared);
                } else if !crate::song::is_playing()
                    && let Some((path, _, _)) = crate::song::last_song()
                {
                    self.song_play(&path);
                }
            }
            Action::SongPause => {
                if crate::song::is_playing() && !crate::song::is_paused() {
                    let _ = crate::song::toggle_pause(&self.shared);
                }
            }
            Action::SongStop => {
                crate::song::stop_playback(&self.shared);
            }
            Action::SongSeek { position_ms } => {
                if let Err(e) = crate::song::seek_playback(position_ms as f64, &self.shared) {
                    crate::log::log(format!("song: seek failed: {e}"));
                }
            }
            Action::SongClose => {
                crate::song::close_song(&self.shared);
            }
            Action::Window { .. }
            | Action::ThemeSet { .. }
            | Action::ThemeToggle
            | Action::MidiRefresh
            | Action::SettingsApply { .. }
            | Action::KeyboardApply { .. }
            | Action::RuntimeApply { .. }
            | Action::CardSizesApply { .. } => {}
        }
    }

    fn probe_key_down(&mut self, vk: u16) {
        if self.probe_key_notes.contains_key(&vk) {
            return;
        }
        if let Some(f) = self.keymap.func(vk) {
            if f.kind == crate::keymap::FuncKind::Sustain {
                self.send(SynthMsg::Sustain(true));
            } else {
                self.apply_key_func(f);
            }
            return;
        }
        let Some((off, ch)) = self.keymap.note_info(vk) else {
            return;
        };
        let hand = ch as usize;
        let mapped = if hand < 2 {
            self.kbd.hand_channels()[hand].min(1) as usize
        } else {
            hand.min(1)
        };
        let ch_id = if mapped == 0 {
            crate::synth::channel_notes::LEFT_HAND_CHANNEL
        } else {
            crate::synth::channel_notes::RIGHT_HAND_CHANNEL
        };
        let key_code = self.kbd.key_sig();
        let key_semi = crate::keys::key_sig_semitone(key_code);
        let n = 60 + self.kbd.octave(mapped) * 12 + off + key_semi;
        if !(NOTE_MIN as i32..=NOTE_MAX as i32).contains(&n) {
            return;
        }
        let vel = self.kbd.velocity(mapped).clamp(1, 127) as u8;
        self.probe_key_notes.insert(vk, (n as u8, ch_id));
        self.ui_note_on_src_ch(n as u8, vel, "MCP keyboard", ch_id);
    }

    fn probe_key_up(&mut self, vk: u16) {
        if let Some((n, ch)) = self.probe_key_notes.remove(&vk) {
            self.ui_note_off_src_ch(n, "MCP keyboard", ch);
        } else if let Some(f) = self.keymap.func(vk)
            && f.kind == crate::keymap::FuncKind::Sustain
        {
            self.send(SynthMsg::Sustain(false));
        }
    }

    pub(super) fn ui_note_on_src(&mut self, note: u8, vel: u8, source: &str) {
        self.ui_note_on_src_ch(
            note,
            vel,
            source,
            crate::synth::channel_notes::MIDI_INPUT_CHANNEL,
        );
    }

    pub(super) fn ui_note_on_src_ch(&mut self, note: u8, vel: u8, source: &str, channel: i8) {
        if !(NOTE_MIN..=NOTE_MAX).contains(&note) {
            return;
        }
        crate::synth::channel_notes::note_on(channel, note);
        let msg = SynthMsg::NoteOn { note, vel };
        crate::midi::log_input_msg(source, msg, None, None);
        self.send(msg);
    }

    pub(super) fn ui_note_off_src(&mut self, note: u8, source: &str) {
        self.ui_note_off_src_ch(
            note,
            source,
            crate::synth::channel_notes::MIDI_INPUT_CHANNEL,
        );
    }

    pub(super) fn ui_note_off_src_ch(&mut self, note: u8, source: &str, channel: i8) {
        crate::synth::channel_notes::note_off(channel, note);
        let msg = SynthMsg::NoteOff { note };
        crate::midi::log_input_msg(source, msg, None, None);
        self.send(msg);
    }

    /// Apply a function-key action triggered by clicking an on-screen keycap
    /// (physical keys do the same inside the keyboard polling thread).
    pub(super) fn apply_key_func(&mut self, f: KeyFunc) {
        let changed = match f.kind {
            FuncKind::KeyUp => self.kbd.adjust_key_sig(f.step),
            FuncKind::KeyDown => self.kbd.adjust_key_sig(-f.step),
            FuncKind::OctUp => self.kbd.adjust_octave(f.ch as usize, f.step),
            FuncKind::OctDown => self.kbd.adjust_octave(f.ch as usize, -f.step),
            FuncKind::VelUp => self.kbd.adjust_velocity(f.ch as usize, f.step),
            FuncKind::VelDown => self.kbd.adjust_velocity(f.ch as usize, -f.step),
            FuncKind::GroupUp => self.kbd.adjust_group(f.step),
            FuncKind::GroupDown => self.kbd.adjust_group(-f.step),
            FuncKind::GroupSet => self.kbd.set_group(f.step.max(0) as usize),
            // Transport function keys are handled by the keyboard thread's
            // KeyAction events; direct on-screen clicks toggle them here.
            FuncKind::Play => {
                if crate::song::is_paused() {
                    let _ = crate::song::toggle_pause(&self.shared);
                } else if !crate::song::is_playing()
                    && let Some((path, _, _)) = crate::song::last_song()
                {
                    let _ = crate::song::replay_playback(&path, self.shared.clone());
                }
                false
            }
            FuncKind::Pause => {
                if crate::song::is_playing() {
                    let _ = crate::song::toggle_pause(&self.shared);
                }
                false
            }
            FuncKind::Record => {
                if crate::song::is_recording() {
                    self.song_stop_recording_and_save();
                } else {
                    if crate::song::is_playing() {
                        crate::song::stop_playback(&self.shared);
                    }
                    crate::song::start_recording();
                    crate::log::log("song: recording started (keymap key)");
                }
                false
            }
            FuncKind::Stop => {
                if crate::song::is_recording() {
                    self.song_stop_recording_and_save();
                } else if crate::song::is_playing() {
                    crate::song::stop_playback(&self.shared);
                }
                false
            }
            FuncKind::PlayPause => {
                if crate::song::is_playing() || crate::song::is_paused() {
                    let _ = crate::song::toggle_pause(&self.shared);
                } else if let Some((path, _, _)) = crate::song::last_song() {
                    let _ = crate::song::replay_playback(&path, self.shared.clone());
                }
                false
            }
            FuncKind::RecordStop => {
                if crate::song::is_recording() {
                    self.song_stop_recording_and_save();
                } else {
                    if crate::song::is_playing() {
                        crate::song::stop_playback(&self.shared);
                    }
                    crate::song::start_recording();
                    crate::log::log("song: recording started (keymap key)");
                }
                false
            }
            FuncKind::Sustain => false,
            FuncKind::SustainSwitch => {
                let on = !self.kbd.sustain_latched();
                self.kbd.set_sustain_latch(on);
                crate::log::log(format!("sustain switch: {}", if on { "on" } else { "off" }));
                false
            }
        };
        if changed {
            self.save_play_state();
        }
    }

    /// Persist the per-hand octave / velocity state (all live setting groups)
    /// and log the current group.
    pub(super) fn save_play_state(&mut self) {
        let o = [self.kbd.octave(0), self.kbd.octave(1)];
        let v = [
            self.kbd.velocity(0).clamp(0, 127),
            self.kbd.velocity(1).clamp(0, 127),
        ];
        let key = key_name(self.kbd.key_sig());
        let groups = self.kbd.groups();
        let current = self.kbd.group();
        let saved: Vec<crate::config::PlayGroupConfig> = groups
            .iter()
            .map(|g| crate::config::PlayGroupConfig {
                octave_left: g.octaves[0],
                octave_right: g.octaves[1],
                velocity_left: g.velocities[0],
                velocity_right: g.velocities[1],
                key_signature: Some(key_name(g.key_sig).to_string()),
                channels: (0..crate::keys::CHANNELS)
                    .map(|ch| crate::config::PlayChannelConfig {
                        octave: g.octaves[ch],
                        velocity: g.velocities[ch],
                    })
                    .collect(),
            })
            .collect();
        crate::config::update(|c| {
            c.octave_left = Some(o[0]);
            c.octave_right = Some(o[1]);
            c.velocity_left = Some(v[0]);
            c.velocity_right = Some(v[1]);
            c.key_signature = Some(key.to_string());
            c.play_groups = Some(saved);
            c.play_group = Some(current);
            let hands = self.kbd.hand_channels();
            c.hand_channels = Some(vec![hands[0], hands[1]]);
        });
        crate::log::log(format!(
            "play state: group {}/{} · key {} · octaves L/R {:+}/{:+} · velocities L/R {}/{}",
            current + 1,
            self.kbd.group_count(),
            key,
            o[0],
            o[1],
            v[0],
            v[1]
        ));
    }

    pub(super) fn set_lang_pref(&mut self, lp: LangPref, ctx: &egui::Context) {
        if lp == self.lang_pref {
            return;
        }
        self.lang_pref = lp;
        self.lang = lp.resolve();
        self.cjk_font_rx = None;
        self.cjk_font_pending = self.lang != UiLang::Zh;
        install_fonts_for_lang(ctx, self.lang);
        crate::config::update(|c| c.language = Some(lp.key().to_string()));
        crate::log::log(format!(
            "language: {} -> {}",
            lp.key(),
            match self.lang {
                UiLang::Zh => "zh",
                UiLang::En => "en",
            }
        ));
    }

    /// After the first frame, install the CJK fallback font that was built on
    /// a background thread for non-Chinese UI (keeps first-frame time low).
    pub(super) fn poll_late_cjk_font(&mut self, ctx: &egui::Context) {
        if self.cjk_font_pending {
            // Start the background read only after the first frame has been
            // painted/presented, so it does not compete with first-frame work.
            self.cjk_font_pending = false;
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let fonts = build_fonts(true);
                let _ = tx.send(fonts);
            });
            self.cjk_font_rx = Some(rx);
            return;
        }
        let Some(rx) = self.cjk_font_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(fonts) => {
                self.cjk_font_rx = None;
                ctx.set_fonts(fonts);
                crate::log::log("fonts: late CJK fallback installed after first frame");
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.cjk_font_rx = None;
            }
        }
    }

    pub(super) fn source(&self) -> SoundSource {
        if self.source_gs {
            SoundSource::Gs
        } else if self.source_vst {
            SoundSource::Vst
        } else {
            SoundSource::Synth
        }
    }

    pub(super) fn apply_keymap(&mut self, name: &str) {
        let Some(m) = self
            .keymaps
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(name))
            .cloned()
        else {
            return;
        };
        self.keymap = m.clone();
        self.kbd.set_keymap(m);
        crate::config::update(|c| c.keymap = Some(name.to_string()));
    }

    pub(super) fn reload_keymaps(&mut self) {
        self.keymaps = keymap::available_maps();
        let cur = self.keymap.name.clone();
        let next = self
            .keymaps
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(&cur))
            .cloned()
            .or_else(|| keymap::pick_map(&self.keymaps, None).cloned())
            .unwrap_or_else(keymap::kwpiano_map);
        let name = next.name.clone();
        self.keymap = next.clone();
        self.kbd.set_keymap(next);
        crate::config::update(|c| c.keymap = Some(name));
        crate::log::log(format!(
            "keymaps reloaded: {} available ({})",
            self.keymaps.len(),
            self.keymaps
                .iter()
                .map(|m| m.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }

    pub(super) fn active_nocturne_model(&self) -> PianoModel {
        let mut model = if self.nocturne_preset == NocturnePreset::Custom {
            self.nocturne_custom_model
        } else {
            crate::engine::nocturne::presets::factory(self.nocturne_preset)
        };
        // Global Engine tab tuning overrides the per-model A4/temperament.
        model.a4 = self.engine_a4 as f64;
        model.temperament = self.engine_temperament.nocturne_law();
        model
    }

    /// Select which built-in engine plays (also leaves VST/GS sources).
    pub(super) fn set_builtin_engine(&mut self, engine: BuiltinEngine) {
        if self.builtin_engine == engine {
            return;
        }
        if self.source_gs || self.source_vst {
            self.set_source(SoundSource::Synth);
        }
        self.builtin_engine = engine;
        self.shared.set_builtin_engine(engine);
        match engine {
            BuiltinEngine::Nocturne => {
                self.shared.set_nocturne_model(self.active_nocturne_model());
            }
            BuiltinEngine::Prelude => {}
        }
        self.shared.resync_sustain();
        crate::config::update(|c| c.builtin_engine = Some(engine.key().to_string()));
        crate::log::log(format!("built-in engine: {}", engine.key()));
    }

    /// Select a Nocturne factory preset (switching the engine/source as needed).
    pub(super) fn set_nocturne_preset(&mut self, p: NocturnePreset) {
        if self.source_gs || self.source_vst {
            self.set_source(SoundSource::Synth);
        }
        let changed_preset = self.nocturne_preset != p || self.nocturne_user_active.is_some();
        self.nocturne_preset = p;
        self.nocturne_user_active = None;
        if self.builtin_engine != BuiltinEngine::Nocturne {
            self.set_builtin_engine(BuiltinEngine::Nocturne);
        } else if changed_preset {
            self.shared.set_nocturne_model(self.active_nocturne_model());
        }
        self.shared.resync_sustain();
        crate::config::update(|c| {
            c.nocturne_preset = Some(p.key().to_string());
            c.nocturne_user_model = None;
        });
        crate::log::log(format!("nocturne preset: {}", p.key()));
    }

    pub(super) fn set_preset(&mut self, p: Preset) {
        if self.source_gs || self.source_vst {
            self.set_source(SoundSource::Synth);
        }
        if self.builtin_engine != BuiltinEngine::Prelude {
            self.set_builtin_engine(BuiltinEngine::Prelude);
        }
        let was_user = self.prelude_user_active.take();
        if p == self.preset && was_user.is_none() {
            return;
        }
        self.preset = p;
        self.shared.send(SynthMsg::SetPreset(p));
        crate::config::update(|c| {
            c.preset = Some(p.key().to_string());
            c.prelude_user_model = None;
        });
        crate::log::log(format!("preset: {}", preset_name(p, UiLang::En)));
    }

    /// Deferred startup IO, run only after the first frame has been presented:
    /// frame 2 reloads user keymaps from disk and opens the MIDI input, frame 3
    /// enumerates audio hosts and starts the output stream.
    pub(super) fn poll_deferred_io(&mut self, ctx: &egui::Context) {
        match self.io_stage {
            IoStage::WaitFirstFrame => {
                if !self.first_frame {
                    return;
                }
                let t_maps = Instant::now();
                self.keymaps = keymap::available_maps();
                let want = self
                    .saved_keymap_name
                    .clone()
                    .unwrap_or_else(|| self.keymap.name.clone());
                if let Some(m) = keymap::pick_map(&self.keymaps, Some(&want)).cloned() {
                    // Only hot-swap the polling thread when the map really
                    // changed; a swap resets the hands' velocities to the map
                    // defaults, which must not clobber the saved values when
                    // the reloaded map is identical to the bundled one.
                    let differs = m.notes != self.keymap.notes
                        || m.funcs != self.keymap.funcs
                        || m.base_vel != self.keymap.base_vel;
                    self.keymap = m.clone();
                    if differs {
                        self.kbd.set_keymap(m);
                    }
                }
                if want != self.keymap.name {
                    crate::config::update(|c| c.keymap = Some(self.keymap.name.clone()));
                }
                crate::log::log(format!(
                    "deferred: reloading user keymaps -> available={} · active={}",
                    self.keymaps.len(),
                    self.keymap.name
                ));
                crate::log::log(format!(
                    "deferred keymaps ready: {:.1} ms after start (took {:.2} ms, MIDI scans in background)",
                    self.started.elapsed().as_secs_f64() * 1000.0,
                    t_maps.elapsed().as_secs_f64() * 1000.0
                ));
                self.io_stage = IoStage::Audio;
                ctx.request_repaint();
            }
            IoStage::Audio => {
                crate::log::log(format!(
                    "deferred: starting audio engine ({:.1} ms after start)",
                    self.started.elapsed().as_secs_f64() * 1000.0
                ));
                let t_audio = Instant::now();
                self.audio.init(
                    self.preset,
                    self.saved_audio_host.as_deref(),
                    self.saved_audio_device.as_deref(),
                );
                crate::log::log(format!(
                    "audio ready: {:.1} ms after start (deferred init took {:.2} ms)",
                    self.started.elapsed().as_secs_f64() * 1000.0,
                    t_audio.elapsed().as_secs_f64() * 1000.0
                ));
                self.io_stage = IoStage::Vst;
                ctx.request_repaint();
            }
            IoStage::Vst => {
                self.io_stage = IoStage::Done;
                crate::log::log(format!(
                    "startup deferred stages done: {:.1} ms after start{}",
                    self.started.elapsed().as_secs_f64() * 1000.0,
                    if self.vst_load.is_some() {
                        " (VST loading in background)"
                    } else if self.shared.vst.has_instance() {
                        " (VST ready)"
                    } else {
                        ""
                    }
                ));
                ctx.request_repaint();
            }
            IoStage::Done => {}
        }
    }

    /// Persist the tracked window geometry into config.json.
    pub(super) fn flush_window_state(&mut self) {
        let Some((x, y, w, h)) = self.window_last_normal else {
            self.window_dirty = false;
            return;
        };
        let maximized = self.window_maximized;
        crate::config::update(|c| {
            c.window_x = Some(x);
            c.window_y = Some(y);
            c.window_w = Some(w);
            c.window_h = Some(h);
            c.window_maximized = Some(maximized);
        });
        self.window_dirty = false;
    }

    /// Restore the previous window state on the first frame (only when it is
    /// still visible on a connected monitor; otherwise fall back to the default
    /// centered window), then track geometry so it can be saved on exit.
    pub(super) fn handle_window_state(&mut self, frame: &eframe::Frame) {
        let Some(win) = frame.winit_window() else {
            return;
        };
        if let Some(saved) = self.window_pending_restore.take() {
            if saved_window_visible(win, &saved) {
                win.set_outer_position(winit::dpi::PhysicalPosition::new(saved.x, saved.y));
                let _ = win.request_inner_size(winit::dpi::PhysicalSize::new(saved.w, saved.h));
                if saved.maximized {
                    // egui-winit's helper cloaks the hidden window while
                    // maximizing, so SW_MAXIMIZE never flashes an unpainted window.
                    egui_winit::set_maximized(win, true);
                }
                self.window_last_normal = Some((saved.x, saved.y, saved.w, saved.h));
                self.window_maximized = saved.maximized;
                self.pending_fit = false;
                self.window_track_after = Some(Instant::now() + Duration::from_millis(350));
                crate::log::log(format!(
                    "window restored: {}x{} at ({}, {}){}",
                    saved.w,
                    saved.h,
                    saved.x,
                    saved.y,
                    if saved.maximized { " maximized" } else { "" }
                ));
            } else {
                crate::log::log(
                    "saved window state not visible on any monitor: using default centered window",
                );
                crate::config::update(|c| {
                    c.window_x = None;
                    c.window_y = None;
                    c.window_w = None;
                    c.window_h = None;
                    c.window_maximized = None;
                });
                self.window_last_normal = None;
                self.window_maximized = false;
            }
            return;
        }
        if let Some(t) = self.window_track_after {
            if Instant::now() < t {
                return;
            }
            self.window_track_after = None;
        }
        if win.is_minimized().unwrap_or(false) {
            return;
        }
        let maximized = win.is_maximized();
        let mut changed = false;
        if !maximized {
            if let (Ok(pos), size) = (win.outer_position(), win.inner_size()) {
                if size.width >= 300 && size.height >= 120 {
                    let cur = (pos.x, pos.y, size.width, size.height);
                    if self.window_last_normal != Some(cur) {
                        self.window_last_normal = Some(cur);
                        changed = true;
                    }
                }
            }
        }
        if self.window_maximized != maximized {
            self.window_maximized = maximized;
            changed = true;
        }
        if changed {
            self.window_dirty = true;
            self.window_last_change = Instant::now();
        }
        if self.window_dirty && self.window_last_change.elapsed() >= Duration::from_millis(400) {
            self.flush_window_state();
        }
    }
}

impl kwp {
    /// Called on the close-request frame right after the window is hidden:
    /// snapshot window state synchronously (tiny write) and move the potentially
    /// slow VST state save onto a background thread; `main` joins it after
    /// eframe returns so the process exits gracefully without blocking the UI.
    pub(super) fn begin_fast_shutdown(&mut self) {
        if self.exit_cleanup_started {
            return;
        }
        self.exit_cleanup_started = true;
        let t0 = Instant::now();
        if self.window_last_normal.is_some() {
            self.flush_window_state();
        }
        let inst = self.shared.vst.instance();
        let has_vst = inst.is_some();
        let fresh_protected = self.vst_fresh_protected;
        let active_favorite = self.vst_active_favorite.clone();
        let spawned = std::thread::Builder::new()
            .name("kwpiano-exit-save".to_string())
            .spawn(move || {
                let t = Instant::now();
                if let Some(inst) = inst {
                    if fresh_protected {
                        crate::log::log(format!(
                            "vst: skipped state save for {} (fresh load preserves existing saved state, background exit)",
                            inst.name()
                        ));
                    } else {
                        match inst.save_state_to_slot(active_favorite.as_deref()) {
                            Ok(n) if n > 0 => crate::log::log(format!(
                                "vst: saved state for {} ({n} bytes, background exit)",
                                inst.name()
                            )),
                            Ok(_) => {}
                            Err(e) => {
                                crate::log::log(format!("vst: save state on exit failed: {e}"))
                            }
                        }
                    }
                }
                crate::log::log(format!(
                    "shutdown: background cleanup finished in {:.1} ms",
                    t.elapsed().as_secs_f64() * 1000.0
                ));
            });
        match spawned {
            Ok(h) => {
                if let Ok(mut g) = EXIT_CLEANUP.lock() {
                    *g = Some(h);
                }
                crate::log::log(format!(
                    "shutdown: window hidden; background cleanup started after {:.2} ms (vst={has_vst})",
                    t0.elapsed().as_secs_f64() * 1000.0
                ));
            }
            Err(e) => {
                crate::log::log(format!(
                    "shutdown: could not spawn background cleanup thread: {e}"
                ));
                // Fall back to synchronous save so state is not lost.
                if let Some(inst) = self.shared.vst.instance()
                    && !self.vst_fresh_protected
                {
                    let _ = inst.save_state_to_slot(self.vst_active_favorite.as_deref());
                }
            }
        }
    }
}

static EXIT_CLEANUP: std::sync::Mutex<Option<std::thread::JoinHandle<()>>> =
    std::sync::Mutex::new(None);

pub(super) fn wait_exit_cleanup() {
    let handle = EXIT_CLEANUP.lock().ok().and_then(|mut g| g.take());
    if let Some(h) = handle {
        crate::log::log("shutdown: waiting for background cleanup before exit");
        let _ = h.join();
        crate::log::log("shutdown: cleanup complete, exiting");
    }
}

impl Drop for kwp {
    fn drop(&mut self) {
        if self.exit_cleanup_started {
            // Window state was already flushed and the VST save is running on
            // the background exit thread (joined by main()).
            return;
        }
        if self.window_last_normal.is_some() {
            self.flush_window_state();
        }
        // Remember the VST instrument's current parameters for the next run,
        // unless it is an unmodified fresh load (preserve the saved state).
        if let Some(inst) = self.shared.vst.instance()
            && !self.vst_fresh_protected
        {
            match inst.save_state_to_slot(self.vst_active_favorite.as_deref()) {
                Ok(n) if n > 0 => crate::log::log(format!(
                    "vst: saved state for {} ({n} bytes, app exit)",
                    inst.name()
                )),
                Ok(_) => {}
                Err(e) => crate::log::log(format!("vst: save state on exit failed: {e}")),
            }
        }
    }
}
