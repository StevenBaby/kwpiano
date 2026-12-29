use super::*;

const PRELUDE_BOX_W: f32 = 50.0;
const PRELUDE_GAP: f32 = 6.0;

/// One parameter block: caption above a full-width Master-volume-style
/// slider row (slider + fixed value box). `value` is stored in engine units;
/// `scale` converts it to the displayed unit (e.g. 1000 for seconds → ms).
pub(super) fn prelude_slider(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    decimals: usize,
    scale: f32,
    pal: Palette,
    s: f32,
) -> (bool, bool) {
    let row_w = ui.available_width();
    let slider_w = (row_w - PRELUDE_BOX_W * s - PRELUDE_GAP * s).max(120.0 * s);
    let mut changed = false;
    let mut finished = false;
    let mut shown = *value * scale;
    ui.label(egui::RichText::new(label).size(11.5 * s).color(pal.text));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.spacing_mut().slider_width = slider_w;
        let sr = ui.add_sized(
            [slider_w, 22.0 * s],
            egui::Slider::new(&mut shown, range.clone()).show_value(false),
        );
        changed |= sr.changed();
        finished |= sr.drag_stopped() || sr.clicked() || sr.lost_focus();
        ui.add_space(PRELUDE_GAP * s);
        let dr = fixed_value_box(
            ui,
            &mut shown,
            range,
            0.5,
            decimals,
            PRELUDE_BOX_W * s,
            22.0 * s,
        );
        changed |= dr.changed();
        finished |= dr.drag_stopped() || dr.clicked() || dr.lost_focus();
    });
    if changed {
        *value = shown / scale;
    }
    (changed, finished)
}

/// Compact tab strip for the Prelude window.
fn prelude_tab_bar(
    ui: &mut egui::Ui,
    lang: UiLang,
    current: PreludeTab,
    pal: Palette,
    s: f32,
) -> Option<PreludeTab> {
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0 * s;
        let font = egui::FontId::proportional(13.0 * s);
        for (tab, zh, en) in [
            (PreludeTab::Tone, "音色", "Tone"),
            (PreludeTab::Decay, "衰减", "Decay"),
            (PreludeTab::Envelope, "包络", "Envelope"),
            (PreludeTab::Global, "全局", "Global"),
        ] {
            let active = current == tab;
            let galley = ui.painter().layout_no_wrap(
                lang.pick(zh, en).to_string(),
                font.clone(),
                Color32::PLACEHOLDER,
            );
            let w = galley.size().x + 16.0 * s;
            let (_, rect) = ui.allocate_space(egui::vec2(w, 24.0 * s));
            let id = ui.make_persistent_id(("prelude-tab", tab as u8));
            let resp = ui
                .interact(rect, id, Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let color = if active {
                pal.accent
            } else if resp.hovered() {
                pal.text
            } else {
                pal.dim
            };
            let pt = ui.painter_at(rect);
            let pos = egui::pos2(
                rect.center().x - galley.size().x * 0.5,
                rect.center().y - galley.size().y * 0.5 - 1.0 * s,
            );
            pt.galley(pos, galley, color);
            if active {
                let line = egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 6.0 * s, rect.bottom() - 2.0 * s),
                    egui::vec2(rect.width() - 12.0 * s, 2.0 * s),
                );
                pt.rect_filled(line, cr(1.0 * s), pal.accent);
            }
            if resp.clicked() && !active {
                picked = Some(tab);
            }
        }
    });
    picked
}

macro_rules! param_row {
    ($ui:expr, $value:expr, $zh:expr, $en:expr, $lo:expr, $hi:expr, $dec:expr, $scale:expr, $lang:expr, $pal:expr, $s:expr) => {
        prelude_slider(
            $ui,
            $lang.pick($zh, $en),
            $value,
            $lo..=$hi,
            $dec,
            $scale,
            $pal,
            $s,
        )
    };
}

