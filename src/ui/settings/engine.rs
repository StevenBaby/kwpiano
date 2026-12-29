use super::super::*;

impl kwp {
    /// Apply the global built-in-engine tuning. `persist` writes config.json;
    /// `rebuild` lets an active Nocturne engine rebuild with the new tuning.
    pub(super) fn apply_engine_tuning(
        &mut self,
        a4_hz: f32,
        temperament: Temperament,
        persist: bool,
        rebuild: bool,
    ) {
        let a4 = a4_hz.clamp(415.0, 466.0);
        let changed = (a4 - self.engine_a4).abs() > 1e-4 || temperament != self.engine_temperament;
        let was_dirty = self.engine_tuning_dirty;
        self.engine_a4 = a4;
        self.engine_temperament = temperament;
        self.shared.set_tuning(a4, temperament);
        if changed {
            self.engine_tuning_dirty = true;
            crate::log::log(format!(
                "engine tuning: A4 = {:.1} Hz · {}",
                a4,
                temperament.key()
            ));
        }
        if persist && (changed || was_dirty) {
            let key = temperament.key().to_string();
            crate::config::update(move |c| {
                c.engine_a4 = Some(a4);
                c.engine_temperament = Some(key);
            });
        }
        if rebuild && self.engine_tuning_dirty {
            self.engine_tuning_dirty = false;
            if self.builtin_engine == BuiltinEngine::Nocturne {
                let model = self.active_nocturne_model();
                self.shared.set_nocturne_model(model);
                crate::log::log("engine tuning: Nocturne model rebuild queued in background");
            }
        }
    }

    pub(super) fn settings_tab_engine(&mut self, ui: &mut egui::Ui, scroll_h: f32) {
        let s = crate::os::ui::dialog_scale(self.ui_scale);
        let dim = self.pal.dim;
        egui::ScrollArea::vertical()
            .id_salt("settings-scroll-engine")
            .auto_shrink([false, false])
            .max_height(scroll_h)
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(self.lang.pick("引擎设置", "Engine settings")).strong(),
                );
                ui.add_space(4.0);
                if ui
                    .add_sized(
                        [ui.available_width(), 26.0],
                        egui::Button::new(
                            self.lang
                                .pick("前奏 · 引擎设置…", "Prelude · Engine Settings…"),
                        ),
                    )
                    .on_hover_text(
                        self.lang
                            .pick("打开前奏引擎控制界面", "Open the Prelude engine controls"),
                    )
                    .clicked()
                {
                    self.open_prelude_window(ui.ctx());
                }
                if ui
                    .add_sized(
                        [ui.available_width(), 26.0],
                        egui::Button::new(
                            self.lang
                                .pick("夜曲 · 引擎设置…", "Nocturne · Engine Settings…"),
                        ),
                    )
                    .on_hover_text(
                        self.lang
                            .pick("打开夜曲引擎控制界面", "Open the Nocturne engine controls"),
                    )
                    .clicked()
                {
                    self.open_nocturne_window(ui.ctx());
                }
                ui.add_space(10.0);

                ui.label(
                    egui::RichText::new(self.lang.pick("引擎调音", "Engine tuning")).strong(),
                );
                ui.label(
                    egui::RichText::new(self.lang.pick(
                        "作用于内置引擎 Prelude 与 Nocturne；A4 保持所选频率不变，其余音按律制调整。",
                        "Applies to the built-in Prelude and Nocturne engines; A4 stays at the selected frequency and the other notes follow the temperament.",
                    ))
                    .size(10.5 * s)
                    .color(dim),
                );
                ui.add_space(10.0);

                ui.label(egui::RichText::new(self.lang.pick("标准音", "Reference pitch")).strong());
                let mut a4 = self.engine_a4;
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 24.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        const BOX_W: f32 = 86.0;
                        const GAP: f32 = 6.0;
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.label(egui::RichText::new("A4 =").size(12.5 * s));
                        ui.add_space(GAP);
                        let slider_w = (ui.available_width() - BOX_W - GAP).max(120.0);
                        ui.spacing_mut().slider_width = slider_w;
                        let sr = ui.add_sized(
                            [slider_w, 22.0],
                            egui::Slider::new(&mut a4, 415.0..=466.0).show_value(false),
                        );
                        ui.add_space(GAP);
                        let dr = ui.add_sized(
                            [BOX_W, 22.0],
                            egui::DragValue::new(&mut a4)
                                .range(415.0..=466.0)
                                .speed(0.1)
                                .fixed_decimals(1)
                                .suffix(" Hz"),
                        );
                        let changed = sr.changed() || dr.changed();
                        let finish = sr.drag_stopped()
                            || sr.clicked()
                            || dr.drag_stopped()
                            || dr.clicked()
                            || dr.lost_focus();
                        let temp = self.engine_temperament;
                        let rounded = (a4 * 10.0).round() / 10.0;
                        if changed {
                            self.apply_engine_tuning(rounded, temp, false, false);
                        }
                        if finish {
                            self.apply_engine_tuning(rounded, temp, true, true);
                        }
                    },
                );
                ui.add_space(10.0);

                ui.label(egui::RichText::new(self.lang.pick("律制", "Temperament")).strong());
                ui.add_space(4.0);
                let mut picked = None;
                egui::ComboBox::from_id_salt("settings-engine-temperament")
                    .width(ui.available_width())
                    .selected_text(temperament_name(self.engine_temperament, self.lang))
                    .show_ui(ui, |ui| {
                        for t in Temperament::ALL {
                            let sel = self.engine_temperament == t;
                            if ui
                                .selectable_label(sel, temperament_name(t, self.lang))
                                .clicked()
                            {
                                picked = Some(t);
                            }
                        }
                    });
                if let Some(t) = picked {
                    let a4 = self.engine_a4;
                    self.apply_engine_tuning(a4, t, true, true);
                }
                ui.add_space(10.0);
                if ui
                    .button(self.lang.pick(
                        "恢复默认（A4 = 440 Hz · 十二平均律）",
                        "Reset to A4 = 440 Hz · Equal temperament",
                    ))
                    .clicked()
                {
                    let temp = Temperament::Equal;
                    self.apply_engine_tuning(440.0, temp, true, true);
                }
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(self.lang.pick(
                        "修改后新弹奏的音符生效；Nocturne 会在后台重建引擎，期间可能有短暂静音。",
                        "New notes use the new tuning immediately; Nocturne rebuilds its engine in the background and may be briefly silent.",
                    ))
                    .size(10.5 * s)
                    .color(dim),
                );
            });
    }
}
