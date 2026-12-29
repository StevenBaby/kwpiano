use super::super::*;

impl kwp {
    pub(super) fn settings_tab_about(&mut self, ui: &mut egui::Ui, scroll_h: f32) {
        let s = self.dialog_scale();
        egui::ScrollArea::vertical()
            .id_salt("settings-scroll-about")
            .auto_shrink([false, false])
            .max_height(scroll_h)
            .show(ui, |ui| {
                let pal = self.pal;
                let lang = self.lang;
                let full_version = crate::window_title();
                let version = full_version
                    .strip_prefix("kwpiano ")
                    .unwrap_or(&full_version);
                let repo = "github.com/StevenBaby/kwpiano";
                let repo_url = "https://github.com/StevenBaby/kwpiano";

                // App icon (loaded lazily once, reused while the app runs).
                let tex_id = if let Some(t) = &self.about_icon {
                    t.id()
                } else {
                    let icon = app_icon();
                    let img = egui::ColorImage::from_rgba_unmultiplied(
                        [icon.width as usize, icon.height as usize],
                        &icon.rgba,
                    );
                    let handle = ui.ctx().load_texture(
                        "kwpiano-about-icon",
                        img,
                        egui::TextureOptions::LINEAR,
                    );
                    let id = handle.id();
                    self.about_icon = Some(handle);
                    id
                };

                ui.vertical_centered(|ui| {
                    ui.add_space(2.0 * s);
                    ui.add(egui::Image::new(egui::load::SizedTexture::new(
                        tex_id,
                        egui::vec2(84.0 * s, 84.0 * s),
                    )));
                    ui.add_space(4.0 * s);
                    ui.label(
                        egui::RichText::new("kwpiano")
                            .size(24.0 * s)
                            .strong()
                            .color(pal.accent),
                    );
                    ui.label(
                        egui::RichText::new(format!("{version} · MIDI Piano"))
                            .size(11.0 * s)
                            .color(pal.dim),
                    );
                    ui.add_space(6.0 * s);
                    ui.label(
                        egui::RichText::new(lang.pick(
                            "用 Rust + egui/glow + cpal + midir 编写的 MIDI 钢琴",
                            "MIDI piano built with Rust + egui/glow + cpal + midir",
                        ))
                        .size(11.0 * s),
                    );
                });

                ui.add_space(10.0 * s);
                ui.separator();
                ui.add_space(8.0 * s);

                let dashes = |ui: &mut egui::Ui, key: &str, value: &str| {
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [92.0 * s, 18.0 * s],
                            egui::Label::new(
                                egui::RichText::new(key).size(11.0 * s).color(pal.dim),
                            ),
                        );
                        ui.add(
                            egui::Label::new(egui::RichText::new(value).size(11.0 * s)).wrap(),
                        );
                    });
                    ui.add_space(3.0 * s);
                };

                dashes(ui, lang.pick("版本", "Version"), &full_version);
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [92.0 * s, 18.0 * s],
                        egui::Label::new(
                            egui::RichText::new(lang.pick("项目地址", "Repository"))
                                .size(11.0 * s)
                                .color(pal.dim),
                        ),
                    );
                    ui.hyperlink_to(
                        egui::RichText::new(repo).size(11.0 * s),
                        repo_url,
                    );
                });
                ui.add_space(3.0 * s);
                let ui_stack = format!(
                    "Rust · egui / eframe · glow (OpenGL) / wgpu ({})",
                    crate::os::wgpu::wgpu_backend_name()
                );
                dashes(ui, lang.pick("界面", "UI"), &ui_stack);
                dashes(ui, lang.pick("音频", "Audio"), crate::os::about::audio_stack());
                dashes(ui, "MIDI", crate::os::about::midi_stack());
                dashes(
                    ui,
                    lang.pick("音色", "Sound"),
                    if crate::os::about::has_gs_wavetable() {
                        lang.pick(
                            "11 种内置物理建模音色 · Microsoft GS Wavetable Synth · VST 乐器",
                            "11 built-in physical-modeling presets · Microsoft GS Wavetable Synth · VST instruments",
                        )
                    } else {
                        lang.pick(
                            "11 种内置物理建模音色 · VST 乐器",
                            "11 built-in physical-modeling presets · VST instruments",
                        )
                    },
                );
                dashes(
                    ui,
                    lang.pick("插件", "Plugins"),
                    "VST3 · VST2 64-bit · VST2 32-bit bridge",
                );

                ui.add_space(8.0 * s);
                ui.separator();
                ui.add_space(10.0 * s);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(lang.pick(
                            "感谢使用 kwpiano",
                            "Thanks for using kwpiano",
                        ))
                        .size(11.0 * s)
                        .color(pal.dim),
                    );
                });
            });
    }
}
