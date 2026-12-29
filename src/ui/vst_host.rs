use super::*;

impl kwp {
    /// Open the VST Plugins window, or bring the existing one to the front.
    pub(super) fn open_vst_manager_window(&mut self, ctx: &egui::Context) {
        if self.show_vst {
            raise_existing_window(
                &mut self.show_vst,
                &mut self.reopen_window,
                ctx,
                "kwpiano-vst",
                "vst",
            );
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
        let (base, path) = if let Some(inst) = self.shared.vst.instance() {
            (inst.name().to_string(), Some(inst.path().to_path_buf()))
        } else {
            let p = self.vst_path.as_ref()?;
            (
                p.file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| p.display().to_string()),
                Some(p.clone()),
            )
        };
        if let Some(state) = path
            .as_deref()
            .and_then(|p| self.vst_state_name_for_path(p))
        {
            Some(format!("{base} ({state})"))
        } else {
            Some(base)
        }
    }

    /// Render the Sound menu's Favorites / Recent submenus; selections are
    /// returned through `pick_fav` and `pick_recent`.
    pub(super) fn vst_sound_submenus(
        &self,
        ui: &mut egui::Ui,
        lang: UiLang,
        pick_fav: &mut Option<(PathBuf, String)>,
        pick_recent: &mut Option<(PathBuf, Option<String>)>,
    ) {
        ui.menu_button(lang.pick("收藏", "Favorites"), |ui| {
            if self.vst_favorites.is_empty() {
                ui.add_enabled(
                    false,
                    egui::Button::new(lang.pick("暂无收藏", "No favorites")),
                );
            } else {
                for f in &self.vst_favorites {
                    let base = self.vst_plugin_name_for_path(&f.path);
                    let label = match f.name.as_deref().filter(|n| !n.trim().is_empty()) {
                        Some(n) => format!("{base} ({n})"),
                        None => base,
                    };
                    let active = self.source_vst
                        && self.vst_active_favorite.as_deref() == Some(f.id.as_str())
                        && self.vst_path.as_ref().is_some_and(|p| {
                            crate::vst::path_key(p) == crate::vst::path_key(&f.path)
                        });
                    if ui.selectable_label(active, label).clicked() {
                        *pick_fav = Some((f.path.clone(), f.id.clone()));
                    }
                }
            }
        });
        ui.menu_button(lang.pick("最近", "Recent"), |ui| {
            if self.vst_recent.is_empty() {
                ui.add_enabled(
                    false,
                    egui::Button::new(lang.pick("暂无最近记录", "No recent items")),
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
                        *pick_recent = Some((r.path.clone(), r.favorite_id.clone()));
                    }
                }
            }
        });
    }

    /// Base display name for a plug-in path (from the scan list, or file stem).
    pub(super) fn vst_plugin_name_for_path(&self, path: &Path) -> String {
        let pk = crate::vst::path_key(path);
        if let Some(e) = self
            .vst_plugins
            .iter()
            .find(|e| crate::vst::path_key(&e.path) == pk)
        {
            return e.name.clone();
        }
        path.file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string())
    }

    pub(super) fn vst_editor_is_open(&self) -> bool {
        self.shared
            .vst
            .instance()
            .is_some_and(|i| i.editor_is_open())
    }

    pub(super) fn sound_label(&self) -> String {
        if self.source_gs {
            crate::ui::gs_display_name().to_string()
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
                SoundSource::Gs => crate::ui::gs_display_name().to_string(),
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
            // When the app starts in a built-in sound source, the first switch
            // back to VST should restore the saved active favourite state, not
            // just the base state (which may be a different/default sound).
            if let Some(fid) = self.vst_active_favorite.clone()
                && self.vst_favorites.iter().any(|f| f.id == fid)
            {
                self.load_vst_favorite(&path, &fid, true);
            } else {
                self.load_vst_path(&path, true);
            }
        } else {
            self.open_vst_manager_window(ctx);
        }
    }

    /// Start loading a plug-in on a background thread. The old instance (if
    /// any) keeps playing until the new one is ready; [`Self::poll_vst_load`]
    /// swaps it in on the UI thread.
    pub(super) fn load_vst_path(&mut self, path: &Path, switch_source: bool) {
        if self.vst_state_apply.is_some() {
            crate::log::log("vst: state switch already in progress; ignoring load request");
            return;
        }
        if self.try_switch_state_in_place(path, None, switch_source) {
            return;
        }
        self.start_vst_load(path, switch_source, true, true, None);
    }

    /// Load a plug-in without restoring its saved UI/parameter state.
    pub(super) fn load_vst_path_fresh(&mut self, path: &Path, switch_source: bool) {
        self.start_vst_load(path, switch_source, true, false, None);
    }

    /// Load a plug-in using an independent favourite state slot.
    pub(super) fn load_vst_favorite(
        &mut self,
        path: &Path,
        favorite_id: &str,
        switch_source: bool,
    ) {
        if self.vst_state_apply.is_some() {
            crate::log::log("vst: state switch already in progress; ignoring favourite request");
            return;
        }
        if self.try_switch_state_in_place(path, Some(favorite_id), switch_source) {
            return;
        }
        self.start_vst_load(
            path,
            switch_source,
            true,
            false,
            Some(favorite_id.to_string()),
        );
    }

    /// Complete an in-place state switch (sync or async) on the UI side.
    fn finish_vst_state_switch(
        &mut self,
        path: &Path,
        favorite_id: Option<&str>,
        switch_source: bool,
    ) {
        self.shared.vst.panic();
        self.vst_active_favorite = favorite_id.map(str::to_string);
        self.vst_fresh_protected = false;
        self.vst_dirty = false;
        self.vst_last_autosave = Instant::now();
        crate::config::update(|c| {
            c.vst_active_favorite = self.vst_active_favorite.clone();
        });
        self.record_vst_recent(path, favorite_id);
        if switch_source && !self.source_vst {
            self.set_source(SoundSource::Vst);
        }
        self.shared.resync_sustain();
    }

    /// Reuse the currently loaded instance when its path matches.
    /// State is applied asynchronously on the plug-in's own editor/loader
    /// thread: Kontakt deadlocks if setState is called from the UI thread,
    /// and Keyscape/Omnisphere/Trilian (Spectrasonics) also work through this
    /// path (verified ~130-380 ms) without reloading a second instance.
    fn try_switch_state_in_place(
        &mut self,
        path: &Path,
        favorite_id: Option<&str>,
        switch_source: bool,
    ) -> bool {
        let key = crate::vst::path_key(path);
        let target_sr = self.audio.sample_rate.max(8_000);
        let Some(inst) = self
            .shared
            .vst
            .instance()
            .filter(|i| crate::vst::path_key(i.path()) == key && i.sample_rate() == target_sr)
        else {
            return false;
        };
        self.save_vst_state("switching state in place");
        let blob = if let Some(fid) = favorite_id {
            match crate::vst::read_favorite_state_blob(fid) {
                Ok(b) => b,
                Err(e) => {
                    crate::log::log(format!("vst: could not read favourite state {fid}: {e}"));
                    None
                }
            }
        } else {
            match inst.read_saved_state_blob() {
                Ok(b) => b,
                Err(e) => {
                    crate::log::log(format!("vst: could not read base state: {e}"));
                    None
                }
            }
        };
        let Some(blob) = blob else {
            if favorite_id.is_some() {
                crate::log::log(format!(
                    "vst: no saved blob for favourite {} yet; keeping current sound state",
                    favorite_id.unwrap_or("")
                ));
            }
            self.finish_vst_state_switch(path, favorite_id, switch_source);
            return true;
        };
        let state_label = if favorite_id.is_some() {
            "favourite"
        } else {
            "base"
        };
        // Try all plug-ins through the plug-in's own editor/loader thread
        // (asynchronously), so the UI thread never blocks on setState.
        let bytes = blob.len();
        if let Some(rx) = inst.apply_state_blob_async(blob) {
            crate::log::log(format!(
                "vst: applying {state_label} state on plug-in thread for {} ({bytes} bytes)",
                inst.name()
            ));
            self.vst_state_apply = Some(VstStateApplyJob {
                path: path.to_path_buf(),
                started: Instant::now(),
                bytes,
                switch_source,
                favorite_id: favorite_id.map(str::to_string),
                rx,
            });
            self.vst_dirty = false;
            self.vst_last_autosave = Instant::now();
            return true;
        }
        crate::log::log(format!(
            "vst: no plug-in thread available for in-place state switch on {}; reloading",
            inst.name()
        ));
        false
    }

    fn start_vst_load(
        &mut self,
        path: &Path,
        switch_source: bool,
        save_old_state: bool,
        restore_state: bool,
        favorite_id: Option<String>,
    ) {
        if self
            .vst_load
            .as_ref()
            .is_some_and(|j| j.path == path && j.favorite_id == favorite_id)
        {
            return;
        }
        let sr = self.audio.sample_rate.max(8_000);
        if save_old_state && self.shared.vst.has_instance() {
            self.save_vst_state("loading plug-in");
        }
        // Reloading the same plug-in (e.g. switching between favourite states
        // of Keyscape) must not keep a live old instance around: some
        // engines (Spectrasonics) cannot run two instances in one process and
        // the newly loaded instance ends up silent. Drop the old one first.
        let same_plugin = self
            .shared
            .vst
            .instance()
            .is_some_and(|i| crate::vst::path_key(i.path()) == crate::vst::path_key(path));
        if same_plugin {
            crate::log::log(format!(
                "vst: unloading current instance before reloading same plug-in {}",
                path.display()
            ));
            self.shared.vst.set_instance(None);
        }
        // A favourite load passes its independent state blob into the loader
        // so it is applied before `start_processing()` (afterwards some plug-ins
        // like Keyscape go silent). Fall back to the base state if the slot has
        // no blob yet.
        let favorite_blob = favorite_id
            .as_deref()
            .and_then(|fid| crate::vst::read_favorite_state_blob(fid).ok().flatten());
        let restore_base = if favorite_id.is_some() {
            favorite_blob.is_none()
        } else {
            restore_state
        };
        crate::log::log(format!(
            "vst: loading {} (background, {})",
            path.display(),
            if favorite_id.is_some() {
                "with favourite state"
            } else if restore_base {
                "with saved state"
            } else {
                "fresh / no state"
            }
        ));
        self.vst_error = None;
        let preload = crate::vst::spawn_preload(
            path.to_path_buf(),
            sr,
            restore_base,
            favorite_blob,
            self.vst_async_load,
        );
        self.vst_load = Some(VstLoadJob {
            path: preload.path,
            started: preload.started,
            switch_source,
            restore_state: restore_base,
            favorite_id,
            rx: preload.rx,
        });
    }

    /// Whether any favourite state exists for this plug-in path.
    pub(super) fn vst_is_favorite(&self, path: &Path) -> bool {
        let key = crate::vst::path_key(path);
        self.vst_favorites
            .iter()
            .any(|f| crate::vst::path_key(&f.path) == key)
    }

    /// Display name of a favourite entry (its custom state label).
    pub(super) fn vst_favorite_name(&self, id: &str) -> Option<&str> {
        self.vst_favorites
            .iter()
            .find(|f| f.id == id)
            .and_then(|f| f.name.as_deref())
            .filter(|n| !n.trim().is_empty())
    }

    fn vst_state_name_for_path(&self, path: &Path) -> Option<&str> {
        let pk = crate::vst::path_key(path);
        if let Some(id) = self.vst_active_favorite.as_deref()
            && let Some(f) = self
                .vst_favorites
                .iter()
                .find(|f| f.id == id && crate::vst::path_key(&f.path) == pk)
        {
            return f.name.as_deref().filter(|n| !n.trim().is_empty());
        }
        let mut named = self
            .vst_favorites
            .iter()
            .filter(|f| crate::vst::path_key(&f.path) == pk)
            .filter_map(|f| f.name.as_deref().filter(|n| !n.trim().is_empty()));
        let first = named.next()?;
        if named.next().is_none() {
            Some(first)
        } else {
            None
        }
    }

    fn next_favorite_id(&self, path: &Path) -> String {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in crate::vst::path_key(path).as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        let mut seed = 0u64;
        loop {
            seed = seed.wrapping_add(1);
            let id = format!("f{nanos:x}{seed:x}{h:08x}");
            if !self.vst_favorites.iter().any(|f| f.id == id) {
                break id;
            }
        }
    }

    fn persist_vst_favorites(&mut self) {
        let list: Vec<crate::config::VstFavoriteConfig> = self
            .vst_favorites
            .iter()
            .map(|f| crate::config::VstFavoriteConfig::Entry {
                id: f.id.clone(),
                path: f.path.to_string_lossy().to_string(),
                name: f.name.clone(),
            })
            .collect();
        let active = self.vst_active_favorite.clone();
        crate::config::update(|c| {
            c.vst_favorites = if list.is_empty() { None } else { Some(list) };
            c.vst_favorite_names = None;
            c.vst_active_favorite = active;
        });
    }

    fn persist_vst_recent(&mut self) {
        let list: Vec<crate::config::VstRecentConfig> = self
            .vst_recent
            .iter()
            .map(|r| crate::config::VstRecentConfig::Entry {
                path: r.path.to_string_lossy().to_string(),
                favorite_id: r.favorite_id.clone(),
            })
            .collect();
        crate::config::update(|c| {
            c.vst_recent = if list.is_empty() { None } else { Some(list) };
        });
    }

    /// Toggle favourite state:
    /// - `favorite_id` Some: remove that specific favourite slot.
    /// - None: remove all favourites for the path if any exist, otherwise
    ///   create a new favourite (capturing the live state when loaded).
    pub(super) fn toggle_vst_favorite(&mut self, path: &Path, favorite_id: Option<&str>) {
        if let Some(id) = favorite_id {
            self.remove_vst_favorite_by_id(id);
            return;
        }
        let key = crate::vst::path_key(path);
        let existing: Vec<String> = self
            .vst_favorites
            .iter()
            .filter(|f| crate::vst::path_key(&f.path) == key)
            .map(|f| f.id.clone())
            .collect();
        if !existing.is_empty() {
            if existing.len() == 1 {
                self.remove_vst_favorite_by_id(&existing[0]);
            } else {
                crate::log::log(format!(
                    "vst: {} has {} favourite states; manage individual states in Favorites",
                    path.display(),
                    existing.len()
                ));
            }
            return;
        }
        let id = self.next_favorite_id(path);
        let live_blob = self
            .shared
            .vst
            .instance()
            .filter(|i| crate::vst::path_key(i.path()) == key)
            .and_then(|i| i.state_blob().ok());
        if let Some(blob) = live_blob {
            let _ = crate::vst::save_favorite_state_blob(&id, path, &blob);
        }
        self.vst_favorites.insert(
            0,
            VstFavoriteEntry {
                id: id.clone(),
                path: path.to_path_buf(),
                name: None,
            },
        );
        self.persist_vst_favorites();
        crate::log::log(format!("vst: added favourite {} ({id})", path.display()));
    }

    /// Rename (or clear, when empty) the label of one favourite state slot.
    pub(super) fn rename_vst_favorite_state(&mut self, id: &str, name: &str) {
        let trimmed = name.trim();
        if let Some(f) = self.vst_favorites.iter_mut().find(|f| f.id == id) {
            f.name = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            };
        }
        self.persist_vst_favorites();
        crate::log::log(format!("vst: renamed favourite state {id} -> {trimmed:?}"));
    }

    /// Duplicate one favourite state slot, including its saved state blob.
    pub(super) fn copy_vst_favorite(&mut self, id: &str, copy_word: &str) -> Option<String> {
        let idx = self.vst_favorites.iter().position(|f| f.id == id)?;
        let orig = self.vst_favorites[idx].clone();
        let new_id = self.next_favorite_id(&orig.path);
        let copy_name = match orig
            .name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
        {
            Some(n) => format!("{n} {copy_word}"),
            None => copy_word.to_string(),
        };
        let mut copied =
            crate::vst::copy_favorite_state_blob(&orig.id, &new_id, &orig.path).unwrap_or(false);
        if !copied
            && let Some(inst) = self
                .shared
                .vst
                .instance()
                .filter(|i| crate::vst::path_key(i.path()) == crate::vst::path_key(&orig.path))
            && let Ok(blob) = inst.state_blob()
        {
            copied = crate::vst::save_favorite_state_blob(&new_id, &orig.path, &blob).is_ok();
        }
        let entry = VstFavoriteEntry {
            id: new_id.clone(),
            path: orig.path.clone(),
            name: Some(copy_name),
        };
        self.vst_favorites.insert(idx + 1, entry);
        self.persist_vst_favorites();
        crate::log::log(format!(
            "vst: duplicated favourite state {} -> {} (state copied: {copied})",
            orig.id, new_id
        ));
        Some(new_id)
    }

    /// Remove one specific favourite state slot.
    pub(super) fn remove_vst_favorite_by_id(&mut self, id: &str) {
        let Some(idx) = self.vst_favorites.iter().position(|f| f.id == id) else {
            return;
        };
        let removed = self.vst_favorites.remove(idx);
        let _ = crate::vst::remove_favorite_state_blob(&removed.id);
        if self.vst_active_favorite.as_deref() == Some(removed.id.as_str()) {
            self.vst_active_favorite = None;
        }
        let mut recent_changed = false;
        for r in &mut self.vst_recent {
            if r.favorite_id.as_deref() == Some(removed.id.as_str()) {
                r.favorite_id = None;
                recent_changed = true;
            }
        }
        if recent_changed {
            self.persist_vst_recent();
        }
        self.persist_vst_favorites();
        crate::log::log(format!(
            "vst: removed favourite {} ({})",
            removed.path.display(),
            removed.id
        ));
    }

    /// Clear all favourite state slots and their state blobs.
    pub(super) fn clear_vst_favorites(&mut self) {
        for f in self.vst_favorites.drain(..) {
            let _ = crate::vst::remove_favorite_state_blob(&f.id);
        }
        self.vst_active_favorite = None;
        let mut recent_changed = false;
        for r in &mut self.vst_recent {
            if r.favorite_id.is_some() {
                r.favorite_id = None;
                recent_changed = true;
            }
        }
        if recent_changed {
            self.persist_vst_recent();
        }
        self.persist_vst_favorites();
        crate::log::log("vst: cleared favourites");
    }

    /// Remove one Recent entry (matched by plug-in path and state slot).
    pub(super) fn remove_vst_recent(&mut self, path: &Path, favorite_id: Option<&str>) {
        let key = crate::vst::path_key(path);
        let fid = favorite_id.map(str::to_string);
        self.vst_recent
            .retain(|r| !(crate::vst::path_key(&r.path) == key && r.favorite_id == fid));
        self.persist_vst_recent();
        crate::log::log(format!("vst: removed from recent {}", path.display()));
    }

    /// Clear the Recent list and persist the change.
    pub(super) fn clear_vst_recent(&mut self) {
        self.vst_recent.clear();
        self.persist_vst_recent();
        crate::log::log("vst: cleared recent list");
    }

    fn record_vst_recent(&mut self, path: &Path, favorite_id: Option<&str>) {
        let key = crate::vst::path_key(path);
        let fid = favorite_id.map(str::to_string);
        // Keep each loaded state slot as its own Recent row so multiple
        // favourite states of the same plug-in are all visible.
        self.vst_recent
            .retain(|r| !(crate::vst::path_key(&r.path) == key && r.favorite_id == fid));
        self.vst_recent.insert(
            0,
            VstRecentEntry {
                path: path.to_path_buf(),
                favorite_id: fid,
            },
        );
        self.vst_recent.truncate(20);
        self.persist_vst_recent();
    }

    /// Move a favourite state relative to another one (drag reorder).
    pub(super) fn move_vst_favorite(&mut self, drag_id: &str, target_id: &str, after: bool) {
        if drag_id == target_id {
            return;
        }
        let Some(old) = self.vst_favorites.iter().position(|f| f.id == drag_id) else {
            return;
        };
        let item = self.vst_favorites.remove(old);
        let Some(tpos) = self.vst_favorites.iter().position(|f| f.id == target_id) else {
            self.vst_favorites.insert(old, item);
            return;
        };
        let insert = if after { tpos + 1 } else { tpos };
        let insert = insert.min(self.vst_favorites.len());
        self.vst_favorites.insert(insert, item);
        self.persist_vst_favorites();
        crate::log::log(format!(
            "vst: reordered favourite {drag_id} relative to {target_id} (after={after})"
        ));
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
        self.vst_fresh_protected = false;
        self.vst_active_favorite = None;
        crate::config::update(|c| c.vst_active_favorite = None);
        if inst.editor_is_open() {
            let _ = inst.close_editor();
        }
        crate::log::log(format!(
            "vst: resetting plugin configuration ({name}) -> reloading defaults"
        ));
        self.start_vst_load(&path, false, false, false, None);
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

    /// Non-blocking poll for an asynchronous in-place state switch.
    pub(super) fn poll_vst_state_apply(&mut self, ctx: &egui::Context) {
        let msg = match self.vst_state_apply.as_ref() {
            Some(job) => match job.rx.try_recv() {
                Ok(res) => Some(res),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(30));
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.vst_state_apply = None;
                    self.vst_error =
                        Some("plug-in state apply thread exited unexpectedly".to_string());
                    ctx.request_repaint();
                    return;
                }
            },
            None => return,
        };
        let Some(res) = msg else {
            return;
        };
        let job = self.vst_state_apply.take().expect("vst state apply job");
        let elapsed_ms = job.started.elapsed().as_secs_f64() * 1000.0;
        match res {
            Ok(()) => {
                crate::log::log(format!(
                    "vst: applied {} state in place via plug-in thread ({} bytes, {:.0} ms)",
                    if job.favorite_id.is_some() {
                        "favourite"
                    } else {
                        "base"
                    },
                    job.bytes,
                    elapsed_ms
                ));
                self.vst_error = None;
                self.finish_vst_state_switch(
                    &job.path,
                    job.favorite_id.as_deref(),
                    job.switch_source,
                );
            }
            Err(e) => {
                crate::log::log(format!(
                    "vst: plug-in thread state apply failed after {:.0} ms: {e}",
                    elapsed_ms
                ));
                self.vst_error = Some(e);
            }
        }
        ctx.request_repaint();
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
                let loaded_favorite_id = job.favorite_id.clone();
                let fresh_protected = loaded_favorite_id.is_none()
                    && !job.restore_state
                    && !self.vst_reset_in_progress
                    && handle.has_saved_state();
                if fresh_protected {
                    crate::log::log(format!(
                        "vst: preserving existing saved state for {name} (fresh load will not overwrite it)"
                    ));
                }
                // If a stateful base load's blob matches exactly one favourite
                // state slot (the base state mirrors the last active favourite),
                // restore that favourite binding so its "(name)" stays visible.
                let matched_favorite = if loaded_favorite_id.is_none()
                    && job.restore_state
                    && !self.vst_reset_in_progress
                {
                    handle.state_blob().ok().and_then(|live| {
                        let pk = crate::vst::path_key(&path);
                        let mut found: Option<String> = None;
                        for f in &self.vst_favorites {
                            if crate::vst::path_key(&f.path) != pk {
                                continue;
                            }
                            if let Ok(Some(fb)) = crate::vst::read_favorite_state_blob(&f.id)
                                && fb == live
                            {
                                if found.is_some() {
                                    return None;
                                }
                                found = Some(f.id.clone());
                            }
                        }
                        found
                    })
                } else {
                    None
                };
                if let Some(fid) = matched_favorite.as_deref() {
                    crate::log::log(format!(
                        "vst: matched loaded base state to favourite state {fid}"
                    ));
                }
                let favorite_id = loaded_favorite_id.or(matched_favorite);
                self.shared.vst.set_instance(Some(handle));
                self.shared.resync_sustain();
                self.vst_path = Some(path.clone());
                self.vst_error = None;
                self.vst_dirty = false;
                self.vst_fresh_protected = fresh_protected;
                self.vst_active_favorite = if self.vst_reset_in_progress {
                    None
                } else {
                    favorite_id
                };
                self.vst_last_autosave = Instant::now();
                crate::config::update(|c| {
                    c.vst_plugin = Some(path.to_string_lossy().to_string());
                    c.vst_active_favorite = self.vst_active_favorite.clone();
                });
                self.record_vst_recent(&path, self.vst_active_favorite.clone().as_deref());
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
        // Direct-list / fresh loads must never overwrite an existing saved
        // state (used by Favorites and Recent).
        if self.vst_fresh_protected {
            crate::log::log(format!(
                "vst: skipped state save for {} ({why}; fresh load preserves existing saved state)",
                inst.name()
            ));
            self.vst_dirty = false;
            self.vst_last_autosave = Instant::now();
            return;
        }
        match inst.save_state_to_slot(self.vst_active_favorite.as_deref()) {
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
            let worker_exe = crate::os::vst::vst2::bridge_worker_path();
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
        // Linux: the plug-in editor lives on this (UI) thread; pump its
        // platform events once per frame while it is open.
        if crate::os::vst::editor_needs_ui_service()
            && let Some(inst) = self.shared.vst.instance()
            && inst.editor_is_open()
        {
            inst.service_editor();
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        self.poll_vst_load(ctx);
        self.poll_vst_state_apply(ctx);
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