impl kwp {
    /// Open the Prelude window, or bring it to the front.
    pub(super) fn open_prelude_window(&mut self, ctx: &egui::Context) {
        if self.show_prelude {
            raise_existing_window(
                &mut self.show_prelude,
                &mut self.reopen_window,
                ctx,
                "Prelude",
                "prelude",
            );
        } else {
            self.show_prelude = true;
            self.center_prelude = true;
        }
    }

    pub(super) fn persist_prelude(&mut self) {
        let mut map = std::collections::BTreeMap::new();
        for p in Preset::ALL {
            let patch = self.prelude_patches[p.index()];
            if patch != PreludePatch::factory(p) {
                map.insert(p.key().to_string(), patch);
            }
        }
        let params = self.prelude_params;
        let preset = self.preset;
        let user = self.prelude_user_active.clone();
        let changed_count = map.len();
        crate::config::update(move |c| {
            c.preset = Some(preset.key().to_string());
            c.prelude = Some(params);
            c.prelude_patches = if map.is_empty() { None } else { Some(map) };
            c.prelude_user_model = user;
        });
        self.prelude_dirty = false;
        crate::log::log(format!(
            "Prelude: saved (tune={:+.0}ct width={:.0}% · {changed_count} custom sound(s))",
            self.prelude_params.tune_cents, self.prelude_params.width
        ));
    }

    fn prelude_user_model(&self) -> crate::engine::prelude_user::PreludeUserEngine {
        crate::engine::prelude_user::PreludeUserEngine {
            params: self.prelude_params,
            patch: self.prelude_patches[Preset::Custom.index()],
        }
        .clamped()
    }

    pub(super) fn activate_prelude_user(&mut self, name: &str) {
        let Some(pos) = self
            .prelude_user_models
            .iter()
            .position(|(n, _)| n.eq_ignore_ascii_case(name))
        else {
            crate::log::log(format!("Prelude: user engine '{name}' not found"));
            return;
        };
        let (name, model) = (
            self.prelude_user_models[pos].0.clone(),
            self.prelude_user_models[pos].1,
        );
        if self.source_gs || self.source_vst {
            self.set_source(SoundSource::Synth);
        }
        if self.builtin_engine != BuiltinEngine::Prelude {
            self.set_builtin_engine(BuiltinEngine::Prelude);
        }
        self.prelude_user_active = Some(name.clone());
        self.preset = Preset::Custom;
        self.prelude_params = model.params;
        self.prelude_patches[Preset::Custom.index()] = model.patch;
        self.shared.set_prelude_params(&model.params);
        self.shared.set_prelude_patch(Preset::Custom, &model.patch);
        self.shared.send(SynthMsg::SetPreset(Preset::Custom));
        self.prelude_dirty = false;
        self.persist_prelude();
        crate::log::log(format!("Prelude: selected user engine '{name}'"));
    }

    pub(super) fn load_prelude_user_file(&mut self) {
        let mut dlg = rfd::FileDialog::new()
            .add_filter("Prelude engine", &["json"])
            .add_filter("All files", &["*"]);
        if let Some(dir) = crate::engine::prelude_user::ensure_user_engine_dir() {
            dlg = dlg.set_directory(dir);
        }
        let Some(path) = dlg.pick_file() else {
            return;
        };
        match crate::engine::prelude_user::load_file(&path) {
            Ok((name, model)) => {
                if let Err(e) = crate::engine::prelude_user::save(&name, &model) {
                    crate::log::log(format!("Prelude: import user engine failed: {e}"));
                }
                if let Some(pos) = self
                    .prelude_user_models
                    .iter()
                    .position(|(n, _)| n.eq_ignore_ascii_case(&name))
                {
                    self.prelude_user_models[pos] = (name.clone(), model);
                } else {
                    self.prelude_user_models.push((name.clone(), model));
                }
                self.prelude_user_models
                    .sort_by(|(a, _), (b, _)| a.to_lowercase().cmp(&b.to_lowercase()));
                self.activate_prelude_user(&name);
                crate::log::log(format!(
                    "Prelude: loaded user engine '{}' from {}",
                    name,
                    path.display()
                ));
            }
            Err(e) => crate::log::log(format!("Prelude: load user engine failed: {e}")),
        }
    }

