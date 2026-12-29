use super::*;

impl eframe::App for kwp {
    /// Clear every frame with the current theme background instead of eframe's
    /// default dark translucent grey; otherwise uncovered/torn regions flash a
    /// dark colour that is very visible on the light theme (and subtle in dark).
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.pal.bg.to_normalized_gamma_f32()
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        crate::probe::logic_tick();
        // Probe-driven window open/close requests.
        for action in crate::probe::take_actions() {
            match action {
                crate::probe::Action::Window { window, open } => {
                    use crate::probe::WindowKind;
                    match (window, open) {
                        (WindowKind::Settings, true) => self.open_settings_window(ctx),
                        (WindowKind::Settings, false) => self.show_settings = false,
                        (WindowKind::Log, true) => self.open_log_window(ctx),
                        (WindowKind::Log, false) => self.show_log = false,
                        (WindowKind::Vst, true) => self.open_vst_manager_window(ctx),
                        (WindowKind::Vst, false) => self.show_vst = false,
                        (WindowKind::Prelude, true) => self.open_prelude_window(ctx),
                        (WindowKind::Prelude, false) => self.show_prelude = false,
                        (WindowKind::Nocturne, true) => self.open_nocturne_window(ctx),
                        (WindowKind::Nocturne, false) => self.show_nocturne = false,
                        (WindowKind::MidiInfo, true) => self.open_midi_info_window(),
                        (WindowKind::MidiInfo, false) => self.midi_info_editor = None,
                    }
                    crate::log::log(format!(
                        "probe: ui {} {}",
                        if open { "open" } else { "close" },
                        window.key()
                    ));
                }
                crate::probe::Action::ThemeSet { dark } => {
                    self.apply_probe_theme(ctx, dark);
                }
                crate::probe::Action::ThemeToggle => {
                    self.apply_probe_theme(ctx, !self.dark);
                }
                crate::probe::Action::SettingsApply { patch } => {
                    self.apply_probe_settings_json(ctx, &patch);
                }
                crate::probe::Action::KeyboardApply { patch } => {
                    self.apply_probe_keyboard_json(&patch);
                }
                crate::probe::Action::CardSizesApply { patch } => {
                    self.apply_card_sizes_json(&patch);
                    ctx.request_repaint();
                }
                crate::probe::Action::MidiRefresh => {
                    self.midi.rescan_async(None);
                    crate::log::log("MIDI: manual rescan requested (MCP)");
                }
                #[cfg(feature = "mcp")]
                crate::probe::Action::RuntimeApply { patch } => {
                    self.apply_probe_runtime_json(ctx, &patch);
                }
                other => self.handle_probe_input(other),
            }
        }
        // Keep the current temporary keyboard layout/key/velocity state during
        // offline export; the song's initial display group must not overwrite it.
        if self.offline_video.is_none() {
            self.apply_pending_song_group();
        }
        self.sync_live_key_snapshot();
        #[cfg(feature = "mcp")]
        {
            self.publish_keyboard_snapshot();
            self.publish_runtime_snapshot();
        }
        if tray::take_show_request() {
            let was_hidden = self.hidden_to_tray;
            self.hidden_to_tray = false;
            self.force_exit = false;
            if let Some(win) = frame.winit_window() {
                win.set_visible(true);
                if let Some(hwnd) = crate::os::window::native_window_handle(win) {
                    tray::restore_window_placement(hwnd);
                }
                win.focus_window();
            }
            if was_hidden {
                for (id, open) in [
                    ("kwpiano-log", self.show_log),
                    ("kwpiano-settings", self.show_settings),
                    ("kwpiano-vst", self.show_vst),
                    ("kwpiano-card-stage", !self.stage_card.docked),
                    (
                        "kwpiano-card-layout",
                        !self.layout_card.docked && self.show_layout,
                    ),
                    (
                        "kwpiano-card-piano",
                        !self.piano_card.docked && self.show_piano,
                    ),
                    (
                        "kwpiano-card-staff",
                        !self.staff_card.docked && self.show_staff,
                    ),
                ] {
                    if open {
                        let vid = egui::ViewportId::from_hash_of(id);
                        ctx.send_viewport_cmd_to(vid, egui::ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd_to(vid, egui::ViewportCommand::Minimized(false));
                    }
                }
            }
            crate::log::log("tray: restoring main window");
            ctx.request_repaint();
        }
        // Secondary windows are deferred viewports with their own pass. On
        // Wayland a maximized/uncovered child does not always get a frame
        // callback for the resize, so nothing requests its repaint and it stays
        // black until something else wakes it. Ask egui to repaint each open
        // child from here (logic runs on every pass, even when the main window
        // is covered and App::ui is skipped).
        for (open, key) in [
            (self.show_settings, "kwpiano-settings"),
            (self.show_log, "kwpiano-log"),
            (self.show_vst, "kwpiano-vst"),
            (self.show_prelude, "Prelude"),
            (self.show_nocturne, "Nocturne"),
            (self.export_dialog.is_some(), "kwpiano-export-dialog"),
            (!self.stage_card.docked, "kwpiano-card-stage"),
            (
                !self.layout_card.docked && self.show_layout,
                "kwpiano-card-layout",
            ),
            (
                !self.piano_card.docked && self.show_piano,
                "kwpiano-card-piano",
            ),
        ] {
            if open {
                ctx.request_repaint_of(egui::ViewportId::from_hash_of(key));
            }
        }
        if tray::take_exit_request() {
            self.force_exit = true;
            crate::log::log("tray: exit requested");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.shutting_down {
            if !self.force_exit && self.close_to_tray && self.show_tray_icon {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.hide_all_windows(ctx, frame);
                self.hidden_to_tray = true;
                crate::log::log("window hidden to tray (close to tray enabled)");
                return;
            }
            self.shutting_down = true;
            tray::shutdown();
            self.hide_all_windows(ctx, frame);
            self.begin_fast_shutdown();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        crate::ui::app_ptr::set_app_ptr(self as *mut Self);
        // Wayland: re-open a window that was closed one frame ago to "raise" it
        // (see open_settings_window / raise_viewport).
        if let Some(w) = self.reopen_window.take() {
            match w {
                "settings" => self.show_settings = true,
                "log" => self.show_log = true,
                "vst" => self.show_vst = true,
                "prelude" => self.show_prelude = true,
                "nocturne" => self.show_nocturne = true,
                _ => {}
            }
        }
        self.keymap_edit_context_opened = false;
        if self.shutting_down {
            return;
        }
        if !self.beep_filter_installed {
            self.beep_filter_installed = true;
            if let Some(win) = frame.winit_window() {
                win_beep::install(win);
            }
        }
        if !self.tray_ready {
            tray::set_language(self.lang == UiLang::Zh);
            if let Some(win) = frame.winit_window() {
                if let Some(hwnd) = crate::os::window::native_window_handle(win) {
                    tray::install(hwnd, ui.ctx().clone(), self.show_tray_icon);
                    self.tray_ready = true;
                }
            }
        }
        tray::set_language(self.lang == UiLang::Zh);
        let frame_start = Instant::now();
        let was_first_frame = !self.first_frame;
        let now = Instant::now();
        self.handle_window_state(frame);
        if !was_first_frame && !self.splash_closed {
            // eframe has painted and shown its first frame by now; remove the
            // native pre-window so the real UI takes over seamlessly.
            self.splash_closed = true;
            crate::log::log(format!(
                "eframe: first frame shown at {:.1} ms after start; handing off from pre-window",
                self.started.elapsed().as_secs_f64() * 1000.0
            ));
            crate::splash::close();
        }
        let ctx = ui.ctx().clone();
        if self.offline_video.is_none() {
            self.handle_dropped_files(&ctx);
        }
        self.drop_overlay(&ctx);
        if self.offline_video.is_some() {
            // Offline MP4 export renders frames into an offscreen FBO; show the
            // latest rendered frame as a live preview instead of a blank window.
            let bg = self.pal.bg;
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(bg).inner_margin(egui::Margin::ZERO))
                .show(ui, |ui| {
                    if let Some(tex) = self.export_preview_tex.as_ref() {
                        let area = ui.max_rect();
                        let ts = tex.resolution_vec2();
                        if ts.x > 0.0 && ts.y > 0.0 {
                            let scale = (area.width() / ts.x).min(area.height() / ts.y);
                            let rect = egui::Rect::from_center_size(area.center(), ts * scale);
                            ui.painter().image(
                                tex.id(),
                                rect,
                                egui::Rect::from_min_max(
                                    egui::Pos2::ZERO,
                                    egui::Pos2::new(1.0, 1.0),
                                ),
                                egui::Color32::WHITE,
                            );
                        }
                    }
                });
            self.export_dialog_window(&ctx);
            // Wait for the main window to finish resizing / maximizing and its
            // viewport size to settle before rendering frame 0, otherwise the
            // first video frame uses stale logical dimensions.
            let (vw, vh) = ctx.input(|i| {
                i.viewport()
                    .inner_rect
                    .map(|r| (r.width(), r.height()))
                    .unwrap_or((0.0, 0.0))
            });
            if let Some(ov) = self.offline_video.as_mut()
                && ov.next_frame == 0
            {
                if self.pending_fit || vw < 1.0 || vh < 1.0 {
                    ov.wait_frames = 3;
                    ov.last_viewport = None;
                } else if ov.last_viewport != Some((vw, vh)) {
                    ov.last_viewport = Some((vw, vh));
                    ov.wait_frames = 3;
                } else if ov.wait_frames > 0 {
                    ov.wait_frames -= 1;
                }
                if ov.wait_frames == 0 {
                    ov.window_logical = (vw, vh);
                }
            }
            let ready = self
                .offline_video
                .as_ref()
                .is_some_and(|ov| ov.next_frame > 0 || ov.wait_frames == 0);
            let offload = self.offline_video.as_ref().and_then(|ov| {
                ov.render_device
                    .as_ref()
                    .map(|rd| (rd.device.clone(), rd.queue.clone()))
            });
            if ready {
                if let Some((device, queue)) = offload {
                    self.run_offscreen_batch_wgpu(&ctx, device, queue);
                } else if let Some(rs) = frame.wgpu_render_state() {
                    let device = rs.device.clone();
                    let queue = rs.queue.clone();
                    self.run_offscreen_batch_wgpu(&ctx, device, queue);
                } else {
                    self.schedule_offscreen_batch(&ctx, ui);
                }
            }
            ctx.request_repaint();
            return;
        }
        let dt = (now - self.last_tick).as_secs_f32().clamp(0.0005, 0.05);
        self.last_tick = now;
        self.poll_deferred_io(&ctx);
        self.poll_vst_runtime(&ctx);
        if self.first_frame && self.poll_gpu_cache(&ctx) {
            ctx.request_repaint_after(Duration::from_millis(120));
        }

        // Ctrl+, toggles the settings window (opens, or closes if already open).
        if ctx.input(|i| i.key_pressed(egui::Key::Comma) && i.modifiers.ctrl) {
            self.open_settings_window(&ctx);
        }

        // Hot-plug polling for MIDI inputs + audio stream errors.
        self.midi.poll();
        self.audio.poll_hosts(self.preset);
        if self.audio.hosts_pending() {
            ctx.request_repaint_after(Duration::from_millis(20));
        }
        if let Some(err) = self.audio.take_error() {
            crate::log::log(format!("audio stream error: {err}"));
            if self.audio.api() == Some(crate::audio::API_ASIO) {
                // ASIO drivers request a reset after their control panel changed
                // the buffer size / sample rate; rebuild the stream.
                crate::log::log("restarting ASIO output after stream invalidation");
                self.audio.restart(self.preset);
            } else {
                self.audio.running = false;
                self.message = Some(err);
            }
        }

        // Linux: there is no keyboard polling thread — feed egui key events
        // into the keymap on the UI thread right here (no-op on Windows).
        if self.offline_video.is_none() {
            self.kbd.poll_linux(&ctx, &self.shared);
        }

        // Computer keyboard: actions from the polling thread (note events go
        // straight into the synth queue there).
        while let Some(action) = self.kbd.poll() {
            if self.offline_video.is_some() || crate::song::input_locked() {
                continue;
            }
            match action {
                crate::keys::KeyAction::StateChanged => self.save_play_state(),
                crate::keys::KeyAction::SongPlay => {
                    if crate::song::is_paused() {
                        let _ = crate::song::toggle_pause(&self.shared);
                    } else if !crate::song::is_playing()
                        && let Some((path, _, _)) = crate::song::last_song()
                    {
                        self.song_play(&path);
                    }
                }
                crate::keys::KeyAction::SongPause => {
                    if crate::song::is_playing() {
                        let _ = crate::song::toggle_pause(&self.shared);
                    }
                }
                crate::keys::KeyAction::SongRecord => {
                    if crate::song::is_recording() {
                        self.song_stop_recording_and_save();
                    } else {
                        if crate::song::is_playing() {
                            crate::song::stop_playback(&self.shared);
                        }
                        crate::song::start_recording();
                        crate::log::log("song: recording started (keymap key)");
                    }
                }
                crate::keys::KeyAction::SongStop => {
                    if crate::song::is_recording() {
                        self.song_stop_recording_and_save();
                    } else if crate::song::is_playing() {
                        crate::song::stop_playback(&self.shared);
                    }
                }
                crate::keys::KeyAction::SongPlayPause => {
                    if crate::song::is_playing() || crate::song::is_paused() {
                        let _ = crate::song::toggle_pause(&self.shared);
                    } else if let Some((path, _, _)) = crate::song::last_song() {
                        self.song_play(&path);
                    }
                }
                crate::keys::KeyAction::SongRecordStop => {
                    if crate::song::is_recording() {
                        self.song_stop_recording_and_save();
                    } else {
                        if crate::song::is_playing() {
                            crate::song::stop_playback(&self.shared);
                        }
                        crate::song::start_recording();
                        crate::log::log("song: recording started (keymap key)");
                    }
                }
            }
        }

        // Lock-free snapshot + glow animation state.
        let snap = self.shared.status.snapshot();
        self.card_window_snap = snap;
        // Only keep repainting at 60 fps while something visible is actually
        // changing (key glow fade, keycaps, level meters), not merely because a
        // voice is still decaying silently/reverbing.
        let animating = self.tick_visual_state(&snap, dt);

        if let Some(cpu) = frame.info().cpu_usage {
            if self.first_frame && !self.first_paint_logged {
                self.first_paint_logged = true;
                crate::log::log(format!(
                    "first frame total (update+paint+present) {:.1} ms",
                    cpu * 1000.0
                ));
            }
        }
        if !self.first_frame {
            self.first_frame = true;
            crate::log::log(format!(
                "first frame build begin at {:.1} ms after start",
                self.started.elapsed().as_secs_f64() * 1000.0
            ));
            if let Some(gl) = frame.gl() {
                use eframe::glow::HasContext as _;
                let (vendor, renderer, version) = unsafe {
                    (
                        gl.get_parameter_string(eframe::glow::VENDOR),
                        gl.get_parameter_string(eframe::glow::RENDERER),
                        gl.get_parameter_string(eframe::glow::VERSION),
                    )
                };
                crate::log::log(format!(
                    "renderer: glow · GL {version} · {renderer} · {vendor}"
                ));
            } else if let Some(rs) = frame.wgpu_render_state() {
                let info = rs.adapter.get_info();
                crate::log::log(format!(
                    "renderer: wgpu · {:?} · {} · {}",
                    info.backend, info.name, info.driver
                ));
            }
        }

        if !was_first_frame {
            self.poll_late_cjk_font(&ctx);
        }

        // Scale type, spacing and heights with the window.
        // `ViewportInfo::inner_rect` is None on some platforms (Wayland): fall
        // back to the visible viewport rect so the scale is still derived from
        // the real window width instead of BASE_W (which made every widget
        // stay at s=1.0 — tiny — on a 2560px window at 100% scaling).
        let (win_w, win_h) = ctx.input(|i| {
            i.viewport()
                .inner_rect
                .map(|r| (r.width(), r.height()))
                .filter(|(w, h)| *w > 0.0 && *h > 0.0)
                .unwrap_or_else(|| {
                    let r = i.viewport_rect();
                    (r.width(), r.height())
                })
        });
        let _ = win_h;
        // Scale follows the window width in auto mode, or the user-selected
        // manual factor from Settings → Interface → UI scale.
        let auto_s = (win_w / BASE_W).clamp(0.72, 2.6);
        let s = self
            .ui_scale_pref
            .map(|v| v.clamp(0.72, 2.6))
            .unwrap_or(auto_s);
        self.ui_scale = s;
        // egui's own widgets (context menu, dialogs, tooltips, secondary
        // viewports) read the global text styles / spacing. The platform
        // decides whether they follow the main UI scale; when the scale is 1
        // (Windows auto) nothing is touched.
        let ds = crate::os::ui::dialog_scale(s, self.ui_scale_pref.is_some());
        if (self.dialog_scale_applied - ds).abs() > 0.001 {
            self.dialog_scale_applied = ds;
            ctx.all_styles_mut(|style| {
                let d = egui::Spacing::default();
                style.spacing.item_spacing = Vec2::new(8.0 * ds, 8.0 * ds);
                style.spacing.button_padding = Vec2::new(10.0 * ds, 6.0 * ds);
                style.spacing.icon_width = d.icon_width * ds;
                style.spacing.icon_width_inner = d.icon_width_inner * ds;
                style.spacing.icon_spacing = d.icon_spacing * ds;
                style.spacing.interact_size = d.interact_size * ds;
                style.spacing.indent = d.indent * ds;
                style.spacing.menu_spacing = d.menu_spacing * ds;
                style.spacing.slider_width = d.slider_width * ds;
                style.spacing.combo_width = d.combo_width * ds;
                style.spacing.text_edit_width = d.text_edit_width * ds;
                style.spacing.window_margin = egui::Margin::same((6.0 * ds).round() as i8);
                style.spacing.menu_margin = egui::Margin::same((6.0 * ds).round() as i8);
                style.text_styles.insert(
                    egui::TextStyle::Body,
                    egui::FontId::new(13.0 * ds, egui::FontFamily::Proportional),
                );
                style.text_styles.insert(
                    egui::TextStyle::Button,
                    egui::FontId::new(12.5 * ds, egui::FontFamily::Proportional),
                );
                style.text_styles.insert(
                    egui::TextStyle::Small,
                    egui::FontId::new(11.0 * ds, egui::FontFamily::Proportional),
                );
                style.text_styles.insert(
                    egui::TextStyle::Monospace,
                    egui::FontId::new(13.0 * ds, egui::FontFamily::Monospace),
                );
                style.text_styles.insert(
                    egui::TextStyle::Heading,
                    egui::FontId::new(18.0 * ds, egui::FontFamily::Proportional),
                );
            });
        }
        if self.perf_log && (self.ui_last_win != Some((win_w, win_h))) {
            self.ui_last_win = Some((win_w, win_h));
            crate::log::log(format!(
                "ui: window {win_w:.0}x{win_h:.0} (logical) -> scale {s:.3} (content needs {:.0})",
                750.0 * s
            ));
        }

        // Theme cross-fade: t = 0 dark, 1 light.
        let theme_t = ctx.animate_value_with_time(
            egui::Id::unique("kwpiano-theme"),
            if self.dark { 0.0 } else { 1.0 },
            0.18,
        );
        self.theme_t = theme_t;
        self.pal = Palette::mix(&Palette::dark(), &Palette::light(), theme_t);

        let (panel_response, content_h, layout_h_used, gap_used) =
            self.paint_main_panel(ui, s, &snap, dt);

        self.vst_loading_overlay(&ctx, s);

        // Re-fit the window whenever a panel is toggled (and on startup): natural
        // content height with the layout card at its canonical height. Never
        // send InnerSize while maximized: on Windows that un-maximizes the
        // window and changes its logical width (breaking auto UI scale).
        if self.pending_fit {
            self.pending_fit = false;
            if self.window_maximized {
                crate::log::log("window fit skipped (maximized)");
            } else {
                let natural_h = if self.show_layout {
                    content_h - layout_h_used - gap_used + LAYOUT_FIT_H * s
                } else {
                    content_h - gap_used
                };
                let target_h = natural_h + 20.0 * s + 2.0;
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(win_w, target_h)));
                crate::log::log(format!(
                    "window fit: {:.0}x{:.0} (content {:.0})",
                    win_w, target_h, content_h
                ));
            }
        }

