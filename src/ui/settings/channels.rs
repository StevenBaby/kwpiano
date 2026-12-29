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
        let s = self.dialog_scale();
        let dim = self.pal.dim;
        egui::ScrollArea::vertical()
            .id_salt("settings-scroll-channels")
            .auto_shrink([false, false])
            .max_height(scroll_h)
            .show(ui, |ui| {
                ui.label(egui::RichText::new(self.lang.pick("通道", "Channels")).strong());
                ui.add_space(8.0 * s);
                let group = self.kbd.current_group();
                let mut changed = false;
                let row_h = 24.0 * s;
                let ch_w = 108.0 * s;
                let swatch_w = 32.0 * s;
                let oct_label_w = 50.0 * s;
                let oct_box_w = 56.0 * s;
                let vel_label_w = 46.0 * s;
                let value_w = 34.0 * s;
                let gap = 8.0 * s;
                let gap_small = 4.0 * s;
                // One unified row per channel:
                // -2 all channels merged (total chord), -1 MIDI, 0 left, 1 right.
                // All columns use fixed widths scaled with the dialog scale so
                // the hand rows line up vertically and the octave value box keeps
                // its shape.
                for slot in 0..4usize {
                    let ch_id = [-2i8, -1, 0, 1][slot];
                    let hand = if ch_id >= 0 {
                        Some(ch_id as usize)
                    } else {
                        None
                    };
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        channel_text_cell(
                            ui,
                            ch_w,
                            row_h,
                            egui::RichText::new(format!(
                                "{} {ch_id}",
                                self.lang.pick("通道", "Channel")
                            ))
                            .strong(),
                        );
                        ui.add_space(gap);
                        ui.allocate_ui_with_layout(
                            Vec2::new(swatch_w, row_h),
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
                            ui.add_space(gap);
                            channel_text_cell(
                                ui,
                                oct_label_w,
                                row_h,
                                self.lang.pick("八度", "Octave"),
                            );
                            ui.add_space(gap_small);
                            let mut oct = group.octaves[h];
                            if octave_drag_cell(ui, oct_box_w, row_h, &mut oct).changed()
                                && self.kbd.set_octave(h, oct)
                            {
                                changed = true;
                            }
                            ui.add_space(gap);
                            channel_text_cell(
                                ui,
                                vel_label_w,
                                row_h,
                                self.lang.pick("力度", "Velocity"),
                            );
                            ui.add_space(gap_small);
                            let slider_w =
                                (ui.available_width() - value_w - gap_small).max(60.0 * s);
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
                            ui.add_space(gap_small);
                            channel_value_cell(
                                ui,
                                value_w,
                                row_h,
                                egui::RichText::new(format!("{:>3}", self.kbd.velocity(h)))
                                    .monospace()
                                    .size(11.0 * s)
                                    .color(dim),
                            );
                        }
                    });
                    if slot + 1 < 4 {
                        ui.add_space(4.0 * s);
                        ui.separator();
                        ui.add_space(4.0 * s);
                    }
                }
                if changed {
                    self.save_play_state();
                }
            });
    }
}

fn channel_text_cell(ui: &mut egui::Ui, w: f32, h: f32, text: impl Into<egui::WidgetText>) {
    ui.allocate_ui_with_layout(
        Vec2::new(w, h),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.add(egui::Label::new(text));
        },
    );
}

fn channel_value_cell(ui: &mut egui::Ui, w: f32, h: f32, text: impl Into<egui::WidgetText>) {
    ui.allocate_ui_with_layout(
        Vec2::new(w, h),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.add(egui::Label::new(text));
        },
    );
}

fn octave_drag_cell(ui: &mut egui::Ui, w: f32, h: f32, oct: &mut i32) -> egui::Response {
    ui.allocate_ui_with_layout(
        Vec2::new(w, h),
        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
        |ui| {
            ui.spacing_mut().button_padding = egui::vec2(2.0, 0.0);
            ui.add(
                egui::DragValue::new(oct)
                    .range(crate::keys::OCTAVE_MIN..=crate::keys::OCTAVE_MAX)
                    .speed(1.0)
                    .min_size(egui::vec2((w - 2.0).max(24.0), (h - 4.0).max(14.0))),
            )
        },
    )
    .inner
}
