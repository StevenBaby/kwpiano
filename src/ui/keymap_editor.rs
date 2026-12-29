use super::*;

/// VST-manager-style collapsible group header for preset categories.
fn preset_group_header(
    ui: &mut egui::Ui,
    pal: Palette,
    id_key: &str,
    label: &str,
    count: usize,
    collapsed: bool,
    s: f32,
) -> bool {
    let h = 24.0 * s;
    let (_, rect) = ui.allocate_space(egui::vec2(ui.available_width(), h));
    let resp = ui
        .interact(
            rect,
            ui.make_persistent_id(("keyedit-preset-group", id_key)),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = resp.hovered();
    let p = ui.painter_at(rect);
    let bg = if hovered {
        rgba(pal.text, 18)
    } else {
        rgba(pal.text, 9)
    };
    p.rect_filled(rect, cr(4.0 * s), bg);
    let tri_color = if hovered { pal.text } else { pal.dim };
    let cx = rect.left() + 12.0 * s;
    let cy = rect.center().y;
    let tri = if collapsed {
        vec![
            egui::pos2(cx - 3.5 * s, cy - 4.0 * s),
            egui::pos2(cx + 4.0 * s, cy),
            egui::pos2(cx - 3.5 * s, cy + 4.0 * s),
        ]
    } else {
        vec![
            egui::pos2(cx - 4.0 * s, cy - 3.0 * s),
            egui::pos2(cx + 4.0 * s, cy - 3.0 * s),
            egui::pos2(cx, cy + 4.0 * s),
        ]
    };
    p.add(egui::Shape::convex_polygon(tri, tri_color, Stroke::NONE));
    p.text(
        egui::pos2(rect.left() + 23.0 * s, cy),
        egui::Align2::LEFT_CENTER,
        format!("{label} ({count})"),
        FontId::proportional(11.5 * s),
        pal.text,
    );
    resp.clicked()
}

/// VST-manager-style preset row: hover fill, accent bar for the active item.
fn preset_row(
    ui: &mut egui::Ui,
    pal: Palette,
    id_key: &str,
    label: &str,
    selected: bool,
    s: f32,
) -> bool {
    let row_h = 26.0 * s;
    let (_, rect) = ui.allocate_space(egui::vec2(ui.available_width(), row_h));
    let resp = ui
        .interact(
            rect,
            ui.make_persistent_id(("keyedit-preset-row", id_key)),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = resp.hovered();
    let bg = if selected {
        rgba(pal.accent, 36)
    } else if hovered {
        rgba(pal.text, 12)
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, cr(4.0 * s), bg);
    }
    if selected {
        let bar = egui::Rect::from_min_size(rect.min, egui::vec2(3.0 * s, rect.height()));
        ui.painter().rect_filled(bar, cr(1.5 * s), pal.accent);
    }
    ui.painter().text(
        egui::pos2(rect.left() + 24.0 * s, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5 * s),
        if selected { pal.accent } else { pal.text },
    );
    resp.clicked()
}

impl kwp {
    fn unique_user_map_name(&self, base: &str) -> String {
        let mut name = format!("{base}-custom");
        let mut n = 2;
        loop {
            let taken = self
                .keymaps
                .iter()
                .any(|m| m.name.eq_ignore_ascii_case(&name))
                || keymap::BUNDLED_MAPS
                    .iter()
                    .any(|(b, _)| b.eq_ignore_ascii_case(&name));
            if !taken {
                return name;
            }
            name = format!("{base}-custom{n}");
            n += 1;
        }
    }

    /// Push the in-memory keymap to the active keyboard engine without
    /// resetting the user's current group velocities.
    pub(super) fn sync_keymap_to_engine(&mut self) {
        let cur = self.kbd.group();
        let saved_vel = self
            .kbd
            .groups()
            .get(cur)
            .map(|g| g.velocities)
            .unwrap_or(PlayGroupState::cleared().velocities);
        self.kbd.set_keymap(self.keymap.clone());
        for ch in 0..2 {
            let now = self.kbd.velocity(ch);
            let delta = saved_vel[ch] - now;
            if delta != 0 {
                self.kbd.adjust_velocity(ch, delta);
            }
        }
    }

    fn replace_keymap_in_list(&mut self) {
        if let Some(pos) = self
            .keymaps
            .iter()
            .position(|m| m.name.eq_ignore_ascii_case(&self.keymap.name))
        {
            self.keymaps[pos] = self.keymap.clone();
        } else {
            self.keymaps.push(self.keymap.clone());
        }
    }

    pub(super) fn enter_keymap_edit(&mut self) {
        if !self.keymap.user {
            let base = self.keymap.name.clone();
            let name = self.unique_user_map_name(&base);
            let mut km = self.keymap.clone();
            km.name = name;
            km.user = true;
            self.keymap = km;
            self.replace_keymap_in_list();
            self.sync_keymap_to_engine();
            crate::log::log(format!(
                "keymap: editing built-in layout as user copy '{}'",
                self.keymap.name
            ));
        }
        self.keymap_edit = true;
        self.keymap_edit_vk = None;
        self.keymap_dialog = None;
        self.keymap_preset_expanded.clear();
        crate::log::log(format!("keymap: edit mode ON ({})", self.keymap.name));
    }

    /// Restore the default keymap (`kwpiano`) and key signature C.
    /// Unavailable while a user custom keymap is active.
    pub(super) fn restore_default_keymap(&mut self) -> bool {
        if self.keymap.user {
            crate::log::log("keymap: restore default unavailable for custom keymap");
            return false;
        }
        self.exit_keymap_edit();
        self.apply_keymap("kwpiano");
        self.kbd.set_key_sig(0); // 恢复默认曲调 C
        self.save_play_state();
        crate::log::log("keymap: restored default keymap (kwpiano) and key signature C");
        true
    }

    pub(super) fn exit_keymap_edit(&mut self) {
        self.keymap_edit = false;
        self.keymap_edit_vk = None;
        self.keymap_dialog = None;
        self.keymap_preset_expanded.clear();
        crate::log::log("keymap: edit mode OFF");
    }

    /// Load a `.map` keymap file into the map list and make it active.
    pub(super) fn load_keymap_path(&mut self, path: &std::path::Path) -> Result<(), String> {
        match keymap::KeyMap::load_from_file(path) {
            Ok(m) => {
                let name = m.name.clone();
                if let Some(pos) = self
                    .keymaps
                    .iter()
                    .position(|x| x.name.eq_ignore_ascii_case(&name))
                {
                    self.keymaps[pos] = m;
                } else {
                    self.keymaps.push(m);
                }
                self.exit_keymap_edit();
                self.apply_keymap(&name);
                crate::log::log(format!("keymap: loaded '{}' from {}", name, path.display()));
                Ok(())
            }
            Err(e) => {
                crate::log::log(format!("keymap: load failed: {e}"));
                Err(e)
            }
        }
    }

    fn load_keymap_file(&mut self) {
        let mut dlg = rfd::FileDialog::new()
            .add_filter("kwpiano keymap", &["map"])
            .add_filter("All files", &["*"]);
        if let Some(dir) = keymap::user_keymap_dir().filter(|d| d.is_dir()) {
            dlg = dlg.set_directory(dir);
        }
        let Some(path) = dlg.pick_file() else {
            return;
        };
        let _ = self.load_keymap_path(&path);
    }

    fn save_keymap(&mut self) {
        if !self.keymap.user {
            crate::log::log("keymap: built-in layout cannot be overwritten; use Save As");
            return;
        }
        let Some(dir) = keymap::ensure_user_keymap_dir() else {
            crate::log::log("keymap: no user keymap folder");
            return;
        };
        let path = dir.join(format!("{}.map", self.keymap.name));
        match self.keymap.save_to_file(&path) {
            Ok(()) => {
                self.replace_keymap_in_list();
                crate::config::update(|c| c.keymap = Some(self.keymap.name.clone()));
                crate::log::log(format!("keymap: saved {}", path.display()));
            }
            Err(e) => crate::log::log(format!("keymap: save failed: {e}")),
        }
    }

    fn save_keymap_as(&mut self) {
        let mut dlg = rfd::FileDialog::new()
            .add_filter("kwpiano keymap", &["map"])
            .set_file_name(format!("{}.map", self.keymap.name));
        if let Some(dir) = keymap::ensure_user_keymap_dir() {
            dlg = dlg.set_directory(dir);
        }
        let Some(mut path) = dlg.save_file() else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("map");
        }
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("custom")
            .to_string();
        let mut km = self.keymap.clone();
        km.name = name.clone();
        km.user = true;
        match km.save_to_file(&path) {
            Ok(()) => {
                self.keymap = km;
                self.exit_keymap_edit();
                self.replace_keymap_in_list();
                self.sync_keymap_to_engine();
                crate::config::update(|c| c.keymap = Some(name.clone()));
                crate::log::log(format!("keymap: saved as {}", path.display()));
            }
            Err(e) => crate::log::log(format!("keymap: save as failed: {e}")),
        }
    }

    /// Delete a user keymap: remove its `.map` file, drop it from the list and
    /// fall back to the bundled `kwpiano` map if it was active.
    fn remove_user_map(&mut self, name: &str) {
        if let Some(dir) = keymap::user_keymap_dir() {
            let _ = std::fs::remove_file(dir.join(format!("{name}.map")));
        }
        self.keymaps
            .retain(|m| !(m.user && m.name.eq_ignore_ascii_case(name)));
        if self.keymap.user && self.keymap.name.eq_ignore_ascii_case(name) {
            self.exit_keymap_edit();
            self.apply_keymap("kwpiano");
        }
        crate::log::log(format!("keymap: removed user map '{name}'"));
    }

    /// Right-click "Keyboard map" submenu modeled after FreePiano: bundled
    /// maps expanded inline, user maps, load/save/save as, remove user maps
    /// and edit mode.
    pub(super) fn keymap_layout_menu(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let pal = self.pal;
        ui.menu_button(lang.pick("键盘映射", "Keyboard map"), |ui| {
            if ui.button(lang.pick("载入…", "Load…")).clicked() {
                self.load_keymap_file();
                egui::Popup::close_all(ui.ctx());
            }
            if ui
                .add_enabled(
                    self.keymap.user,
                    egui::Button::new(lang.pick("保存", "Save")),
                )
                .on_hover_text(
                    lang.pick("保存到用户键盘映射文件夹", "Save to the user keymap folder"),
                )
                .clicked()
            {
                self.save_keymap();
                egui::Popup::close_all(ui.ctx());
            }
            if ui.button(lang.pick("另存为…", "Save As…")).clicked() {
                self.save_keymap_as();
                egui::Popup::close_all(ui.ctx());
            }
            ui.separator();

            // Built-in maps expanded directly into the menu (group before Edit).
            for (name, _) in keymap::BUNDLED_MAPS {
                let sel = self.keymap.name.eq_ignore_ascii_case(name);
                let label = format!("{}{}", if sel { "* " } else { "  " }, name);
                if ui.button(label).clicked() {
                    self.exit_keymap_edit();
                    self.apply_keymap(name);
                    egui::Popup::close_all(ui.ctx());
                }
            }
            let users: Vec<String> = self
                .keymaps
                .iter()
                .filter(|m| m.user)
                .map(|m| m.name.clone())
                .collect();
            if !users.is_empty() {
                ui.separator();
                for name in &users {
                    let sel = self.keymap.name.eq_ignore_ascii_case(name);
                    let label = format!("{}{}", if sel { "* " } else { "  " }, name);
                    if ui.button(label).clicked() {
                        self.exit_keymap_edit();
                        self.apply_keymap(name);
                        egui::Popup::close_all(ui.ctx());
                    }
                }
            }
            ui.separator();

            if !users.is_empty() {
                ui.menu_button(lang.pick("清除", "Clear"), |ui| {
                    for name in &users {
                        let del = lang.pick("删除", "Delete");
                        if ui.button(format!("{del} {name}")).clicked() {
                            self.remove_user_map(name);
                            egui::Popup::close_all(ui.ctx());
                        }
                    }
                });
            }

            let restore_label = lang.pick("恢复默认", "Restore default");
            let restore = ui
                .add_enabled(!self.keymap.user, egui::Button::new(restore_label))
                .on_hover_text(if self.keymap.user {
                    lang.pick(
                        "自定义键盘映射不可恢复默认",
                        "Restore default is unavailable for custom keymaps",
                    )
                } else {
                    lang.pick(
                        "切换回默认键盘映射 kwpiano",
                        "Switch back to the default kwpiano keymap",
                    )
                });
            if restore.clicked() {
                self.restore_default_keymap();
                egui::Popup::close_all(ui.ctx());
            }
            let edit_label = if self.keymap_edit {
                lang.pick("结束编辑", "Finish editing")
            } else {
                lang.pick("编辑", "Edit")
            };
            if ui.button(edit_label).clicked() {
                if self.keymap_edit {
                    self.exit_keymap_edit();
                } else {
                    self.enter_keymap_edit();
                }
                egui::Popup::close_all(ui.ctx());
            }
            let _ = pal;
        });
    }

    /// Open the binding editor dialog for one keycap while edit mode is on.
    /// `anchor` is the keycap rect + screen rect, used to position the dialog
    /// beside the clicked key; right-clicking another key moves it again.
    pub(super) fn open_key_editor(&mut self, vk: u16, label: &str, anchor: Option<(Rect, Rect)>) {
        let note = self.keymap.notes.get(&vk).copied();
        let func = self.keymap.funcs.get(&vk).copied();
        let channel = note
            .map(|(_, ch)| ch.min(crate::keys::CHANNELS as u8 - 1))
            .or_else(|| {
                func.map(|f| {
                    if matches!(
                        f.kind,
                        FuncKind::OctUp | FuncKind::OctDown | FuncKind::VelUp | FuncKind::VelDown
                    ) {
                        f.ch.min(crate::keys::CHANNELS as u8 - 1)
                    } else {
                        0
                    }
                })
            })
            .unwrap_or(0);
        let mut st = KeyEditorState {
            vk,
            key_label: label.to_string(),
            tab: KeyEditorTab::Note,
            mode: KeyEditorMode::Note,
            letter: 0,
            accidental: 0,
            octave: 4,
            channel,
            preset_idx: 0,
        };
        if let Some((off, _)) = note {
            st.set_from_offset(off);
            st.channel = channel;
        } else if let Some(f) = func {
            st.mode = KeyEditorMode::Preset;
            st.tab = KeyEditorTab::Preset;
            st.preset_idx = KEY_PRESETS
                .iter()
                .position(|p| p.kind == f.kind && p.ch == f.ch && p.step == f.step)
                .or_else(|| {
                    KEY_PRESETS
                        .iter()
                        .position(|p| p.kind == f.kind && p.ch == f.ch)
                })
                .or_else(|| KEY_PRESETS.iter().position(|p| p.kind == f.kind))
                .unwrap_or(0);
        }
        self.keymap_edit_vk = Some(vk);
        self.keymap_dialog = Some(st);
        self.keymap_preset_expanded.clear();
        if let Some((key_rect, screen)) = anchor {
            const DLG_W: f32 = 370.0;
            const DLG_H: f32 = 420.0;
            const MARGIN: f32 = 8.0;
            let mut x = key_rect.right() + 14.0;
            if x + DLG_W > screen.right() - MARGIN {
                x = key_rect.left() - 14.0 - DLG_W;
            }
            if x < screen.left() + MARGIN {
                x = (key_rect.center().x - DLG_W * 0.5).clamp(
                    screen.left() + MARGIN,
                    (screen.right() - DLG_W - MARGIN).max(screen.left() + MARGIN),
                );
            }
            let mut y = key_rect.top() - 48.0;
            if y + DLG_H > screen.bottom() - MARGIN {
                y = screen.bottom() - MARGIN - DLG_H;
            }
            if y < screen.top() + MARGIN {
                y = screen.top() + MARGIN;
            }
            self.keymap_dialog_move_to = Some(Pos2::new(x, y));
        }
    }

    fn clear_editor_binding(&mut self, vk: u16) {
        self.keymap.notes.remove(&vk);
        self.keymap.funcs.remove(&vk);
        self.replace_keymap_in_list();
        self.sync_keymap_to_engine();
        crate::log::log(format!("keymap: cleared binding for vk 0x{vk:02x}"));
    }

    fn apply_editor_binding(&mut self, st: &KeyEditorState) {
        let vk = st.vk;
        self.keymap.notes.remove(&vk);
        self.keymap.funcs.remove(&vk);
        match st.mode {
            KeyEditorMode::Note => {
                self.keymap.notes.insert(
                    vk,
                    (
                        st.note_offset(),
                        st.channel.min(crate::keys::CHANNELS as u8 - 1),
                    ),
                );
                crate::log::log(format!(
                    "keymap: {} → NoteOn ch{} {} (octave {})",
                    st.key_label,
                    st.channel.min(crate::keys::CHANNELS as u8 - 1),
                    st.note_number_label(),
                    st.octave - 4
                ));
            }
            KeyEditorMode::Preset => {
                let p = st.preset();
                self.keymap.funcs.insert(
                    vk,
                    KeyFunc {
                        kind: p.kind,
                        ch: p.ch,
                        step: p.step,
                    },
                );
                crate::log::log(format!(
                    "keymap: {} → preset {:?} ch{} step{}",
                    st.key_label, p.kind, p.ch, p.step
                ));
            }
        }
        self.replace_keymap_in_list();
        self.sync_keymap_to_engine();
    }

    /// Floating key binding dialog with standard underlined tabs (like the
    /// Settings window): Note (numeric buttons) and Preset (VST-manager-style
    /// collapsible list, all groups collapsed by default).
    pub(super) fn keymap_editor_window(&mut self, ctx: &egui::Context) {
        if self.keymap_dialog.is_none() {
            return;
        }
        let lang = self.lang;
        let pal = self.pal;
        let s = self.dialog_scale();
        let win_w = 340.0 * s;
        let mut st = self.keymap_dialog.clone().unwrap();
        let mut preset_expanded = self.keymap_preset_expanded.clone();
        let mut auto_apply = self.keymap_auto_apply;
        let mut dirty = self.keymap_edit_dirty;
        self.keymap_edit_dirty = false;
        let mut do_apply = false;
        let mut do_clear = false;
        let mut do_close = false;

        let mut win = egui::Window::new(format!(
            "{} · {}",
            lang.pick("按键设置", "Key setting"),
            st.key_label
        ))
        .id(egui::Id::unique("kwpiano-keymap-edit-dialog"))
        .collapsible(false)
        .resizable(false)
        .default_width(win_w)
        .min_width(win_w)
        .max_width(win_w)
        .default_pos(Pos2::new(420.0, 240.0));
        if let Some(pos) = self.keymap_dialog_move_to.take() {
            win = win.current_pos(pos);
        }
        win.show(ctx, |ui| {
            ui.set_width(win_w);
            ui.spacing_mut().item_spacing.y = 5.0 * s;

            // Standard tab bar matching the Settings window style.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0 * s;
                let tab_font = egui::FontId::proportional(13.0 * s);
                for (tab, zh, en) in [
                    (KeyEditorTab::Note, "音符", "Note"),
                    (KeyEditorTab::Preset, "预设", "Preset"),
                    (KeyEditorTab::Settings, "设置", "Settings"),
                ] {
                    let active = st.tab == tab;
                    let text = lang.pick(zh, en);
                    let galley = ui.painter().layout_no_wrap(
                        text.to_string(),
                        tab_font.clone(),
                        Color32::PLACEHOLDER,
                    );
                    let w = galley.size().x + 14.0 * s;
                    let (_, rect) = ui.allocate_space(egui::vec2(w, 26.0 * s));
                    let tab_id = ui.make_persistent_id(("keyedit-tab", tab as u8));
                    let resp = ui
                        .interact(rect, tab_id, Sense::click())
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
                            egui::pos2(rect.left() + 6.0 * s, rect.bottom() - 3.0 * s),
                            egui::vec2(rect.width() - 12.0 * s, 2.0 * s),
                        );
                        pt.rect_filled(line, cr(1.0 * s), pal.accent);
                    }
                    if resp.clicked() && !active {
                        st.tab = tab;
                        match tab {
                            KeyEditorTab::Note => st.mode = KeyEditorMode::Note,
                            KeyEditorTab::Preset => st.mode = KeyEditorMode::Preset,
                            KeyEditorTab::Settings => {}
                        }
                    }
                }
            });
            ui.add_space(2.0 * s);
            ui.separator();
            ui.add_space(8.0 * s);

            // Fixed-height content area so switching tabs does not resize the
            // dialog (avoids the window jumping between tabs).
            let content_h = 202.0 * s;
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), content_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| match st.tab {
                    KeyEditorTab::Note => {
                        form_label(ui, lang.pick("音符", "Note"));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0 * s;
                            for (i, n) in
                                ["1", "2", "3", "4", "5", "6", "7"].into_iter().enumerate()
                            {
                                if ui.selectable_label(st.letter == i, n).clicked() {
                                    st.letter = i;
                                    dirty = true;
                                }
                            }
                        });
                        form_label(ui, lang.pick("升降记号", "Accidental"));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0 * s;
                            for (val, zh, en) in [
                                (0i8, "无", "Natural"),
                                (1, "# (升)", "# (sharp)"),
                                (-1, "b (降)", "b (flat)"),
                            ] {
                                if ui
                                    .selectable_label(st.accidental == val, lang.pick(zh, en))
                                    .clicked()
                                {
                                    st.accidental = val;
                                    dirty = true;
                                }
                            }
                        });
                        form_label(ui, lang.pick("八度", "Octave"));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0 * s;
                            // FreePiano numbered mode displays octave as -4..+4
                            // (scientific octave 0..8, middle C octave 4 = 0).
                            for o in 0..=8 {
                                let rel = o - 4;
                                let label = if rel > 0 {
                                    format!("+{rel}")
                                } else {
                                    format!("{rel}")
                                };
                                if ui.selectable_label(st.octave == o, label).clicked() {
                                    st.octave = o;
                                    dirty = true;
                                }
                            }
                        });
                        form_label(ui, lang.pick("通道", "Channel"));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0 * s;
                            for ch in 0..crate::keys::CHANNELS as u8 {
                                if ui
                                    .selectable_label(st.channel == ch, format!("{ch}"))
                                    .clicked()
                                {
                                    st.channel = ch;
                                    dirty = true;
                                }
                            }
                        });
                        ui.label(
                            egui::RichText::new(lang.pick(
                                "也可以直接点击下方钢琴键盘选择音符",
                                "You can also click a key on the piano below to pick the note",
                            ))
                            .size(11.0 * s)
                            .color(pal.dim),
                        );
                    }
                    KeyEditorTab::Preset => {
                        let mut toggle_group: Option<String> = None;
                        egui::ScrollArea::vertical()
                            .id_salt("keyedit-preset-list")
                            .auto_shrink([false, false])
                            .max_height(content_h)
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0 * s;
                                for &(gzh, gen_label) in KEY_PRESET_GROUPS {
                                    let group_label = lang.pick(gzh, gen_label);
                                    let count =
                                        KEY_PRESETS.iter().filter(|p| p.group_zh == gzh).count();
                                    let collapsed = !preset_expanded.contains(gzh);
                                    if preset_group_header(
                                        ui,
                                        pal,
                                        gzh,
                                        group_label,
                                        count,
                                        collapsed,
                                        s,
                                    ) {
                                        toggle_group = Some(gzh.to_string());
                                    }
                                    if collapsed {
                                        continue;
                                    }
                                    for (i, p) in KEY_PRESETS.iter().enumerate() {
                                        if p.group_zh != gzh {
                                            continue;
                                        }
                                        let sel = st.preset_idx == i;
                                        if preset_row(
                                            ui,
                                            pal,
                                            &format!("{gzh}|{}", p.zh),
                                            lang.pick(p.zh, p.en),
                                            sel,
                                            s,
                                        ) {
                                            st.preset_idx = i;
                                            st.mode = KeyEditorMode::Preset;
                                            dirty = true;
                                        }
                                    }
                                }
                            });
                        if let Some(g) = toggle_group {
                            if !preset_expanded.remove(&g) {
                                preset_expanded.insert(g);
                            }
                            ui.ctx().request_repaint();
                        }
                    }
                    KeyEditorTab::Settings => {
                        ui.checkbox(&mut auto_apply, lang.pick("自动应用", "Auto Apply"));
                        ui.label(
                            egui::RichText::new(lang.pick(
                                "勾选后：修改音符、预设立即生效，无需再点应用",
                                "When checked, note and preset changes apply immediately without pressing Apply",
                            ))
                            .size(11.0 * s)
                            .color(pal.dim),
                        );
                    }
                },
            );

            let rel_oct = st.octave - 4;
            let rel_oct_text = if rel_oct > 0 {
                format!("+{rel_oct}")
            } else {
                format!("{rel_oct}")
            };
            let binding_text = match st.mode {
                KeyEditorMode::Note => {
                    let oct_word = match lang {
                        UiLang::Zh => "八度",
                        UiLang::En => "octave",
                    };
                    match lang {
                        UiLang::Zh => format!(
                            "{} {} {rel_oct_text} · 通道 {}",
                            st.note_number_label(),
                            oct_word,
                            st.channel
                        ),
                        UiLang::En => format!(
                            "{} {} {rel_oct_text} · ch {}",
                            st.note_number_label(),
                            oct_word,
                            st.channel
                        ),
                    }
                }
                KeyEditorMode::Preset => {
                    let p = st.preset();
                    format!(
                        "{} · {}",
                        lang.pick(p.group_zh, p.group_en),
                        lang.pick(p.zh, p.en)
                    )
                }
            };
            ui.label(
                egui::RichText::new(format!(
                    "{}: {} → {}",
                    lang.pick("将绑定为", "Binding"),
                    st.key_label,
                    binding_text
                ))
                .size(11.0 * s)
                .color(pal.accent),
            );

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(lang.pick("应用", "Apply")).clicked() {
                    do_apply = true;
                }
                if ui.button(lang.pick("清除绑定", "Clear")).clicked() {
                    do_clear = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(lang.pick("关闭", "Close")).clicked() {
                        do_close = true;
                    }
                });
            });
        });

        self.keymap_preset_expanded = preset_expanded;
        self.keymap_auto_apply = auto_apply;
        if auto_apply && dirty {
            do_apply = true;
        }
        if do_apply {
            self.apply_editor_binding(&st);
            self.keymap_dialog = Some(st);
        } else if do_clear {
            self.clear_editor_binding(st.vk);
            self.keymap_dialog = Some(st);
        } else if do_close {
            self.keymap_dialog = None;
        } else {
            // Keep piano-picked note changes made during this frame.
            self.keymap_dialog = Some(st);
        }
    }

    /// FreePiano "Keygroup" menu: Change Group + Add / Insert / Delete /
    /// Copy settings / Paste settings / Clear settings / Restore default.
    pub(super) fn keygroup_menu(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        ui.menu_button(lang.pick("键盘分组", "Keygroup"), |ui| {
            let cur = self.kbd.group();
            let n = self.kbd.group_count();
            ui.menu_button(lang.pick("切换分组", "Change Group"), |ui| {
                for i in 0..n {
                    let label = format!("{}{}", if i == cur { "* " } else { "  " }, i + 1);
                    if ui.button(label).clicked() {
                        if self.kbd.set_group(i) {
                            self.save_play_state();
                            crate::log::log(format!("keygroup: switched to group {}", i + 1));
                        }
                        egui::Popup::close_all(ui.ctx());
                    }
                }
            });
            ui.separator();
            if ui
                .add_enabled(
                    n < crate::keys::MAX_GROUPS,
                    egui::Button::new(lang.pick("添加分组", "Add group")),
                )
                .clicked()
            {
                let idx = self.kbd.add_group();
                self.save_play_state();
                crate::log::log(format!(
                    "keygroup: added group {} (now {})",
                    idx + 1,
                    self.kbd.group_count()
                ));
                egui::Popup::close_all(ui.ctx());
            }
            if ui
                .add_enabled(
                    n < crate::keys::MAX_GROUPS,
                    egui::Button::new(lang.pick("插入分组", "Insert group")),
                )
                .clicked()
            {
                let idx = self.kbd.insert_group();
                self.save_play_state();
                crate::log::log(format!(
                    "keygroup: inserted group at {} (now {})",
                    idx + 1,
                    self.kbd.group_count()
                ));
                egui::Popup::close_all(ui.ctx());
            }
            if ui
                .add_enabled(
                    n > 1,
                    egui::Button::new(lang.pick("删除分组", "Delete group")),
                )
                .clicked()
            {
                if self.kbd.delete_group() {
                    self.save_play_state();
                    crate::log::log(format!(
                        "keygroup: deleted group (now {}, active {})",
                        self.kbd.group_count(),
                        self.kbd.group() + 1
                    ));
                }
                egui::Popup::close_all(ui.ctx());
            }
            ui.separator();
            if ui.button(lang.pick("复制设置", "Copy settings")).clicked() {
                let g = self.kbd.current_group();
                self.keygroup_clipboard = Some(g);
                crate::log::log(format!("keygroup: copied group {} settings", cur + 1));
                egui::Popup::close_all(ui.ctx());
            }
            if ui
                .add_enabled(
                    self.keygroup_clipboard.is_some(),
                    egui::Button::new(lang.pick("粘贴设置", "Paste settings")),
                )
                .clicked()
            {
                if let Some(g) = self.keygroup_clipboard {
                    self.kbd.set_current_group(g);
                    self.save_play_state();
                    crate::log::log(format!("keygroup: pasted settings into group {}", cur + 1));
                }
                egui::Popup::close_all(ui.ctx());
            }
            if ui.button(lang.pick("清除设置", "Clear settings")).clicked() {
                self.kbd.set_current_group(PlayGroupState::cleared());
                self.save_play_state();
                crate::log::log(format!("keygroup: cleared group {}", cur + 1));
                egui::Popup::close_all(ui.ctx());
            }
            if ui
                .button(lang.pick("恢复默认", "Restore default"))
                .clicked()
            {
                let base = self.keymap.base_vel;
                let g = PlayGroupState::from_hands([0, 0], [base[0] as i32, base[1] as i32], 0);
                self.kbd.set_current_group(g);
                self.save_play_state();
                crate::log::log(format!(
                    "keygroup: restored default settings in group {}",
                    cur + 1
                ));
                egui::Popup::close_all(ui.ctx());
            }
        });
    }
}
