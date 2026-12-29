use super::*;

impl kwp {
    pub(super) fn header(&mut self, ui: &mut egui::Ui, s: f32) {
        let pal = self.pal;
        // One fixed-height row so the title, chips, volume slider and theme
        // switch all share the same vertical centre.
        let row_h = 24.0 * s;
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::hover());
        let right_w = (286.0 * s).min(rect.width() * 0.5);
        let left_rect = Rect::from_min_max(rect.min, Pos2::new(rect.right() - right_w, rect.max.y));
        let right_rect =
            Rect::from_min_max(Pos2::new(rect.right() - right_w, rect.top()), rect.max);

        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(left_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                let title = ui.label(
                    egui::RichText::new("kwpiano")
                        .color(pal.accent)
                        .strong()
                        .size(18.0 * s),
                );
                let ver_text = crate::version_label();
                let ver_font = egui::FontId::proportional(8.0 * s);
                let ver_galley = ui
                    .painter()
                    .layout_no_wrap(ver_text, ver_font, pal.dim);
                let ver_pos = Pos2::new(
                    title.rect.right() + 2.5 * s,
                    title.rect.bottom() - ver_galley.size().y,
                );
                ui.painter().galley(ver_pos, ver_galley.clone(), pal.dim);
                ui.add_space(2.5 * s + ver_galley.size().x + 10.0 * s);

                // MIDI device chip (click → settings)
                let (text, full, color, tcol) = match (
                    self.midi.input_disabled,
                    self.midi.connected_name(),
                    self.midi.error.as_deref(),
                ) {
                    (true, _, _) => (
                        "MIDI · None".to_string(),
                        self.lang
                            .pick(
                                "MIDI 输入已禁用（None）\n单击更改 MIDI 输入设备",
                                "MIDI input disabled (None)\nClick to change MIDI input device",
                            )
                            .to_string(),
                        pal.dim,
                        pal.dim,
                    ),
                    (false, Some(n), _) => (
                        format!("MIDI · {}", truncate_chars(n, 26)),
                        match self.lang {
                            UiLang::Zh => format!("已连接 MIDI 输入：{n}\n单击切换 MIDI 输入设备"),
                            UiLang::En => format!("MIDI input connected: {n}\nClick to switch MIDI input device"),
                        },
                        pal.green,
                        pal.text,
                    ),
                    (false, None, Some(e)) => (
                        self.lang.pick("MIDI · 连接失败", "MIDI · Failed").to_string(),
                        match self.lang {
                            UiLang::Zh => format!(
                                "{e}\n\n端口可能被其他程序占用，或设备状态异常。\n解除占用 / 重新拔插键盘后会自动重连；\n右键菜单「MIDI 输入」可手动选择端口。"
                            ),
                            UiLang::En => format!(
                                "{e}\n\nThe port may be in use by another program, or the device is in a bad state.\nFree it / replug the keyboard to reconnect automatically;\nthe right-click 'MIDI Input' menu lets you pick a port."
                            ),
                        },
                        pal.red,
                        pal.text,
                    ),
                    (false, None, None) => (
                        self.lang.pick("MIDI · 未连接", "MIDI · Disconnected").to_string(),
                        self.lang
                            .pick(
                                "未发现 MIDI 输入设备。\n接入 MIDI 键盘后会自动连接；也可在右键菜单「MIDI 输入」里选择。",
                                "No MIDI input device found.\nConnect a MIDI keyboard to link automatically, or choose one from the right-click 'MIDI Input' menu.",
                            )
                            .to_string(),
                        pal.dim,
                        pal.dim,
                    ),
                };
                let resp = chip(ui, s, &text, color, tcol).on_hover_text(full);
                let mut pick_port: Option<usize> = None;
                let mut pick_none = false;
                let mut do_refresh = false;
                egui::Popup::menu(&resp)
                    .id(egui::Id::unique("kwpiano-header-midi-menu"))
                    .show(|ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        if ui
                            .selectable_label(self.midi.input_disabled, "None")
                            .clicked()
                        {
                            pick_none = true;
                        }
                        if self.midi.ports.is_empty() {
                            ui.label(
                                egui::RichText::new(self.lang.pick(
                                    "未发现 MIDI 输入设备",
                                    "No MIDI input devices found",
                                ))
                                .size(10.5)
                                .color(pal.dim),
                            );
                        }
                        for (i, p) in self.midi.ports.iter().enumerate() {
                            let sel = !self.midi.input_disabled && self.midi.connected == Some(i);
                            let label = format!("{}{}", if sel { "* " } else { "  " }, p.name);
                            if ui.selectable_label(sel, label).clicked() {
                                pick_port = Some(i);
                            }
                        }
                        ui.separator();
                        if ui
                            .selectable_label(false, self.lang.pick("重新扫描 MIDI 设备", "Rescan MIDI devices"))
                            .clicked()
                        {
                            do_refresh = true;
                        }
                    });
                if pick_none {
                    self.midi.select_none();
                } else if let Some(i) = pick_port {
                    self.midi.select(i);
                }
                if do_refresh {
                    self.midi.refresh();
                }