        // Right-click anywhere → MIDI input / preset / terminal / settings.
        panel_response.container_context_menu(|ui| {
            // While editing the keyboard layout, right-clicking a keycap opens
            // the key-binding dialog instead of the main context menu.
            if self.keymap_edit_context_opened {
                self.keymap_edit_context_opened = false;
                egui::Popup::close_all(ui.ctx());
                return;
            }
            if self.keymap_edit
                && let Some(pos) = ui.ctx().input(|i| i.pointer.interact_pos())
                && self.hit_layout(pos).is_some()
            {
                egui::Popup::close_all(ui.ctx());
                return;
            }
            let mut card_target = self.card_menu_target;
            if card_target.is_none()
                && let Some(pos) = ui.ctx().input(|i| i.pointer.interact_pos())
            {
                card_target = self.main_card_at(pos);
            }
            self.song_file_menu(ui);
            let card_lang = self.lang;
            ui.menu_button(card_lang.pick("卡片", "Cards"), |ui| {
                ui.menu_button(card_lang.pick("添加卡片", "Add card"), |ui| {
                    for kind in CardKind::ALL {
                        let visible = self.card_visible(kind);
                        let label = self.card_window_title(kind);
                        let tip = if visible {
                            card_lang.pick(
                                "已打开：点击置前或聚焦窗口",
                                "Open: click to bring forward or focus the window",
                            )
                        } else {
                            card_lang.pick("点击添加到主界面", "Click to add this card")
                        };
                        if ui
                            .selectable_label(visible, label)
                            .on_hover_text(tip)
                            .clicked()
                        {
                            let ctx = ui.ctx().clone();
                            self.add_card(kind, &ctx);
                            ui.close();
                        }
                    }
                });
                ui.separator();
                let target = card_target
                    .filter(|k| self.card_visible(*k))
                    .or_else(|| {
                        self.card_visible(self.current_card)
                            .then_some(self.current_card)
                    })
                    .or_else(|| {
                        self.card_order
                            .iter()
                            .rev()
                            .copied()
                            .find(|k| self.card_visible(*k))
                    });
                if let Some(target) = target {
                    self.card_context_menu(ui, target);
                } else {
                    ui.label(card_lang.pick("当前没有打开的卡片", "No open cards"));
                }
            });
            self.keymap_layout_menu(ui);
            self.keygroup_menu(ui);
            ui.separator();
            let mut pick_port: Option<usize> = None;
            let mut pick_none = false;
            let mut do_refresh = false;
            ui.menu_button(self.lang.pick("MIDI 输入", "MIDI Input"), |ui| {
                if ui
                    .button(format!(
                        "{}None",
                        if self.midi.input_disabled { "* " } else { "  " }
                    ))
                    .clicked()
                {
                    pick_none = true;
                }
                if self.midi.ports.is_empty() {
                    ui.label(
                        egui::RichText::new(
                            self.lang
                                .pick("未发现 MIDI 输入设备", "No MIDI input devices found"),
                        )
                        .size(10.5)
                        .color(self.pal.dim),
                    );
                }
                for (i, p) in self.midi.ports.iter().enumerate() {
                    let sel = !self.midi.input_disabled && self.midi.connected == Some(i);
                    let text = format!("{}{}", if sel { "* " } else { "  " }, p.name);
                    if ui.button(text).clicked() {
                        pick_port = Some(i);
                    }
                }
                ui.separator();
                if ui
                    .button(self.lang.pick("重新扫描 MIDI 设备", "Rescan MIDI devices"))
                    .clicked()
                {
                    do_refresh = true;
                }
            });
            if pick_none {
                self.midi.select_none();
                egui::Popup::close_all(ui.ctx());
            } else if let Some(i) = pick_port {
                self.midi.select(i);
                egui::Popup::close_all(ui.ctx());
            }
            if do_refresh {
                self.midi.refresh();
                egui::Popup::close_all(ui.ctx());
            }

            let mut pick_preset: Option<Preset> = None;
            let mut pick_nocturne: Option<NocturnePreset> = None;
            let mut load_nocturne_user = false;
            let mut save_nocturne_user = false;
            let mut save_as_nocturne_user = false;
            let mut load_prelude_user = false;
            let mut save_prelude_user = false;
            let mut save_as_prelude_user = false;
            let mut open_engine_settings = false;
            let mut open_nocturne_settings = false;
            let mut pick_gs = false;
            let mut pick_vst = false;
            let mut pick_vst_favorite: Option<(PathBuf, String)> = None;
            let mut pick_vst_recent: Option<(PathBuf, Option<String>)> = None;
            let mut open_vst = false;
            let mut toggle_editor = false;
            let vst_has_instance = self.shared.vst.has_instance();
            let vst_editor_close = self.vst_editor_action_closes();
            let vst_row_name = self.vst_display_name();
            let vst_tag = self
                .shared
                .vst
                .instance()
                .map(|i| i.kind_badge())
                .unwrap_or("VST");
            let dim_col = self.pal.dim;
            ui.menu_button(self.lang.pick("音色", "Sound"), |ui| {
                ui.label(
                    egui::RichText::new(self.lang.pick("内置音色", "Built-in sounds"))
                        .size(10.5)
                        .color(dim_col),
                );
                ui.menu_button(self.lang.pick("前奏", "Prelude"), |ui| {
                    for p in Preset::FACTORY {
                        let sel = !self.source_gs
                            && !self.source_vst
                            && self.builtin_engine == BuiltinEngine::Prelude
                            && self.preset == p;
                        if ui
                            .selectable_label(sel, preset_name(p, self.lang))
                            .clicked()
                        {
                            pick_preset = Some(p);
                        }
                    }
                    if !self.source_gs
                        && !self.source_vst
                        && self.builtin_engine == BuiltinEngine::Prelude
                        && self.preset == Preset::Custom
                        && self.prelude_user_active.is_none()
                    {
                        ui.separator();
                        let _ = ui.selectable_label(true, preset_name(Preset::Custom, self.lang));
                    }
                    ui.separator();
                    if ui.button(self.lang.pick("载入…", "Load…")).clicked() {
                        load_prelude_user = true;
                        egui::Popup::close_all(ui.ctx());
                    }
                    if ui
                        .add_enabled(
                            self.prelude_user_active.is_some(),
                            egui::Button::new(self.lang.pick("保存", "Save")),
                        )
                        .clicked()
                    {
                        save_prelude_user = true;
                        egui::Popup::close_all(ui.ctx());
                    }
                    if ui.button(self.lang.pick("另存为…", "Save As…")).clicked() {
                        save_as_prelude_user = true;
                        egui::Popup::close_all(ui.ctx());
                    }
                    ui.separator();
                    if ui
                        .button(self.lang.pick("引擎设置", "Engine Settings"))
                        .on_hover_text(
                            self.lang
                                .pick("打开前奏引擎控制界面", "Open the Prelude engine controls"),
                        )
                        .clicked()
                    {
                        open_engine_settings = true;
                    }
                });
                ui.menu_button(self.lang.pick("夜曲", "Nocturne"), |ui| {
                    for p in NocturnePreset::FACTORY {
                        let sel = !self.source_gs
                            && !self.source_vst
                            && self.builtin_engine == BuiltinEngine::Nocturne
                            && self.nocturne_preset == p;
                        if ui
                            .selectable_label(sel, nocturne_preset_name(p, self.lang))
                            .clicked()
                        {
                            pick_nocturne = Some(p);
                        }
                    }
                    if !self.source_gs
                        && !self.source_vst
                        && self.builtin_engine == BuiltinEngine::Nocturne
                        && self.nocturne_preset == NocturnePreset::Custom
                        && self.nocturne_user_active.is_none()
                    {
                        ui.separator();
                        let _ = ui.selectable_label(
                            true,
                            nocturne_preset_name(NocturnePreset::Custom, self.lang),
                        );
                    }
                    ui.separator();
                    if ui.button(self.lang.pick("载入…", "Load…")).clicked() {
                        load_nocturne_user = true;
                        egui::Popup::close_all(ui.ctx());
                    }
                    if ui
                        .add_enabled(
                            self.nocturne_user_active.is_some(),
                            egui::Button::new(self.lang.pick("保存", "Save")),
                        )
                        .clicked()
                    {
                        save_nocturne_user = true;
                        egui::Popup::close_all(ui.ctx());
                    }
                    if ui.button(self.lang.pick("另存为…", "Save As…")).clicked() {
                        save_as_nocturne_user = true;
                        egui::Popup::close_all(ui.ctx());
                    }
                    ui.separator();
                    if ui
                        .button(self.lang.pick("引擎设置", "Engine Settings"))
                        .on_hover_text(
                            self.lang
                                .pick("打开夜曲引擎控制界面", "Open the Nocturne engine controls"),
                        )
                        .clicked()
                    {
                        open_nocturne_settings = true;
                    }
                });
                ui.separator();
                ui.label(
                    egui::RichText::new(self.lang.pick("系统音色", "System sounds"))
                        .size(10.5)
                        .color(dim_col),
                );
                let gs_row = (crate::ui::gs_display_name(), egui::Atom::grow(), "Synth");
                if ui.selectable_label(self.source_gs, gs_row).clicked() {
                    pick_gs = true;
                }
                ui.separator();
                ui.label(
                    egui::RichText::new(self.lang.pick("插件音色", "Plugin sounds"))
                        .size(10.5)
                        .color(dim_col),
                );
                if let Some(name) = &vst_row_name {
                    let row = (name.as_str(), egui::Atom::grow(), vst_tag);
                    if ui.selectable_label(self.source_vst, row).clicked() {
                        pick_vst = true;
                    }
                }
                self.vst_sound_submenus(
                    ui,
                    self.lang,
                    &mut pick_vst_favorite,
                    &mut pick_vst_recent,
                );
                if vst_has_instance {
                    let label = if vst_editor_close {
                        self.lang.pick("关闭编辑器", "Close Editor")
                    } else {
                        self.lang.pick("打开编辑器", "Open Editor")
                    };
                    if ui.selectable_label(false, label).clicked() {
                        toggle_editor = true;
                    }
                }
                let choose = self.lang.pick("选择 VST 插件…", "Choose VST plugin…");
                if ui.selectable_label(false, choose).clicked() {
                    open_vst = true;
                }
            });
            if let Some(p) = pick_preset {
                self.set_preset(p);
                egui::Popup::close_all(ui.ctx());
            }
            if load_prelude_user {
                self.load_prelude_user_file();
                egui::Popup::close_all(ui.ctx());
            }
            if save_prelude_user {
                self.save_prelude_user();
                egui::Popup::close_all(ui.ctx());
            }
            if save_as_prelude_user {
                self.save_prelude_user_as();
                egui::Popup::close_all(ui.ctx());
            }
            if load_nocturne_user {
                self.load_nocturne_user_file();
                egui::Popup::close_all(ui.ctx());
            }
            if save_nocturne_user {
                self.save_nocturne_user();
                egui::Popup::close_all(ui.ctx());
            }
            if save_as_nocturne_user {
                self.save_nocturne_user_as();
                egui::Popup::close_all(ui.ctx());
            }
            if let Some(p) = pick_nocturne {
                self.set_nocturne_preset(p);
                egui::Popup::close_all(ui.ctx());
            }
            if open_nocturne_settings {
                self.open_nocturne_window(ui.ctx());
                egui::Popup::close_all(ui.ctx());
            }
            if open_engine_settings {
                self.open_prelude_window(ui.ctx());
                egui::Popup::close_all(ui.ctx());
            }
            if pick_gs {
                self.set_source_gs(true);
                egui::Popup::close_all(ui.ctx());
            }
            if pick_vst {
                self.activate_vst(ui.ctx());
                egui::Popup::close_all(ui.ctx());
            }
            if let Some((path, id)) = pick_vst_favorite {
                self.load_vst_favorite(&path, &id, true);
                egui::Popup::close_all(ui.ctx());
            }
            if let Some((path, fid)) = pick_vst_recent {
                if let Some(id) = fid {
                    self.load_vst_favorite(&path, &id, true);
                } else {
                    self.load_vst_path(&path, true);
                }
                egui::Popup::close_all(ui.ctx());
            }
            if open_vst {
                self.open_vst_manager_window(ui.ctx());
                egui::Popup::close_all(ui.ctx());
            }
            if toggle_editor {
                self.toggle_vst_editor();
                egui::Popup::close_all(ui.ctx());
            }
            let mut pick_layout: Option<KeyboardLayout> = None;
            let mut pick_layout_none = false;
            ui.menu_button(self.lang.pick("键盘布局", "Keyboard layout"), |ui| {
                let none_text = format!(
                    "{}{}",
                    if !self.show_layout { "* " } else { "  " },
                    self.lang.pick("无", "None")
                );
                if ui.button(none_text).clicked() {
                    pick_layout_none = true;
                }
                for k in KeyboardLayout::ALL {
                    let sel = self.show_layout && self.layout_kind == k;
                    let text = format!("{}{}", if sel { "* " } else { "  " }, k.label(self.lang));
                    if ui.button(text).clicked() {
                        pick_layout = Some(k);
                    }
                }
            });
            if pick_layout_none {
                if self.show_layout {
                    self.show_layout = false;
                    self.pending_fit = true;
                    crate::config::update(|c| c.show_layout = Some(false));
                    crate::log::log("keyboard layout: None (hidden)");
                }
                egui::Popup::close_all(ui.ctx());
            } else if let Some(k) = pick_layout {
                let was_hidden = !self.show_layout;
                if k != self.layout_kind || was_hidden {
                    self.layout_kind = k;
                    self.show_layout = true;
                    self.pending_fit = true;
                    crate::config::update(|c| {
                        c.keyboard_layout = Some(k.key().to_string());
                        c.show_layout = Some(true);
                    });
                    crate::log::log(format!("keyboard layout: {}", k.key()));
                }
                egui::Popup::close_all(ui.ctx());
            }
            let mut pick_piano_view: Option<PianoView> = None;
            let mut pick_piano_none = false;
            ui.menu_button(self.lang.pick("钢琴视图", "Piano view"), |ui| {
                let none_text = format!(
                    "{}{}",
                    if !self.show_piano { "* " } else { "  " },
                    self.lang.pick("无", "None")
                );
                if ui.button(none_text).clicked() {
                    pick_piano_none = true;
                }
                for v in PianoView::ALL {
                    let sel = self.show_piano && self.piano_view == v;
                    let text = format!("{}{}", if sel { "* " } else { "  " }, v.label(self.lang));
                    if ui.button(text).clicked() {
                        pick_piano_view = Some(v);
                    }
                }
            });
            if pick_piano_none {
                if self.show_piano {
                    self.show_piano = false;
                    self.pending_fit = true;
                    crate::config::update(|c| c.show_piano = Some(false));
                    crate::log::log("piano view: None (hidden)");
                }
                egui::Popup::close_all(ui.ctx());
            } else if let Some(v) = pick_piano_view {
                let was_hidden = !self.show_piano;
                if v != self.piano_view || was_hidden {
                    self.piano_view = v;
                    self.show_piano = true;
                    self.pending_fit = true;
                    crate::config::update(|c| {
                        c.piano_view = Some(v.key().to_string());
                        c.show_piano = Some(true);
                    });
                    crate::log::log(format!("piano view: {}", v.key()));
                }
                egui::Popup::close_all(ui.ctx());
            }

            let mut pick_lang: Option<LangPref> = None;
            ui.menu_button(self.lang.pick("语言", "Language"), |ui| {
                for lp in LangPref::ALL {
                    if ui
                        .selectable_label(self.lang_pref == lp, lp.menu_label())
                        .clicked()
                    {
                        pick_lang = Some(lp);
                    }
                }
            });
            if let Some(lp) = pick_lang {
                self.set_lang_pref(lp, ui.ctx());
                egui::Popup::close_all(ui.ctx());
            }

            if self.context_menu_terminal {
                ui.separator();
                if ui.button(self.lang.pick("终端", "Terminal")).clicked() {
                    // Always open / raise (like Settings). The old toggle hid
                    // an open Terminal on the first click, so "show Terminal"
                    // appeared to need two clicks once it had been opened.
                    self.open_log_window(ui.ctx());
                    ui.close();
                }
            }
            ui.separator();
            if ui
                .add(
                    egui::Button::new(self.lang.pick("功能设置", "Settings"))
                        .shortcut_text("Ctrl+,"),
                )
                .clicked()
            {
                self.open_settings_window(ui.ctx());
                egui::Popup::close_all(ui.ctx());
            }
        });

