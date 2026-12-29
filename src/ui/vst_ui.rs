use super::*;

struct VstListRow<'a> {
    entry: &'a VstEntry,
    favorite_id: Option<String>,
    display_name: String,
}

enum VstLoadPick {
    Fresh(PathBuf),
    Base(PathBuf),
    Favorite(PathBuf, String),
}

/// Build a display row for a plug-in path that is not in the scan list (for
/// example a VST picked directly with Browse…).
fn vst_entry_from_path(path: &std::path::Path) -> Option<VstEntry> {
    let format = crate::vst::detect_format(path).ok()?;
    let name = path.file_stem()?.to_string_lossy().trim().to_string();
    if name.is_empty() {
        return None;
    }
    Some(VstEntry {
        name,
        vendor: String::new(),
        path: path.to_path_buf(),
        format,
        kind: crate::vst::VstKind::Unknown,
    })
}

fn lookup_vst_entry<'a>(
    path: &std::path::Path,
    by_key: &std::collections::HashMap<String, &'a VstEntry>,
    fallback: &'a [VstEntry],
) -> Option<&'a VstEntry> {
    let pk = crate::vst::path_key(path);
    by_key.get(&pk).copied().or_else(|| {
        fallback
            .iter()
            .find(|e| crate::vst::path_key(&e.path) == pk)
    })
}

fn vst_plain_row(e: &VstEntry) -> VstListRow<'_> {
    VstListRow {
        entry: e,
        favorite_id: None,
        display_name: e.name.clone(),
    }
}

