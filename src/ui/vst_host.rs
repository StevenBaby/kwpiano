use super::*;

impl kwp {
    /// Open the VST Plugins window, or bring the existing one to the front.
    pub(super) fn open_vst_manager_window(&mut self, ctx: &egui::Context) {
        if self.show_vst {
            raise_viewport(ctx, "kwpiano-vst");
        } else {
            self.show_vst = true;
            self.center_vst = true;
        }
    }

    /// Whether the editor toggle should close (vs open/raise).
    pub(super) fn vst_editor_action_closes(&self) -> bool {
        self.shared
            .vst
            .instance()
            .is_some_and(|i| i.editor_is_open() && i.editor_is_in_front())
    }

    pub(super) fn vst_display_name(&self) -> Option<String> {
        if let Some(inst) = self.shared.vst.instance() {
            return Some(inst.name().to_string());
        }
        self.vst_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
    }

    pub(super) fn vst_editor_is_open(&self) -> bool {
        self.shared
            .vst
            .instance()
            .is_some_and(|i| i.editor_is_open())
    }

    pub(super) fn sound_label(&self) -> String {
        if self.source_gs {
            "Microsoft GS Wavetable Synth".to_string()
        } else if self.source_vst {
            self.vst_display_name()
                .unwrap_or_else(|| self.lang.pick("VST 插件", "VST plugin").to_string())
        } else if self.builtin_engine == BuiltinEngine::Nocturne {
            format!(
                "{} · {}",
                self.lang.pick("夜曲", "Nocturne"),
                nocturne_preset_name(self.nocturne_preset, self.lang)
            )
        } else {
            format!(
                "{} · {}",
                self.lang.pick("前奏", "Prelude"),
                preset_name(self.preset, self.lang)
            )
        }
    }

    /// Switch the sound source between the built-in synth, the Microsoft GS
    /// Wavetable Synth and a loaded VST3 plug-in.
    pub(super) fn set_source(&mut self, src: SoundSource) {
        if src == self.source() {
            return;
        }
        if self.source_vst && src != SoundSource::Vst {
            self.save_vst_state("switching sound source");
        }
        self.source_gs = src == SoundSource::Gs;
        self.source_vst = src == SoundSource::Vst;
        self.gs.set_enabled(self.source_gs);
        if !self.source_gs {
            self.shared.set_gs(false);
        }
        if self.source_vst {
            // Queue the new plug-in's panic before activating/resyncing so the
            // active sustain pedal is re-sent after all sound off.
            self.shared.vst.panic();
        }
        self.shared.set_vst(self.source_vst);
        if self.source_gs {
            // Clear any built-in synth voices; the synth keeps running (muted)
            // so the note highlights / voice counter stay live.
            self.shared.send(SynthMsg::AllSoundOff);
        }
        // Re-send the active sustain pedal to the newly selected source.
        self.shared.resync_sustain();
        crate::config::update(|c| {
            c.sound_source = Some(
                match src {
                    SoundSource::Synth => "synth",
                    SoundSource::Gs => "gs",
                    SoundSource::Vst => "vst",
                }
                .to_string(),
            );
        });
        crate::log::log(format!(
            "sound source: {}",
            match src {
                SoundSource::Gs => "Microsoft GS Wavetable Synth".to_string(),
                SoundSource::Vst => self
                    .vst_display_name()
                    .unwrap_or_else(|| "VST3".to_string()),
                SoundSource::Synth => preset_name(self.preset, UiLang::En).to_string(),
            }
        ));
    }

    pub(super) fn set_source_gs(&mut self, on: bool) {
        if on {
            self.set_source(SoundSource::Gs);
        } else if self.source_gs {
            self.set_source(SoundSource::Synth);
        }
    }

    pub(super) fn activate_vst(&mut self, ctx: &egui::Context) {
        if self.shared.vst.has_instance() {
            self.set_source(SoundSource::Vst);
        } else if let Some(path) = self.vst_path.clone() {
            self.load_vst_path(&path, true);
        } else {
            self.open_vst_manager_window(ctx);
        }
    }

    /// Start loading a plug-in on a background thread. The old instance (if
    /// any) keeps playing until the new one is ready; [`Self::poll_vst_load`]
    /// swaps it in on the UI thread.
    pub(super) fn load_vst_path(&mut self, path: &Path, switch_source: bool) {
        self.start_vst_load(path, switch_source, true);
    }

