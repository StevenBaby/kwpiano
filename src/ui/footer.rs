use super::*;

impl kwp {
    /// Status bar inside the computer-keyboard card: `唱名法 = 固定调唱名法 ▾ ·
    /// Key = C ▾ · Velocity = L / R ▾ · Octave = L / R ▾ · Sustain = Off`.
    /// Clicking 唱名法 picks 固定调唱名法 / 首调唱名法; Key opens the 12-key
    /// dropdown; Velocity opens sliders for both hands; Octave opens −/+ steppers;
    /// Sustain toggles a latched pedal that stays down until clicked again.
    pub(super) fn paint_footer(&mut self, ui: &mut egui::Ui, s: f32, rect: Rect) {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Act {
            Menu(FooterMenu),
            Sustain,
            None,
        }
        struct Seg {
            id: &'static str,
            act: Act,
            text: String,
        }
        let font = FontId::monospace((10.5 * s).max(9.0));
        let color = self.pal.dim;
        let sep = "    ·    ";
        let latched = self.kbd.sustain_latched();
        // While a `.fpm` plays, mirror its setting-group keys/velocity/octave
        // in the footer instead of the live computer-keyboard state.
        let song_cfg = crate::song::display_config();
        let eff_key = song_cfg
            .map(|c| c.key_sig as i32)
            .unwrap_or_else(|| self.kbd.key_sig());
        let eff_vel = song_cfg
            .map(|c| [c.velocity[0] as i32, c.velocity[1] as i32])
            .unwrap_or([self.kbd.velocity(0), self.kbd.velocity(1)]);
        let eff_oct = song_cfg
            .map(|c| [c.octave[0] as i32, c.octave[1] as i32])
            .unwrap_or([self.kbd.octave(0), self.kbd.octave(1)]);
        let (eff_group, eff_groups) = song_cfg
            .map(|c| (c.group_index as usize + 1, (c.group_count as usize).max(1)))
            .unwrap_or((self.kbd.group() + 1, self.kbd.group_count()));
        // Flash the Sustain button briefly when a piano/MIDI sustain-off was
        // attempted while the master latch is on (sustain is locked).
        if !latched {
            self.sustain_flash_until = None;
        }
        let now = Instant::now();
        if self.sustain_flash_until.is_some_and(|t| now >= t) {
            self.sustain_flash_until = None;
        }
        let seq = self.shared.sustain_off_seq();
        if seq != self.sustain_off_seq_seen {
            self.sustain_off_seq_seen = seq;
            if latched && self.sustain_blink {
                self.sustain_flash_until = Some(now + Duration::from_millis(500));
            }
        }
        let flash_remaining = self
            .sustain_flash_until
            .map(|t| t.saturating_duration_since(now))
            .unwrap_or_default();
        let flashing = self.sustain_blink && latched && !flash_remaining.is_zero();
        let hand_ch = self.kbd.hand_channels();
        let segs = [
            Seg {
                id: "footer-notation-hit",
                act: Act::Menu(FooterMenu::LabelStyle),
                text: format!(
                    "{} = {} ▾",
                    self.lang.pick("音符", "Notes"),
                    self.label_style.footer_label(self.lang)
                ),
            },
            Seg {
                id: "",
                act: Act::None,
                text: sep.to_string(),
            },
            Seg {
                id: "footer-key-hit",
                act: Act::Menu(FooterMenu::Key),
                // Two-char fits ("Db", "F#") reserved so single-letter keys
                // ("C".."B") keep the same width and the arrow never moves.
                text: format!(
                    "{} = {:<2} ▾",
                    self.lang.pick("曲调", "Key"),
                    key_name(eff_key)
                ),
            },
            Seg {
                id: "",
                act: Act::None,
                text: sep.to_string(),
            },
            Seg {
                id: "footer-vel-hit",
                act: Act::Menu(FooterMenu::Velocity),
                text: format!(
                    "{}: {:>3} / {:>3} ▾",
                    self.lang.pick("力度", "Velocity"),
                    eff_vel[0],
                    eff_vel[1]
                ),
            },
            Seg {
                id: "",
                act: Act::None,
                text: sep.to_string(),
            },
            Seg {
                id: "footer-oct-hit",
                act: Act::Menu(FooterMenu::Octave),
                text: format!(
                    "{}: {:+} / {:+} ▾",
                    self.lang.pick("八度", "Octave"),
                    eff_oct[0],
                    eff_oct[1]
                ),
            },
            Seg {
                id: "",
                act: Act::None,
                text: sep.to_string(),
            },
            Seg {
                id: "footer-group-hit",
                act: Act::Menu(FooterMenu::Group),
                text: format!(
                    "{}: {}/{}",
                    self.lang.pick("分组", "Group"),
                    eff_group,
                    eff_groups
                ),
            },
            Seg {
                id: "",
                act: Act::None,
                text: sep.to_string(),
            },
            Seg {
                id: "footer-channel-hit",
                act: Act::Menu(FooterMenu::Channel),
                text: format!(
                    "{}: {} / {} ▾",
                    self.lang.pick("通道", "Channel"),
                    hand_ch[0],
                    hand_ch[1]
                ),
            },
            Seg {
                id: "",
                act: Act::None,
                text: sep.to_string(),
            },
            Seg {
                id: "footer-sustain-hit",
                act: Act::Sustain,
                text: self.lang.pick("延音", "Sustain").to_string(),
            },
        ];
        let galleys: Vec<_> = segs
            .iter()
            .map(|sg| {
                let clickable = !matches!(sg.act, Act::None);
                ui.painter().layout_no_wrap(
                    sg.text.clone(),
                    font.clone(),
                    if clickable {
                        Color32::PLACEHOLDER
                    } else {
                        color
                    },
                )
            })
            .collect();
        let total_w: f32 = galleys.iter().map(|g| g.size().x).sum();
        let line_h = galleys[0].size().y;
        let mut x = rect.center().x - total_w * 0.5;
        let top = rect.center().y - line_h * 0.5;
        let painter = ui.painter_at(rect);
        let mut anchor_rects: [Option<Rect>; 6] = [None; 6];
        let mut menu_resps: [Option<egui::Response>; 6] = std::array::from_fn(|_| None);
        let mut clicked_any = false;
        for (sg, g) in segs.iter().zip(galleys.iter()) {
            let seg_rect = Rect::from_min_size(Pos2::new(x, top), g.size());
            match sg.act {
                Act::None => painter.galley(seg_rect.left_top(), g.clone(), color),
                Act::Menu(menu) => {
                    // Anchor for the native dropdown popup: start right after
                    // the "=" so the menu drops down aligned with the value.
                    let prefix = match menu {
                        FooterMenu::LabelStyle => Some(self.lang.pick("音符 = ", "Notes = ")),
                        FooterMenu::Key => Some(self.lang.pick("曲调 = ", "Key = ")),
                        FooterMenu::Group => Some(self.lang.pick("分组: ", "Group: ")),
                        FooterMenu::Channel => Some(self.lang.pick("通道: ", "Channel: ")),
                        _ => None,
                    };
                    let value_x = match prefix {
                        Some(pfx) => {
                            x + ui
                                .painter()
                                .layout_no_wrap(pfx.to_string(), font.clone(), color)
                                .size()
                                .x
                        }
                        None => seg_rect.left(),
                    };
                    let anchor_rect =
                        Rect::from_min_max(Pos2::new(value_x, seg_rect.top()), seg_rect.max);
                    let anchor_resp = ui.interact(
                        anchor_rect,
                        ui.scope_id().with((sg.id, "anchor")),
                        Sense::hover(),
                    );
                    let hit = seg_rect.expand2(Vec2::new(5.0 * s, 3.0 * s));
                    let resp = ui.interact(hit, ui.scope_id().with(sg.id), Sense::click());
                    let active = self.footer_menu == Some(menu);
                    let hot = resp.hovered() || active;
                    if hot {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let col = if hot { self.pal.accent } else { color };
                    painter.galley(seg_rect.left_top(), g.clone(), col);
                    if resp.clicked() {
                        clicked_any = true;
                        self.footer_menu = if active { None } else { Some(menu) };
                    }
                    let slot = match menu {
                        FooterMenu::LabelStyle => 0,
                        FooterMenu::Key => 1,
                        FooterMenu::Velocity => 2,
                        FooterMenu::Octave => 3,
                        FooterMenu::Group => 4,
                        FooterMenu::Channel => 5,
                    };
                    anchor_rects[slot] = Some(seg_rect);
                    menu_resps[slot] = Some(anchor_resp);
                }
                Act::Sustain => {
                    let hit = seg_rect.expand2(Vec2::new(5.0 * s, 3.0 * s));
                    let resp = ui.interact(hit, ui.scope_id().with(sg.id), Sense::click());
                    let hot = resp.hovered();
                    if hot {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    // Colour marks the state: accent = latched on, dim = off.
                    // When locked, a blocked piano sustain-off briefly flashes
                    // the button bright accent / high contrast.
                    let mut col = if latched {
                        self.pal.accent
                    } else if hot {
                        mix_color(color, self.pal.accent, 0.35)
                    } else {
                        color
                    };
                    if flashing {
                        // Exactly two short flashes within 500 ms.
                        let elapsed = (0.5 - flash_remaining.as_secs_f32()).max(0.0);
                        let phase = ((elapsed / 0.125) as i32) % 2 == 0;
                        let pill = seg_rect.expand2(Vec2::new(6.0 * s, 2.0 * s));
                        if phase {
                            painter.rect_filled(pill, cr(4.0 * s), rgba(self.pal.accent, 220));
                            col = Color32::WHITE;
                        } else {
                            painter.rect_filled(pill, cr(4.0 * s), rgba(self.pal.accent, 40));
                            col = self.pal.accent;
                        }
                        ui.ctx().request_repaint_after(Duration::from_millis(16));
                    }
                    painter.galley(seg_rect.left_top(), g.clone(), col);
                    if resp.clicked() {
                        clicked_any = true;
                        let on = !latched;
                        self.kbd.set_sustain_latch(on);
                        self.shared.set_sustain_lock(on);
                        crate::config::update(|c| c.sustain_latch = Some(on));
                        crate::log::log(format!("sustain latch: {on}"));
                        self.footer_menu = None;
                    }
                }
            }
            x += g.size().x;
        }

        let Some(menu) = self.footer_menu else {
            return;
        };
        let menu_idx = match menu {
            FooterMenu::LabelStyle => 0,
            FooterMenu::Key => 1,
            FooterMenu::Velocity => 2,
            FooterMenu::Octave => 3,
            FooterMenu::Group => 4,
            FooterMenu::Channel => 5,
        };

        // Dropdowns (唱名法 / Key) use egui's native menu popup — the same look
        // and close behaviour as the ComboBox dropdowns in the settings window.
        if matches!(
            menu,
            FooterMenu::LabelStyle | FooterMenu::Key | FooterMenu::Group
        ) {
            let Some(resp) = menu_resps[menu_idx].as_ref() else {
                return;
            };
            let id = match menu {
                FooterMenu::LabelStyle => egui::Id::unique("kwpiano-footer-notation-menu"),
                FooterMenu::Key => egui::Id::unique("kwpiano-footer-key-menu"),
                _ => egui::Id::unique("kwpiano-footer-group-menu"),
            };
            let mut open = true;
            let mut close = false;
            egui::Popup::menu(resp)
                .id(id)
                .open_bool(&mut open)
                .show(|ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    match menu {
                        FooterMenu::LabelStyle => {
                            for st in KeyLabelStyle::ALL {
                                let row =
                                    (egui::Atom::grow(), st.label(self.lang), egui::Atom::grow());
                                if ui.selectable_label(self.label_style == st, row).clicked() {
                                    if st != self.label_style {
                                        self.label_style = st;
                                        crate::config::update(|c| {
                                            c.key_label_style = Some(st.key().to_string())
                                        });
                                    }
                                    close = true;
                                }
                            }
                        }
                        FooterMenu::Key => {
                            let cur = self.kbd.key_sig();
                            for code in KEY_CHOICES {
                                let name = key_name(code);
                                let row = (
                                    egui::Atom::grow(),
                                    egui::RichText::new(format!("1={name}")),
                                    egui::Atom::grow(),
                                );
                                if ui.selectable_label(cur == code, row).clicked() {
                                    if self.kbd.set_key_sig(code) {
                                        self.save_play_state();
                                    }
                                    close = true;
                                }
                            }
                        }
                        FooterMenu::Group => {
                            let cur = self.kbd.group();
                            let count = self.kbd.group_count();
                            for i in 0..count {
                                let row = (
                                    egui::Atom::grow(),
                                    egui::RichText::new(format!("{}", i + 1)),
                                    egui::Atom::grow(),
                                );
                                if ui.selectable_label(cur == i, row).clicked() {
                                    if self.kbd.set_group(i) {
                                        self.save_play_state();
                                    }
                                    close = true;
                                }
                            }
                        }
                        _ => {}
                    }
                });
            if close || !open {
                self.footer_menu = None;
            }
            return;
        }

        let anchor_rect = anchor_rects[menu_idx].unwrap_or(rect);
        let anchor = Pos2::new(anchor_rect.left().max(rect.left()), rect.bottom() + 1.0 * s);
        let area_resp = egui::Area::new(egui::Id::unique("kwpiano-footer-menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(anchor)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| match menu {
                    FooterMenu::Channel => {
                        ui.label(
                            egui::RichText::new(self.lang.pick("通道", "Channel"))
                                .size(10.5)
                                .color(color),
                        );
                        ui.add_space(2.0);
                        let hands = self.kbd.hand_channels();
                        for (hand, zh, en) in [(0usize, "左", "L"), (1, "右", "R")] {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0 * s;
                                ui.add_sized(
                                    [32.0 * s, 22.0 * s],
                                    egui::Label::new(self.lang.pick(zh, en)),
                                );
                                let mut pick = hands[hand];
                                egui::ComboBox::from_id_salt(("footer-hand-channel", hand))
                                    .width(54.0 * s)
                                    .selected_text(format!("{pick}"))
                                    .show_ui(ui, |ui| {
                                        for ch in 0..crate::keys::CHANNELS as u8 {
                                            ui.selectable_value(&mut pick, ch, format!("{ch}"));
                                        }
                                    });
                                if pick != hands[hand] && self.kbd.set_hand_channel(hand, pick) {
                                    self.save_play_state();
                                    crate::log::log(format!(
                                        "channel: hand {hand} -> channel {pick}"
                                    ));
                                }
                            });
                        }
                    }
                    FooterMenu::Velocity => {
                        ui.label(
                            egui::RichText::new(self.lang.pick("力度", "Velocity"))
                                .size(10.5)
                                .color(color),
                        );
                        ui.add_space(2.0);
                        for (ch, hand) in [
                            (0usize, self.lang.pick("左手", "Left")),
                            (1, self.lang.pick("右手", "Right")),
                        ] {
                            ui.horizontal(|ui| {
                                // Same popup width as the Octave panel: label
                                // 32 + gap 4 + slider 46 + gap 4 + box 32 =
                                // 118·s content (130·s outer with 6 px margins).
                                ui.spacing_mut().item_spacing.x = 0.0;
                                ui.add_sized([32.0 * s, 22.0 * s], egui::Label::new(hand));
                                let mut v = self.kbd.velocity(ch);
                                let mut changed = false;
                                ui.add_space(4.0 * s);
                                ui.spacing_mut().slider_width = 46.0 * s;
                                let slider = egui::Slider::new(&mut v, 0..=127).show_value(false);
                                if ui.add_sized([46.0 * s, 22.0 * s], slider).changed() {
                                    changed = true;
                                }
                                ui.add_space(4.0 * s);
                                // Fixed-width value box, vertically centred with
                                // the slider: small button padding makes the box
                                // fit 0..127 without growing with more digits, and
                                // the 22·s container matches the slider's height
                                // (egui's DragValue otherwise overflows to 40×20
                                // and shifts 1 px down).
                                ui.spacing_mut().button_padding = egui::vec2(2.0 * s, 0.0);
                                // Monospace + 3-character space padding reserves the
                                // width of "127", so the digit block keeps a constant
                                // width and stays centred for every value 0..=127.
                                ui.style_mut().drag_value_text_style = egui::TextStyle::Monospace;
                                let box_w = (32.0 * s).max(32.0);
                                let dr = ui
                                    .allocate_ui_with_layout(
                                        Vec2::new(box_w, 22.0 * s),
                                        egui::Layout::centered_and_justified(
                                            egui::Direction::LeftToRight,
                                        ),
                                        |ui| {
                                            ui.add(
                                                egui::DragValue::new(&mut v)
                                                    .range(0..=127)
                                                    .speed(1)
                                                    .custom_formatter(|n, _| {
                                                        format!("{:>3}", n.round() as i64)
                                                    })
                                                    .custom_parser(|t| t.trim().parse::<f64>().ok())
                                                    .min_size(Vec2::new(box_w, 18.0 * s)),
                                            )
                                        },
                                    )
                                    .inner;
                                if dr.changed() {
                                    changed = true;
                                }
                                if changed && self.kbd.set_velocity(ch, v) {
                                    self.footer_dirty = true;
                                    if !ui.ctx().input(|i| i.pointer.any_down()) {
                                        self.footer_dirty = false;
                                        self.save_play_state();
                                    }
                                }
                            });
                        }
                        if self.footer_dirty && ui.ctx().input(|i| !i.pointer.any_down()) {
                            self.footer_dirty = false;
                            self.save_play_state();
                        }
                    }
                    FooterMenu::Octave => {
                        ui.label(
                            egui::RichText::new(self.lang.pick("八度", "Octave"))
                                .size(10.5)
                                .color(color),
                        );
                        ui.add_space(2.0);
                        for (ch, hand) in [
                            (0usize, self.lang.pick("左手", "Left")),
                            (1, self.lang.pick("右手", "Right")),
                        ] {
                            ui.horizontal(|ui| {
                                // Compact fixed cells, all 22·s high: both rows'
                                // − / + buttons and value column line up exactly
                                // both horizontally and vertically.
                                ui.spacing_mut().item_spacing.x = 0.0;
                                ui.spacing_mut().button_padding = egui::vec2(2.0 * s, 0.0);
                                let row_h = 22.0 * s;
                                let btn_w = 22.0 * s;
                                ui.add_sized([32.0 * s, row_h], egui::Label::new(hand));
                                ui.add_space(4.0 * s);
                                let minus =
                                    egui::Button::new("−").min_size(Vec2::new(btn_w, 18.0 * s));
                                if ui.add_sized([btn_w, row_h], minus).clicked()
                                    && self.kbd.adjust_octave(ch, -1)
                                {
                                    self.save_play_state();
                                }
                                ui.add_space(4.0 * s);
                                ui.add_sized(
                                    [30.0 * s, row_h],
                                    egui::Label::new(format!("{:+}", self.kbd.octave(ch))),
                                );
                                ui.add_space(4.0 * s);
                                let plus =
                                    egui::Button::new("+").min_size(Vec2::new(btn_w, 18.0 * s));
                                if ui.add_sized([btn_w, row_h], plus).clicked()
                                    && self.kbd.adjust_octave(ch, 1)
                                {
                                    self.save_play_state();
                                }
                            });
                        }
                    }
                    _ => {}
                });
            });

        if !clicked_any {
            let pointer = ui.input(|i| i.pointer.latest_pos()).unwrap_or(Pos2::ZERO);
            let inside = area_resp.response.rect.contains(pointer);
            let any_click = ui.input(|i| i.pointer.any_click());
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if (any_click && !inside) || esc {
                self.footer_menu = None;
            }
        }
    }
}