fn vst_badge_width(ui: &egui::Ui, s: f32) -> f32 {
    ui.painter()
        .layout_no_wrap(
            "VST2 32".to_string(),
            FontId::monospace(9.5 * s),
            Color32::PLACEHOLDER,
        )
        .size()
        .x
        + 10.0 * s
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
    display_name: &str,
    selected: bool,
    indent: f32,
    badge_w: f32,
    enabled: bool,
    favorite: bool,
    favorite_id: Option<&str>,
    special_group: Option<VstGroup>,
    lang: UiLang,
    collapse_all: &mut bool,
    expand_all: &mut bool,
    toggle_favorite: &mut Option<(PathBuf, Option<String>)>,
    special_remove: &mut Option<(PathBuf, Option<String>)>,
    special_clear: &mut bool,
    special_rename: &mut Option<String>,
    special_copy: &mut Option<String>,
    fav_drag_active: bool,
    fav_dragging: bool,
    fav_drag_start: &mut Option<String>,
    fav_row_rects: &mut Vec<(String, egui::Rect)>,
    s: f32,
) -> bool {
    let row_h = 28.0 * s;
    let (_, rect) = ui.allocate_space(egui::vec2(ui.available_width(), row_h));
    let row_id =
        ui.make_persistent_id(("vst-entry", e.path.clone(), favorite_id.map(str::to_string)));
    // Disabled (effect) rows still sense clicks so the right-click context
    // menu works on them; left-click loading is gated by `enabled`.
    let is_fav_row = special_group == Some(VstGroup::Favorites) && favorite_id.is_some();
    let sense = if is_fav_row {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let resp = ui.interact(rect, row_id, sense);
    let resp = if is_fav_row {
        resp.on_hover_cursor(egui::CursorIcon::Grab)
    } else if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };
    if is_fav_row && let Some(fid) = favorite_id {
        fav_row_rects.push((fid.to_string(), rect));
        if resp.drag_started() {
            *fav_drag_start = Some(fid.to_string());
        }
    }
    let hovered = resp.hovered();
    let bg = if selected {
        rgba(pal.accent, 36)
    } else if hovered && enabled {
        rgba(pal.text, 12)
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, cr(4.0 * s), bg);
    }
    if selected {
        let bar = egui::Rect::from_min_size(rect.min, egui::vec2(3.0 * s, rect.height()));
        ui.painter().rect_filled(bar, cr(1.5 * s), pal.accent);
    }
    if fav_dragging {
        ui.painter().rect_stroke(
            rect.shrink(0.5 * s),
            cr(4.0 * s),
            Stroke::new(1.5 * s, pal.accent),
            StrokeKind::Inside,
        );
    } else if fav_drag_active
        && is_fav_row
        && let Some(pos) = ui.ctx().input(|i| i.pointer.hover_pos())
        && rect.contains(pos)
    {
        let y = if pos.y >= rect.center().y {
            rect.bottom() - 1.0 * s
        } else {
            rect.top() + 1.0 * s
        };
        ui.painter().line_segment(
            [
                egui::pos2(rect.left() + 3.0 * s, y),
                egui::pos2(rect.right() - 3.0 * s, y),
            ],
            Stroke::new(2.0 * s, pal.accent),
        );
    }
    let badge_color = match e.format.badge() {
        "VST3" => pal.blue,
        "VST2" => pal.green,
        _ => pal.purple,
    };
    let mut inner = rect;
    inner.min.x += 10.0 * s + indent;
    inner.max.x -= if enabled { 30.0 * s } else { 10.0 * s };
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            let badge_galley = ui.painter().layout_no_wrap(
                e.format.badge().to_string(),
                FontId::monospace(9.5 * s),
                Color32::PLACEHOLDER,
            );
            let (badge_rect, _) =
                ui.allocate_exact_size(egui::vec2(badge_w, 18.0 * s), Sense::hover());
            let p = ui.painter();
            let badge_alpha = if enabled { 32 } else { 14 };
            let stroke_alpha = if enabled { 160 } else { 70 };
            p.rect_filled(badge_rect, cr(4.0 * s), rgba(badge_color, badge_alpha));
            p.rect_stroke(
                badge_rect,
                cr(4.0 * s),
                Stroke::new(1.0 * s, rgba(badge_color, stroke_alpha)),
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
            ui.add_space(4.0 * s);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(display_name.to_string())
                        .size(13.0 * s)
                        .color(if enabled { pal.text } else { pal.dim }),
                )
                .truncate()
                .selectable(false),
            );
        },
    );
    let mut star_clicked = false;
    if enabled {
        let star_center = egui::pos2(rect.right() - 15.0 * s, rect.center().y);
        let star_rect = egui::Rect::from_center_size(star_center, egui::vec2(22.0 * s, 22.0 * s));
        let star_resp = ui
            .interact(
                star_rect,
                ui.make_persistent_id(("vst-fav", &e.path, favorite_id.map(str::to_string))),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(lang.pick("收藏 / 取消收藏", "Favourite / Unfavourite"));
        let star_color = if favorite {
            pal.accent
        } else if star_resp.hovered() {
            pal.text
        } else {
            rgba(pal.dim, 170)
        };
        ui.painter_at(star_rect).text(
            star_center,
            egui::Align2::CENTER_CENTER,
            if favorite { "★" } else { "☆" },
            FontId::proportional(13.0 * s),
            star_color,
        );
        if star_resp.clicked() {
            *toggle_favorite = Some((e.path.clone(), favorite_id.map(str::to_string)));
            star_clicked = true;
        }
    }
    let tip = if display_name != e.name {
        format!("{}\n{}", display_name, e.path.display())
    } else {
        e.path.display().to_string()
    };
    let resp = resp.on_hover_text(tip);
    if let Some(group) = special_group {
        let resp = resp.context_menu(|ui| {
            let (remove_label, clear_label) = match group {
                VstGroup::Recent => (
                    lang.pick("从最近移除", "Remove from Recent"),
                    lang.pick("清空最近列表", "Clear Recent"),
                ),
                _ => (
                    lang.pick("从收藏移除", "Remove from Favorites"),
                    lang.pick("清空收藏", "Clear Favorites"),
                ),
            };
            if group == VstGroup::Favorites
                && let Some(fid) = favorite_id
            {
                if ui
                    .button(lang.pick("重命名状态…", "Rename state…"))
                    .clicked()
                {
                    *special_rename = Some(fid.to_string());
                    ui.close();
                }
                if ui
                    .button(lang.pick("复制收藏", "Duplicate Favorite"))
                    .clicked()
                {
                    *special_copy = Some(fid.to_string());
                    ui.close();
                }
            }
            if ui.button(remove_label).clicked() {
                *special_remove = Some((e.path.clone(), favorite_id.map(str::to_string)));
                ui.close();
            }
            if ui.button(clear_label).clicked() {
                *special_clear = true;
                ui.close();
            }
        });
        let _ = resp;
    } else {
        vst_list_context_menu(&resp, lang, collapse_all, expand_all);
    }
    enabled && resp.clicked() && !star_clicked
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
    s: f32,
) -> bool {
    let h = 26.0 * s;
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
    p.rect_filled(rect, cr(4.0 * s), bg);
    let tri_color = if hovered { pal.text } else { pal.dim };
    let cx = rect.left() + 12.0 * s;
    let cy = rect.center().y;
    let tri = if collapsed {
        vec![
            egui::pos2(cx - 3.5 * s, cy - 4.0 * s),
            egui::pos2(cx + 4.0 * s, cy),
            egui::pos2(cx - 3.5 * s, cy + 4.0 * s),
        ]
    } else {
        vec![
            egui::pos2(cx - 4.0 * s, cy - 3.0 * s),
            egui::pos2(cx + 4.0 * s, cy - 3.0 * s),
            egui::pos2(cx, cy + 4.0 * s),
        ]
    };
    p.add(egui::Shape::convex_polygon(tri, tri_color, Stroke::NONE));
    let mut inner = rect;
    inner.min.x += 22.0 * s;
    inner.max.x -= 10.0 * s;
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!("{label} ({count})"))
                        .size(11.5 * s)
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
        crate::probe::window_tick("vst");
        let s = self.dialog_scale();
        let viewport_id = egui::ViewportId::from_hash_of("kwpiano-vst");
        let mut builder = egui::ViewportBuilder::default()
            .with_title(self.lang.pick("VST 插件", "VST Plugins"))
            .with_icon(app_icon())
            .with_transparent(false)
            .with_inner_size([600.0 * s, 560.0 * s])
            .with_min_inner_size([420.0 * s, 340.0 * s]);
        if self.center_vst {
            self.center_vst = false;
            if let Some(pos) = centered_viewport_pos(ctx, 600.0 * s, 560.0 * s) {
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
                        .inner_margin(egui::Margin::same((14.0 * s).round() as i8)),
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
                    let mut pick: Option<VstLoadPick> = None;
                    let mut toggle_favorite: Option<(PathBuf, Option<String>)> = None;
                    let mut special_remove: Option<(PathBuf, Option<String>)> = None;
                    let mut special_clear = false;
                    let mut special_rename: Option<String> = None;
                    let mut special_copy: Option<String> = None;
                    let mut fav_drag_start: Option<String> = None;
                    let mut fav_row_rects: Vec<(String, egui::Rect)> = Vec::new();
                    let mut ctx_collapse_all = false;
                    let mut ctx_expand_all = false;

                    ui.horizontal(|ui| {
                        let tab_font = egui::FontId::proportional(13.0 * s);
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
                            let w = galley.size().x + 18.0 * s;
                            let (_, rect) = ui.allocate_space(egui::vec2(w, 26.0 * s));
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
                                rect.center().y - galley.size().y * 0.5 - 1.0 * s,
                            );
                            p.galley(pos, galley, color);
                            if active {
                                let line = egui::Rect::from_min_size(
                                    egui::pos2(rect.left() + 6.0 * s, rect.bottom() - 3.0 * s),
                                    egui::vec2(rect.width() - 12.0 * s, 2.0 * s),
                                );
                                p.rect_filled(line, cr(1.0 * s), pal.accent);
                            }
                            if resp.clicked() && !active {
                                self.vst_tab = tab;
                                if tab == VstTab::Effects
                                    && matches!(
                                        self.vst_group,
                                        VstGroup::Recent | VstGroup::Favorites
                                    )
                                {
                                    self.vst_group = VstGroup::Flat;
                                    let gk = self.vst_group.key();
                                    crate::config::update(|c| {
                                        c.vst_group = Some(gk.to_string());
                                    });
                                }
                                let tk = self.vst_tab.key();
                                crate::config::update(|c| {
                                    c.vst_tab = Some(tk.to_string());
                                });
                            }
                        }
                    });
                    ui.add_space(2.0 * s);
                    ui.separator();
                    ui.add_space(8.0 * s);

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
                                                            .size(12.0 * s)
                                                            .color(pal.accent),
                                                    );
                                                    ui.add_space(4.0 * s);
                                                }
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(info_text)
                                                            .size(11.0 * s)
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
                                ui.label(egui::RichText::new(err).size(11.0 * s).color(pal.red));
                            }
                            ui.add_space(6.0 * s);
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
                            ui.add_space(4.0 * s);
                            let visible: Vec<&VstEntry> = self
                                .vst_plugins
                                .iter()
                                .filter(|e| {
                                    (if effects_tab {
                                        e.kind == VstKind::Effect
                                    } else {
                                        e.kind != VstKind::Effect
                                    }) && (needle.is_empty()
                                        || e.name.to_lowercase().contains(&needle)
                                        || self.vst_favorites.iter().any(|f| {
                                            crate::vst::path_key(&f.path)
                                                == crate::vst::path_key(&e.path)
                                                && f.name.as_deref().is_some_and(|n| {
                                                    n.to_lowercase().contains(&needle)
                                                })
                                        }))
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
                                    .size(11.0 * s)
                                    .color(pal.dim),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let font = egui::FontId::proportional(11.5 * s);
                                        // Layout is right-to-left, so entries
                                        // render left-to-right in reverse:
                                        // Favorites · Recent · Flat · Folder · Vendor · Type.
                                        let group_tabs: &[(VstGroup, &str, &str)] = if effects_tab {
                                            &[
                                                (VstGroup::Type, "类型", "Type"),
                                                (VstGroup::Vendor, "厂商", "Vendor"),
                                                (VstGroup::Folder, "文件夹", "Folder"),
                                                (VstGroup::Flat, "平铺", "Flat"),
                                            ]
                                        } else {
                                            &[
                                                (VstGroup::Type, "类型", "Type"),
                                                (VstGroup::Vendor, "厂商", "Vendor"),
                                                (VstGroup::Folder, "文件夹", "Folder"),
                                                (VstGroup::Flat, "平铺", "Flat"),
                                                (VstGroup::Recent, "最近", "Recent"),
                                                (VstGroup::Favorites, "收藏", "Favorites"),
                                            ]
                                        };
                                        for &(g, zh, en) in group_tabs {
                                            let label = self.lang.pick(zh, en);
                                            let active = self.vst_group == g;
                                            let galley = ui.painter().layout_no_wrap(
                                                label.to_string(),
                                                font.clone(),
                                                Color32::PLACEHOLDER,
                                            );
                                            let w = galley.size().x + 14.0 * s;
                                            let (_, rect) =
                                                ui.allocate_space(egui::vec2(w, 22.0 * s));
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
                                                rect.center().y - galley.size().y * 0.5 - 1.0 * s,
                                            );
                                            p.galley(pos, galley, color);
                                            if active {
                                                let line = egui::Rect::from_min_size(
                                                    egui::pos2(
                                                        rect.left() + 4.0 * s,
                                                        rect.bottom() - 3.0 * s,
                                                    ),
                                                    egui::vec2(rect.width() - 8.0 * s, 1.5 * s),
                                                );
                                                p.rect_filled(line, cr(1.0 * s), pal.accent);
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
                                let gk = g.key();
                                crate::config::update(|c| {
                                    c.vst_group = Some(gk.to_string());
                                });
                            }
                            ui.add_space(2.0 * s);
                            let badge_w = vst_badge_width(ui, s);
                            let mut fallback_entries: Vec<VstEntry> = Vec::new();
                            let mut groups: Vec<(
                                Option<String>,
                                String,
                                Vec<VstListRow>,
                            )> = Vec::new();
                            match self.vst_group {
                                VstGroup::Flat => {
                                    let rows: Vec<VstListRow> =
                                        visible.iter().map(|e| vst_plain_row(e)).collect();
                                    groups.push((None, String::new(), rows));
                                }
                                VstGroup::Recent | VstGroup::Favorites => {
                                    let mut by_key: std::collections::HashMap<
                                        String,
                                        &VstEntry,
                                    > = std::collections::HashMap::new();
                                    for e in &visible {
                                        by_key.insert(crate::vst::path_key(&e.path), *e);
                                    }
                                    // Recent/Favorite entries may point at plug-ins
                                    // loaded with Browse… that are outside the scanned
                                    // folders, so they are absent from `visible`.
                                    let fallback_paths: Vec<&PathBuf> =
                                        if self.vst_group == VstGroup::Recent {
                                            self.vst_recent.iter().map(|r| &r.path).collect()
                                        } else {
                                            self.vst_favorites.iter().map(|f| &f.path).collect()
                                        };
                                    for path in fallback_paths {
                                        let pk = crate::vst::path_key(path);
                                        if by_key.contains_key(&pk)
                                            || fallback_entries
                                                .iter()
                                                .any(|e| crate::vst::path_key(&e.path) == pk)
                                        {
                                            continue;
                                        }
                                        let entry = self
                                            .vst_plugins
                                            .iter()
                                            .find(|e| crate::vst::path_key(&e.path) == pk)
                                            .cloned()
                                            .or_else(|| vst_entry_from_path(path));
                                        if let Some(e) = entry {
                                            fallback_entries.push(e);
                                        }
                                    }
                                    let mut listed: Vec<VstListRow> = Vec::new();
                                    if self.vst_group == VstGroup::Recent {
                                        for r in &self.vst_recent {
                                            let Some(e) = lookup_vst_entry(&r.path, &by_key, &fallback_entries) else {
                                                continue;
                                            };
                                            let fav_id = r.favorite_id.clone().filter(|id| {
                                                self.vst_favorites.iter().any(|f| &f.id == id)
                                            });
                                            let fav_name =
                                                fav_id.as_deref().and_then(|id| self.vst_favorite_name(id));
                                            let display_name = match fav_name {
                                                Some(n) => format!("{} ({})", e.name, n),
                                                None => e.name.clone(),
                                            };
                                            if !needle.is_empty()
                                                && !display_name.to_lowercase().contains(&needle)
                                                && !e.name.to_lowercase().contains(&needle)
                                            {
                                                continue;
                                            }
                                            listed.push(VstListRow {
                                                entry: e,
                                                favorite_id: fav_id,
                                                display_name,
                                            });
                                        }
                                    } else {
                                        for f in &self.vst_favorites {
                                            let Some(e) = lookup_vst_entry(&f.path, &by_key, &fallback_entries) else {
                                                continue;
                                            };
                                            let display_name = match f
                                                .name
                                                .as_deref()
                                                .filter(|n| !n.trim().is_empty())
                                            {
                                                Some(n) => format!("{} ({})", e.name, n),
                                                None => e.name.clone(),
                                            };
                                            if !needle.is_empty()
                                                && !display_name.to_lowercase().contains(&needle)
                                                && !e.name.to_lowercase().contains(&needle)
                                            {
                                                continue;
                                            }
                                            listed.push(VstListRow {
                                                entry: e,
                                                favorite_id: Some(f.id.clone()),
                                                display_name,
                                            });
                                        }
                                    }
                                    groups.push((None, String::new(), listed));
                                }
                                VstGroup::Folder => {
                                    let mut map: std::collections::BTreeMap<
                                        String,
                                        (String, Vec<VstListRow>),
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
                                            .push(vst_plain_row(e));
                                    }
                                    for (k, (label, entries)) in map {
                                        groups.push((Some(k), label, entries));
                                    }
                                }
                                VstGroup::Vendor => {
                                    let mut map: std::collections::BTreeMap<
                                        String,
                                        (String, Vec<VstListRow>),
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
                                            .push(vst_plain_row(e));
                                    }
                                    for (k, (label, entries)) in map {
                                        groups.push((Some(k), label, entries));
                                    }
                                }
                                VstGroup::Type => {
                                    let mut map: std::collections::BTreeMap<
                                        String,
                                        (String, Vec<VstListRow>),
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
                                            .push(vst_plain_row(e));
                                    }
                                    for (k, (label, entries)) in map {
                                        groups.push((Some(k), label, entries));
                                    }
                                }
                            }
                            let avail_h = (ui.available_height() - 4.0 * s).max(120.0 * s);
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
                                    ui.spacing_mut().item_spacing.y = 2.0 * s;
                                    for (group_key, label, entries) in &groups {
                                        let collapse_key = group_key.as_ref().map(|k| {
                                            format!("{:?}|{}", self.vst_group, k)
                                        });
                                        let collapsed = collapse_key
                                            .as_ref()
                                            .is_some_and(|k| !self.vst_expanded.contains(k));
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
                                                s,
                                            ) {
                                                toggle_group = Some(k.clone());
                                            }
                                            if collapsed {
                                                continue;
                                            }
                                        }
                                        let indent = if group_key.is_some() {
                                            14.0 * s
                                        } else {
                                            0.0
                                        };
                                        for row in entries {
                                            let e = row.entry;
                                            let favorite = self.vst_is_favorite(&e.path);
                                            let special_group = if matches!(
                                                self.vst_group,
                                                VstGroup::Recent | VstGroup::Favorites
                                            ) {
                                                Some(self.vst_group)
                                            } else {
                                                None
                                            };
                                            if vst_list_row(
                                                ui,
                                                pal,
                                                e,
                                                &row.display_name,
                                                list_enabled
                                                    && loaded_path.as_ref() == Some(&e.path)
                                                    && (self.vst_active_favorite.is_none()
                                                        || row.favorite_id.as_deref()
                                                            == self
                                                                .vst_active_favorite
                                                                .as_deref()),
                                                indent,
                                                badge_w,
                                                list_enabled,
                                                favorite,
                                                row.favorite_id.as_deref(),
                                                special_group,
                                                self.lang,
                                                &mut ctx_collapse_all,
                                                &mut ctx_expand_all,
                                                &mut toggle_favorite,
                                                &mut special_remove,
                                                &mut special_clear,
                                                &mut special_rename,
                                                &mut special_copy,
                                                self.vst_fav_drag.is_some(),
                                                row.favorite_id.is_some()
                                                    && self.vst_fav_drag.as_deref()
                                                        == row.favorite_id.as_deref(),
                                                &mut fav_drag_start,
                                                &mut fav_row_rects,
                                                s,
                                            ) {
                                                pick = Some(match self.vst_group {
                                                    VstGroup::Recent | VstGroup::Favorites => {
                                                        if let Some(id) =
                                                            row.favorite_id.clone()
                                                        {
                                                            VstLoadPick::Favorite(
                                                                e.path.clone(),
                                                                id,
                                                            )
                                                        } else {
                                                            VstLoadPick::Base(e.path.clone())
                                                        }
                                                    }
                                                    _ => VstLoadPick::Fresh(e.path.clone()),
                                                });
                                            }
                                        }
                                    }
                                    if groups
                                        .iter()
                                        .all(|(_, _, entries)| entries.is_empty())
                                    {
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
                                        } else if needle.is_empty()
                                            && self.vst_group == VstGroup::Recent
                                        {
                                            self.lang.pick(
                                                "还没有最近加载过的乐器",
                                                "No recently loaded instruments yet",
                                            )
                                        } else if needle.is_empty()
                                            && self.vst_group == VstGroup::Favorites
                                        {
                                            self.lang.pick(
                                                "还没有收藏的乐器，点击列表右侧 ☆ 收藏",
                                                "No favorite instruments yet — click ☆ on a row to add one",
                                            )
                                        } else {
                                            self.lang
                                                .pick("没有匹配的乐器插件", "No matching instruments")
                                        };
                                        ui.label(
                                            egui::RichText::new(msg).size(11.0 * s).color(pal.dim),
                                        );
                                    }
                                });
                            if let Some(k) = toggle_group {
                                if !self.vst_expanded.remove(&k) {
                                    self.vst_expanded.insert(k);
                                }
                                ui.ctx().request_repaint();
                            }
                            if ctx_collapse_all {
                                self.vst_expanded.clear();
                                ui.ctx().request_repaint();
                            } else if ctx_expand_all {
                                for (group_key, _, _) in &groups {
                                    if let Some(k) = group_key {
                                        self.vst_expanded
                                            .insert(format!("{:?}|{}", self.vst_group, k));
                                    }
                                }
                                ui.ctx().request_repaint();
                            }
                        }
                        VstTab::Settings => {
                            let avail_h = (ui.available_height() - 2.0 * s).max(120.0 * s);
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
                                        ui.add_space(4.0 * s);
                                        ui.label(
                                            egui::RichText::new(
                                                self.lang.pick("正在扫描…", "Scanning…"),
                                            )
                                            .size(11.0 * s)
                                            .color(pal.dim),
                                        );
                                    }
                                    ui.add_space(10.0 * s);
                                    ui.separator();
                                    ui.add_space(6.0 * s);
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
                                    ui.add_space(6.0 * s);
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
                                            .size(11.0 * s)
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
                                                        .size(11.0 * s),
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
                            crate::os::shell::open_dir(&dir);
                        }
                    }
                    if do_browse {
                        if let Some(path) = self.browse_vst_dialog() {
                            pick = Some(VstLoadPick::Fresh(path));
                        }
                    }
                    if let Some((path, fav_id)) = toggle_favorite {
                        self.toggle_vst_favorite(&path, fav_id.as_deref());
                    }
                    let had_special_action =
                        special_remove.is_some() || special_clear || special_copy.is_some();
                    if let Some((path, fav_id)) = special_remove {
                        match self.vst_group {
                            VstGroup::Recent => {
                                self.remove_vst_recent(&path, fav_id.as_deref());
                            }
                            VstGroup::Favorites => {
                                if let Some(id) = fav_id {
                                    self.remove_vst_favorite_by_id(&id);
                                }
                            }
                            _ => {}
                        }
                    }
                    if special_clear {
                        match self.vst_group {
                            VstGroup::Recent => self.clear_vst_recent(),
                            VstGroup::Favorites => self.clear_vst_favorites(),
                            _ => {}
                        }
                    }
                    if let Some(id) = special_copy {
                        let word = self.lang.pick("副本", "copy").to_string();
                        self.copy_vst_favorite(&id, &word);
                    }
                    if had_special_action {
                        ui.ctx().request_repaint();
                    }
                    if let Some(id) = special_rename {
                        if let Some(fav) = self.vst_favorites.iter().find(|f| f.id == id).cloned()
                        {
                            let plugin_name = self
                                .vst_plugins
                                .iter()
                                .find(|e| {
                                    crate::vst::path_key(&e.path)
                                        == crate::vst::path_key(&fav.path)
                                })
                                .map(|e| e.name.clone())
                                .unwrap_or_else(|| {
                                    fav.path
                                        .file_stem()
                                        .map(|s| s.to_string_lossy().to_string())
                                        .unwrap_or_else(|| fav.path.display().to_string())
                                });
                            self.vst_rename_input = fav.name.unwrap_or(plugin_name);
                            self.vst_rename_target = Some(id);
                        }
                    }
                    if let Some(id) = fav_drag_start {
                        self.vst_fav_drag = Some(id);
                        ui.ctx().request_repaint();
                    }
                    if let Some(drag_id) = self.vst_fav_drag.clone() {
                        let (pos, released) = ui.ctx().input(|i| {
                            (i.pointer.hover_pos(), i.pointer.any_released())
                        });
                        if released {
                            if let Some(pos) = pos {
                                let mut target: Option<(String, bool)> = None;
                                for (fid, rect) in &fav_row_rects {
                                    if rect.contains(pos) {
                                        target = Some((fid.clone(), pos.y >= rect.center().y));
                                        break;
                                    }
                                }
                                if let Some((tid, after)) = target {
                                    self.move_vst_favorite(&drag_id, &tid, after);
                                }
                            }
                            self.vst_fav_drag = None;
                            ui.ctx().request_repaint();
                        } else {
                            ui.ctx().request_repaint();
                        }
                    }
                    if let Some(pick) = pick {
                        match pick {
                            VstLoadPick::Fresh(path) => {
                                self.load_vst_path_fresh(&path, true);
                            }
                            VstLoadPick::Base(path) => {
                                self.load_vst_path(&path, true);
                            }
                            VstLoadPick::Favorite(path, id) => {
                                self.load_vst_favorite(&path, &id, true);
                            }
                        }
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
                            .corner_radius(cr(8.0 * s))
                            .inner_margin(egui::Margin::same((14.0 * s).round() as i8)),
                    )
                    .show(ui.ctx(), |ui| {
                        ui.set_width(300.0 * s);
                        ui.label(
                            egui::RichText::new(
                                lang.pick("重置插件配置？", "Reset plugin configuration?"),
                            )
                            .size(14.0 * s)
                            .strong()
                            .color(pal.text),
                        );
                        ui.add_space(6.0 * s);
                        ui.label(
                            egui::RichText::new(lang.pick(
                                "将清除该插件保存的状态并重新加载默认配置，此操作不可撤销。",
                                "This clears the plugin's saved state and reloads its factory defaults. This cannot be undone.",
                            ))
                            .size(11.0 * s)
                            .color(pal.dim),
                        );
                        ui.add_space(12.0 * s);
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
            if let Some(fav_id) = self.vst_rename_target.clone() {
                let Some(fav_path) = self
                    .vst_favorites
                    .iter()
                    .find(|f| f.id == fav_id)
                    .map(|f| f.path.clone())
                else {
                    self.vst_rename_target = None;
                    return;
                };
                let lang = self.lang;
                let pal = self.pal;
                let plugin_name = self
                    .vst_plugins
                    .iter()
                    .find(|e| {
                        crate::vst::path_key(&e.path) == crate::vst::path_key(&fav_path)
                    })
                    .map(|e| e.name.clone())
                    .unwrap_or_else(|| {
                        fav_path
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| fav_path.display().to_string())
                    });
                let mut confirm = false;
                let mut cancel = false;
                let modal = egui::Modal::new(egui::Id::unique("kwpiano-vst-rename-state"))
                    .frame(
                        egui::Frame::NONE
                            .fill(pal.panel)
                            .stroke(Stroke::new(1.0, pal.border))
                            .corner_radius(cr(8.0 * s))
                            .inner_margin(egui::Margin::same((14.0 * s).round() as i8)),
                    )
                    .show(ui.ctx(), |ui| {
                        ui.set_width(320.0 * s);
                        ui.label(
                            egui::RichText::new(lang.pick(
                                "重命名收藏状态",
                                "Rename favorite state",
                            ))
                            .size(14.0 * s)
                            .strong()
                            .color(pal.text),
                        );
                        ui.add_space(6.0 * s);
                        ui.label(
                            egui::RichText::new(format!(
                                "{} · {}",
                                lang.pick("插件", "Plugin"),
                                plugin_name
                            ))
                            .size(11.0 * s)
                            .color(pal.dim),
                        );
                        ui.add_space(6.0 * s);
                        let edit = ui.add(
                            egui::TextEdit::singleline(&mut self.vst_rename_input)
                                .hint_text(lang.pick(
                                    "输入状态名称（留空恢复插件名）",
                                    "State name (empty = plugin name)",
                                ))
                                .desired_width(f32::INFINITY),
                        );
                        if edit.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        {
                            confirm = true;
                        }
                        ui.add_space(12.0 * s);
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui
                                    .button(lang.pick("重命名", "Rename"))
                                    .clicked()
                                {
                                    confirm = true;
                                }
                                if ui.button(lang.pick("取消", "Cancel")).clicked() {
                                    cancel = true;
                                }
                            },
                        );
                    });
                if modal.should_close() || cancel {
                    self.vst_rename_target = None;
                }
                if confirm {
                    let name = self.vst_rename_input.trim().to_string();
                    self.rename_vst_favorite_state(&fav_id, &name);
                    self.vst_rename_target = None;
                    ui.ctx().request_repaint();
                }
            }
        });
        if close_requested {
            self.show_vst = false;
        }
    }
}