    fn start_vst_load(&mut self, path: &Path, switch_source: bool, save_old_state: bool) {
        if self.vst_load.as_ref().is_some_and(|j| j.path == path) {
            return;
        }
        let sr = self.audio.sample_rate.max(8_000);
        if save_old_state && self.shared.vst.has_instance() {
            self.save_vst_state("loading plug-in");
        }
        crate::log::log(format!("vst: loading {} (background)", path.display()));
        self.vst_error = None;
        let preload = crate::vst::spawn_preload(path.to_path_buf(), sr);
        self.vst_load = Some(VstLoadJob {
            path: preload.path,
            started: preload.started,
            switch_source,
            rx: preload.rx,
        });
    }

    /// Reset the loaded plug-in's configuration: delete its saved state file
    /// and reload it from scratch with factory defaults (no old state saved).
    pub(super) fn reset_vst_configuration(&mut self) {
        if self.vst_load.is_some() {
            return;
        }
        let Some(inst) = self.shared.vst.instance() else {
            self.vst_error = Some(
                self.lang
                    .pick("尚未加载 VST 插件", "No VST plugin loaded")
                    .to_string(),
            );
            return;
        };
        let name = inst.name().to_string();
        let path = self
            .vst_path
            .clone()
            .unwrap_or_else(|| inst.path().to_path_buf());
        match inst.clear_saved_state() {
            Ok(true) => crate::log::log(format!("vst: cleared saved state for {name} (reset)")),
            Ok(false) => crate::log::log(format!("vst: no saved state for {name} (reset)")),
            Err(e) => {
                crate::log::log(format!("vst: failed to clear state for {name}: {e}"));
                self.vst_error = Some(e);
                return;
            }
        }
        self.vst_reset_in_progress = true;
        self.vst_dirty = false;
        if inst.editor_is_open() {
            let _ = inst.close_editor();
        }
        crate::log::log(format!(
            "vst: resetting plugin configuration ({name}) -> reloading defaults"
        ));
        self.start_vst_load(&path, false, false);
    }

