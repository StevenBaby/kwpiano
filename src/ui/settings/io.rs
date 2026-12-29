use super::super::*;

impl kwp {
    pub(super) fn settings_tab_audio(&mut self, ui: &mut egui::Ui, scroll_h: f32) {
        let s = crate::os::ui::dialog_scale(self.ui_scale);
        egui::ScrollArea::vertical()
            .id_salt("settings-scroll-audio")
            .auto_shrink([false, false])
            .max_height(scroll_h)
            .show(ui, |ui| {
                // ---- audio output
                ui.label(
                    egui::RichText::new(self.lang.pick("主音频输出", "Master audio output"))
                        .strong(),
                );
                let cur_api = self.audio.api().unwrap_or("").to_string();
                let cur_is_asio = cur_api == crate::audio::API_ASIO;
                let cur_is_wasapi = matches!(
                    cur_api.as_str(),
                    crate::audio::API_WASAPI | crate::audio::API_WASAPI_EX
                );
                // Host APIs are whatever cpal enumerated on this machine: WASAPI
                // + ASIO (background) on Windows, ALSA on Linux. Never hard-code
                // a Windows-only name — offer what is actually there.
                let host_apis: Vec<String> = {
                    let mut v: Vec<String> = self
                        .audio
                        .hosts
                        .iter()
                        .map(|h| h.api.clone())
                        .filter(|a| *a != crate::audio::API_ASIO)
                        .collect();
                    if self
                        .audio
                        .hosts
                        .iter()
                        .any(|h| h.api == crate::audio::API_ASIO)
                    {
                        v.push(crate::audio::API_ASIO.to_string());
                    }
                    v.dedup();
                    v
                };
                let cur_host = self.audio.api().unwrap_or("").to_string();
                let cur_host_display = if cur_host == crate::audio::API_WASAPI
                    || cur_host == crate::audio::API_WASAPI_EX
                {
                    crate::audio::API_WASAPI.to_string()
                } else {
                    cur_host.clone()
                };
                let mut pick_api: Option<String> = None;
                ui.horizontal(|ui| {
                    form_label(ui, self.lang.pick("输出方式", "Output mode"));
                    egui::ComboBox::from_id_salt("settings-audio-api")
                        .width(ui.available_width())
                        .selected_text(&cur_host_display)
                        .show_ui(ui, |ui| {
                            for api in &host_apis {
                                if ui.selectable_label(*api == cur_host_display, api).clicked() {
                                    pick_api = Some(api.clone());
                                }
                            }
                        });
                });
                if let Some(api) = pick_api {
                    if api == crate::audio::API_WASAPI {
                        self.audio.switch_wasapi(self.wasapi_exclusive, self.preset);
                        self.save_audio_choice();
                    } else if api == crate::audio::API_ASIO {
                        self.audio.switch_asio(self.preset);
                        self.save_audio_choice();
                    } else if self.audio.hosts.iter().any(|h| h.api == api) {
                        self.audio.switch_host(&api, self.preset);
                        self.save_audio_choice();
                    }
                }
                if cur_is_wasapi {
                    let mut pick_mode: Option<bool> = None;
                    ui.horizontal(|ui| {
                        form_label(ui, self.lang.pick("WASAPI 模式", "WASAPI mode"));
                        egui::ComboBox::from_id_salt("settings-wasapi-mode")
                            .width(ui.available_width())
                            .selected_text(if self.wasapi_exclusive {
                                self.lang.pick("独占", "Exclusive")
                            } else {
                                self.lang.pick("系统共享", "Shared")
                            })
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(
                                        !self.wasapi_exclusive,
                                        self.lang.pick("系统共享", "Shared"),
                                    )
                                    .clicked()
                                {
                                    pick_mode = Some(false);
                                }
                                if ui
                                    .selectable_label(
                                        self.wasapi_exclusive,
                                        self.lang.pick("独占", "Exclusive"),
                                    )
                                    .clicked()
                                {
                                    pick_mode = Some(true);
                                }
                            });
                    });
                    if let Some(ex) = pick_mode {
                        if ex != self.wasapi_exclusive {
                            self.wasapi_exclusive = ex;
                            self.audio.switch_wasapi(ex, self.preset);
                            self.save_audio_choice();
                        }
                    }
                }
                let dev_text = self
                    .audio
                    .device()
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| self.lang.pick("无可用设备", "No devices").to_string());
                let mut pick_dev: Option<usize> = None;
                ui.horizontal(|ui| {
                    form_label(ui, self.lang.pick("输出设备", "Output device"));
                    egui::ComboBox::from_id_salt("settings-audio-dev")
                        .width(ui.available_width())
                        .selected_text(dev_text)
                        .show_ui(ui, |ui| {
                            if let Some(h) = self.audio.hosts.get(self.audio.host_idx) {
                                for (i, d) in h.devices.iter().enumerate() {
                                    if ui
                                        .selectable_label(i == self.audio.dev_idx, &d.name)
                                        .clicked()
                                    {
                                        pick_dev = Some(i);
                                    }
                                }
                            }
                        });
                });
                if let Some(i) = pick_dev {
                    self.audio.switch_device(i, self.preset);
                    self.save_audio_choice();
                }
                if cur_is_asio {
                    let mut open_panel = false;
                    ui.horizontal(|ui| {
                        form_label(ui, self.lang.pick("驱动设置", "Driver panel"));
                        let w = ui.available_width();
                        let btn =
                            egui::Button::new("ASIO Configuration").min_size(egui::vec2(w, 24.0));
                        if ui.add_enabled(self.audio.running, btn).clicked() {
                            open_panel = true;
                        }
                    });
                    if open_panel {
                        if self.audio.open_asio_control_panel() {
                            crate::log::log("opening ASIO control panel");
                        } else {
                            crate::log::log(
                                "ASIO control panel unavailable (ASIO output is not running)",
                            );
                        }
                    }
                }
                if self.audio.running {
                    let frames = self.audio.buffer_frames;
                    let sr = self.audio.sample_rate.max(1);
                    let ms = frames as f32 / sr as f32 * 1000.0;
                    ui.label(
                        egui::RichText::new(match self.lang {
                            UiLang::Zh => format!(
                                "{} Hz · {} 声道 · 缓冲 {} 帧（{:.1} ms）",
                                self.audio.sample_rate, self.audio.channels, frames, ms
                            ),
                            UiLang::En => format!(
                                "{} Hz · {} ch · buffer {} frames ({:.1} ms)",
                                self.audio.sample_rate, self.audio.channels, frames, ms
                            ),
                        })
                        .size(10.5 * s)
                        .color(self.pal.dim),
                    );
                } else if !self.audio.error_text.is_empty() {
                    ui.label(
                        egui::RichText::new(match self.lang {
                            UiLang::Zh => format!("输出失败：{}", self.audio.error_text),
                            UiLang::En => format!("Output failed: {}", self.audio.error_text),
                        })
                        .size(10.5 * s)
                        .color(self.pal.red),
                    );
                }
                ui.add_space(8.0);
            });
    }

    pub(super) fn settings_tab_midi(&mut self, ui: &mut egui::Ui, scroll_h: f32) {
        let s = crate::os::ui::dialog_scale(self.ui_scale);
        egui::ScrollArea::vertical()
            .id_salt("settings-scroll-midi")
            .auto_shrink([false, false])
            .max_height(scroll_h)
            .show(ui, |ui| {
                // ---- MIDI input
                ui.label(egui::RichText::new(self.lang.pick("MIDI 输入", "MIDI input")).strong());
                let cur = if self.midi.input_disabled {
                    "None".to_string()
                } else {
                    self.midi
                        .connected_name()
                        .map(str::to_string)
                        .unwrap_or_else(|| self.lang.pick("未连接", "Not connected").to_string())
                };
                let mut pick_port: Option<usize> = None;
                let mut pick_input_none = false;
                egui::ComboBox::from_id_salt("settings-midi")
                    .width(ui.available_width())
                    .selected_text(cur)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(self.midi.input_disabled, "None")
                            .clicked()
                        {
                            pick_input_none = true;
                        }
                        for (i, p) in self.midi.ports.iter().enumerate() {
                            let sel = !self.midi.input_disabled && self.midi.connected == Some(i);
                            if ui.selectable_label(sel, &p.name).clicked() {
                                pick_port = Some(i);
                            }
                        }
                    });
                if pick_input_none {
                    self.midi.select_none();
                } else if let Some(i) = pick_port {
                    self.midi.select(i);
                }
                ui.horizontal(|ui| {
                    form_label(ui, self.lang.pick("输入通道", "Input channel"));
                    let mut pick_ch = self.midi_in_channel;
                    let label = if pick_ch == 0 {
                        self.lang.pick("全部", "All").to_string()
                    } else {
                        format!("{pick_ch}")
                    };
                    egui::ComboBox::from_id_salt("settings-midi-in-channel")
                        .width(ui.available_width())
                        .selected_text(label)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut pick_ch, 0, self.lang.pick("全部", "All"));
                            for ch in 1..=16u8 {
                                ui.selectable_value(&mut pick_ch, ch, format!("{ch}"));
                            }
                        });
                    if pick_ch != self.midi_in_channel {
                        self.midi_in_channel = pick_ch;
                        crate::midi::set_midi_input_channel(pick_ch);
                        crate::config::update(|c| {
                            c.midi_input_channel = if pick_ch == 0 { None } else { Some(pick_ch) };
                        });
                        crate::log::log(format!(
                            "MIDI input channel filter: {}",
                            if pick_ch == 0 {
                                "All".to_string()
                            } else {
                                pick_ch.to_string()
                            }
                        ));
                    }
                });

                ui.add_space(10.0);

                // ---- MIDI output
                ui.label(egui::RichText::new(self.lang.pick("MIDI 输出", "MIDI output")).strong());
                let out_status = self.midi.out.status();
                let out_wanted = self.midi.out.wanted();
                let out_cur = out_wanted.clone().unwrap_or_else(|| "None".to_string());
                let mut pick_out: Option<usize> = None;
                let mut pick_out_none = false;
                egui::ComboBox::from_id_salt("settings-midi-output")
                    .width(ui.available_width())
                    .selected_text(out_cur)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(out_wanted.is_none(), "None").clicked() {
                            pick_out_none = true;
                        }
                        for (i, p) in self.midi.output_ports.iter().enumerate() {
                            let sel = out_wanted.as_deref() == Some(p.name.as_str());
                            if ui.selectable_label(sel, &p.name).clicked() {
                                pick_out = Some(i);
                            }
                        }
                    });
                if pick_out_none {
                    self.midi.select_output_none();
                } else if let Some(i) = pick_out {
                    self.midi.select_output(i);
                }
                ui.horizontal(|ui| {
                    form_label(ui, self.lang.pick("输出通道", "Output channel"));
                    let wire = self.midi_out_channel.min(15);
                    let mut pick_ch = wire;
                    egui::ComboBox::from_id_salt("settings-midi-out-channel")
                        .width(ui.available_width())
                        .selected_text(format!("{}", wire + 1))
                        .show_ui(ui, |ui| {
                            for ch in 0..16u8 {
                                ui.selectable_value(&mut pick_ch, ch, format!("{}", ch + 1));
                            }
                        });
                    if pick_ch != wire {
                        self.midi_out_channel = pick_ch;
                        crate::midi::set_midi_output_channel(pick_ch);
                        crate::config::update(|c| c.midi_output_channel = Some(pick_ch));
                        crate::log::log(format!("MIDI output channel: {}", pick_ch + 1));
                    }
                });
                if let Some(err) = out_status.error {
                    ui.label(
                        egui::RichText::new(match self.lang {
                            UiLang::Zh => format!("MIDI 输出连接失败：{err}"),
                            UiLang::En => format!("MIDI output failed: {err}"),
                        })
                        .size(10.5 * s)
                        .color(self.pal.red),
                    );
                }

                ui.add_space(8.0);

                if ui
                    .button(self.lang.pick("重新扫描 MIDI 设备", "Rescan MIDI devices"))
                    .clicked()
                {
                    self.midi.refresh();
                }
                ui.add_space(8.0);
            });
    }
}
