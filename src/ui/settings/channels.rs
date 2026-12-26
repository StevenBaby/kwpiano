use super::super::*;

impl kwp {
    pub(super) fn settings_tab_channels(&mut self, ui: &mut egui::Ui, scroll_h: f32) {
        egui::ScrollArea::vertical()
            .id_salt("settings-scroll-channels")
            .auto_shrink([false, false])
            .max_height(scroll_h)
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(self.lang.pick(
                        "电脑键盘通道",
                        "Computer keyboard channels",
                    ))
                    .strong(),
                );
                ui.label(
                    egui::RichText::new(self.lang.pick(
                        "电脑键盘使用两个通道；八度与力度按当前分组分别设置",
                        "The computer keyboard uses two channels; octave and velocity are per keygroup",
                    ))
                    .size(10.0)
                    .color(self.pal.dim),
                );
                ui.add_space(6.0);
                let group = self.kbd.current_group();
                let mut changed = false;
                for ch in 0..crate::keys::CHANNELS {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let row_h = 24.0;
                        ui.add_sized(
                            [90.0, row_h],
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "{} {ch}",
                                    self.lang.pick("通道", "Channel")
                                ))
                                .strong(),
                            ),
                        );
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.add_sized(
                                    [32.0, row_h],
                                    egui::Label::new(
                                        egui::RichText::new(format!(
                                            "{:>3}",
                                            self.kbd.velocity(ch)
                                        ))
                                        .monospace()
                                        .size(10.5)
                                        .color(self.pal.dim),
                                    ),
                                );
                                ui.add_space(4.0);
                                let mut vel = group.velocities[ch];
                                ui.spacing_mut().slider_width = 86.0;
                                let slid = ui
                                    .add_sized(
                                        [86.0, row_h],
                                        egui::Slider::new(&mut vel, 0..=127).show_value(false),
                                    )
                                    .changed();
                                if slid && self.kbd.set_velocity(ch, vel) {
                                    changed = true;
                                }
                                ui.add_space(4.0);
                                ui.label(self.lang.pick("力度", "Velocity"));
                                ui.add_space(8.0);
                                let mut oct = group.octaves[ch];
                                if ui
                                    .add_sized(
                                        [48.0, row_h],
                                        egui::DragValue::new(&mut oct)
                                            .range(
                                                crate::keys::OCTAVE_MIN
                                                    ..=crate::keys::OCTAVE_MAX,
                                            )
                                            .speed(0.1),
                                    )
                                    .changed()
                                    && self.kbd.set_octave(ch, oct)
                                {
                                    changed = true;
                                }
                                ui.add_space(4.0);
                                ui.label(self.lang.pick("八度", "Octave"));
                            },
                        );
                    });
                    if ch + 1 < crate::keys::CHANNELS {
                        ui.separator();
                    }
                }
                if changed {
                    self.save_play_state();
                }
            });
    }
}