    /// Non-blocking poll for a finished background plug-in load.
    pub(super) fn poll_vst_load(&mut self, ctx: &egui::Context) {
        let Some(job) = self.vst_load.as_ref() else {
            return;
        };
        match job.rx.try_recv() {
            Ok(res) => {
                let job = self.vst_load.take().expect("vst load job");
                self.finish_vst_load(job, res);
                ctx.request_repaint();
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(30));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.vst_load = None;
                self.vst_error = Some("plug-in loader thread exited unexpectedly".to_string());
            }
        }
    }

    fn finish_vst_load(
        &mut self,
        job: VstLoadJob,
        res: Result<Arc<crate::vst::VstHandle>, String>,
    ) {
        let sr = self.audio.sample_rate.max(8_000);
        let path = job.path;
        let elapsed_ms = job.started.elapsed().as_secs_f64() * 1000.0;
        match res {
            Ok(handle) => {
                let name = handle.name().to_string();
                let vendor = handle.vendor().to_string();
                let kind = handle.kind_badge();
                let loaded_sr = handle.sample_rate();
                let has_editor = handle.has_editor();
                self.shared.vst.set_instance(Some(handle));
                self.shared.resync_sustain();
                self.vst_path = Some(path.clone());
                self.vst_error = None;
                self.vst_dirty = false;
                self.vst_last_autosave = Instant::now();
                crate::config::update(|c| {
                    c.vst_plugin = Some(path.to_string_lossy().to_string());
                });
                crate::log::log(format!(
                    "vst: loaded {name} by {vendor} [{kind}] @ {loaded_sr} Hz ({elapsed_ms:.0} ms, {:.1} ms after start, editor: {has_editor})",
                    self.started.elapsed().as_secs_f64() * 1000.0
                ));
                if self.vst_reset_in_progress {
                    self.vst_reset_in_progress = false;
                    crate::log::log(format!("vst: reset complete ({name})"));
                }
                if job.switch_source {
                    self.set_source(SoundSource::Vst);
                }
            }
            Err(e) => {
                self.vst_reset_in_progress = false;
                crate::log::log(format!("vst: failed to load {}: {e}", path.display()));
                self.vst_error = Some(e);
                if self
                    .shared
                    .vst
                    .instance()
                    .is_some_and(|i| i.sample_rate() != sr)
                {
                    self.shared.vst.set_instance(None);
                }
            }
        }
    }

    /// Small floating spinner shown while a plug-in loads in the background.
    pub(super) fn vst_loading_overlay(&self, ctx: &egui::Context, s: f32) {
        let Some(job) = self.vst_load.as_ref() else {
            return;
        };
        let name = job
            .path
            .file_stem()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| job.path.display().to_string());
        let text = match self.lang {
            UiLang::Zh => format!("正在加载 {name}…"),
            UiLang::En => format!("Loading {name}…"),
        };
        let pal = self.pal;
        egui::Area::new(egui::Id::unique("kwpiano-vst-loading"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 12.0 * s])
            .interactable(false)
            .show(ctx, |ui| {
                // Match the header MIDI / sound chips: 24*s pill, monospace
                // 9.5*s text, same horizontal padding and pill corner radius.
                let spinner_sz = 12.0 * s;
                let pad_x = 12.0 * s;
                let gap = 6.0 * s;
                let text_galley =
                    ui.painter()
                        .layout_no_wrap(text.clone(), FontId::monospace(9.5 * s), pal.text);
                let w = pad_x * 2.0 + spinner_sz + gap + text_galley.size().x;
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 24.0 * s), Sense::hover());
                let p = ui.painter_at(rect);
                p.rect_filled(rect, cr(12.0 * s), pal.panel);
                p.rect_stroke(
                    rect,
                    cr(12.0 * s),
                    Stroke::new(1.0, pal.border),
                    StrokeKind::Inside,
                );
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(rect.shrink2(Vec2::new(pad_x, 0.0)))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        ui.add(egui::Spinner::new().size(spinner_sz).color(pal.accent));
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(text)
                                    .monospace()
                                    .size(9.5 * s)
                                    .color(pal.text),
                            )
                            .selectable(false),
                        );
                    },
                );
            });
    }

    /// Persist the loaded plug-in's parameters to disk (debounced, on editor
    /// close, before switching plug-ins/sources and on app exit).
    pub(super) fn save_vst_state(&mut self, why: &str) {
        if self.vst_reset_in_progress {
            return;
        }
        let Some(inst) = self.shared.vst.instance() else {
            self.vst_dirty = false;
            return;
        };
        match inst.save_state_to_disk() {
            Ok(n) if n > 0 => {
                crate::log::log(format!(
                    "vst: saved state for {} ({n} bytes, {why})",
                    inst.name()
                ));
            }
            Ok(_) => {}
            Err(e) => {
                crate::log::log(format!("vst: save state failed: {e}"));
            }
        }
        self.vst_dirty = false;
        self.vst_last_autosave = Instant::now();
    }

    /// Native file picker for manually loading a VST3 / VST2 file from disk.
    pub(super) fn browse_vst_dialog(&self) -> Option<PathBuf> {
        let mut dlg = rfd::FileDialog::new()
            .set_title(self.lang.pick("选择 VST 插件", "Choose VST plugin"))
            .add_filter(
                self.lang
                    .pick("VST 插件 (*.vst3, *.dll)", "VST plugins (*.vst3, *.dll)"),
                &["vst3", "dll"],
            )
            .add_filter("VST3 (*.vst3)", &["vst3"])
            .add_filter("VST2 (*.dll)", &["dll"]);
        let start = self
            .vst_path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|p| p.is_dir())
            .map(Path::to_path_buf)
            .or_else(|| crate::vst::user_vst_dir().filter(|p| p.is_dir()))
            .or_else(|| crate::vst::scan_dirs().into_iter().find(|p| p.is_dir()));
        if let Some(dir) = start {
            dlg = dlg.set_directory(dir);
        }
        dlg.pick_file()
    }

    pub(super) fn start_vst_scan(&mut self) {
        if self.vst_scanning {
            return;
        }
        self.vst_scanning = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.vst_scan_rx = Some(rx);
        let dirs = crate::vst::scan_folders(&self.vst_scan_paths, &self.vst_scan_excluded);
        std::thread::spawn(move || {
            let mut entries = crate::vst::scan_plugins_in(&dirs);
            let mut cache = crate::vst::VstMetaCache::load();
            for e in &mut entries {
                if let Some((kind, vendor)) = cache.get(&e.path) {
                    if kind != crate::vst::VstKind::Unknown {
                        e.kind = kind;
                    }
                    if e.vendor.trim().is_empty() && !vendor.trim().is_empty() {
                        e.vendor = vendor;
                    }
                }
            }
            // Show the list immediately; then resolve unknown kinds / empty
            // vendors in isolated helper processes (crashes/hangs are contained
            // and cached for subsequent scans).
            let _ = tx.send(entries.clone());
            let main_exe = std::env::current_exe().unwrap_or_default();
            let worker_exe = crate::vst::bridge_worker_path();
            let mut jobs: Vec<(usize, PathBuf, crate::vst::VstFormat)> = Vec::new();
            for (i, e) in entries.iter().enumerate() {
                let needs_kind = e.kind == crate::vst::VstKind::Unknown;
                let needs_vendor =
                    e.vendor.trim().is_empty() && e.format == crate::vst::VstFormat::Vst3;
                if needs_kind || needs_vendor {
                    jobs.push((i, e.path.clone(), e.format));
                }
            }
            let (job_tx, job_rx) =
                std::sync::mpsc::channel::<(usize, PathBuf, crate::vst::VstFormat)>();
            let job_rx = std::sync::Arc::new(std::sync::Mutex::new(job_rx));
            let (res_tx, res_rx) =
                std::sync::mpsc::channel::<(usize, Option<crate::vst::ProbeResult>)>();
            let mut workers = Vec::new();
            let n_workers = 4.min(jobs.len().max(1));
            for _ in 0..n_workers {
                let rx = job_rx.clone();
                let tx_res = res_tx.clone();
                let main_exe = main_exe.clone();
                let worker_exe = worker_exe.clone();
                workers.push(std::thread::spawn(move || {
                    loop {
                        let job = {
                            let guard = match rx.lock() {
                                Ok(g) => g,
                                Err(_) => break,
                            };
                            guard.recv()
                        };
                        let Ok((idx, path, format)) = job else {
                            break;
                        };
                        let res = crate::vst::probe_plugin_process(
                            &main_exe,
                            &worker_exe,
                            &path,
                            format,
                            std::time::Duration::from_secs(3),
                        );
                        if tx_res.send((idx, res)).is_err() {
                            break;
                        }
                    }
                }));
            }
            drop(res_tx);
            for job in jobs {
                if job_tx.send(job).is_err() {
                    break;
                }
            }
            drop(job_tx);
            drop(job_rx);
            let mut last_log = std::time::Instant::now();
            while let Ok((idx, res)) = res_rx.recv() {
                if res.is_none() {
                    cache.insert(
                        &entries[idx].path,
                        crate::vst::VstKind::Unknown,
                        &entries[idx].vendor,
                    );
                }
                if let Some(r) = res {
                    let e = &mut entries[idx];
                    let mut changed = false;
                    if r.kind != crate::vst::VstKind::Unknown && e.kind != r.kind {
                        e.kind = r.kind;
                        changed = true;
                    }
                    if e.vendor.trim().is_empty() && !r.vendor.trim().is_empty() {
                        e.vendor = r.vendor.trim().to_string();
                        changed = true;
                    }
                    if !r.name.trim().is_empty() && e.format == crate::vst::VstFormat::Vst3 {
                        // Keep the bundle/file stem as the canonical display name.
                    }
                    let kind_for_cache = if e.kind == crate::vst::VstKind::Unknown {
                        r.kind
                    } else {
                        e.kind
                    };
                    let vendor_for_cache = if r.vendor.trim().is_empty() {
                        e.vendor.clone()
                    } else {
                        r.vendor.clone()
                    };
                    cache.insert(&e.path, kind_for_cache, &vendor_for_cache);
                    if changed {
                        let _ = tx.send(entries.clone());
                    }
                }
                if last_log.elapsed() > std::time::Duration::from_secs(2) {
                    last_log = std::time::Instant::now();
                    let effects = entries
                        .iter()
                        .filter(|e| e.kind == crate::vst::VstKind::Effect)
                        .count();
                    crate::log::log(format!("vst: classifying… {} effect(s) so far", effects));
                }
            }
            for w in workers {
                let _ = w.join();
            }
            cache.save();
            let instruments = entries
                .iter()
                .filter(|e| e.kind == crate::vst::VstKind::Instrument)
                .count();
            let effects = entries
                .iter()
                .filter(|e| e.kind == crate::vst::VstKind::Effect)
                .count();
            let unknown = entries
                .iter()
                .filter(|e| e.kind == crate::vst::VstKind::Unknown)
                .count();
            crate::log::log(format!(
                "vst: classification done: {instruments} instrument(s), {effects} effect(s), {unknown} unknown"
            ));
            let _ = tx.send(entries);
        });
    }

    pub(super) fn save_vst_scan_paths(&self) {
        let paths: Vec<String> = self
            .vst_scan_paths
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect();
        let excluded: Vec<String> = self
            .vst_scan_excluded
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect();
        crate::config::update(|c| {
            c.vst_scan_paths = if paths.is_empty() {
                None
            } else {
                Some(paths.clone())
            };
            c.vst_scan_excluded = if excluded.is_empty() {
                None
            } else {
                Some(excluded.clone())
            };
        });
        crate::log::log(format!(
            "vst: scan folders: {}",
            crate::vst::scan_folders(&self.vst_scan_paths, &self.vst_scan_excluded)
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }

    pub(super) fn add_vst_scan_dir(&mut self, dir: PathBuf) {
        let key = crate::vst::path_key(&dir);
        let standard = crate::vst::all_standard_scan_dirs()
            .iter()
            .any(|p| crate::vst::path_key(p) == key);
        let mut changed = false;
        if self
            .vst_scan_excluded
            .iter()
            .any(|p| crate::vst::path_key(p) == key)
        {
            self.vst_scan_excluded
                .retain(|p| crate::vst::path_key(p) != key);
            changed = true;
        }
        if !standard
            && !self
                .vst_scan_paths
                .iter()
                .any(|p| crate::vst::path_key(p) == key)
        {
            self.vst_scan_paths.push(dir);
            changed = true;
        }
        if changed {
            self.save_vst_scan_paths();
            self.vst_scanned = false;
            self.start_vst_scan();
        }
    }

    pub(super) fn remove_vst_scan_dir(&mut self, dir: &Path) {
        let key = crate::vst::path_key(dir);
        let before_paths = self.vst_scan_paths.len();
        self.vst_scan_paths
            .retain(|p| crate::vst::path_key(p) != key);
        let mut changed = self.vst_scan_paths.len() != before_paths;
        let standard = crate::vst::all_standard_scan_dirs()
            .iter()
            .any(|p| crate::vst::path_key(p) == key);
        if standard
            && !self
                .vst_scan_excluded
                .iter()
                .any(|p| crate::vst::path_key(p) == key)
        {
            self.vst_scan_excluded.push(dir.to_path_buf());
            changed = true;
        }
        if changed {
            self.save_vst_scan_paths();
            self.vst_scanned = false;
            self.start_vst_scan();
        }
    }

    pub(super) fn pick_vst_scan_folder(&self) -> Option<PathBuf> {
        let mut dlg = rfd::FileDialog::new()
            .set_title(self.lang.pick("选择扫描文件夹", "Choose scan folder"));
        if let Some(dir) = self.vst_scan_paths.iter().rev().find(|p| p.is_dir()) {
            dlg = dlg.set_directory(dir);
        } else if let Some(dir) = crate::vst::user_vst_dir().filter(|p| p.is_dir()) {
            dlg = dlg.set_directory(dir);
        }
        dlg.pick_folder()
    }

    pub(super) fn toggle_vst_editor(&mut self) {
        let Some(inst) = self.shared.vst.instance() else {
            self.vst_error = Some(
                self.lang
                    .pick("尚未加载 VST 插件", "No VST plugin loaded")
                    .to_string(),
            );
            return;
        };
        if inst.editor_is_open() {
            if !inst.editor_is_in_front() {
                // Already open but minimized or covered: raise it instead of
                // closing so the user can see the editor again.
                let _ = inst.raise_editor();
                crate::log::log(format!("vst: editor raised ({})", inst.name()));
                return;
            }
            if let Err(e) = inst.close_editor() {
                crate::log::log(format!("vst: close editor failed: {e}"));
                self.vst_error = Some(e);
            }
            self.save_vst_state("editor closed");
            return;
        }
        if !inst.has_editor() {
            self.vst_error = Some(
                self.lang
                    .pick(
                        "此 VST 插件没有编辑器界面",
                        "This VST plugin has no editor GUI",
                    )
                    .to_string(),
            );
            return;
        }
        match inst.open_editor() {
            Ok(()) => {
                crate::log::log(format!("vst: editor opening ({})", inst.name()));
            }
            Err(e) => {
                crate::log::log(format!("vst: editor failed: {e}"));
                self.vst_error = Some(e);
            }
        }
    }

    /// Per-frame VST housekeeping: scan results, audio-side errors, editor
    /// window events, parameter-edit service and sample-rate changes.
    pub(super) fn poll_vst_runtime(&mut self, ctx: &egui::Context) {
        self.poll_vst_load(ctx);
        // Scan worker result (initial list, then incremental vendor updates).
        let mut latest: Option<Vec<VstEntry>> = None;
        let mut disconnected = false;
        if let Some(rx) = self.vst_scan_rx.as_ref() {
            loop {
                match rx.try_recv() {
                    Ok(v) => latest = Some(v),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if let Some(v) = latest {
            if !self.vst_scanned {
                crate::log::log(format!("vst: scan found {} plugin(s)", v.len()));
            }
            self.vst_plugins = v;
            self.vst_scanning = false;
            self.vst_scanned = true;
        }
        if disconnected {
            self.vst_scan_rx = None;
            self.vst_scanning = false;
            self.vst_scanned = true;
        }
        if self.vst_scanning || self.vst_scan_rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        if self.show_vst && !self.vst_scanned && !self.vst_scanning && self.vst_scan_rx.is_none() {
            self.start_vst_scan();
        }

        // Audio-thread processing error.
        if let Some(err) = self.shared.vst.take_error() {
            crate::log::log(format!("vst: audio error: {err}"));
            self.vst_error = Some(err);
        }

        // Service the edit controller and the native editor window.
        if let Some(inst) = self.shared.vst.instance() {
            if inst.service_control() {
                self.vst_dirty = true;
                self.vst_dirty_since = Instant::now();
                // Repaint soon so the debounced state save runs even when the
                // main window is otherwise idle.
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
        let inst_now = self.shared.vst.instance();
        if let Some(err) = inst_now.as_ref().and_then(|i| i.take_editor_error()) {
            crate::log::log(format!("vst: editor failed: {err}"));
            self.vst_error = Some(err);
        }
        let editor_open_now = inst_now.as_ref().is_some_and(|i| i.editor_is_open());
        if editor_open_now
            && !self.vst_editor_was_open
            && let Some(inst) = inst_now.as_ref()
        {
            crate::log::log(format!("vst: editor opened ({})", inst.name()));
        }
        let editor_closed = self.vst_editor_was_open && !editor_open_now;
        self.vst_editor_was_open = editor_open_now;
        if editor_closed {
            self.save_vst_state("editor closed");
        } else if self.vst_dirty && self.vst_dirty_since.elapsed() >= Duration::from_millis(1800) {
            self.save_vst_state("auto-save");
        } else if self.vst_editor_is_open()
            && self
                .shared
                .vst
                .instance()
                .is_some_and(|i| i.is_vst2_family())
            && self.vst_last_autosave.elapsed() >= Duration::from_secs(4)
        {
            // VST2 plug-ins do not report parameter edits via dirty flags; save
            // periodically while their editor is open.
            self.save_vst_state("auto-save");
        }

        // Keep the plug-in at the audio device's sample rate.
        if self.audio.running {
            let sr = self.audio.sample_rate;
            let mismatch = self
                .shared
                .vst
                .instance()
                .is_some_and(|i| i.sample_rate() != sr);
            if mismatch && self.vst_load.is_none() {
                if let Some(path) = self.vst_path.clone() {
                    crate::log::log(format!(
                        "vst: sample rate changed to {sr} Hz, reloading plug-in"
                    ));
                    self.load_vst_path(&path, false);
                }
            }
        }
    }
}