    pub(super) fn save_prelude_user(&mut self) {
        let Some(name) = self.prelude_user_active.clone() else {
            crate::log::log("Prelude: not a user engine; use Save As");
            return;
        };
        let model = self.prelude_user_model();
        match crate::engine::prelude_user::save(&name, &model) {
            Ok(path) => {
                if let Some(pos) = self
                    .prelude_user_models
                    .iter()
                    .position(|(n, _)| n.eq_ignore_ascii_case(&name))
                {
                    self.prelude_user_models[pos].1 = model;
                }
                self.prelude_dirty = false;
                crate::config::update(|c| c.prelude_user_model = Some(name.clone()));
                crate::log::log(format!("Prelude: saved user engine {}", path.display()));
            }
            Err(e) => crate::log::log(format!("Prelude: save user engine failed: {e}")),
        }
    }

    pub(super) fn save_prelude_user_as(&mut self) {
        let default_name = self
            .prelude_user_active
            .clone()
            .unwrap_or_else(|| "prelude".to_string());
        let mut dlg = rfd::FileDialog::new()
            .add_filter("Prelude engine", &["json"])
            .set_file_name(format!("{default_name}.json"));
        if let Some(dir) = crate::engine::prelude_user::ensure_user_engine_dir() {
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
        let model = self.prelude_user_model();
        if let Err(e) = crate::engine::prelude_user::save_to_path(&path, &model) {
            crate::log::log(format!("Prelude: save user engine failed: {e}"));
            return;
        }
        if path.parent() != Some(crate::engine::prelude_user::user_engine_dir().as_path()) {
            if let Err(e) = crate::engine::prelude_user::save(&name, &model) {
                crate::log::log(format!("Prelude: copy user engine failed: {e}"));
            }
        }
        if let Some(pos) = self
            .prelude_user_models
            .iter()
            .position(|(n, _)| n.eq_ignore_ascii_case(&name))
        {
            self.prelude_user_models[pos] = (name.clone(), model);
        } else {
            self.prelude_user_models.push((name.clone(), model));
        }
        self.prelude_user_models
            .sort_by(|(a, _), (b, _)| a.to_lowercase().cmp(&b.to_lowercase()));
        self.activate_prelude_user(&name);
        crate::log::log(format!("Prelude: saved user engine as {}", path.display()));
    }

    pub(super) fn remove_prelude_user(&mut self, name: &str) {
        if let Err(e) = crate::engine::prelude_user::remove(name) {
            crate::log::log(format!("Prelude: remove user engine failed: {e}"));
        }
        self.prelude_user_models
            .retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        if self
            .prelude_user_active
            .as_deref()
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
        {
            self.set_preset(Preset::Grand);
        }
        crate::log::log(format!("Prelude: removed user engine '{name}'"));
    }

    /// Prelude: per-sound complete controls for the built-in engine.
    pub(super) fn prelude_window(&mut self, ctx: &egui::Context) {
        if !self.show_prelude {
            return;
        }
        let lang = self.lang;
        let s = crate::os::ui::dialog_scale(self.ui_scale);
        let viewport_id = egui::ViewportId::from_hash_of("Prelude");
        let mut builder = egui::ViewportBuilder::default()
            .with_title(lang.pick("前奏", "Prelude"))
            .with_icon(app_icon())
            .with_transparent(false)
            .with_inner_size([380.0 * s, 660.0 * s])
            .with_min_inner_size([340.0 * s, 560.0 * s]);
        if self.center_prelude {
            self.center_prelude = false;
            if let Some(pos) = centered_viewport_pos(ctx, 380.0, 660.0) {
                builder = builder.with_position(pos);
            }
        }
        ctx.show_viewport_deferred(viewport_id, builder, |ui, _class| {
            crate::ui::app_ptr::with_app(|app| app.prelude_window_ui(ui));
        });
    }

    /// Body of the Prelude window (deferred viewport: own pass).
    fn prelude_window_ui(&mut self, ui: &mut egui::Ui) {
        crate::probe::window_tick("prelude");
        let s = crate::os::ui::dialog_scale(self.ui_scale);
        let mut close_requested = false;
        let lang = self.lang;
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
                        egui::RichText::new(lang.pick("前奏", "Prelude"))
                            .size(21.0 * s)
                            .strong()
                            .color(pal.text),
                    );
                    ui.label(
                        egui::RichText::new(lang.pick(
                            "前奏 · 可调加法/模态合成核心 · 每个音色独立参数",
                            "Prelude · adjustable additive/modal core · per-sound parameters",
                        ))
                        .size(10.5 * s)
                        .color(pal.dim),
                    );
                    ui.add_space(6.0);
                    ui.spacing_mut().item_spacing.y = 3.0;

                    // Sound selector.
                    let mut pick_preset: Option<Preset> = None;
                    let mut pick_user: Option<String> = None;
                    let user_names: Vec<String> = self
                        .prelude_user_models
                        .iter()
                        .map(|(n, _)| n.clone())
                        .collect();
                    let selected_text = if let Some(name) = self.prelude_user_active.as_deref() {
                        match lang {
                            UiLang::Zh => format!("{name}（用户）"),
                            UiLang::En => format!("{name} (user)"),
                        }
                    } else {
                        preset_name(self.preset, lang).to_string()
                    };
                    ui.horizontal(|ui| {
                        form_label(ui, lang.pick("音色", "Sound"));
                        let combo_w = (ui.available_width() - 30.0).max(140.0);
                        egui::ComboBox::from_id_salt("prelude-preset")
                            .width(combo_w)
                            .selected_text(selected_text)
                            .show_ui(ui, |ui| {
                                for p in Preset::FACTORY {
                                    let sel = !self.source_gs
                                        && !self.source_vst
                                        && self.builtin_engine == BuiltinEngine::Prelude
                                        && self.preset == p
                                        && self.prelude_user_active.is_none();
                                    if ui.selectable_label(sel, preset_name(p, lang)).clicked() {
                                        pick_preset = Some(p);
                                    }
                                }
                                let show_custom = self.preset == Preset::Custom
                                    && self.prelude_user_active.is_none();
                                if show_custom || !self.prelude_user_models.is_empty() {
                                    ui.separator();
                                }
                                if show_custom {
                                    let _ = ui.selectable_label(
                                        true,
                                        preset_name(Preset::Custom, lang),
                                    );
                                }
                                for (name, _) in &self.prelude_user_models {
                                        let sel = self
                                            .prelude_user_active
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
                            .id(egui::Id::unique("kwpiano-prelude-engine-gear-menu"))
                            .show(|ui| {
                                ui.set_min_width(160.0);
                                if ui.button(lang.pick("载入…", "Load…")).clicked() {
                                    load_requested = true;
                                    egui::Popup::close_all(ui.ctx());
                                }
                                if ui
                                    .add_enabled(
                                        self.prelude_user_active.is_some(),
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
                        self.activate_prelude_user(&name);
                    } else if let Some(p) = pick_preset {
                        self.set_preset(p);
                    }
                    if self.source_gs || self.source_vst {
                        ui.label(
                            egui::RichText::new(lang.pick(
                                "当前音源不是内置合成器；以下参数会在切回内置音色后生效。",
                                "The active source is not the built-in synth; these controls apply when switching back to a built-in sound.",
                            ))
                            .size(10.0 * s)
                            .color(pal.accent),
                        );
                    }

                    ui.add_space(10.0);
                    if let Some(tab) = prelude_tab_bar(ui, lang, self.prelude_tab, pal, s) {
                        self.prelude_tab = tab;
                    }
                    ui.separator();
                    ui.add_space(2.0);

                    let preset_idx = self.preset.index();
                    let mut patch = self.prelude_patches[preset_idx];
                    let mut global = self.prelude_params;
                    let mut changed = false;
                    let mut finished = false;

                    match self.prelude_tab {
                        PreludeTab::Tone => {
                            let (c, f) = param_row!(
                                ui, &mut patch.tilt_base, "倾斜（基础亮度）", "Tilt (base)",
                                0.1, 4.0, 2, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.tilt_vel, "倾斜力度响应", "Tilt (velocity)",
                                0.0, 3.0, 2, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.inharm_base, "非谐性 (×1e-4)", "Inharmonicity (×1e-4)",
                                0.0, 20.0, 2, 10_000.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.inharm_pitch, "非谐性斜率 (×1e-4)", "Inharm. Slope (×1e-4)",
                                0.0, 20.0, 2, 10_000.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.detune_base, "失谐 (音分)", "Detune (cents)",
                                0.0, 20.0, 2, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.detune_pitch, "失谐斜率 (音分)", "Detune Slope (cents)",
                                0.0, 20.0, 2, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.strike, "击弦点 (0–0.45)", "Strike (0–0.45)",
                                0.0, 0.45, 3, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.partials, "分音数 (1–12)", "Partials (1–12)",
                                1.0, 12.0, 0, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.reverb, "混响", "Reverb",
                                0.0, 1.0, 2, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                        }
                        PreludeTab::Decay => {
                            let (c, f) = param_row!(
                                ui, &mut patch.decay_base, "衰减速率", "Decay Rate",
                                0.0, 10.0, 3, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.decay_pitch, "音高衰减斜率", "Decay Key Slope",
                                0.0, 10.0, 2, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.decay_exp, "衰减曲线指数", "Decay Curve",
                                0.25, 4.0, 2, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.edge_base, "分音衰减", "Partial Damping",
                                0.0, 2.0, 2, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.edge_extra, "高次分音衰减", "Damping Slope",
                                0.0, 2.0, 2, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.edge_exp, "分音衰减指数", "Damping Curve",
                                0.25, 3.0, 2, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.slow_mix, "余韵混合", "Aftersound Mix",
                                0.0, 0.92, 2, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.slow_rate, "余韵衰减率", "Aftersound Rate",
                                0.01, 1.0, 2, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                        }
                        PreludeTab::Envelope => {
                            let (c, f) = param_row!(
                                ui, &mut patch.attack_base, "起音 (ms)", "Attack (ms)",
                                0.0, 1000.0, 1, 1000.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.attack_vel, "起音力度斜率 (ms)", "Attack Velocity (ms)",
                                0.0, 500.0, 1, 1000.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.release_base, "释放 (ms)", "Release (ms)",
                                0.0, 5000.0, 0, 1000.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.release_pitch, "释放斜率 (ms)", "Release Key (ms)",
                                0.0, 2000.0, 0, 1000.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.level_gain, "电平", "Level",
                                0.0, 2.0, 2, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.level_floor, "力度下限", "Velocity Floor",
                                0.0, 1.0, 2, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.level_exp, "力度曲线", "Velocity Curve",
                                0.25, 3.0, 2, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.hammer, "槌击噪声", "Hammer Noise",
                                0.0, 0.5, 3, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut patch.hammer_hz, "槌击频率 (Hz)", "Hammer Freq (Hz)",
                                200.0, 12000.0, 0, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                        }
                        PreludeTab::Global => {
                            let (c, f) = param_row!(
                                ui, &mut global.tune_cents, "音高微调 (ct)", "Tune (ct)",
                                -100.0, 100.0, 0, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut global.width, "立体声宽度 (%)", "Stereo Width (%)",
                                0.0, 200.0, 0, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            let (c, f) = param_row!(
                                ui, &mut global.sustain_voices,
                                "延音复音上限 (4–32)", "Sustain Voices (4–32)",
                                4.0, 32.0, 0, 1.0, lang, pal, s
                            );
                            changed |= c;
                            finished |= f;
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new(lang.pick(
                                    "全局参数实时作用于所有音色；Tone / Decay / Envelope 的参数属于当前音色，修改对新触发的音符生效。",
                                    "Global controls apply live to every sound; Tone / Decay / Envelope belong to the current sound and apply to new notes.",
                                ))
                                .size(10.0 * s)
                                .color(pal.dim),
                            );
                        }
                    }

                    if changed {
                        if self.prelude_tab == PreludeTab::Global {
                            global = global.clamped();
                            self.prelude_params = global;
                            self.shared.set_prelude_params(&global);
                        } else {
                            patch = patch.clamped();
                            if self.preset == Preset::Custom {
                                self.prelude_patches[preset_idx] = patch;
                                self.shared.set_prelude_patch(Preset::Custom, &patch);
                            } else {
                                // Editing a factory sound never modifies it: copy it
                                // into Custom (with the edit applied) and switch there.
                                let old = self.preset;
                                let custom_idx = Preset::Custom.index();
                                self.prelude_patches[custom_idx] = patch;
                                self.shared.set_prelude_patch(Preset::Custom, &patch);
                                self.set_preset(Preset::Custom);
                                crate::log::log(format!(
                                    "Prelude: editing {} created/switched to Custom",
                                    old.key()
                                ));
                            }
                        }
                        self.prelude_dirty = true;
                    }
                    if finished && self.prelude_dirty {
                        self.persist_prelude();
                    }

                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(lang.pick(
                            "修改任意出厂音色会自动转入「自定义」音色；全局音高与立体声宽度实时生效。",
                            "Editing a factory sound automatically switches to Custom; global tune and width apply live.",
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
                                "恢复当前音色的出厂参数（同时重置全局音高与宽度）",
                                "Restore the current sound's factory parameters (and global tune/width)",
                            ))
                            .clicked()
                        {
                            reset_requested = true;
                        }
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.label(
                                    egui::RichText::new(match lang {
                                        UiLang::Zh => format!(
                                            "{} · 音高 {:+.0}ct · 宽度 {:.0}%",
                                            preset_name(self.preset, lang),
                                            self.prelude_params.tune_cents,
                                            self.prelude_params.width
                                        ),
                                        UiLang::En => format!(
                                            "{} · tune {:+.0}ct · width {:.0}%",
                                            preset_name(self.preset, lang),
                                            self.prelude_params.tune_cents,
                                            self.prelude_params.width
                                        ),
                                    })
                                    .size(10.0 * s)
                                    .color(pal.dim),
                                );
                            },
                        );
                    });
                });
        }
        if load_requested {
            self.load_prelude_user_file();
        }
        if save_requested {
            self.save_prelude_user();
        }
        if save_as_requested {
            self.save_prelude_user_as();
        }
        if let Some(name) = clear_requested {
            self.remove_prelude_user(&name);
        }
        if reset_requested {
            self.prelude_user_active = None;
            let idx = self.preset.index();
            let patch = PreludePatch::factory(self.preset);
            self.prelude_patches[idx] = patch;
            self.shared.set_prelude_patch(self.preset, &patch);
            let global = PreludeParams::default();
            self.prelude_params = global;
            self.shared.set_prelude_params(&global);
            self.prelude_dirty = true;
            self.persist_prelude();
        }
        if close_requested {
            self.show_prelude = false;
            if self.prelude_dirty {
                self.persist_prelude();
            }
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
    }
}
