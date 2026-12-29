use super::piano_model_ui::{model_controls, model_tab_bar};
use super::*;

impl kwp {
    /// Open the Nocturne window, or bring it to the front.
    pub(super) fn open_nocturne_window(&mut self, ctx: &egui::Context) {
        if self.show_nocturne {
            raise_existing_window(
                &mut self.show_nocturne,
                &mut self.reopen_window,
                ctx,
                "Nocturne",
                "nocturne",
            );
        } else {
            self.show_nocturne = true;
            self.center_nocturne = true;
        }
    }

    fn persist_nocturne(&mut self) {
        let preset = self.nocturne_preset;
        let model = self.active_nocturne_model();
        let custom = self.nocturne_custom_model;
        let user = self.nocturne_user_active.clone();
        crate::config::update(move |c| {
            c.nocturne_preset = Some(preset.key().to_string());
            if preset == NocturnePreset::Custom {
                c.nocturne_custom_model = Some(custom);
            }
            c.nocturne_user_model = user;
        });
        self.shared.set_nocturne_model(model);
        self.nocturne_dirty = false;
        crate::log::log(format!(
            "Nocturne: saved {} model; rebuilding engine in background",
            preset.key()
        ));
    }

    pub(super) fn activate_nocturne_user(&mut self, name: &str) {
        let Some(pos) = self
            .nocturne_user_models
            .iter()
            .position(|(n, _)| n.eq_ignore_ascii_case(name))
        else {
            crate::log::log(format!("Nocturne: user engine '{name}' not found"));
            return;
        };
        let (name, model) = (
            self.nocturne_user_models[pos].0.clone(),
            self.nocturne_user_models[pos].1,
        );
        if self.source_gs || self.source_vst {
            self.set_source(SoundSource::Synth);
        }
        self.nocturne_user_active = Some(name.clone());
        self.nocturne_preset = NocturnePreset::Custom;
        self.nocturne_custom_model = model;
        if self.builtin_engine != BuiltinEngine::Nocturne {
            self.set_builtin_engine(BuiltinEngine::Nocturne);
        } else {
            self.shared.set_nocturne_model(model);
        }
        self.shared.resync_sustain();
        crate::config::update(|c| {
            c.nocturne_preset = Some("custom".to_string());
            c.nocturne_custom_model = Some(model);
            c.nocturne_user_model = Some(name.clone());
        });
        self.nocturne_dirty = false;
        crate::log::log(format!("Nocturne: selected user engine '{name}'"));
    }

    pub(super) fn load_nocturne_user_file(&mut self) {
        let mut dlg = rfd::FileDialog::new()
            .add_filter("Nocturne engine", &["json"])
            .add_filter("All files", &["*"]);
        if let Some(dir) = crate::engine::nocturne::user::ensure_user_engine_dir() {
            dlg = dlg.set_directory(dir);
        }
        let Some(path) = dlg.pick_file() else {
            return;
        };
        match crate::engine::nocturne::user::load_file(&path) {
            Ok((name, model)) => {
                // Import a copy into the user engine folder so it survives a
                // restart and can be cleared from the list.
                if let Err(e) = crate::engine::nocturne::user::save(&name, &model) {
                    crate::log::log(format!("Nocturne: import user engine failed: {e}"));
                }
                if let Some(pos) = self
                    .nocturne_user_models
                    .iter()
                    .position(|(n, _)| n.eq_ignore_ascii_case(&name))
                {
                    self.nocturne_user_models[pos] = (name.clone(), model);
                } else {
                    self.nocturne_user_models.push((name.clone(), model));
                }
                self.nocturne_user_models
                    .sort_by(|(a, _), (b, _)| a.to_lowercase().cmp(&b.to_lowercase()));
                self.activate_nocturne_user(&name);
                crate::log::log(format!(
                    "Nocturne: loaded user engine '{}' from {}",
                    name,
                    path.display()
                ));
            }
            Err(e) => crate::log::log(format!("Nocturne: load user engine failed: {e}")),
        }
    }

