use super::super::*;

impl kwp {
    pub(super) fn save_channel_colors(&self) {
        let entries: Vec<crate::config::ChannelColorEntry> = [-2i8, -1, 0, 1]
            .into_iter()
            .map(|ch| {
                let col = self.channel_color(ch);
                crate::config::ChannelColorEntry {
                    channel: ch,
                    color: Some([col.r(), col.g(), col.b()]),
                }
            })
            .collect();
        crate::config::update(|c| {
            c.channels = Some(entries);
            c.channel_colors = None;
            c.total_chord_color = None;
        });
    }

    pub(super) fn settings_tab_channels(&mut self, ui: &mut egui::Ui, scroll_h: f32) {
        let s = crate::os::ui::dialog_scale(self.ui_scale);
        let dim = self.pal.dim;
        egui::ScrollArea::vertical()
            .id_salt("settings-scroll-channels")
            .auto_shrink([false, false])
            .max_height(scroll_h)
            .show(ui, |ui| {
                ui.label(egui::RichText::new(self.lang.pick("通道", "Channels")).strong());
                ui.add_space(8.0);
                let group = self.kbd.current_group();
                let mut changed = false;
                // One unified row per channel:
                // -2 all channels merged (total chord), -1 MIDI, 0 left, 1 right.
                for slot in 0..4usize {
                    let ch_id = [-2i8, -1, 0, 1][slot];
                    let hand = if ch_id >= 0 {
                        Some(ch_id as usize)
                    } else {
                        None
                    };
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let row_h = 24.0;
                        ui.add_sized(
                            [92.0, row_h],
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "{} {ch_id}",
                                    self.lang.pick("通道", "Channel")
                                ))
                                .strong(),
                            ),
                        );
                        ui.add_space(8.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(34.0, row_h),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                let before = self.channel_colors[slot];
                                let mut col = before;
                                ui.push_id(("channel-colour", slot), |ui| {
                                    ui.color_edit_button_srgba(&mut col);
                                });
                                // Compare the value directly so a picker edit
                                // always applies even if the button response
                                // itself does not flag `changed`.
                                if col != before {
                                    self.channel_colors[slot] = col;
                                    self.save_channel_colors();
                                    crate::log::log(format!(
                                        "channel colour: ch{ch_id} -> #{:02x}{:02x}{:02x}",
                                        col.r(),
                                        col.g(),
                                        col.b()
                                    ));
                                }
                            },
                        );
                        if let Some(h) = hand {
                            ui.add_space(8.0);
                            ui.add_sized(
                                [54.0, row_h],
                                egui::Label::new(self.lang.pick("八度", "Octave")),
                            );
                            ui.add_space(4.0);
                            let mut oct = group.octaves[h];
                            if ui
                                .add_sized(
                                    [48.0, row_h],
                                    egui::DragValue::new(&mut oct)
                                        .range(crate::keys::OCTAVE_MIN..=crate::keys::OCTAVE_MAX),
                                )
                                .changed()
                                && self.kbd.set_octave(h, oct)
                            {
                                changed = true;
                            }
                            ui.add_space(12.0);
                            ui.add_sized(
                                [34.0, row_h],
                                egui::Label::new(self.lang.pick("力度", "Velocity")),
                            );
                            ui.add_space(4.0);
                            const VALUE_W: f32 = 32.0;
                            const GAP: f32 = 4.0;
                            let slider_w = (ui.available_width() - VALUE_W - GAP).max(80.0);
                            ui.spacing_mut().slider_width = slider_w;
                            let mut vel = group.velocities[h];
                            if ui
                                .add_sized(
                                    [slider_w, row_h],
                                    egui::Slider::new(&mut vel, 0..=127).show_value(false),
                                )
                                .changed()
                                && self.kbd.set_velocity(h, vel)
                            {
                                changed = true;
                            }
                            ui.add_space(GAP);
                            ui.add_sized(
                                [VALUE_W, row_h],
                                egui::Label::new(
                                    egui::RichText::new(format!("{:>3}", self.kbd.velocity(h)))
                                        .monospace()
                                        .size(10.5 * s)
                                        .color(dim),
                                ),
                            );
                        }
                    });
                    if slot + 1 < 4 {
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(4.0);
                    }
                }
                if changed {
                    self.save_play_state();
                }
            });
    }
}