                // Sound chip right after the MIDI chip (same pill style):
                // single click opens the 音色 picker.
                let sound_text = format!(
                    "{} · {}",
                    self.lang.pick("音色", "Sound"),
                    truncate_chars(&self.sound_label(), 22)
                );
                let sresp = chip(ui, s, &sound_text, pal.accent, pal.text)
                    .on_hover_text(self.lang.pick("当前音色\n单击选择音色", "Current sound\nClick to choose a sound"));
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
                let vst_tag = self.shared.vst.instance().map(|i| i.kind_badge()).unwrap_or("VST");
                egui::Popup::menu(&sresp)
                    .id(egui::Id::unique("kwpiano-header-sound-menu"))
                    .show(|ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        ui.label(egui::RichText::new(self.lang.pick("内置音色", "Built-in sounds")).size(10.5).color(pal.dim));
                        ui.menu_button(self.lang.pick("前奏", "Prelude"), |ui| {
                            for p in Preset::FACTORY {
                                let sel = !self.source_gs && !self.source_vst && self.builtin_engine == BuiltinEngine::Prelude && self.preset == p;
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
                                let _ = ui.selectable_label(
                                    true,
                                    preset_name(Preset::Custom, self.lang),
                                );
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
                                .on_hover_text(self.lang.pick(
                                    "打开前奏引擎控制界面",
                                    "Open the Prelude engine controls",
                                ))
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
                                .on_hover_text(self.lang.pick(
                                    "打开夜曲引擎控制界面",
                                    "Open the Nocturne engine controls",
                                ))
                                .clicked()
                            {
                                open_nocturne_settings = true;
                            }
                        });
                        ui.separator();
                        ui.label(egui::RichText::new(self.lang.pick("系统音色", "System sounds")).size(10.5).color(pal.dim));
                        // crate::ui::gs_display_name() is the Windows port name; on
                        // other platforms the same GS MIDI output may be any port.
                        let gs_label = crate::ui::gs_display_name();
                        let gs_row = (gs_label, egui::Atom::grow(), "Synth");
                        if ui.selectable_label(self.source_gs, gs_row).clicked() {
                            pick_gs = true;
                        }
                        ui.separator();
                        ui.label(egui::RichText::new(self.lang.pick("插件音色", "Plugin sounds")).size(10.5).color(pal.dim));
                        if let Some(name) = &vst_row_name {
                            let row = (name.as_str(), egui::Atom::grow(), vst_tag);
                            if ui.selectable_label(self.source_vst, row).clicked() {
                                pick_vst = true;
                            }
                        }
                        ui.menu_button(self.lang.pick("收藏", "Favorites"), |ui| {
                            if self.vst_favorites.is_empty() {
                                ui.add_enabled(
                                    false,
                                    egui::Button::new(
                                        self.lang.pick("暂无收藏", "No favorites"),
                                    ),
                                );
                            } else {
                                for f in &self.vst_favorites {
                                    let base = self.vst_plugin_name_for_path(&f.path);
                                    let label = match f
                                        .name
                                        .as_deref()
                                        .filter(|n| !n.trim().is_empty())
                                    {
                                        Some(n) => format!("{base} ({n})"),
                                        None => base,
                                    };
                                    let active = self.source_vst
                                        && self.vst_active_favorite.as_deref()
                                            == Some(f.id.as_str())
                                        && self.vst_path.as_ref().is_some_and(|p| {
                                            crate::vst::path_key(p)
                                                == crate::vst::path_key(&f.path)
                                        });
                                    if ui.selectable_label(active, label).clicked() {
                                        pick_vst_favorite =
                                            Some((f.path.clone(), f.id.clone()));
                                    }
                                }
                            }
                        });
                        ui.menu_button(self.lang.pick("最近", "Recent"), |ui| {
                            if self.vst_recent.is_empty() {
                                ui.add_enabled(
                                    false,
                                    egui::Button::new(
                                        self.lang.pick("暂无最近记录", "No recent items"),
                                    ),
                                );
                            } else {
                                for r in &self.vst_recent {
                                    let base = self.vst_plugin_name_for_path(&r.path);
                                    let state = r
                                        .favorite_id
                                        .as_deref()
                                        .and_then(|id| self.vst_favorite_name(id));
                                    let label = match state {
                                        Some(n) => format!("{base} ({n})"),
                                        None => base,
                                    };
                                    if ui.selectable_label(false, label).clicked() {
                                        pick_vst_recent =
                                            Some((r.path.clone(), r.favorite_id.clone()));
                                    }
                                }
                            }
                        });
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
                }
                if pick_vst {
                    self.activate_vst(ui.ctx());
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
                }
                if toggle_editor {
                    self.toggle_vst_editor();
                }

                if !self.audio.running {
                    let tip = if !self.audio.error_text.is_empty() {
                        self.audio.error_text.clone()
                    } else {
                        self.message
                            .clone()
                            .unwrap_or_else(|| {
                                self.lang
                                    .pick("无法打开输出设备，详见终端输出", "Cannot open audio output; see terminal log")
                                    .to_string()
                            })
                    };
                    let resp = chip(
                        ui,
                        s,
                        self.lang.pick("音频输出不可用", "Audio output unavailable"),
                        pal.red,
                        pal.text,
                    );
                    if resp.on_hover_text(tip).clicked() {
                        self.open_log_window(ui.ctx());
                    }
                }
            },
        );

        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(right_rect)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| {
                self.theme_switch(ui, s);
                ui.add_space(6.0 * s);
                self.fullscreen_button(ui, s);
                ui.add_space(8.0 * s);
                self.song_transport(ui, s);
            },
        );
    }

    /// Small fullscreen toggle button (icon-only, drawn with four corner marks).
    pub(super) fn fullscreen_button(&mut self, ui: &mut egui::Ui, s: f32) {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(24.0 * s, 22.0 * s), Sense::click());
        let resp = resp.on_hover_text(if self.fullscreen {
            self.lang.pick("退出全屏", "Exit fullscreen")
        } else {
            self.lang.pick("全屏显示", "Fullscreen")
        });
        if resp.clicked() {
            self.fullscreen = !self.fullscreen;
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        }
        let p = ui.painter_at(rect);
        let r = cr(6.0 * s);
        let hovered = resp.hovered();
        let bg = if hovered {
            rgba(self.pal.text, 20)
        } else {
            rgba(self.pal.text, 8)
        };
        let border = if hovered {
            rgba(self.pal.text, 70)
        } else {
            rgba(self.pal.text, 26)
        };
        p.rect_filled(rect, r, bg);
        p.rect_stroke(rect, r, Stroke::new(1.0 * s, border), StrokeKind::Inside);
        let col = if hovered {
            self.pal.text
        } else {
            rgba(self.pal.text, 190)
        };
        let cx = rect.center().x;
        let cy = rect.center().y;
        let arm = 3.2 * s;
        let len = 4.2 * s;
        let stroke = Stroke::new(1.4 * s, col);
        // Four outward corners (expanded when fullscreen, inward when normal).
        for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let x = cx + sx * arm;
            let y = cy + sy * arm;
            p.line_segment([Pos2::new(x, y), Pos2::new(x - sx * len, y)], stroke);
            p.line_segment([Pos2::new(x, y), Pos2::new(x, y - sy * len)], stroke);
        }
    }

    /// Animated pill toggle switch for light/dark theme (knob right = dark).
    pub(super) fn theme_switch(&mut self, ui: &mut egui::Ui, s: f32) {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(36.0 * s, 18.0 * s), Sense::click());
        let resp = resp.on_hover_text(
            self.lang
                .pick("切换亮色/暗色主题", "Toggle light/dark theme"),
        );
        if resp.clicked() {
            self.dark = !self.dark;
            ui.ctx().set_theme(if self.dark {
                egui::ThemePreference::Dark
            } else {
                egui::ThemePreference::Light
            });
            crate::config::update(|c| {
                c.theme = Some(if self.dark { "dark" } else { "light" }.to_string())
            });
        }
        let p = ui.painter_at(rect);
        let t = self.theme_t.clamp(0.0, 1.0); // 1 = light, 0 = dark
        let d = Palette::dark();
        let l = Palette::light();
        let radius = cr(rect.height() * 0.5);
        let fill = mix_color(rgba(d.accent, 75), rgba(l.dim, 45), t);
        let stroke_c = mix_color(rgba(d.accent, 210), rgba(l.dim, 180), t);
        p.rect_filled(rect, radius, fill);
        p.rect_stroke(rect, radius, Stroke::new(1.0, stroke_c), StrokeKind::Inside);
        let inset = rect.height() * 0.5;
        let right_x = rect.right() - inset;
        let left_x = rect.left() + inset;
        let knob_x = right_x + (left_x - right_x) * t;
        let knob_r = (rect.height() * 0.5 - 3.0 * s).max(2.0);
        let knob_color = mix_color(d.accent, l.text, t);
        p.circle_filled(Pos2::new(knob_x, rect.center().y), knob_r, knob_color);
    }
}
