mod about;
mod advanced;
mod channels;
mod engine;
mod file;
mod interface;
mod io;
#[cfg(feature = "mcp")]
mod keyboard_mcp;
mod mcp;
#[cfg(feature = "mcp")]
mod runtime_mcp;
mod sound;

use super::*;
pub(crate) use interface::{gpu_adapters, gpu_probe_active};
#[cfg(feature = "mcp")]
pub(crate) use keyboard_mcp::keyboard_snapshot;
#[cfg(feature = "mcp")]
pub(crate) use runtime_mcp::runtime_snapshot;

const SETTINGS_W: f32 = 540.0;
const SETTINGS_H: f32 = 620.0;

impl kwp {
    /// Open Settings, or bring the existing Settings window to the front.
    pub(super) fn open_settings_window(&mut self, ctx: &egui::Context) {
        if self.show_settings {
            raise_existing_window(
                &mut self.show_settings,
                &mut self.reopen_window,
                ctx,
                "kwpiano-settings",
                "settings",
            );
        } else {
            self.show_settings = true;
            self.center_settings = true;
        }
    }

    /// Functional settings in their own OS window (right-click → Settings, or Ctrl+,).
    pub(super) fn settings_window(&mut self, ctx: &egui::Context) {
        // Settings in its own OS window (right-click → 功能设置, or Ctrl+,).
        if self.show_settings {
            // The settings window scales with the main UI (`s`), like the
            // panels: its sizes and fonts are written for s = 1.
            let s = crate::os::ui::dialog_scale(self.ui_scale);
            let set_w = SETTINGS_W * s;
            let set_h = SETTINGS_H * s;
            let viewport_id = egui::ViewportId::from_hash_of("kwpiano-settings");
            let mut builder = egui::ViewportBuilder::default()
                .with_title(self.lang.pick("功能设置", "Settings"))
                .with_icon(app_icon())
                .with_transparent(false)
                .with_inner_size([set_w, set_h])
                .with_min_inner_size([470.0 * s, 420.0 * s]);
            if self.center_settings {
                self.center_settings = false;
                if let Some(pos) = centered_viewport_pos(&ctx, set_w, set_h) {
                    builder = builder.with_position(pos);
                }
            }
            ctx.show_viewport_deferred(viewport_id, builder, |ui, _class| {
                crate::ui::app_ptr::with_app(|app| app.settings_window_ui(ui));
            });
        }
    }

    /// Body of the Settings window (a deferred viewport: it repaints on its own,
    /// so it keeps working even when the main window is covered/hidden).
    fn settings_window_ui(&mut self, ui: &mut egui::Ui) {
        crate::probe::window_tick("settings");
        let s = crate::os::ui::dialog_scale(self.ui_scale);
        let mut close_requested = false;
        {
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                close_requested = true;
            }
            if ui
                .ctx()
                .input(|i| i.key_pressed(egui::Key::Comma) && i.modifiers.ctrl)
            {
                close_requested = true;
            }
            let bg = self.pal.bg;
            // Paint the whole viewport background explicitly before the panel
            // so no stale/torn region can show through between frames.
            let screen = ui.max_rect();
            ui.painter()
                .rect_filled(screen, egui::CornerRadius::ZERO, bg);
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::NONE
                        .fill(bg)
                        .inner_margin(egui::Margin::same((14.0 * s).round() as i8)),
                )
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0 * s;
                        let tab_font = egui::FontId::proportional(12.0 * s);
                        for (tab, zh, en) in [
                            (SettingsTab::Interface, "界面", "Interface"),
                            (SettingsTab::Audio, "音频", "Audio"),
                            (SettingsTab::Midi, "MIDI", "MIDI"),
                            (SettingsTab::Sound, "声音", "Sound"),
                            (SettingsTab::Engine, "引擎", "Engine"),
                            (SettingsTab::File, "文件", "File"),
                            (SettingsTab::Channels, "通道", "Channels"),
                            (SettingsTab::Advanced, "高级", "Advanced"),
                            (SettingsTab::About, "关于", "About"),
                        ] {
                            let active = self.settings_tab == tab;
                            let text = self.lang.pick(zh, en);
                            let galley = ui.painter().layout_no_wrap(
                                text.to_string(),
                                tab_font.clone(),
                                Color32::PLACEHOLDER,
                            );
                            let w = galley.size().x + 10.0 * s;
                            let (_, rect) = ui.allocate_space(egui::vec2(w, 26.0 * s));
                            let tab_id = ui.make_persistent_id(("settings-tab", tab as u8));
                            let resp = ui
                                .interact(rect, tab_id, Sense::click())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            let color = if active {
                                self.pal.accent
                            } else if resp.hovered() {
                                self.pal.text
                            } else {
                                self.pal.dim
                            };
                            let pt = ui.painter_at(rect);
                            let pos = egui::pos2(
                                rect.center().x - galley.size().x * 0.5,
                                rect.center().y - galley.size().y * 0.5 - 1.0 * s,
                            );
                            pt.galley(pos, galley, color);
                            if active {
                                let line = egui::Rect::from_min_size(
                                    egui::pos2(rect.left() + 5.0 * s, rect.bottom() - 3.0 * s),
                                    egui::vec2(rect.width() - 10.0 * s, 2.0 * s),
                                );
                                pt.rect_filled(line, cr(1.0 * s), self.pal.accent);
                            }
                            if resp.clicked() && !active {
                                self.settings_tab = tab;
                            }
                        }
                    });
                    ui.add_space(2.0);
                    ui.separator();
                    ui.add_space(8.0);
                    let scroll_h = (ui.available_height() - 2.0).max(80.0);
                    match self.settings_tab {
                        SettingsTab::Audio => self.settings_tab_audio(ui, scroll_h),
                        SettingsTab::Midi => self.settings_tab_midi(ui, scroll_h),
                        SettingsTab::Sound => self.settings_tab_sound(ui, scroll_h),
                        SettingsTab::Engine => self.settings_tab_engine(ui, scroll_h),
                        SettingsTab::File => self.settings_tab_file(ui, scroll_h),
                        SettingsTab::Channels => self.settings_tab_channels(ui, scroll_h),
                        SettingsTab::Interface => self.settings_tab_interface(ui, scroll_h),
                        SettingsTab::Advanced => self.settings_tab_advanced(ui, scroll_h),
                        SettingsTab::About => self.settings_tab_about(ui, scroll_h),
                    }
                });
        }
        if close_requested {
            self.show_settings = false;
        }
        // Keep a low-rate heartbeat: on Wayland a resized (maximized) child
        // window gets no frame callback, so nothing asks it to repaint and it
        // stays black until some other event arrives. 4 Hz is cheap.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
    }
}