    pub(super) fn save_nocturne_user(&mut self) {
        let Some(name) = self.nocturne_user_active.clone() else {
            crate::log::log("Nocturne: not a user engine; use Save As");
            return;
        };
        let model = self.active_nocturne_model();
        match crate::engine::nocturne::user::save(&name, &model) {
            Ok(path) => {
                if let Some(pos) = self
                    .nocturne_user_models
                    .iter()
                    .position(|(n, _)| n.eq_ignore_ascii_case(&name))
                {
                    self.nocturne_user_models[pos].1 = model;
                }
                self.nocturne_dirty = false;
                crate::config::update(|c| c.nocturne_user_model = Some(name.clone()));
                crate::log::log(format!("Nocturne: saved user engine {}", path.display()));
            }
            Err(e) => crate::log::log(format!("Nocturne: save user engine failed: {e}")),
        }
    }

    pub(super) fn save_nocturne_user_as(&mut self) {
        let default_name = self
            .nocturne_user_active
            .clone()
            .unwrap_or_else(|| "nocturne".to_string());
        let mut dlg = rfd::FileDialog::new()
            .add_filter("Nocturne engine", &["json"])
            .set_file_name(format!("{default_name}.json"));
        if let Some(dir) = crate::engine::nocturne::user::ensure_user_engine_dir() {
            dlg = dlg.set_directory(dir);
        }
        let Some(mut path) = dlg.save_file() else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("json");
        }
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("engine")
            .to_string();
        let model = self.active_nocturne_model();
        if let Err(e) = crate::engine::nocturne::user::save_to_path(&path, &model) {
            crate::log::log(format!("Nocturne: save user engine failed: {e}"));
            return;
        }
        if path.parent() != Some(crate::engine::nocturne::user::user_engine_dir().as_path()) {
            if let Err(e) = crate::engine::nocturne::user::save(&name, &model) {
                crate::log::log(format!("Nocturne: copy user engine failed: {e}"));
            }
        }
        if let Some(pos) = self
            .nocturne_user_models
            .iter()
            .position(|(n, _)| n.eq_ignore_ascii_case(&name))
        {
            self.nocturne_user_models[pos] = (name.clone(), model);
        } else {
            self.nocturne_user_models.push((name.clone(), model));
        }
        self.nocturne_user_models
            .sort_by(|(a, _), (b, _)| a.to_lowercase().cmp(&b.to_lowercase()));
        self.activate_nocturne_user(&name);
        crate::log::log(format!("Nocturne: saved user engine as {}", path.display()));
    }

    pub(super) fn remove_nocturne_user(&mut self, name: &str) {
        if let Err(e) = crate::engine::nocturne::user::remove(name) {
            crate::log::log(format!("Nocturne: remove user engine failed: {e}"));
        }
        self.nocturne_user_models
            .retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        if self
            .nocturne_user_active
            .as_deref()
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
        {
            self.set_nocturne_preset(NocturnePreset::Concert);
        }
        crate::log::log(format!("Nocturne: removed user engine '{name}'"));
    }

    /// Nocturne runs on the full physical-modelling backend, with
    /// the Concert / Studio / Warm / Custom preset set and all model controls.
    pub(super) fn nocturne_window(&mut self, ctx: &egui::Context) {
        let s = crate::os::ui::dialog_scale(self.ui_scale);
        if !self.show_nocturne {
            return;
        }
        let lang = self.lang;
        let viewport_id = egui::ViewportId::from_hash_of("Nocturne");
        let mut builder = egui::ViewportBuilder::default()
            .with_title(lang.pick("夜曲 · 引擎设置", "Nocturne · Engine Settings"))
            .with_icon(app_icon())
            .with_transparent(false)
            .with_inner_size([380.0 * s, 680.0 * s])
            .with_min_inner_size([340.0 * s, 560.0 * s]);
        if self.center_nocturne {
            self.center_nocturne = false;
            if let Some(pos) = centered_viewport_pos(ctx, 380.0, 680.0) {
                builder = builder.with_position(pos);
            }
        }
        ctx.show_viewport_deferred(viewport_id, builder, |ui, _class| {
            crate::ui::app_ptr::with_app(|app| app.nocturne_window_ui(ui));
        });
    }

    /// Body of the Nocturne window (deferred viewport: own pass).
    fn nocturne_window_ui(&mut self, ui: &mut egui::Ui) {
        crate::probe::window_tick("nocturne");
        let s = crate::os::ui::dialog_scale(self.ui_scale);
        let lang = self.lang;
        let mut close_requested = false;
        let pal = self.pal;
        let mut reset_requested = false;
        let mut load_requested = false;
        let mut save_requested = false;
        let mut save_as_requested = false;
        let mut clear_requested: Option<String> = None;
        {
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                close_requested = true;
            }
            if ui
                .ctx()
                .input(|i| i.key_pressed(egui::Key::Escape) && i.modifiers.is_none())
            {
                close_requested = true;
            }
            let screen = ui.max_rect();
            ui.painter()
                .rect_filled(screen, egui::CornerRadius::ZERO, pal.bg);
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::NONE
                        .fill(pal.bg)
                        .inner_margin(egui::Margin::same((14.0 * s).round() as i8)),
                )
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(lang.pick(
                            "夜曲 · 引擎设置",
                            "Nocturne · Engine Settings",
                        ))
                        .size(20.0 * s)
                        .strong()
                        .color(pal.text),
                    );
                    ui.label(
                        egui::RichText::new(lang.pick(
                            "夜曲物理建模钢琴引擎",
                            "Nocturne physically modelled piano engine",
                        ))
                        .size(10.5 * s)
                        .color(pal.dim),
                    );
                    ui.add_space(6.0);
                    ui.spacing_mut().item_spacing.y = 3.0;

                    let mut pick_preset: Option<NocturnePreset> = None;
                    let mut pick_user: Option<String> = None;
                    let user_names: Vec<String> = self
                        .nocturne_user_models
                        .iter()
                        .map(|(n, _)| n.clone())
                        .collect();
                    let selected_text = if let Some(name) = self.nocturne_user_active.as_deref() {
                        match lang {
                            UiLang::Zh => format!("{name}（用户）"),
                            UiLang::En => format!("{name} (user)"),
                        }
                    } else {
                        nocturne_preset_name(self.nocturne_preset, lang).to_string()
                    };
                    ui.horizontal(|ui| {
                        form_label(ui, lang.pick("音色", "Sound"));
                        let combo_w = (ui.available_width() - 30.0).max(140.0);
                        egui::ComboBox::from_id_salt("nocturne-preset")
                            .width(combo_w)
                            .selected_text(selected_text)
                            .show_ui(ui, |ui| {
                                for p in NocturnePreset::FACTORY {
                                    let sel = !self.source_gs
                                        && !self.source_vst
                                        && self.builtin_engine == BuiltinEngine::Nocturne
                                        && self.nocturne_preset == p
                                        && self.nocturne_user_active.is_none();
                                    if ui
                                        .selectable_label(sel, nocturne_preset_name(p, lang))
                                        .clicked()
                                    {
                                        pick_preset = Some(p);
                                    }
                                }
                                let show_custom = self.nocturne_preset == NocturnePreset::Custom
                                    && self.nocturne_user_active.is_none();
                                if show_custom || !self.nocturne_user_models.is_empty() {
                                    ui.separator();
                                }
                                if show_custom {
                                    let _ = ui.selectable_label(
                                        true,
                                        nocturne_preset_name(NocturnePreset::Custom, lang),
                                    );
                                }
                                for (name, _) in &self.nocturne_user_models {
                                        let sel = self
                                            .nocturne_user_active
                                            .as_deref()
                                            .is_some_and(|n| n.eq_ignore_ascii_case(name));
                                        let label = match lang {
                                            UiLang::Zh => format!("{name}（用户）"),
                                            UiLang::En => format!("{name} (user)"),
                                        };
                                        if ui.selectable_label(sel, label).clicked() {
                                            pick_user = Some(name.clone());
                                        }
                                    }
                            });
                        let gear = gear_button(ui, pal).on_hover_text(lang.pick(
                            "用户引擎模型：载入 / 保存 / 清除",
                            "User engine models: load / save / clear",
                        ));
                        egui::Popup::menu(&gear)
                            .id(egui::Id::unique("kwpiano-nocturne-engine-gear-menu"))
                            .show(|ui| {
                                ui.set_min_width(160.0);
                                if ui.button(lang.pick("载入…", "Load…")).clicked() {
                                    load_requested = true;
                                    egui::Popup::close_all(ui.ctx());
                                }
                                if ui
                                    .add_enabled(
                                        self.nocturne_user_active.is_some(),
                                        egui::Button::new(lang.pick("保存", "Save")),
                                    )
                                    .clicked()
                                {
                                    save_requested = true;
                                    egui::Popup::close_all(ui.ctx());
                                }
                                if ui.button(lang.pick("另存为…", "Save As…")).clicked() {
                                    save_as_requested = true;
                                    egui::Popup::close_all(ui.ctx());
                                }
                                if !user_names.is_empty() {
                                    ui.separator();
                                    ui.menu_button(lang.pick("清除", "Clear"), |ui| {
                                        for name in &user_names {
                                            let del = lang.pick("删除", "Delete");
                                            if ui.button(format!("{del} {name}")).clicked() {
                                                clear_requested = Some(name.clone());
                                                egui::Popup::close_all(ui.ctx());
                                            }
                                        }
                                    });
                                }
                            });
                    });
                    if let Some(name) = pick_user {
                        self.activate_nocturne_user(&name);
                    } else if let Some(p) = pick_preset {
                        self.set_nocturne_preset(p);
                    }
                    if self.source_gs || self.source_vst {
                        ui.label(
                            egui::RichText::new(lang.pick(
                                "当前音源不是内置合成器；选择夜曲后会切回内置音源。",
                                "The active source is not the built-in synth; choosing a Nocturne preset switches back to it.",
                            ))
                            .size(10.0 * s)
                            .color(pal.accent),
                        );
                    }
                    ui.add_space(8.0);
                    if let Some(tab) =
                        model_tab_bar(ui, lang, self.nocturne_tab, "nocturne", pal)
                    {
                        self.nocturne_tab = tab;
                    }
                    ui.separator();
                    ui.add_space(2.0);

                    let mut m = self.active_nocturne_model();
                    let mut changed = false;
                    let mut finished = false;
                    let scroll_h = (ui.available_height() - 88.0).max(160.0);
                    egui::ScrollArea::vertical()
                        .max_height(scroll_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let (c, f) =
                                model_controls(ui, lang, self.nocturne_tab, &mut m, pal);
                            changed |= c;
                            finished |= f;
                        });
                    if changed {
                        if self.nocturne_preset == NocturnePreset::Custom {
                            self.nocturne_custom_model = m;
                        } else {
                            let old = self.nocturne_preset;
                            self.nocturne_custom_model = m;
                            self.nocturne_preset = NocturnePreset::Custom;
                            self.nocturne_user_active = None;
                            crate::config::update(|c| {
                                c.nocturne_preset = Some("custom".to_string());
                                c.nocturne_user_model = None;
                            });
                            crate::log::log(format!(
                                "Nocturne: editing {} created/switched to Custom",
                                old.key()
                            ));
                        }
                        self.nocturne_dirty = true;
                    }
                    if finished && self.nocturne_dirty {
                        self.persist_nocturne();
                    }

                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(lang.pick(
                            "修改出厂音色会自动转入「自定义」；松手后保存模型并在后台重建（约 1–3 秒）。",
                            "Editing a factory preset switches to Custom; on release the model is saved and rebuilt in the background (~1–3 s).",
                        ))
                        .size(10.0 * s)
                        .color(pal.dim),
                    );
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui
                            .button(lang.pick("重置为默认", "Reset to defaults"))
                            .on_hover_text(lang.pick(
                                "把自定义音色恢复为 Concert Grand 模型",
                                "Restore the Custom sound to the Concert Grand model",
                            ))
                            .clicked()
                        {
                            reset_requested = true;
                        }
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.label(
                                    egui::RichText::new(nocturne_preset_name(
                                        self.nocturne_preset,
                                        lang,
                                    ))
                                    .size(10.0 * s)
                                    .color(pal.dim),
                                );
                            },
                        );
                    });
                });
        }
        if load_requested {
            self.load_nocturne_user_file();
        }
        if save_requested {
            self.save_nocturne_user();
        }
        if save_as_requested {
            self.save_nocturne_user_as();
        }
        if let Some(name) = clear_requested {
            self.remove_nocturne_user(&name);
        }
        if reset_requested {
            self.nocturne_custom_model =
                crate::engine::nocturne::presets::factory(NocturnePreset::Custom);
            self.nocturne_preset = NocturnePreset::Custom;
            self.nocturne_user_active = None;
            self.nocturne_dirty = true;
            self.persist_nocturne();
        }
        if close_requested {
            self.show_nocturne = false;
            if self.nocturne_dirty {
                self.persist_nocturne();
            }
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
    }
}
