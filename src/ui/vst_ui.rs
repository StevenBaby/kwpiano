use super::*;

fn vst_badge_width(ui: &egui::Ui) -> f32 {
    ui.painter()
        .layout_no_wrap(
            "VST2 32".to_string(),
            FontId::monospace(9.5),
            Color32::PLACEHOLDER,
        )
        .size()
        .x
        + 10.0
}

fn vst_list_context_menu(
    resp: &egui::Response,
    lang: UiLang,
    collapse_all: &mut bool,
    expand_all: &mut bool,
) {
    resp.context_menu(|ui| {
        if ui.button(lang.pick("折叠全部", "Collapse all")).clicked() {
            *collapse_all = true;
            ui.close();
        }
        if ui.button(lang.pick("展开全部", "Expand all")).clicked() {
            *expand_all = true;
            ui.close();
        }
    });
}

fn vst_list_row(
    ui: &mut egui::Ui,
    pal: Palette,
    e: &VstEntry,
    selected: bool,
    indent: f32,
    badge_w: f32,
    enabled: bool,
    lang: UiLang,
    collapse_all: &mut bool,
    expand_all: &mut bool,
) -> bool {
    let row_h = 28.0;
    let (_, rect) = ui.allocate_space(egui::vec2(ui.available_width(), row_h));
    let row_id = ui.make_persistent_id(("vst-entry", e.path.clone()));
    // Disabled (effect) rows still sense clicks so the right-click context
    // menu works on them; left-click loading is gated by `enabled`.
    let resp = ui.interact(rect, row_id, Sense::click());
    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };
    let hovered = resp.hovered();
    let bg = if selected {
        rgba(pal.accent, 36)
    } else if hovered && enabled {
        rgba(pal.text, 12)
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, cr(4.0), bg);
    }
    if selected {
        let bar = egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height()));
        ui.painter().rect_filled(bar, cr(1.5), pal.accent);
    }
    let badge_color = match e.format.badge() {
        "VST3" => pal.blue,
        "VST2" => pal.green,
        _ => pal.purple,
    };
    let mut inner = rect;
    inner.min.x += 10.0 + indent;
    inner.max.x -= 10.0;
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            let badge_galley = ui.painter().layout_no_wrap(
                e.format.badge().to_string(),
                FontId::monospace(9.5),
                Color32::PLACEHOLDER,
            );
            let (badge_rect, _) = ui.allocate_exact_size(egui::vec2(badge_w, 18.0), Sense::hover());
            let p = ui.painter();
            let badge_alpha = if enabled { 32 } else { 14 };
            let stroke_alpha = if enabled { 160 } else { 70 };
            p.rect_filled(badge_rect, cr(4.0), rgba(badge_color, badge_alpha));
            p.rect_stroke(
                badge_rect,
                cr(4.0),
                Stroke::new(1.0, rgba(badge_color, stroke_alpha)),
                StrokeKind::Inside,
            );
            p.galley(
                egui::pos2(
                    badge_rect.center().x - badge_galley.size().x * 0.5,
                    badge_rect.center().y - badge_galley.size().y * 0.5,
                ),
                badge_galley,
                if enabled {
                    badge_color
                } else {
                    rgba(badge_color, 110)
                },
            );
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(e.name.clone())
                        .size(13.0)
                        .color(if enabled { pal.text } else { pal.dim }),
                )
                .truncate()
                .selectable(false),
            );
        },
    );
    let resp = resp.on_hover_text(e.path.display().to_string());
    vst_list_context_menu(&resp, lang, collapse_all, expand_all);
    enabled && resp.clicked()
}

