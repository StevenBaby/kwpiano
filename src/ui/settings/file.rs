use super::super::*;

impl kwp {
    pub(super) fn settings_tab_file(&mut self, ui: &mut egui::Ui, scroll_h: f32) {
        let s = crate::os::ui::dialog_scale(self.ui_scale);
        let dim = self.pal.dim;
        egui::ScrollArea::vertical()
            .id_salt("settings-scroll-file")
            .auto_shrink([false, false])
            .max_height(scroll_h)
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(self.lang.pick("文件打开", "File opening")).strong(),
                );
                ui.add_space(4.0);
                if ui
                    .checkbox(
                        &mut self.auto_play_on_open,
                        self.lang
                            .pick("打开文件后自动播放", "Auto-play after opening a file"),
                    )
                    .on_hover_text(self.lang.pick(
                        "开启：打开 .fpm / MIDI 文件后立即播放；关闭：只载入文件并停在开头，按播放键再开始",
                        "On: open a .fpm / MIDI file and start playing; Off: load the file paused at the start until Play is pressed",
                    ))
                    .changed()
                {
                    let on = self.auto_play_on_open;
                    crate::config::update(|c| c.auto_play_on_open = Some(on));
                    crate::log::log(format!("file settings: auto-play on open {on}"));
                }
                ui.add_space(8.0);

                ui.label(
                    egui::RichText::new(self.lang.pick("工具栏按钮", "Toolbar buttons"))
                        .strong(),
                );
                ui.add_space(4.0);
                if ui
                    .checkbox(
                        &mut self.show_save_button,
                        self.lang.pick("显示保存按钮", "Show Save button"),
                    )
                    .on_hover_text(self.lang.pick(
                        "在工具栏显示保存按钮，用于将 FPM 文件信息写回当前 .fpm 文件",
                        "Show the Save button in the toolbar to write FPM metadata back to the current .fpm file",
                    ))
                    .changed()
                {
                    let on = self.show_save_button;
                    crate::config::update(|c| c.show_save_button = Some(on));
                    crate::log::log(format!("file settings: show save button {on}"));
                }
                if ui
                    .checkbox(
                        &mut self.show_save_as_button,
                        self.lang.pick("显示另存为按钮", "Show Save As button"),
                    )
                    .on_hover_text(self.lang.pick(
                        "在工具栏显示另存为按钮，用于将当前 .fpm 另存为新文件",
                        "Show the Save As button in the toolbar to save the current .fpm as a new file",
                    ))
                    .changed()
                {
                    let on = self.show_save_as_button;
                    crate::config::update(|c| c.show_save_as_button = Some(on));
                    crate::log::log(format!("file settings: show save as button {on}"));
                }
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(self.lang.pick(
                        "两个按钮默认隐藏；隐藏时仍可通过右键菜单「文件」中的保存 / 另存为，或双击进度条上方的 FPM 信息编辑后保存。",
                        "Both buttons are hidden by default; when hidden, use Save / Save As in the right-click File menu, or double-click the FPM info above the progress bar to edit and save.",
                    ))
                    .size(10.5 * s)
                    .color(dim),
                );
            });
    }
}