        self.card_windows(&ctx);
        self.settings_window(&ctx);

        self.vst_manager_window(&ctx);

        self.log_window(&ctx);

        self.prelude_window(&ctx);
        self.nocturne_window(&ctx);
        self.keymap_editor_window(&ctx);
        self.song_meta_window(&ctx);
        self.midi_info_window(&ctx);
        if self.offline_video.is_some() {
            ctx.memory_mut(|m| m.stop_text_input());
            egui::Area::new(egui::Id::unique("kwpiano-export-input-lock"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::Pos2::ZERO)
                .show(&ctx, |ui| {
                    let rect =
                        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(win_w, win_h));
                    ui.interact(
                        rect,
                        egui::Id::unique("kwpiano-export-input-lock-hit"),
                        egui::Sense::click_and_drag(),
                    );
                });
        }
        self.export_dialog_window(&ctx);
        crate::probe::finish_frame(&ctx, s);

        // Repaint policy: keep frames coming while sound/glow/meter animates and
        // let vsync pace them (a fixed 16 ms timer on top of vsync made frames
        // double-wait and judder/flicker); fall back to a slow poll when idle.
        // MIDI / keyboard threads wake us immediately when events arrive.
        let recently_input =
            now.saturating_duration_since(self.last_input) < Duration::from_millis(90);
        if self.offline_video.is_some() {
            // Offline export drives frames as fast as the renderer can paint.
            ctx.request_repaint();
        } else if self.io_stage != IoStage::Done {
            // A few startup frames need to follow immediately.
            ctx.request_repaint();
        } else if animating
            || recently_input
            || self.mouse_note.is_some()
            || crate::song::is_playing()
        {
            // Vsync is disabled in NativeOptions (Intel GL busy-spins in
            // swap_buffers), so pace animated frames ourselves; the interval
            // follows the graphics quality setting (16 / 22 / 33 ms).
            ctx.request_repaint_after(Duration::from_millis(
                self.graphics_quality.frame_interval_ms(),
            ));
        } else {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        if self.perf_log {
            self.perf_acc[0] += frame_start.elapsed().as_secs_f64() * 1000.0;
            if let Some(cpu) = frame.info().cpu_usage {
                self.perf_acc[5] += cpu as f64 * 1000.0;
            }
            self.perf_frames += 1;
            if self.perf_frames >= 60 {
                let n = self.perf_frames as f64;
                crate::log::log(format!(
                    "perf: update {:.2} ms · header {:.2} · stage {:.2} · layout {:.2} · piano {:.2} · frame_total {:.2} ms avg/{} frames (voices={} ui_scale={:.2})",
                    self.perf_acc[0] / n,
                    self.perf_acc[1] / n,
                    self.perf_acc[2] / n,
                    self.perf_acc[3] / n,
                    self.perf_acc[4] / n,
                    self.perf_acc[5] / n,
                    self.perf_frames,
                    snap.voices,
                    self.ui_scale,
                ));
                self.perf_acc = [0.0; 6];
                self.perf_frames = 0;
            }
        }
        if was_first_frame {
            crate::log::log(format!(
                "first frame update built in {:.1} ms ({:.1} ms after start)",
                frame_start.elapsed().as_secs_f64() * 1000.0,
                self.started.elapsed().as_secs_f64() * 1000.0
            ));
        }
    }
}

impl kwp {
    /// Hide the main window and all tool windows immediately (used both for
    /// fast shutdown and for hiding to the system tray).
    fn hide_all_windows(&self, ctx: &egui::Context, frame: &eframe::Frame) {
        if let Some(win) = frame.winit_window() {
            if let Some(hwnd) = crate::os::window::native_window_handle(win) {
                tray::remember_window(hwnd);
            }
            win.set_visible(false);
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        for id in [
            "kwpiano-log",
            "kwpiano-settings",
            "kwpiano-vst",
            "kwpiano-card-stage",
            "kwpiano-card-layout",
            "kwpiano-card-piano",
            "kwpiano-card-staff",
        ] {
            ctx.send_viewport_cmd_to(
                egui::ViewportId::from_hash_of(id),
                egui::ViewportCommand::Visible(false),
            );
        }
    }
}
