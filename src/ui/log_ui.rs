use super::*;

impl kwp {
    /// Open the Terminal window, or bring the existing one to the front.
    pub(super) fn open_log_window(&mut self, ctx: &egui::Context) {
        if self.show_log {
            raise_existing_window(
                &mut self.show_log,
                &mut self.reopen_window,
                ctx,
                "kwpiano-log",
                "log",
            );
        } else {
            self.show_log = true;
            self.center_log = true;
        }
    }

    /// Terminal window in its own OS window (egui immediate viewport): a
    /// `Terminal` title bar with an `Output` tab, selectable log text, and a
    /// right-click menu (Clear; Copy appears only when text is selected).
    pub(super) fn log_window(&mut self, ctx: &egui::Context) {
        if self.show_log {
            if (self.log_tab == LogTab::MidiIn && !self.log_midi_in)
                || (self.log_tab == LogTab::MidiOut && !self.log_midi_out)
            {
                self.log_tab = LogTab::Output;
                self.log_selection = None;
                self.log_selection_range = None;
            }
            let viewport_id = egui::ViewportId::from_hash_of("kwpiano-log");
            // The Terminal window scales with the main UI (`s`): its sizes and
            // fonts are written for s = 1 (same as Settings).
            let s = crate::os::ui::dialog_scale(self.ui_scale);
            let log_w = 600.0 * s;
            let log_h = 340.0 * s;
            let mut builder = egui::ViewportBuilder::default()
                .with_title(self.lang.pick("终端", "Terminal"))
                .with_icon(app_icon())
                .with_transparent(false)
                .with_inner_size([log_w, log_h])
                .with_min_inner_size([320.0 * s, 140.0 * s]);
            if self.center_log {
                self.center_log = false;
                if let Some(pos) = centered_viewport_pos(ctx, log_w, log_h) {
                    builder = builder.with_position(pos);
                }
            }
            ctx.show_viewport_deferred(viewport_id, builder, |ui, _class| {
                crate::ui::app_ptr::with_app(|app| app.log_window_ui(ui));
            });
        }
    }

    /// Body of the Terminal window (deferred viewport: own pass).
    fn log_window_ui(&mut self, ui: &mut egui::Ui) {
        crate::probe::window_tick("log");
        let s = crate::os::ui::dialog_scale(self.ui_scale);
        let mut close_requested = false;
        let pal = self.pal;
        let lang = self.lang;
        {
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                close_requested = true;
            }
            let secondary = ui.input(|i| {
                i.pointer.secondary_down()
                    || i.pointer.secondary_pressed()
                    || i.pointer.secondary_released()
            });
            let mut selected: Option<String> = None;
            let mut current_range: Option<egui::text_selection::CCursorRange> = None;
            // Immediate viewports are cleared to transparent black by
            // eframe; paint the full theme background explicitly so no
            // stale/torn region can flash through.
            let screen = ui.max_rect();
            ui.painter()
                .rect_filled(screen, egui::CornerRadius::ZERO, pal.bg);
            let panel = egui::CentralPanel::default()
                .frame(
                    egui::Frame::NONE
                        .fill(pal.bg)
                        .inner_margin(egui::Margin::same((14.0 * s).round() as i8)),
                )
                .show(ui, |ui| {
                    let mut pick_tab: Option<LogTab> = None;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0 * s;
                        let tab_font = egui::FontId::proportional(13.0 * s);
                        for (tab, zh, en, salt) in [
                            (LogTab::Output, "输出", "Output", "terminal-tab-output"),
                            (LogTab::MidiIn, "MIDI IN", "MIDI IN", "terminal-tab-midi-in"),
                            (
                                LogTab::MidiOut,
                                "MIDI OUT",
                                "MIDI OUT",
                                "terminal-tab-midi-out",
                            ),
                            #[cfg(feature = "mcp")]
                            (LogTab::Mcp, "MCP", "MCP", "terminal-tab-mcp"),
                            (LogTab::Plugin, "插件", "Plugin", "terminal-tab-plugin"),
                        ] {
                            if (tab == LogTab::MidiIn && !self.log_midi_in)
                                || (tab == LogTab::MidiOut && !self.log_midi_out)
                            {
                                continue;
                            }
                            let active = self.log_tab == tab;
                            let galley = ui.painter().layout_no_wrap(
                                lang.pick(zh, en).to_string(),
                                tab_font.clone(),
                                Color32::PLACEHOLDER,
                            );
                            let w = galley.size().x + 18.0 * s;
                            let (_, rect) = ui.allocate_space(egui::vec2(w, 26.0 * s));
                            let tab_id = ui.make_persistent_id(salt);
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
                                pick_tab = Some(tab);
                            }
                        }
                    });
                    if let Some(tab) = pick_tab {
                        self.log_tab = tab;
                        self.log_selection = None;
                        self.log_selection_range = None;
                        crate::log::log(format!(
                            "terminal tab: {}",
                            match tab {
                                LogTab::Output => "output",
                                LogTab::MidiIn => "midi-in",
                                LogTab::MidiOut => "midi-out",
                                #[cfg(feature = "mcp")]
                                LogTab::Mcp => "mcp",
                                LogTab::Plugin => "plugin",
                            }
                        ));
                    }
                    ui.add_space(2.0);
                    ui.separator();
                    ui.add_space(8.0);

