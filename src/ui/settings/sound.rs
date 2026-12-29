use super::super::*;

impl kwp {
    pub(super) fn settings_tab_sound(&mut self, ui: &mut egui::Ui, scroll_h: f32) {
        let s = crate::os::ui::dialog_scale(self.ui_scale);
        egui::ScrollArea::vertical()
            .id_salt("settings-scroll-sound")
            .auto_shrink([false, false])
            .max_height(scroll_h)
            .show(ui, |ui| {
                // ---- preset
                ui.label(egui::RichText::new(self.lang.pick("音色", "Sound")).strong());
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
                let sound_resp = ui
                    .add_sized(
                        [ui.available_width(), 26.0],
                        egui::Button::new(self.sound_label()),
                    )
                    .on_hover_text(self.lang.pick("单击选择音色", "Click to choose a sound"));
                egui::Popup::menu(&sound_resp)
                    .id(egui::Id::unique("kwpiano-settings-sound-menu"))
                    .show(|ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        ui.label(
                            egui::RichText::new(self.lang.pick("内置音色", "Built-in sounds"))
                                .size(10.5 * s)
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
                                let _ = ui
                                    .selectable_label(true, preset_name(Preset::Custom, self.lang));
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
                        ui.label(
                            egui::RichText::new(self.lang.pick("系统音色", "System sounds"))
                                .size(10.5 * s)
                                .color(dim_col),
                        );
                        let gs_label = crate::ui::gs_display_name();
                        let gs_row = (gs_label, egui::Atom::grow(), "Synth");
                        if ui.selectable_label(self.source_gs, gs_row).clicked() {
                            pick_gs = true;
                        }
                        ui.separator();
                        ui.label(
                            egui::RichText::new(self.lang.pick("插件音色", "Plugin sounds"))
                                .size(10.5 * s)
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
                if self.source_gs {
                    let st = self.gs.status();
                    if !st.is_empty() {
                        let st_disp = match st.as_str() {
                            "Connected" => self.lang.pick("已连接", "Connected"),
                            "Disabled" => self.lang.pick("未启用", "Disabled"),
                            "GS Wavetable Synth output port not found" => self.lang.pick(
                                "未找到 GS Wavetable 输出端口",
                                "GS Wavetable Synth output port not found",
                            ),
                            _ => st.as_str(),
                        };
                        ui.label(
                            egui::RichText::new(match self.lang {
                                UiLang::Zh => format!("GS 音源：{st_disp}"),
                                UiLang::En => format!("GS synth: {st_disp}"),
                            })
                            .size(10.5 * s)
                            .color(self.pal.dim),
                        );
                    }
                }
                // VST plug-in status + manager / editor buttons live under
                // the sound picker so the currently loaded plug-in is visible.
                if self.shared.vst.has_instance()
                    || self.source_vst
                    || self.vst_error.is_some()
                    || self.vst_load.is_some()
                {
                    if let Some(job) = self.vst_load.as_ref() {
                        let name = job
                            .path
                            .file_stem()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| job.path.display().to_string());
                        ui.horizontal(|ui| {
                            ui.add(egui::Spinner::new().size(13.0 * s).color(self.pal.accent));
                            ui.label(
                                egui::RichText::new(match self.lang {
                                    UiLang::Zh => format!("正在加载 {name}…"),
                                    UiLang::En => format!("Loading {name}…"),
                                })
                                .size(10.5 * s)
                                .color(dim_col),
                            );
                        });
                    }
                    let inst = self.shared.vst.instance();
                    if let Some(inst) = &inst {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} · {} · {} · {} Hz",
                                inst.name(),
                                inst.vendor(),
                                inst.kind_badge(),
                                inst.sample_rate()
                            ))
                            .size(10.5 * s)
                            .color(dim_col),
                        );
                    }
                    if let Some(err) = &self.vst_error {
                        ui.label(egui::RichText::new(err).size(10.5 * s).color(self.pal.red));
                    }
                    let has_editor = inst.as_ref().is_some_and(|i| i.has_editor());
                    let mut toggle_editor = false;
                    let mut open_manager = false;
                    ui.horizontal(|ui| {
                        if ui
                            .button(self.lang.pick("选择 VST 插件…", "Choose VST plugin…"))
                            .clicked()
                        {
                            open_manager = true;
                        }
                        let btn_label = if self.vst_editor_action_closes() {
                            self.lang.pick("关闭编辑器", "Close editor")
                        } else {
                            self.lang.pick("打开编辑器", "Open editor")
                        };
                        if ui
                            .add_enabled(has_editor, egui::Button::new(btn_label))
                            .clicked()
                        {
                            toggle_editor = true;
                        }
                    });
                    if open_manager {
                        self.open_vst_manager_window(ui.ctx());
                    }
                    if toggle_editor {
                        self.toggle_vst_editor();
                    }
                }
                ui.add_space(8.0);

                // ---- master volume (same slider + fixed value box row as Reverb)
                ui.label(egui::RichText::new(self.lang.pick("主音量", "Master volume")).strong());
                let mut vol_pct = self.volume * 100.0;
                let mut vol_changed = false;
                let mut vol_finished = false;
                const VOL_BOX_W: f32 = 50.0;
                const VOL_GAP: f32 = 6.0;
                let vol_row_w = ui.available_width();
                let vol_slider_w = (vol_row_w - VOL_BOX_W - VOL_GAP).max(120.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.spacing_mut().slider_width = vol_slider_w;
                    let slider = egui::Slider::new(&mut vol_pct, 0.0..=100.0).show_value(false);
                    let sr = ui.add_sized([vol_slider_w, 22.0], slider);
                    if sr.changed() {
                        vol_changed = true;
                    }
                    if sr.drag_stopped() || sr.clicked() {
                        vol_finished = true;
                    }
                    ui.add_space(VOL_GAP);
                    let dr =
                        fixed_value_box(ui, &mut vol_pct, 0.0..=100.0, 0.5, 1, VOL_BOX_W, 22.0);
                    if dr.changed() {
                        vol_changed = true;
                    }
                    if dr.drag_stopped() || dr.clicked() || dr.lost_focus() {
                        vol_finished = true;
                    }
                });
                let vol_rounded = (vol_pct * 10.0).round() / 10.0;
                if vol_changed {
                    self.volume = (vol_rounded / 100.0).clamp(0.0, 1.0);
                    self.shared.set_master(self.volume);
                }
                if vol_finished {
                    let v = (vol_rounded / 100.0).clamp(0.0, 1.0);
                    self.volume = v;
                    self.shared.set_master(v);
                    crate::config::update(|c| c.volume = Some(v));
                    crate::log::log(format!("master volume: {:.1}", v * 100.0));
                }
                ui.add_space(6.0);
                ui.label(egui::RichText::new(self.lang.pick("混响", "Reverb")).strong());
                // Fixed-width value box with the number centred; the
                // slider and the box share the same 22 px row height and
                // the box width is reserved so nothing jitters while
                // dragging (0.0 vs 200.0 no longer changes layout).
                let mut rv_pct = self.reverb * 100.0;
                let mut rv_changed = false;
                let mut rv_finished = false;
                const REV_BOX_W: f32 = 50.0;
                const REV_GAP: f32 = 6.0;
                let rev_row_w = ui.available_width();
                let rev_slider_w = (rev_row_w - REV_BOX_W - REV_GAP).max(120.0);
                ui.horizontal(|ui| {
                    // Flush left/right: no automatic item spacing, and
                    // set slider_width so the rail fills its whole slot
                    // (egui otherwise uses the default 100 px rail).
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.spacing_mut().slider_width = rev_slider_w;
                    let slider = egui::Slider::new(&mut rv_pct, 0.0..=200.0).show_value(false);
                    let sr = ui.add_sized([rev_slider_w, 22.0], slider);
                    if sr.changed() {
                        rv_changed = true;
                    }
                    if sr.drag_stopped() || sr.clicked() {
                        rv_finished = true;
                    }
                    ui.add_space(REV_GAP);
                    ui.spacing_mut().button_padding = egui::vec2(2.0, 0.0);
                    let dr = ui
                        .allocate_ui_with_layout(
                            Vec2::new(REV_BOX_W, 22.0),
                            egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                            |ui| {
                                ui.add(
                                    egui::DragValue::new(&mut rv_pct)
                                        .range(0.0..=200.0)
                                        .speed(0.5)
                                        .fixed_decimals(1)
                                        .min_size(egui::vec2(REV_BOX_W, 18.0)),
                                )
                            },
                        )
                        .inner;
                    if dr.changed() {
                        rv_changed = true;
                    }
                    if dr.drag_stopped() || dr.clicked() || dr.lost_focus() {
                        rv_finished = true;
                    }
                });
                // Keep one decimal place so the displayed value matches
                // what is stored.
                let rounded = (rv_pct * 10.0).round() / 10.0;
                if rv_changed {
                    self.reverb = (rounded / 100.0).clamp(0.0, 2.0);
                    self.shared.set_reverb_scale(self.reverb);
                }
                if rv_finished {
                    let v = (rounded / 100.0).clamp(0.0, 2.0);
                    self.reverb = v;
                    self.shared.set_reverb_scale(v);
                    crate::config::update(|c| c.reverb = Some(v));
                    crate::log::log(format!("reverb: {:.1}", v * 100.0));
                }
                ui.label(
                    egui::RichText::new(self.lang.pick(
                        "100 = 各音色默认混响湿度，0 = 关闭",
                        "100 = each preset's default reverb, 0 = off",
                    ))
                    .size(10.0 * s)
                    .color(self.pal.dim),
                );
                ui.separator();
            });
    }
}
