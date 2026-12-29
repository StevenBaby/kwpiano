use super::super::*;

/// Last completed background adapter list (for MCP settings_get, read-only).
static GPU_ADAPTERS_CACHE: std::sync::Mutex<Option<Vec<(String, bool)>>> =
    std::sync::Mutex::new(None);
/// True while the GPU adapter enumeration worker is running.
static GPU_PROBE_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// CPU-side adapter list gathered off the UI thread (empty until ready).
pub(crate) fn gpu_adapters() -> Vec<(String, bool)> {
    GPU_ADAPTERS_CACHE
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_default()
}

/// True while the background GPU detection thread is running.
pub(crate) fn gpu_probe_active() -> bool {
    GPU_PROBE_ACTIVE.load(std::sync::atomic::Ordering::Relaxed)
}

impl kwp {
    /// Poll/trigger the background GPU adapter enumeration. Never blocks the
    /// UI thread: the worker is started once (ideally right after the first
    /// frame) and polled with `try_recv`. Returns true while a probe is in flight.
    pub(crate) fn poll_gpu_cache(&mut self, ctx: &egui::Context) -> bool {
        if self.gpu_cache.is_some() {
            return false;
        }
        if let Some(rx) = &self.gpu_probe_rx {
            match rx.try_recv() {
                Ok(list) => {
                    if let Ok(mut g) = GPU_ADAPTERS_CACHE.lock() {
                        *g = Some(list.clone());
                    }
                    self.gpu_cache = Some(list);
                    self.gpu_probe_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    if let Ok(mut g) = GPU_ADAPTERS_CACHE.lock() {
                        *g = Some(Vec::new());
                    }
                    self.gpu_cache = Some(Vec::new());
                    self.gpu_probe_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.gpu_cache.is_none() && self.gpu_probe_rx.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = ctx.clone();
            GPU_PROBE_ACTIVE.store(true, std::sync::atomic::Ordering::Relaxed);
            crate::log::log("gpu: background adapter detection started");
            let spawn = std::thread::Builder::new()
                .name("kwpiano-gpu-probe".to_string())
                .spawn(move || {
                    let t = std::time::Instant::now();
                    let list = std::panic::catch_unwind(super::super::enumerate_gpu_adapters)
                        .unwrap_or_else(|_| {
                            crate::log::log("gpu: adapter detection panicked");
                            Vec::new()
                        });
                    crate::log::log(format!(
                        "gpu: background adapter detection finished in {:.1} ms ({} adapter(s))",
                        t.elapsed().as_secs_f64() * 1000.0,
                        list.len()
                    ));
                    GPU_PROBE_ACTIVE.store(false, std::sync::atomic::Ordering::Relaxed);
                    let _ = tx.send(list);
                    ctx.request_repaint();
                });
            if spawn.is_ok() {
                self.gpu_probe_rx = Some(rx);
            } else {
                GPU_PROBE_ACTIVE.store(false, std::sync::atomic::Ordering::Relaxed);
                self.gpu_cache = Some(Vec::new());
                crate::log::log("gpu: failed to spawn adapter detection thread");
            }
        }
        self.gpu_probe_rx.is_some()
    }

    pub(super) fn settings_tab_interface(&mut self, ui: &mut egui::Ui, scroll_h: f32) {
        let s = self.dialog_scale();
        egui::ScrollArea::vertical()
            .id_salt("settings-scroll-interface")
            .auto_shrink([false, false])
            .max_height(scroll_h)
            .show(ui, |ui| {
                        // ---- interface
                        if self.poll_gpu_cache(ui.ctx()) {
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_millis(80));
                        }
                        ui.label(egui::RichText::new(self.lang.pick("界面", "Interface")).strong());
                        let mut pick_lang: Option<LangPref> = None;
                        ui.horizontal(|ui| {
                            form_label(ui, self.lang.pick("语言", "Language"));
                            egui::ComboBox::from_id_salt("settings-language")
                                .width(ui.available_width())
                                .selected_text(self.lang_pref.menu_label())
                                .show_ui(ui, |ui| {
                                    for lp in LangPref::ALL {
                                        if ui
                                            .selectable_label(self.lang_pref == lp, lp.menu_label())
                                            .clicked()
                                        {
                                            pick_lang = Some(lp);
                                        }
                                    }
                                });
                        });
                        if let Some(lp) = pick_lang {
                            self.set_lang_pref(lp, ui.ctx());
                        }
                        let gpu_list = self.gpu_cache.clone().unwrap_or_default();
                        let mut pick_gpu: Option<RenderGpu> = None;
                        ui.horizontal(|ui| {
                            form_label(ui, self.lang.pick("渲染显卡", "Render GPU"));
                            let auto_label = self
                                .lang
                                .pick("自动（系统默认 OpenGL）", "Auto (system default OpenGL)")
                                .to_string();
                            let discrete_names: Vec<String> = gpu_list
                                .iter()
                                .filter(|(_, d)| *d)
                                .map(|(n, _)| n.clone())
                                .collect();
                            let discrete_label = if discrete_names.is_empty() {
                                self.lang.pick("独立显卡", "Discrete GPU").to_string()
                            } else {
                                format!(
                                    "{} ({})",
                                    self.lang.pick("独立显卡", "Discrete GPU"),
                                    discrete_names.join(", ")
                                )
                            };
                            let bw = crate::os::wgpu::wgpu_backend_name();
                            let wgpu_label = format!(
                                "{} ({bw})",
                                self.lang.pick("兼容模式", "Compatible")
                            );
                            let cur_label = match &self.render_gpu {
                                RenderGpu::Auto => auto_label.clone(),
                                RenderGpu::Adapter(name) => name.clone(),
                                RenderGpu::Discrete => discrete_label.clone(),
                                RenderGpu::Wgpu => wgpu_label.clone(),
                            };
                            let mut gpu_options: Vec<RenderGpu> = vec![RenderGpu::Auto];
                            for (name, _) in &gpu_list {
                                gpu_options.push(RenderGpu::Adapter(name.clone()));
                            }
                            // Generic wgpu fallback: let wgpu pick a
                            // high-performance adapter when no exact GPU is chosen.
                            gpu_options.push(RenderGpu::Wgpu);
                            if !gpu_options.iter().any(|g| g == &self.render_gpu) {
                                gpu_options.push(self.render_gpu.clone());
                            }
                            egui::ComboBox::from_id_salt("settings-render-gpu")
                                .width(ui.available_width())
                                .selected_text(cur_label)
                                .show_ui(ui, |ui| {
                                    for g in &gpu_options {
                                        let label: &str = match g {
                                            RenderGpu::Auto => auto_label.as_str(),
                                            RenderGpu::Adapter(name) => name.as_str(),
                                            RenderGpu::Discrete => discrete_label.as_str(),
                                            RenderGpu::Wgpu => wgpu_label.as_str(),
                                        };
                                        let is_active = g == &self.render_gpu_active;
                                        let tip = match g {
                                            RenderGpu::Auto => self.lang.pick(
                                                "由系统选择 OpenGL 显卡（启动最快）",
                                                "Let the system pick the OpenGL GPU (fastest startup)",
                                            )
                                            .to_string(),
                                            RenderGpu::Adapter(_) => self
                                                .lang
                                                .pick(
                                                    "使用 {bw}/wgpu 在这块显卡上渲染（重启生效）",
                                                    "Render with {bw}/wgpu on this specific GPU (restart to apply)",
                                                )
                                                .replace("{bw}", bw),
                                            RenderGpu::Discrete => self.lang.pick(
                                                "强制使用独立显卡，修复 Intel 核显 OpenGL 闪烁（启动较慢）",
                                                "Force the discrete GPU to fix Intel iGPU OpenGL flicker (slower startup)",
                                            )
                                            .to_string(),
                                            RenderGpu::Wgpu => self
                                                .lang
                                                .pick(
                                                    "兼容模式：使用 {bw}/wgpu，由 wgpu 自动选择高性能显卡（启动较慢）",
                                                    "Compatible mode: {bw}/wgpu with automatic high-performance adapter selection (slower startup)",
                                                )
                                                .replace("{bw}", bw),
                                        };
                                        let text = if is_active {
                                            egui::RichText::new(label)
                                                .strong()
                                                .color(self.pal.accent)
                                        } else {
                                            egui::RichText::new(label)
                                        };
                                        if ui
                                            .selectable_label(is_active, text)
                                            .on_hover_text(tip)
                                            .clicked()
                                        {
                                            pick_gpu = Some(g.clone());
                                        }
                                    }
                                    if gpu_list.is_empty() && self.gpu_probe_rx.is_some() {
                                        ui.add_enabled(
                                            false,
                                            egui::Label::new(self.lang.pick(
                                                "正在检测显卡…",
                                                "Detecting GPUs…",
                                            )),
                                        );
                                    }
                                })
                                .response
                                .on_hover_text(self.lang.pick(
                                    "切换后需要重启 kwpiano 生效",
                                    "Restart kwpiano after changing this",
                                ));
                        });
                        if let Some(g) = pick_gpu {
                            if g != self.render_gpu {
                                let key = g.key();
                                self.render_gpu = g;
                                crate::config::update(|c| {
                                    c.render_gpu = Some(key.clone())
                                });
                                crate::log::log(format!(
                                    "render gpu preference: {} (restart to apply)",
                                    key
                                ));
                            }
                        }
                        if self.render_gpu != self.render_gpu_active {
                            ui.label(
                                egui::RichText::new(self.lang.pick(
                                    "修改后需要重启 kwpiano 才能生效",
                                    "Restart kwpiano to apply this change",
                                ))
                                .size(11.0 * s)
                                .color(self.pal.dim),
                            );
                        }
                        let mut pick_quality: Option<GraphicsQuality> = None;
                        ui.horizontal(|ui| {
                            form_label(ui, self.lang.pick("画质", "Graphics quality"));
                            egui::ComboBox::from_id_salt("settings-graphics-quality")
                                .width(ui.available_width())
                                .selected_text(self.graphics_quality.label(self.lang))
                                .show_ui(ui, |ui| {
                                    for q in GraphicsQuality::ALL {
                                        let tip = match q {
                                            GraphicsQuality::High => self.lang.pick(
                                                "全部光晕、3D 阴影和渐变，动画约 60 fps",
                                                "All glow, 3D shadows and gradients; animation ~60 fps",
                                            ),
                                            GraphicsQuality::Medium => self.lang.pick(
                                                "减少光晕层数和部分 3D 细节，动画约 45 fps",
                                                "Fewer glow layers and some 3D detail; animation ~45 fps",
                                            ),
                                            GraphicsQuality::Low => self.lang.pick(
                                                "关闭光晕与 3D 阴影/高光，动画约 30 fps，CPU 占用最低",
                                                "No glow, 3D shadows or highlights; animation ~30 fps, lowest CPU",
                                            ),
                                        };
                                        if ui
                                            .selectable_label(self.graphics_quality == q, q.label(self.lang))
                                            .on_hover_text(tip)
                                            .clicked()
                                        {
                                            pick_quality = Some(q);
                                        }
                                    }
                                })
                                .response
                                .on_hover_text(self.lang.pick(
                                    "视觉效果和动画刷新率，立即生效并保存",
                                    "Visual effects and animation frame rate; applies immediately and is saved",
                                ));
                        });
                        if let Some(q) = pick_quality {
                            if q != self.graphics_quality {
                                self.graphics_quality = q;
                                crate::config::update(|c| {
                                    c.graphics_quality = Some(q.key().to_string())
                                });
                                crate::log::log(format!("graphics quality: {}", q.key()));
                            }
                        }
                        let mut ui_scale_choices: Vec<Option<f32>> = vec![
                            None,
                            Some(0.75),
                            Some(0.8),
                            Some(0.9),
                            Some(1.0),
                            Some(1.1),
                            Some(1.25),
                            Some(1.5),
                            Some(1.75),
                            Some(2.0),
                        ];
                        if let Some(cur) = self.ui_scale_pref
                            && !ui_scale_choices
                                .iter()
                                .any(|o| o.is_some_and(|v| (v - cur).abs() < 0.001))
                        {
                            ui_scale_choices.push(Some(cur));
                        }
                        let mut pick_ui_scale: Option<Option<f32>> = None;
                        ui.horizontal(|ui| {
                            form_label(ui, self.lang.pick("界面缩放", "UI scale"));
                            let cur_label = match self.ui_scale_pref {
                                Some(v) => format!("{:.0}%", v * 100.0),
                                None => format!(
                                    "{} ({:.0}%)",
                                    self.lang.pick("自动（跟随窗口）", "Auto (fit window)"),
                                    self.ui_scale * 100.0
                                ),
                            };
                            egui::ComboBox::from_id_salt("settings-ui-scale")
                                .width(ui.available_width())
                                .selected_text(cur_label)
                                .show_ui(ui, |ui| {
                                    for opt in ui_scale_choices {
                                        let label = match opt {
                                            Some(v) => format!("{:.0}%", v * 100.0),
                                            None => self
                                                .lang
                                                .pick("自动（跟随窗口）", "Auto (fit window)")
                                                .to_string(),
                                        };
                                        let sel = match (self.ui_scale_pref, opt) {
                                            (None, None) => true,
                                            (Some(a), Some(b)) => (a - b).abs() < 0.001,
                                            _ => false,
                                        };
                                        if ui.selectable_label(sel, label).clicked() {
                                            pick_ui_scale = Some(opt);
                                        }
                                    }
                                })
                                .response
                                .on_hover_text(self.lang.pick(
                                    "自动按窗口宽度缩放；选择百分比后固定按该比例缩放主界面和对话框",
                                    "Auto scales with the window width; pick a percentage to use a fixed scale for the main UI and dialogs",
                                ));
                        });
                        if let Some(opt) = pick_ui_scale
                            && opt != self.ui_scale_pref
                        {
                            self.ui_scale_pref = opt;
                            crate::config::update(|c| c.ui_scale = opt);
                            crate::log::log(match opt {
                                Some(v) => format!("ui scale: {:.0}% (manual)", v * 100.0),
                                None => "ui scale: auto".to_string(),
                            });
                            ui.ctx().request_repaint();
                        }
                        let mut pick_layout: Option<KeyboardLayout> = None;
                        let mut pick_layout_none = false;
                        ui.horizontal(|ui| {
                            form_label(ui, self.lang.pick("键盘布局", "Keyboard layout"));
                            let layout_text = if self.show_layout {
                                self.layout_kind.label(self.lang).to_string()
                            } else {
                                self.lang.pick("无", "None").to_string()
                            };
                            egui::ComboBox::from_id_salt("settings-keyboard-layout")
                                .width(ui.available_width())
                                .selected_text(layout_text)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_label(
                                            !self.show_layout,
                                            self.lang.pick("无", "None"),
                                        )
                                        .clicked()
                                    {
                                        pick_layout_none = true;
                                    }
                                    for k in KeyboardLayout::ALL {
                                        let sel = self.show_layout && self.layout_kind == k;
                                        if ui.selectable_label(sel, k.label(self.lang)).clicked() {
                                            pick_layout = Some(k);
                                        }
                                    }
                                });
                        });
                        if pick_layout_none {
                            if self.show_layout {
                                self.show_layout = false;
                                self.pending_fit = true;
                                crate::config::update(|c| c.show_layout = Some(false));
                                crate::log::log("keyboard layout: None (hidden)");
                            }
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
                        }
                        let mut pick_keymap: Option<String> = None;
                        ui.horizontal(|ui| {
                            form_label(ui, self.lang.pick("键盘映射", "Keymap"));
                            let cur_name = if self.keymap.user {
                                match self.lang {
                                UiLang::Zh => format!("{}（自定义）", self.keymap.name),
                                UiLang::En => format!("{} (custom)", self.keymap.name),
                            }
                            } else {
                                self.keymap.name.clone()
                            };
                            egui::ComboBox::from_id_salt("settings-keymap")
                                .width(ui.available_width())
                                .selected_text(cur_name)
                                .show_ui(ui, |ui| {
                                    for m in &self.keymaps {
                                        let label = if m.user {
                                            match self.lang {
                                            UiLang::Zh => format!("{}（自定义）", m.name),
                                            UiLang::En => format!("{} (custom)", m.name),
                                        }
                                        } else {
                                            m.name.clone()
                                        };
                                        let sel = m.name.eq_ignore_ascii_case(&self.keymap.name);
                                        if ui.selectable_label(sel, label).clicked() {
                                            pick_keymap = Some(m.name.clone());
                                        }
                                    }
                                });
                        });
                        if let Some(name) = pick_keymap {
                            self.apply_keymap(&name);
                        }
                        ui.horizontal(|ui| {
                            if ui.button(self.lang.pick("重新加载映射", "Reload keymap")).clicked() {
                                self.reload_keymaps();
                            }
                            if ui.button(self.lang.pick("打开映射文件夹", "Open keymap folder")).clicked() {
                                if let Some(dir) = keymap::ensure_user_keymap_dir() {
                                    crate::os::shell::open_dir(&dir);
                                }
                            }
                        });
                        let mut pick_piano_view: Option<PianoView> = None;
                        let mut pick_piano_none = false;
                        ui.horizontal(|ui| {
                            form_label(ui, self.lang.pick("钢琴视图", "Piano view"));
                            let view_text = if self.show_piano {
                                self.piano_view.label(self.lang).to_string()
                            } else {
                                self.lang.pick("无", "None").to_string()
                            };
                            egui::ComboBox::from_id_salt("settings-piano-view")
                                .width(ui.available_width())
                                .selected_text(view_text)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_label(
                                            !self.show_piano,
                                            self.lang.pick("无", "None"),
                                        )
                                        .clicked()
                                    {
                                        pick_piano_none = true;
                                    }
                                    for v in PianoView::ALL {
                                        let tip = match v {
                                            PianoView::Flat => self.lang.pick(
                                                "原来的 2D 平面钢琴键盘",
                                                "Original flat 2D piano keyboard",
                                            ),
                                            PianoView::Perspective => self.lang.pick(
                                                "3D 俯视透视钢琴键盘（键面明暗/黑键抬高）",
                                                "3D top-down perspective keyboard with shaded faces and raised black keys",
                                            ),
                                        };
                                        let sel = self.show_piano && self.piano_view == v;
                                        if ui
                                            .selectable_label(sel, v.label(self.lang))
                                            .on_hover_text(tip)
                                            .clicked()
                                        {
                                            pick_piano_view = Some(v);
                                        }
                                    }
                                });
                        });
                        if pick_piano_none {
                            if self.show_piano {
                                self.show_piano = false;
                                self.pending_fit = true;
                                crate::config::update(|c| c.show_piano = Some(false));
                                crate::log::log("piano view: None (hidden)");
                            }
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
                        }
                        ui.horizontal(|ui| {
                            form_label(ui, self.lang.pick("钢琴比例", "Piano ratio"));
                            let mut aspect = self.piano_aspect_lock;
                            if ui
                                .checkbox(
                                    &mut aspect,
                                    self.lang.pick(
                                        "保持真实钢琴宽高比",
                                        "Lock to real piano aspect ratio",
                                    ),
                                )
                                .on_hover_text(self.lang.pick(
                                    "按真实钢琴琴键区比例锁定（52 个白键 × 23.5mm 宽 / 150mm 长，宽高比约 8.15:1）；开启时拖动钢琴卡片宽高会联动",
                                    "Locks the keybed to a real piano ratio (52 white keys × 23.5 mm wide / 150 mm long, ≈ 8.15:1). Dragging the piano card resizes width and height together while enabled",
                                ))
                                .changed()
                            {
                                self.piano_aspect_lock = aspect;
                                crate::config::update(|c| c.piano_aspect_lock = Some(aspect));
                                crate::log::log(format!("piano aspect lock: {aspect}"));
                            }
                        });
                        let mut pick_label_style: Option<KeyLabelStyle> = None;
                        ui.horizontal(|ui| {
                            form_label(ui, self.lang.pick("音符", "Notes"));
                            egui::ComboBox::from_id_salt("settings-key-label")
                                .width(ui.available_width())
                                .selected_text(self.label_style.label(self.lang))
                                .show_ui(ui, |ui| {
                                    for st in KeyLabelStyle::ALL {
                                        if ui
                                            .selectable_label(
                                                self.label_style == st,
                                                st.label(self.lang),
                                            )
                                            .clicked()
                                        {
                                            pick_label_style = Some(st);
                                        }
                                    }
                                });
                        });
                        if let Some(st) = pick_label_style {
                            if st != self.label_style {
                                self.label_style = st;
                                crate::config::update(|c| {
                                    c.key_label_style = Some(st.key().to_string())
                                });
                            }
                        }
                        let mut pick_active_note_style: Option<KeyLabelStyle> = None;
                        ui.horizontal(|ui| {
                            form_label(
                                ui,
                                self.lang.pick("活动音符", "Active notes"),
                            );
                            egui::ComboBox::from_id_salt("settings-active-note-style")
                                .width(ui.available_width())
                                .selected_text(self.active_note_style.label(self.lang))
                                .show_ui(ui, |ui| {
                                    for st in KeyLabelStyle::ALL {
                                        if ui
                                            .selectable_label(
                                                self.active_note_style == st,
                                                st.label(self.lang),
                                            )
                                            .clicked()
                                        {
                                            pick_active_note_style = Some(st);
                                        }
                                    }
                                });
                        });
                        if let Some(st) = pick_active_note_style {
                            if st != self.active_note_style {
                                self.active_note_style = st;
                                crate::config::update(|c| {
                                    c.active_note_style = Some(st.key().to_string())
                                });
                            }
                        }
                        let mut pick_chord_style: Option<bool> = None;
                        ui.horizontal(|ui| {
                            form_label(ui, self.lang.pick("和弦显示", "Chords"));
                            egui::ComboBox::from_id_salt("settings-chord-display-style")
                                .width(ui.available_width())
                                .selected_text(if self.chord_display_degree {
                                    self.lang.pick("和弦级数", "Chord degrees")
                                } else {
                                    self.lang.pick("和弦名", "Chord names")
                                })
                                .show_ui(ui, |ui| {
                                    for degree in [false, true] {
                                        let text = if degree {
                                            self.lang.pick("和弦级数", "Chord degrees")
                                        } else {
                                            self.lang.pick("和弦名", "Chord names")
                                        };
                                        if ui
                                            .selectable_label(
                                                self.chord_display_degree == degree,
                                                text,
                                            )
                                            .clicked()
                                        {
                                            pick_chord_style = Some(degree);
                                        }
                                    }
                                });
                        });
                        if let Some(degree) = pick_chord_style {
                            if degree != self.chord_display_degree {
                                self.chord_display_degree = degree;
                                crate::config::update(|c| {
                                    c.chord_display_style = Some(
                                        if degree { "degree" } else { "name" }.to_string(),
                                    )
                                });
                            }
                        }
                        let mut pick_key_sig: Option<i32> = None;
                        ui.horizontal(|ui| {
                            form_label(ui, self.lang.pick("曲调（Key）", "Key signature"));
                            let cur = self.kbd.key_sig();
                            egui::ComboBox::from_id_salt("settings-key-signature")
                                .width(ui.available_width())
                                .selected_text(format!("{} (1={})", key_name(cur), key_name(cur)))
                                .show_ui(ui, |ui| {
                                    for code in KEY_CHOICES {
                                        let name = key_name(code);
                                        if ui.selectable_label(cur == code, name).clicked() {
                                            pick_key_sig = Some(code);
                                        }
                                    }
                                });
                        });
                        if let Some(i) = pick_key_sig {
                            if self.kbd.set_key_sig(i) {
                                self.save_play_state();
                            }
                        }
                        if ui
                            .checkbox(&mut self.dark, self.lang.pick("暗色主题", "Dark theme"))
                            .changed()
                        {
                            ui.ctx().set_theme(if self.dark {
                                egui::ThemePreference::Dark
                            } else {
                                egui::ThemePreference::Light
                            });
                            crate::config::update(|c| {
                                c.theme = Some(if self.dark { "dark" } else { "light" }.to_string())
                            });
                        }
                        if ui
                            .checkbox(&mut self.qwerty_enabled, self.lang.pick("电脑键盘演奏", "Computer keyboard input"))
                            .changed()
                        {
                            let on = self.qwerty_enabled;
                            self.kbd.set_enabled(on);
                            crate::config::update(|c| c.qwerty = Some(on));
                        }
                        if ui
                            .checkbox(
                                &mut self.block_system_hotkeys,
                                self.lang.pick("屏蔽系统快捷键", "Block system shortcuts"),
                            )
                            .on_hover_text(self.lang.pick(
                                "kwpiano 在前台时拦截 Win、Alt+Tab、Ctrl+Esc 等系统快捷键（Ctrl+Alt+Del 无法拦截）；切到其他窗口后自动恢复",
                                "While kwpiano is in the foreground, block Windows/system shortcuts such as Win, Alt+Tab and Ctrl+Esc (Ctrl+Alt+Del cannot be blocked); restores automatically after switching away",
                            ))
                            .changed()
                        {
                            let on = self.block_system_hotkeys;
                            self.kbd.set_block_system_hotkeys(on);
                            crate::config::update(|c| c.block_system_hotkeys = Some(on));
                            crate::log::log(format!("block system hotkeys: {on}"));
                        }
                        if ui
                            .checkbox(
                                &mut self.background_play,
                                self.lang.pick("后台演奏", "Background play"),
                            )
                            .on_hover_text(self.lang.pick(
                                "kwpiano 不在前台时，电脑键盘仍继续演奏（不会释放已按下的键）",
                                "Keep computer-keyboard playing while kwpiano is not the foreground window",
                            ))
                            .changed()
                        {
                            let on = self.background_play;
                            self.kbd.set_background_play(on);
                            crate::config::update(|c| c.background_play = Some(on));
                            crate::log::log(format!("background play: {on}"));
                        }
                        if ui
                            .checkbox(&mut self.show_splash, self.lang.pick("显示启动界面", "Show splash screen"))
                            .on_hover_text(self.lang.pick(
                                "启动时先显示转圈的小窗口；关闭后启动直接创建主窗口（下次启动生效）",
                                "Show the small spinner window while starting; turn off to open the main window directly (takes effect next launch)",
                            ))
                            .changed()
                        {
                            let on = self.show_splash;
                            crate::config::update(|c| c.show_splash = Some(on));
                            crate::log::log(format!("splash screen preference: {on} (restart to apply)"));
                        }
                        if ui
                            .checkbox(
                                &mut self.close_to_tray,
                                self.lang.pick("关闭窗口时隐藏到托盘", "Close window to tray"),
                            )
                            .on_hover_text(self.lang.pick(
                                "开启时点击关闭按钮只隐藏窗口到托盘并继续运行；关闭托盘图标时仍会直接退出",
                                "When enabled, closing the window hides it to the tray and keeps running; if the tray icon is hidden, closing still exits",
                            ))
                            .changed()
                        {
                            let on = self.close_to_tray;
                            crate::config::update(|c| c.close_to_tray = Some(on));
                            crate::log::log(format!("close to tray: {on}"));
                        }
                        if ui
                            .checkbox(
                                &mut self.show_tray_icon,
                                self.lang.pick("显示托盘图标", "Show tray icon"),
                            )
                            .on_hover_text(self.lang.pick(
                                "在通知区域显示托盘图标，左键恢复窗口，右键可退出",
                                "Show the notification-area tray icon; left-click restores the window, right-click offers Exit",
                            ))
                            .changed()
                        {
                            let on = self.show_tray_icon;
                            crate::config::update(|c| c.show_tray_icon = Some(on));
                            tray::set_visible(on);
                            crate::log::log(format!("tray icon visible: {on}"));
                        }
                        {
                            let (changed, finished) = super::super::prelude::prelude_slider(
                                ui,
                                self.lang.pick("活动音符衰减", "Active note decay"),
                                &mut self.active_note_decay,
                                0.2..=10.0,
                                1,
                                1.0,
                                self.pal,
                                s,
                            );
                            if changed {
                                let secs = self.active_note_decay.clamp(0.2, 10.0);
                                self.active_note_decay = secs;
                                crate::config::update(|c| {
                                    c.active_note_decay = Some(secs);
                                });
                            }
                            if finished {
                                crate::log::log(format!(
                                    "active note decay: {:.1}s",
                                    self.active_note_decay
                                ));
                            }
                        }
                        {
                            let (changed, finished) = super::super::prelude::prelude_slider(
                                ui,
                                self.lang.pick("活动和弦衰减", "Active chord decay"),
                                &mut self.active_chord_decay,
                                0.2..=10.0,
                                1,
                                1.0,
                                self.pal,
                                s,
                            );
                            if changed {
                                let secs = self.active_chord_decay.clamp(0.2, 10.0);
                                self.active_chord_decay = secs;
                                crate::config::update(|c| {
                                    c.active_chord_decay = Some(secs);
                                });
                            }
                            if finished {
                                crate::log::log(format!(
                                    "active chord decay: {:.1}s",
                                    self.active_chord_decay
                                ));
                            }
                        }
                        if ui
                            .checkbox(
                                &mut self.sustain_blink,
                                self.lang.pick("闪烁延音按钮", "Blink Sustain button"),
                            )
                            .on_hover_text(self.lang.pick(
                                "电脑键盘下方的 Sustain 锁定时，钢琴 Sustain 抬起会在按钮上短暂闪烁提示",
                                "When the footer Sustain master latch is on, briefly flash it if a piano Sustain release is blocked",
                            ))
                            .changed()
                        {
                            let on = self.sustain_blink;
                            crate::config::update(|c| c.sustain_blink = Some(on));
                            crate::log::log(format!("sustain blink: {on}"));
                        }
                        if ui
                            .checkbox(
                                &mut self.allow_multiple_instances,
                                self.lang.pick("允许运行多个实例", "Allow multiple instances"),
                            )
                            .on_hover_text(self.lang.pick(
                                "关闭时只运行一个 kwpiano，再次启动会激活已有窗口；开启后允许同时运行多个（下次启动生效）",
                                "When off only one kwpiano runs and launching again activates the existing window; turn on to allow multiple instances (takes effect next launch)",
                            ))
                            .changed()
                        {
                            let on = self.allow_multiple_instances;
                            crate::config::update(|c| c.allow_multiple_instances = Some(on));
                            crate::log::log(format!("allow multiple instances: {on} (restart to apply)"));
                        }
                        if ui
                            .checkbox(&mut self.show_log, self.lang.pick("显示终端", "Show terminal"))
                            .changed()
                            && self.show_log
                        {
                            self.center_log = true;
                        }
                        ui.add_space(6.0);
                        let keymap_path = crate::paths::keymap_dir().display().to_string();
                        ui.label(
                            egui::RichText::new(match self.lang {
                                UiLang::Zh => format!(
                                    "电脑键盘按所选映射文件演奏（默认 kwpiano.map：F3 / F4 曲调，F5–F8 左右手八度，F9–F12 左右手力度，Esc 踏板）；自定义映射放在 {keymap_path}。右键主界面可打开菜单。"
                                ),
                                UiLang::En => format!(
                                    "The computer keyboard plays through the selected keymap (default kwpiano.map: F3/F4 key signature, F5–F8 left/right octave, F9–F12 left/right velocity, Esc sustain); put custom maps in {keymap_path}. Right-click the main window for the menu."
                                ),
                            })
                            .size(11.0 * s)
                            .color(self.pal.dim),
                        );
            });
    }
}