                    let lines = match self.log_tab {
                        LogTab::Output => crate::log::snapshot(),
                        LogTab::MidiIn => crate::midi::midi_in_log_snapshot(),
                        LogTab::MidiOut => crate::midi::midi_out_log_snapshot(),
                        #[cfg(feature = "mcp")]
                        LogTab::Mcp => crate::mcp::log_snapshot(),
                        LogTab::Plugin => crate::log::plugin_snapshot(),
                    };
                    let snapshot = if lines.is_empty() {
                        match self.log_tab {
                            LogTab::MidiIn => lang
                                .pick("（暂无 MIDI 输入日志）", "(No MIDI input events yet)")
                                .to_string(),
                            LogTab::MidiOut => lang
                                .pick("（暂无 MIDI 输出日志）", "(No MIDI output events yet)")
                                .to_string(),
                            #[cfg(feature = "mcp")]
                            LogTab::Mcp => lang
                                .pick("（暂无 MCP 日志）", "(No MCP activity yet)")
                                .to_string(),
                            LogTab::Plugin => lang
                                .pick("（暂无插件输出）", "(No plug-in output yet)")
                                .to_string(),
                            LogTab::Output => String::new(),
                        }
                    } else {
                        lines.join("\n")
                    };
                    let text_id = ui.make_persistent_id(match self.log_tab {
                        LogTab::Output => "terminal-output-text",
                        LogTab::MidiIn => "terminal-midi-in-text",
                        LogTab::MidiOut => "terminal-midi-out-text",
                        #[cfg(feature = "mcp")]
                        LogTab::Mcp => "terminal-mcp-text",
                        LogTab::Plugin => "terminal-plugin-text",
                    });
                    let mut edit_text = snapshot.as_str();
                    let out = egui::ScrollArea::vertical()
                        .id_salt(match self.log_tab {
                            LogTab::Output => "terminal-scroll",
                            LogTab::MidiIn => "terminal-midi-in-scroll",
                            LogTab::MidiOut => "terminal-midi-out-scroll",
                            #[cfg(feature = "mcp")]
                            LogTab::Mcp => "terminal-mcp-scroll",
                            LogTab::Plugin => "terminal-plugin-scroll",
                        })
                        .stick_to_bottom(true)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            egui::TextEdit::multiline(&mut edit_text)
                                .id(text_id)
                                .font(egui::FontId::monospace(10.5 * s))
                                .text_color(pal.text)
                                .frame(egui::Frame::NONE)
                                .desired_width(f32::INFINITY)
                                .show(ui)
                        })
                        .inner;
                    let current = out.state.cursor.range(&out.galley);
                    current_range = current;
                    selected = current.and_then(|r| {
                        let range = r.as_sorted_char_range();
                        let lo = range.start.0;
                        let hi = range.end.0;
                        if lo >= hi {
                            None
                        } else {
                            Some(snapshot.chars().skip(lo).take(hi - lo).collect::<String>())
                        }
                    });
                    if secondary {
                        // Right-click may move the TextEdit caret and collapse
                        // the selection; restore the saved range so the
                        // highlight stays visible while the menu is open.
                        if let Some(r) = self.log_selection_range {
                            if let Some(mut st) =
                                egui::widgets::text_edit::TextEditState::load(ui.ctx(), text_id)
                            {
                                st.cursor.set_char_range(Some(r));
                                st.store(ui.ctx(), text_id);
                                ui.ctx().request_repaint();
                            }
                        }
                        selected = self.log_selection.clone();
                    }
                });
            let primary_in_panel = !secondary
                && panel.response.container_contains_pointer()
                && ui.input(|i| i.pointer.primary_pressed());
            if !secondary && !primary_in_panel {
                if let Some(sel) = selected.clone() {
                    self.log_selection = Some(sel);
                    if let Some(r) = current_range {
                        if !r.is_empty() {
                            self.log_selection_range = Some(r);
                        }
                    }
                }
            }
            if primary_in_panel {
                // Starting a new click/drag selection inside the terminal
                // dismisses any open right-click menu and drops the old
                // selection bookkeeping.
                self.log_selection = None;
                self.log_selection_range = None;
                egui::Popup::close_all(ui.ctx());
            }
            if selected.is_none() {
                selected = self.log_selection.clone();
            }
            if !primary_in_panel {
                panel.response.container_context_menu(|ui| {
                    if let Some(text) = selected.as_deref().filter(|s| !s.is_empty()) {
                        if ui
                            .button(lang.pick("复制", "Copy"))
                            .on_hover_text(
                                lang.pick("复制选中的终端内容", "Copy the selected terminal text"),
                            )
                            .clicked()
                        {
                            ui.ctx().copy_text(text.to_string());
                            egui::Popup::close_all(ui.ctx());
                        }
                    }
                    if ui
                        .button(lang.pick("清除", "Clear"))
                        .on_hover_text(lang.pick(
                            "清空当前页签的日志内容",
                            "Clear the current tab's log buffer",
                        ))
                        .clicked()
                    {
                        match self.log_tab {
                            LogTab::Output => crate::log::clear(),
                            LogTab::MidiIn => crate::midi::clear_midi_in_log(),
                            LogTab::MidiOut => crate::midi::clear_midi_out_log(),
                            #[cfg(feature = "mcp")]
                            LogTab::Mcp => crate::mcp::clear_log(),
                            LogTab::Plugin => crate::log::clear_plugin(),
                        }
                        egui::Popup::close_all(ui.ctx());
                    }
                });
            }
        }
        if close_requested {
            self.show_log = false;
        }
        // Heartbeat: a maximized Wayland child gets no frame callback, so
        // nothing would repaint it. 4 Hz keeps it alive and cheap.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
    }
}
