use super::super::*;

impl kwp {
    pub(super) fn settings_tab_advanced(&mut self, ui: &mut egui::Ui, scroll_h: f32) {
        egui::ScrollArea::vertical()
            .id_salt("settings-scroll-advanced")
            .auto_shrink([false, false])
            .max_height(scroll_h)
            .show(ui, |ui| {
                ui.label(egui::RichText::new(self.lang.pick("右键菜单", "Context Menu")).strong());
                if ui
                    .checkbox(
                        &mut self.context_menu_terminal,
                        self.lang.pick("右键菜单显示终端", "Show Terminal in context menu"),
                    )
                    .on_hover_text(self.lang.pick(
                        "在主窗口右键菜单中显示「终端」入口（日志与 MIDI 信号记录）",
                        "Show the Terminal entry in the main window right-click menu (logs and MIDI signal recording)",
                    ))
                    .changed()
                {
                    let on = self.context_menu_terminal;
                    crate::config::update(|c| c.context_menu_terminal = Some(on));
                    crate::log::log(format!("context menu terminal: {on}"));
                }
                #[cfg(feature = "mcp")]
                crate::mcp::settings_section_ui(ui, matches!(self.lang, UiLang::Zh), self.pal.dim);
                ui.label(egui::RichText::new("MIDI").strong());
                if ui
                    .checkbox(
                        &mut self.log_midi_in,
                        self.lang.pick("记录 MIDI IN 日志", "Log MIDI IN"),
                    )
                    .on_hover_text(self.lang.pick(
                        "勾选后 Terminal 显示 MIDI IN 页签并记录输入信号；关闭可节省性能并清空日志",
                        "Shows the Terminal MIDI IN tab and records incoming signals; turn off to save performance and clear the buffer",
                    ))
                    .changed()
                {
                    let on = self.log_midi_in;
                    crate::config::update(|c| c.log_midi_in = Some(on));
                    crate::midi::set_midi_log_enabled(self.log_midi_in, self.log_midi_out);
                    if !on && self.log_tab == LogTab::MidiIn {
                        self.log_tab = LogTab::Output;
                        self.log_selection = None;
                        self.log_selection_range = None;
                    }
                    crate::log::log(format!("MIDI IN log: {on}"));
                }
                if ui
                    .checkbox(
                        &mut self.log_midi_out,
                        self.lang.pick("记录 MIDI OUT 日志", "Log MIDI OUT"),
                    )
                    .on_hover_text(self.lang.pick(
                        "勾选后 Terminal 显示 MIDI OUT 页签并记录输出信号；关闭可节省性能并清空日志",
                        "Shows the Terminal MIDI OUT tab and records outgoing signals; turn off to save performance and clear the buffer",
                    ))
                    .changed()
                {
                    let on = self.log_midi_out;
                    crate::config::update(|c| c.log_midi_out = Some(on));
                    crate::midi::set_midi_log_enabled(self.log_midi_in, self.log_midi_out);
                    if !on && self.log_tab == LogTab::MidiOut {
                        self.log_tab = LogTab::Output;
                        self.log_selection = None;
                        self.log_selection_range = None;
                    }
                    crate::log::log(format!("MIDI OUT log: {on}"));
                }
                ui.add_space(8.0);
            });
    }
}