fn vst_group_header(
    ui: &mut egui::Ui,
    pal: Palette,
    id_key: &str,
    label: &str,
    count: usize,
    collapsed: bool,
    lang: UiLang,
    collapse_all: &mut bool,
    expand_all: &mut bool,
) -> bool {
    let h = 26.0;
    let (_, rect) = ui.allocate_space(egui::vec2(ui.available_width(), h));
    let resp = ui
        .interact(
            rect,
            ui.make_persistent_id(("vst-group", id_key)),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label.to_string());
    let hovered = resp.hovered();
    let p = ui.painter_at(rect);
    let bg = if hovered {
        rgba(pal.text, 18)
    } else {
        rgba(pal.text, 9)
    };
    p.rect_filled(rect, cr(4.0), bg);
    let tri_color = if hovered { pal.text } else { pal.dim };
    let cx = rect.left() + 12.0;
    let cy = rect.center().y;
    let tri = if collapsed {
        vec![
            egui::pos2(cx - 3.5, cy - 4.0),
            egui::pos2(cx + 4.0, cy),
            egui::pos2(cx - 3.5, cy + 4.0),
        ]
    } else {
        vec![
            egui::pos2(cx - 4.0, cy - 3.0),
            egui::pos2(cx + 4.0, cy - 3.0),
            egui::pos2(cx, cy + 4.0),
        ]
    };
    p.add(egui::Shape::convex_polygon(tri, tri_color, Stroke::NONE));
    let mut inner = rect;
    inner.min.x += 22.0;
    inner.max.x -= 10.0;
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!("{label} ({count})"))
                        .size(11.5)
                        .strong()
                        .color(pal.text),
                )
                .truncate()
                .selectable(false),
            );
        },
    );
    vst_list_context_menu(&resp, lang, collapse_all, expand_all);
    resp.clicked()
}

impl kwp {
    pub(super) fn vst_manager_window(&mut self, ctx: &egui::Context) {
        if !self.show_vst {
            return;
        }
        let viewport_id = egui::ViewportId::from_hash_of("kwpiano-vst");
        let mut builder = egui::ViewportBuilder::default()
            .with_title(self.lang.pick("VST 插件", "VST Plugins"))
            .with_icon(app_icon())
            .with_transparent(false)
            .with_inner_size([600.0, 560.0])
            .with_min_inner_size([420.0, 340.0]);
        if self.center_vst {
            self.center_vst = false;
            if let Some(pos) = centered_viewport_pos(ctx, 600.0, 560.0) {
                builder = builder.with_position(pos);
            }
        }
        let mut close_requested = false;
        ctx.show_viewport_immediate(viewport_id, builder, |ui, _class| {
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                close_requested = true;
            }
            let bg = self.pal.bg;
            let pal = self.pal;
            // Immediate viewports are cleared to transparent black by eframe;
            // paint the full theme background explicitly to avoid flashes.
            let screen = ui.max_rect();
            ui.painter()
                .rect_filled(screen, egui::CornerRadius::ZERO, bg);
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::NONE
                        .fill(bg)
                        .inner_margin(egui::Margin::same(14)),
                )
                .show(ui, |ui| {
                    let inst = self.shared.vst.instance();
                    let loaded_path = inst.as_ref().map(|i| i.path().to_path_buf());
                    let loaded_name = inst.as_ref().map(|i| i.name().to_string());
                    let loaded_vendor = inst.as_ref().map(|i| i.vendor().to_string());
                    let loaded_kind = inst.as_ref().map(|i| i.kind_badge());
                    let loaded_sr = inst.as_ref().map(|i| i.sample_rate());
                    let has_editor = inst.as_ref().is_some_and(|i| i.has_editor());
                    let editor_close = self.vst_editor_action_closes();
                    let error = self.vst_error.clone();
                    let scanning = self.vst_scanning;
                    let effects_found = self
                        .vst_plugins
                        .iter()
                        .filter(|e| e.kind == VstKind::Effect)
                        .count();
                    let instrument_total = self
                        .vst_plugins
                        .iter()
                        .filter(|e| e.kind != VstKind::Effect)
                        .count();
                    let needle = self.vst_search.trim().to_lowercase();
                    let matched_count = self
                        .vst_plugins
                        .iter()
                        .filter(|e| {
                            e.kind != VstKind::Effect
                                && (needle.is_empty() || e.name.to_lowercase().contains(&needle))
                        })
                        .count();
                    let matched_effects_count = self
                        .vst_plugins
                        .iter()
                        .filter(|e| {
                            e.kind == VstKind::Effect
                                && (needle.is_empty() || e.name.to_lowercase().contains(&needle))
                        })
                        .count();
                    let mut do_scan = false;
                    let mut do_editor = false;
                    let mut do_reset = false;
                    let mut do_folder = false;
                    let mut do_browse = false;
                    let mut do_add_folder = false;
                    let mut remove_dir: Option<PathBuf> = None;
                    let mut pick: Option<PathBuf> = None;
                    let mut ctx_collapse_all = false;
                    let mut ctx_expand_all = false;

                    ui.horizontal(|ui| {
                        let tab_font = egui::FontId::proportional(13.0);
                        for (tab, zh, en) in [
                            (VstTab::Instruments, "乐器", "Instruments"),
                            (VstTab::Effects, "效果器", "Effects"),
                            (VstTab::Settings, "设置", "Settings"),
                        ] {
                            let active = self.vst_tab == tab;
                            let text = self.lang.pick(zh, en);
                            let galley = ui.painter().layout_no_wrap(
                                text.to_string(),
                                tab_font.clone(),
                                Color32::PLACEHOLDER,
                            );
                            let w = galley.size().x + 18.0;
                            let (_, rect) = ui.allocate_space(egui::vec2(w, 26.0));
                            let tab_id = ui.make_persistent_id(("vst-tab", tab as u8));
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
                            let p = ui.painter_at(rect);
                            let pos = egui::pos2(
                                rect.center().x - galley.size().x * 0.5,
                                rect.center().y - galley.size().y * 0.5 - 1.0,
                            );
                            p.galley(pos, galley, color);
                            if active {
                                let line = egui::Rect::from_min_size(
                                    egui::pos2(rect.left() + 6.0, rect.bottom() - 3.0),
                                    egui::vec2(rect.width() - 12.0, 2.0),
                                );
                                p.rect_filled(line, cr(1.0), pal.accent);
                            }
                            if resp.clicked() && !active {
                                self.vst_tab = tab;
                            }
                        }
                    });
                    ui.add_space(2.0);
                    ui.separator();
                    ui.add_space(8.0);

                    match self.vst_tab {
                        VstTab::Instruments | VstTab::Effects => {
                            let effects_tab = self.vst_tab == VstTab::Effects;
                            let list_enabled = !effects_tab;
                            let list_total = if effects_tab {
                                effects_found
                            } else {
                                instrument_total
                            };
                            let list_matched = if effects_tab {
                                matched_effects_count
                            } else {
                                matched_count
                            };
                            let loading_vst = self.vst_load.as_ref().map(|j| {
                                j.path
                                    .file_stem()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_else(|| j.path.display().to_string())
                            });
                            let info_text = if let Some(name) = &loading_vst {
                                match self.lang {
                                    UiLang::Zh => format!("正在加载 {}…", name),
                                    UiLang::En => format!("Loading {}…", name),
                                }
                            } else if let Some(name) = &loaded_name {
                                format!(
                                    "{} · {} · {} · {} Hz",
                                    name,
                                    loaded_vendor.as_deref().unwrap_or(""),
                                    loaded_kind.unwrap_or(""),
                                    loaded_sr.unwrap_or(0)
                                )
                            } else {
                                self.lang
                                    .pick(
                                        "尚未加载插件 — 从下面选择一个 VST 乐器插件",
                                        "No plugin loaded — choose a VST instrument below",
                                    )
                                    .to_string()
                            };
                            ui.horizontal(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let has_instance = inst.is_some();
                                        let reset_enabled = has_instance && loading_vst.is_none();
                                        let reset_tip = if has_instance {
                                            self.lang.pick(
                                                "重置插件配置：清除该插件保存的状态并重新加载默认设置",
                                                "Reset plugin configuration: clear its saved state and reload defaults",
                                            )
                                        } else {
                                            self.lang.pick("尚未加载 VST 插件", "No VST plugin loaded")
                                        };
                                        let reset_fill = rgba(
                                            pal.red,
                                            if reset_enabled { 28 } else { 10 },
                                        );
                                        let reset_stroke = rgba(
                                            pal.red,
                                            if reset_enabled { 140 } else { 50 },
                                        );
                                        let reset_text = egui::RichText::new(
                                            self.lang.pick("重置", "Reset"),
                                        )
                                        .color(if reset_enabled { pal.red } else { pal.dim });
                                        let reset_btn = ui.add_enabled(
                                            reset_enabled,
                                            egui::Button::new(reset_text)
                                                .fill(reset_fill)
                                                .stroke(Stroke::new(1.0, reset_stroke)),
                                        );
                                        let reset_resp = if reset_enabled {
                                            reset_btn.on_hover_text(reset_tip)
                                        } else {
                                            reset_btn.on_disabled_hover_text(reset_tip)
                                        };
                                        if reset_resp.clicked() {
                                            do_reset = true;
                                        }
                                        let btn_label = if editor_close {
                                            self.lang.pick("关闭编辑器", "Close editor")
                                        } else {
                                            self.lang.pick("打开编辑器", "Open editor")
                                        };
                                        let editor_tip = if has_editor {
                                            self.lang.pick(
                                                "打开或关闭插件自带界面（32 位插件在辅助进程中打开）",
                                                "Open or close the plugin's own GUI (32-bit plugins open in the bridge helper)",
                                            )
                                        } else {
                                            self.lang.pick(
                                                "该插件没有编辑器界面",
                                                "This plugin has no editor GUI",
                                            )
                                        };
                                        let btn = ui.add_enabled(
                                            has_editor,
                                            egui::Button::new(btn_label),
                                        );
                                        let btn_resp = if has_editor {
                                            btn.on_hover_text(editor_tip)
                                        } else {
                                            btn.on_disabled_hover_text(editor_tip)
                                        };
                                        if btn_resp.clicked() {
                                            do_editor = true;
                                        }
                                        let browse_resp = ui
                                            .button(self.lang.pick("浏览…", "Browse…"))
                                            .on_hover_text(self.lang.pick(
                                                "从磁盘选择 .vst3 或 .dll 乐器插件文件",
                                                "Choose a .vst3 or .dll instrument plugin file from disk",
                                            ));
                                        if browse_resp.clicked() {
                                            do_browse = true;
                                        }
                                        let btn_h = btn_resp
                                            .rect
                                            .height()
                                            .max(browse_resp.rect.height())
                                            .max(reset_resp.rect.height());
                                        let avail_w = ui.available_width();
                                        ui.allocate_ui_with_layout(
                                            egui::vec2(avail_w, btn_h),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                if loading_vst.is_some() {
                                                    ui.add(
                                                        egui::Spinner::new()
                                                            .size(12.0)
                                                            .color(pal.accent),
                                                    );
                                                    ui.add_space(4.0);
                                                }
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(info_text)
                                                            .size(10.5)
                                                            .color(pal.dim),
                                                    )
                                                    .truncate(),
                                                )
                                                .on_hover_text(self.lang.pick(
                                                    "当前加载的 VST 插件信息",
                                                    "Currently loaded VST plugin",
                                                ));
                                            },
                                        );
                                    },
                                );
                            });
                            if let Some(err) = &error {
                                ui.label(egui::RichText::new(err).size(10.5).color(pal.red));
                            }
                            ui.add_space(6.0);
                            // Height must match the TextEdit's real height (text row +
                            // top/bottom button_padding), otherwise the label's text
                            // sits ~1.5 px above the input text even though the widget
                            // rects are centered.
                            let edit_h = ui.text_style_height(&egui::TextStyle::Body)
                                + 2.0 * ui.spacing().button_padding.y;
                            ui.horizontal(|ui| {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(ui.available_width(), edit_h),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.label(self.lang.pick("搜索", "Search"));
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.vst_search)
                                                .hint_text(
                                                    self.lang.pick("过滤插件…", "Filter plugins…"),
                                                )
                                                .desired_width(ui.available_width()),
                                        )
                                        .on_hover_text(if effects_tab {
                                            self.lang.pick(
                                                "按名称过滤下方的效果器列表",
                                                "Filter the effect list below by name",
                                            )
                                        } else {
                                            self.lang.pick(
                                                "按名称过滤下方的乐器列表",
                                                "Filter the instrument list below by name",
                                            )
                                        });
                                    },
                                );
                            });
                            ui.add_space(4.0);
                            let visible: Vec<&VstEntry> = self
                                .vst_plugins
                                .iter()
                                .filter(|e| {
                                    (if effects_tab {
                                        e.kind == VstKind::Effect
                                    } else {
                                        e.kind != VstKind::Effect
                                    }) && (needle.is_empty()
                                        || e.name.to_lowercase().contains(&needle))
                                })
                                .collect();
                            let mut new_group: Option<VstGroup> = None;
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(match (self.lang, effects_tab) {
                                        (UiLang::Zh, false) => {
                                            format!("找到 {list_matched} 个乐器")
                                        }
                                        (UiLang::En, false) => {
                                            format!("{list_matched} instruments found")
                                        }
                                        (UiLang::Zh, true) => {
                                            format!("找到 {list_matched} 个效果器（不可作为乐器加载）")
                                        }
                                        (UiLang::En, true) => {
                                            format!("{list_matched} effects found (not loadable as instruments)")
                                        }
                                    })
                                    .size(9.5)
                                    .color(pal.dim),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let font = egui::FontId::proportional(11.5);
                                        for (g, zh, en) in [
                                            (VstGroup::Type, "类型", "Type"),
                                            (VstGroup::Vendor, "厂商", "Vendor"),
                                            (VstGroup::Folder, "文件夹", "Folder"),
                                            (VstGroup::Flat, "平铺", "Flat"),
                                        ] {
                                            let label = self.lang.pick(zh, en);
                                            let active = self.vst_group == g;
                                            let galley = ui.painter().layout_no_wrap(
                                                label.to_string(),
                                                font.clone(),
                                                Color32::PLACEHOLDER,
                                            );
                                            let w = galley.size().x + 14.0;
                                            let (_, rect) =
                                                ui.allocate_space(egui::vec2(w, 22.0));
                                            let resp = ui
                                                .interact(
                                                    rect,
                                                    ui.make_persistent_id((
                                                        "vst-group-tab",
                                                        g as u8,
                                                    )),
                                                    Sense::click(),
                                                )
                                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                                            let color = if active {
                                                pal.accent
                                            } else if resp.hovered() {
                                                pal.text
                                            } else {
                                                pal.dim
                                            };
                                            let p = ui.painter_at(rect);
                                            let pos = egui::pos2(
                                                rect.center().x - galley.size().x * 0.5,
                                                rect.center().y - galley.size().y * 0.5 - 1.0,
                                            );
                                            p.galley(pos, galley, color);
                                            if active {
                                                let line = egui::Rect::from_min_size(
                                                    egui::pos2(
                                                        rect.left() + 4.0,
                                                        rect.bottom() - 3.0,
                                                    ),
                                                    egui::vec2(rect.width() - 8.0, 1.5),
                                                );
                                                p.rect_filled(line, cr(1.0), pal.accent);
                                            }
                                            if resp.clicked() && !active {
                                                new_group = Some(g);
                                            }
                                        }
                                    },
                                );
                            });
                            if let Some(g) = new_group {
                                self.vst_group = g;
                            }
                            ui.add_space(2.0);
                            let badge_w = vst_badge_width(ui);
                            let mut groups: Vec<(Option<String>, String, Vec<&VstEntry>)> =
                                Vec::new();
                            match self.vst_group {
                                VstGroup::Flat => {
                                    groups.push((None, String::new(), visible.clone()));
                                }
                                VstGroup::Folder => {
                                    let mut map: std::collections::BTreeMap<
                                        String,
                                        (String, Vec<&VstEntry>),
                                    > = std::collections::BTreeMap::new();
                                    for e in &visible {
                                        let parent = e.path.parent();
                                        let key = parent
                                            .map(crate::vst::path_key)
                                            .unwrap_or_else(|| "~none".to_string());
                                        let label = parent
                                            .map(|p| p.display().to_string())
                                            .unwrap_or_else(|| {
                                                self.lang
                                                    .pick("未知文件夹", "Unknown folder")
                                                    .to_string()
                                            });
                                        map.entry(key)
                                            .or_insert_with(|| (label, Vec::new()))
                                            .1
                                            .push(*e);
                                    }
                                    for (k, (label, entries)) in map {
                                        groups.push((Some(k), label, entries));
                                    }
                                }
                                VstGroup::Vendor => {
                                    let mut map: std::collections::BTreeMap<
                                        String,
                                        (String, Vec<&VstEntry>),
                                    > = std::collections::BTreeMap::new();
                                    for e in &visible {
                                        let vendor = e.vendor.trim();
                                        let (key, label) = if vendor.is_empty() {
                                            (
                                                "~unknown".to_string(),
                                                self.lang
                                                    .pick("未知厂商", "Unknown vendor")
                                                    .to_string(),
                                            )
                                        } else {
                                            (vendor.to_lowercase(), vendor.to_string())
                                        };
                                        map.entry(key)
                                            .or_insert_with(|| (label, Vec::new()))
                                            .1
                                            .push(*e);
                                    }
                                    for (k, (label, entries)) in map {
                                        groups.push((Some(k), label, entries));
                                    }
                                }
                                VstGroup::Type => {
                                    let mut map: std::collections::BTreeMap<
                                        String,
                                        (String, Vec<&VstEntry>),
                                    > = std::collections::BTreeMap::new();
                                    for e in &visible {
                                        let order = match e.format {
                                            crate::vst::VstFormat::Vst3 => "0",
                                            crate::vst::VstFormat::Vst2_64 => "1",
                                            crate::vst::VstFormat::Vst2_32 => "2",
                                        };
                                        let badge = e.format.badge();
                                        let key = format!("{order}-{badge}");
                                        map.entry(key)
                                            .or_insert_with(|| (badge.to_string(), Vec::new()))
                                            .1
                                            .push(*e);
                                    }
                                    for (k, (label, entries)) in map {
                                        groups.push((Some(k), label, entries));
                                    }
                                }
                            }
                            let avail_h = (ui.available_height() - 4.0).max(120.0);
                            let mut toggle_group: Option<String> = None;
                            egui::ScrollArea::vertical()
                                .id_salt(if effects_tab {
                                    "vst-effect-list"
                                } else {
                                    "vst-instrument-list"
                                })
                                .auto_shrink([false, false])
                                .max_height(avail_h)
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    for (group_key, label, entries) in &groups {
                                        let collapse_key = group_key.as_ref().map(|k| {
                                            format!("{:?}|{}", self.vst_group, k)
                                        });
                                        let collapsed = collapse_key
                                            .as_ref()
                                            .is_some_and(|k| self.vst_collapsed.contains(k));
                                        if let Some(k) = &collapse_key {
                                            if vst_group_header(
                                                ui,
                                                pal,
                                                k,
                                                label,
                                                entries.len(),
                                                collapsed,
                                                self.lang,
                                                &mut ctx_collapse_all,
                                                &mut ctx_expand_all,
                                            ) {
                                                toggle_group = Some(k.clone());
                                            }
                                            if collapsed {
                                                continue;
                                            }
                                        }
                                        let indent = if group_key.is_some() { 14.0 } else { 0.0 };
                                        for e in entries {
                                            if vst_list_row(
                                                ui,
                                                pal,
                                                e,
                                                list_enabled
                                                    && loaded_path.as_ref() == Some(&e.path),
                                                indent,
                                                badge_w,
                                                list_enabled,
                                                self.lang,
                                                &mut ctx_collapse_all,
                                                &mut ctx_expand_all,
                                            ) {
                                                pick = Some(e.path.clone());
                                            }
                                        }
                                    }
                                    if visible.is_empty() {
                                        let msg = if scanning {
                                            self.lang.pick("正在扫描…", "Scanning…")
                                        } else if list_total == 0 {
                                            if effects_tab {
                                                self.lang.pick(
                                                    "未发现效果器插件",
                                                    "No effect plugins found",
                                                )
                                            } else {
                                                self.lang.pick(
                                                    "未发现乐器插件。把 .vst3 / .dll 放到标准 VST3/VST2 目录，或在「设置」里添加扫描文件夹后重新扫描。",
                                                    "No instrument plugins found. Put .vst3 / .dll files in the standard VST3/VST2 folders, or add scan folders in Settings and rescan.",
                                                )
                                            }
                                        } else if effects_tab {
                                            self.lang
                                                .pick("没有匹配的效果器插件", "No matching effects")
                                        } else {
                                            self.lang
                                                .pick("没有匹配的乐器插件", "No matching instruments")
                                        };
                                        ui.label(
                                            egui::RichText::new(msg).size(10.0).color(pal.dim),
                                        );
                                    }
                                });
                            if let Some(k) = toggle_group {
                                if !self.vst_collapsed.remove(&k) {
                                    self.vst_collapsed.insert(k);
                                }
                                ui.ctx().request_repaint();
                            }
                            if ctx_collapse_all {
                                for (group_key, _, _) in &groups {
                                    if let Some(k) = group_key {
                                        self.vst_collapsed
                                            .insert(format!("{:?}|{}", self.vst_group, k));
                                    }
                                }
                                ui.ctx().request_repaint();
                            } else if ctx_expand_all {
                                self.vst_collapsed.clear();
                                ui.ctx().request_repaint();
                            }
                        }
                        VstTab::Settings => {
                            let avail_h = (ui.available_height() - 2.0).max(120.0);
                            egui::ScrollArea::vertical()
                                .id_salt("vst-settings-scroll")
                                .auto_shrink([false, false])
                                .max_height(avail_h)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        if ui
                                            .button(self.lang.pick(
                                                "添加文件夹…",
                                                "Add folder…",
                                            ))
                                            .on_hover_text(self.lang.pick(
                                                "选择额外的 VST3 / VST2 扫描文件夹",
                                                "Choose an extra VST3 / VST2 scan folder",
                                            ))
                                            .clicked()
                                        {
                                            do_add_folder = true;
                                        }
                                        let rescan = ui.add_enabled(
                                            !scanning,
                                            egui::Button::new(
                                                self.lang.pick("重新扫描", "Rescan"),
                                            ),
                                        );
                                        let rescan = if scanning {
                                            rescan.on_disabled_hover_text(self.lang.pick(
                                                "正在扫描插件目录…",
                                                "Scanning plugin folders…",
                                            ))
                                        } else {
                                            rescan.on_hover_text(self.lang.pick(
                                                "重新扫描所有 VST3 / VST2 插件目录",
                                                "Rescan all VST3 / VST2 plugin folders",
                                            ))
                                        };
                                        if rescan.clicked() {
                                            do_scan = true;
                                        }
                                        if ui
                                            .button(self.lang.pick(
                                                "打开用户插件目录",
                                                "Open user plugin folder",
                                            ))
                                            .on_hover_text(match self.lang {
                                                UiLang::Zh => format!(
                                                    "打开 {}",
                                                    crate::vst::user_vst_dir()
                                                        .map(|p| p.display().to_string())
                                                        .unwrap_or_default()
                                                ),
                                                UiLang::En => format!(
                                                    "Open {}",
                                                    crate::vst::user_vst_dir()
                                                        .map(|p| p.display().to_string())
                                                        .unwrap_or_default()
                                                ),
                                            })
                                            .clicked()
                                        {
                                            do_folder = true;
                                        }
                                    });
                                    if scanning {
                                        ui.add_space(4.0);
                                        ui.label(
                                            egui::RichText::new(
                                                self.lang.pick("正在扫描…", "Scanning…"),
                                            )
                                            .size(10.0)
                                            .color(pal.dim),
                                        );
                                    }
                                    ui.add_space(10.0);
                                    ui.separator();
                                    ui.add_space(6.0);
                                    ui.label(
                                        egui::RichText::new(
                                            self.lang.pick("扫描文件夹", "Scan folders"),
                                        )
                                        .strong(),
                                    )
                                    .on_hover_text(self.lang.pick(
                                        "标准扫描目录和用户添加的文件夹；移除后会保存并在下次扫描时跳过。",
                                        "Standard scan folders plus user-added folders; removed folders are saved and skipped when scanning.",
                                    ));
                                    ui.add_space(6.0);
                                    let scan_folders = crate::vst::scan_folders(
                                        &self.vst_scan_paths,
                                        &self.vst_scan_excluded,
                                    );
                                    if scan_folders.is_empty() {
                                        ui.label(
                                            egui::RichText::new(self.lang.pick(
                                                "没有扫描文件夹",
                                                "No scan folders",
                                            ))
                                            .size(10.5)
                                            .color(pal.dim),
                                        );
                                    } else {
                                        for p in &scan_folders {
                                            ui.horizontal(|ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(
                                                            p.display().to_string(),
                                                        )
                                                        .size(10.5),
                                                    )
                                                    .truncate(),
                                                )
                                                .on_hover_text(p.display().to_string());
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if ui
                                                            .button(self.lang.pick(
                                                                "移除", "Remove",
                                                            ))
                                                            .on_hover_text(self.lang.pick(
                                                                "从扫描路径中移除该文件夹",
                                                                "Remove this folder from the scan paths",
                                                            ))
                                                            .clicked()
                                                        {
                                                            remove_dir = Some(p.clone());
                                                        }
                                                    },
                                                );
                                            });
                                        }
                                    }
                                });
                        }
                    }

                    if do_add_folder {
                        if let Some(dir) = self.pick_vst_scan_folder() {
                            self.add_vst_scan_dir(dir);
                        }
                    }
                    if let Some(dir) = remove_dir {
                        self.remove_vst_scan_dir(&dir);
                    }
                    if do_scan {
                        self.start_vst_scan();
                    }
                    if do_editor {
                        self.toggle_vst_editor();
                    }
                    if do_reset {
                        self.vst_confirm_reset = true;
                    }
                    if do_folder {
                        if let Some(dir) = crate::vst::user_vst_dir() {
                            let _ = std::fs::create_dir_all(&dir);
                            let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                        }
                    }
                    if do_browse {
                        if let Some(path) = self.browse_vst_dialog() {
                            pick = Some(path);
                        }
                    }
                    if let Some(path) = pick {
                        self.load_vst_path(&path, true);
                    }
                });
            if self.vst_confirm_reset {
                let lang = self.lang;
                let pal = self.pal;
                let mut confirm = false;
                let mut cancel = false;
                let modal = egui::Modal::new(egui::Id::unique("kwpiano-vst-reset-confirm"))
                    .frame(
                        egui::Frame::NONE
                            .fill(pal.panel)
                            .stroke(Stroke::new(1.0, pal.border))
                            .corner_radius(cr(8.0))
                            .inner_margin(egui::Margin::same(14)),
                    )
                    .show(ui.ctx(), |ui| {
                        ui.set_width(300.0);
                        ui.label(
                            egui::RichText::new(
                                lang.pick("重置插件配置？", "Reset plugin configuration?"),
                            )
                            .size(14.0)
                            .strong()
                            .color(pal.text),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(lang.pick(
                                "将清除该插件保存的状态并重新加载默认配置，此操作不可撤销。",
                                "This clears the plugin's saved state and reloads its factory defaults. This cannot be undone.",
                            ))
                            .size(11.0)
                            .color(pal.dim),
                        );
                        ui.add_space(12.0);
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                let reset_text = egui::RichText::new(lang.pick("重置", "Reset"))
                                    .color(pal.red);
                                let reset_btn = egui::Button::new(reset_text)
                                    .fill(rgba(pal.red, 28))
                                    .stroke(Stroke::new(1.0, rgba(pal.red, 140)));
                                if ui.add(reset_btn).clicked() {
                                    confirm = true;
                                }
                                if ui.button(lang.pick("取消", "Cancel")).clicked() {
                                    cancel = true;
                                }
                            },
                        );
                    });
                if modal.should_close() || cancel {
                    self.vst_confirm_reset = false;
                }
                if confirm {
                    self.vst_confirm_reset = false;
                    self.reset_vst_configuration();
                }
            }
        });
        if close_requested {
            self.show_vst = false;
        }
    }
}
