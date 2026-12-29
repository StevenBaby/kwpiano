use super::*;

/// Standard acoustic-piano keybed: 52 white keys × 23.5 mm pitch ≈ 1222 mm
/// wide, visible white-key length 150 mm → width/height ≈ 8.147.
pub(super) const PIANO_KEYBED_ASPECT: f32 = 52.0 * 23.5 / 150.0;
/// Horizontal padding inside the piano card (14 base units each side).
pub(super) const PIANO_CARD_PAD_X_BASE: f32 = 28.0;
/// Vertical overhead inside the piano card: pad_y×2 + strip 6 + gap 8.
pub(super) const PIANO_CARD_OVERHEAD_Y_BASE: f32 = 38.0;
/// Gap used by the default stacked layout (base units).
pub(super) const CARD_GAP_BASE: f32 = 8.0;
/// Default size / limits of the floating staff-notation card (base units).
pub(super) const STAFF_DEFAULT_W: f32 = 720.0;
pub(super) const STAFF_DEFAULT_H: f32 = 220.0;
pub(super) const STAFF_MIN_W: f32 = 420.0;
pub(super) const STAFF_MIN_H: f32 = 160.0;
pub(super) const STAFF_MAX_H: f32 = 520.0;

/// Piano card height (base units) whose inner keybed matches the real ratio.
pub(super) fn piano_card_h_for_w_base(w_base: f32) -> f32 {
    ((w_base - PIANO_CARD_PAD_X_BASE).max(10.0) / PIANO_KEYBED_ASPECT) + PIANO_CARD_OVERHEAD_Y_BASE
}

/// Piano card width (base units) for a given real-ratio card height.
pub(super) fn piano_card_w_for_h_base(h_base: f32) -> f32 {
    ((h_base - PIANO_CARD_OVERHEAD_Y_BASE).max(10.0) * PIANO_KEYBED_ASPECT) + PIANO_CARD_PAD_X_BASE
}

/// Effective main-card geometry in UI base units (relative to the main canvas).
#[derive(Clone, Copy, Debug)]
pub(super) struct CardGeom {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl CardGeom {
    fn to_rect(self, origin: Pos2, s: f32) -> Rect {
        Rect::from_min_size(
            Pos2::new(origin.x + self.x * s, origin.y + self.y * s),
            Vec2::new(self.w * s, self.h * s),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResizeDir {
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl ResizeDir {
    fn left(self) -> bool {
        matches!(self, Self::Left | Self::TopLeft | Self::BottomLeft)
    }
    fn right(self) -> bool {
        matches!(self, Self::Right | Self::TopRight | Self::BottomRight)
    }
    fn top(self) -> bool {
        matches!(self, Self::Top | Self::TopLeft | Self::TopRight)
    }
    fn bottom(self) -> bool {
        matches!(self, Self::Bottom | Self::BottomLeft | Self::BottomRight)
    }
    fn cursor(self) -> egui::CursorIcon {
        match self {
            Self::Left | Self::Right => egui::CursorIcon::ResizeHorizontal,
            Self::Top | Self::Bottom => egui::CursorIcon::ResizeVertical,
            Self::TopLeft | Self::BottomRight => egui::CursorIcon::ResizeNwSe,
            Self::TopRight | Self::BottomLeft => egui::CursorIcon::ResizeNeSw,
        }
    }
    fn id_key(self) -> &'static str {
        match self {
            Self::Left => "l",
            Self::Right => "r",
            Self::Top => "t",
            Self::Bottom => "b",
            Self::TopLeft => "tl",
            Self::TopRight => "tr",
            Self::BottomLeft => "bl",
            Self::BottomRight => "br",
        }
    }
}

impl kwp {
    pub(super) fn card_state(&self, kind: CardKind) -> CardState {
        match kind {
            CardKind::Stage => self.stage_card,
            CardKind::Layout => self.layout_card,
            CardKind::Piano => self.piano_card,
            CardKind::Staff => self.staff_card,
        }
    }

    pub(super) fn card_state_mut(&mut self, kind: CardKind) -> &mut CardState {
        match kind {
            CardKind::Stage => &mut self.stage_card,
            CardKind::Layout => &mut self.layout_card,
            CardKind::Piano => &mut self.piano_card,
            CardKind::Staff => &mut self.staff_card,
        }
    }

    pub(super) fn card_visible(&self, kind: CardKind) -> bool {
        match kind {
            CardKind::Stage => self.show_stage,
            CardKind::Layout => self.show_layout,
            CardKind::Piano => self.show_piano,
            CardKind::Staff => self.show_staff,
        }
    }

    /// Close (hide) a card; it can be restored from Cards → Add card / MCP.
    pub(super) fn close_card(&mut self, kind: CardKind, ctx: &egui::Context) {
        let idx = kind.index();
        self.card_window_open[idx] = false;
        match kind {
            CardKind::Stage => {
                self.show_stage = false;
                crate::config::update(|c| c.show_stage = Some(false));
            }
            CardKind::Layout => {
                self.show_layout = false;
                crate::config::update(|c| c.show_layout = Some(false));
            }
            CardKind::Piano => {
                self.show_piano = false;
                crate::config::update(|c| c.show_piano = Some(false));
            }
            CardKind::Staff => {
                self.show_staff = false;
                crate::config::update(|c| c.show_staff = Some(false));
            }
        }
        self.card_window_dirty = false;
        self.card_window_save_at = None;
        crate::log::log(format!("card: {} closed", kind.key()));
        ctx.request_repaint();
    }

    /// Add/open a card (restores a closed card or brings an open one forward).
    pub(super) fn add_card(&mut self, kind: CardKind, ctx: &egui::Context) {
        let was_visible = self.card_visible(kind);
        let idx = kind.index();
        match kind {
            CardKind::Stage => {
                self.show_stage = true;
                if !was_visible {
                    crate::config::update(|c| c.show_stage = Some(true));
                }
            }
            CardKind::Layout => {
                self.show_layout = true;
                if !was_visible {
                    crate::config::update(|c| c.show_layout = Some(true));
                }
            }
            CardKind::Piano => {
                self.show_piano = true;
                if !was_visible {
                    crate::config::update(|c| c.show_piano = Some(true));
                }
            }
            CardKind::Staff => {
                self.show_staff = true;
                if !was_visible {
                    crate::config::update(|c| c.show_staff = Some(true));
                }
            }
        }
        self.current_card = kind;
        if was_visible {
            if self.card_state(kind).docked {
                self.bring_card_to_front(kind);
            } else {
                ctx.send_viewport_cmd_to(
                    Self::card_viewport_id(kind),
                    egui::ViewportCommand::Focus,
                );
            }
        } else {
            self.card_window_open[idx] = false;
            crate::log::log(format!("card: {} added", kind.key()));
        }
        ctx.request_repaint();
    }

    pub(super) fn bring_card_to_front(&mut self, kind: CardKind) {
        if let Some(pos) = self.card_order.iter().position(|k| *k == kind) {
            self.card_order.copy_within(pos + 1.., pos);
            self.card_order[2] = kind;
        }
    }

    pub(super) fn card_width_base(&self, state: &CardState, avail_base: f32, min_base: f32) -> f32 {
        let avail_base = avail_base.max(1.0);
        let min_base = min_base.min(avail_base);
        state.w.unwrap_or(avail_base).clamp(min_base, avail_base)
    }

    /// Stage/layout effective size in base units. Aspect lock only constrains
    /// user resizing (captured ratio); it keeps default automatic heights until
    /// the ratio was captured.
    pub(super) fn card_dims_base(
        &self,
        state: &CardState,
        avail_base: f32,
        default_h_base: f32,
        min_w: f32,
        min_h: f32,
        max_h: f32,
    ) -> (f32, f32) {
        let w = self.card_width_base(state, avail_base, min_w);
        let mut h = state.h.unwrap_or(default_h_base);
        if state.aspect_lock {
            if let Some(r) = state.aspect.filter(|r| *r > 0.01) {
                if state.w.is_some() && state.h.is_none() {
                    h = w / r;
                } else if state.h.is_some() && state.w.is_none() {
                    h = state.h.unwrap_or(default_h_base);
                }
            }
        }
        (w, h.clamp(min_h, max_h.max(min_h)))
    }

    pub(super) fn piano_dims_base(&self, avail_base: f32) -> (f32, f32) {
        let state = &self.piano_card;
        if !state.aspect_lock {
            let w = self.card_width_base(state, avail_base, PIANO_MIN_W);
            let h = state.h.unwrap_or(PIANO_H).clamp(PIANO_MIN_H, PIANO_MAX_H);
            return (w, h);
        }
        let avail_base = avail_base.max(1.0);
        let min_w = PIANO_MIN_W
            .max(piano_card_w_for_h_base(PIANO_MIN_H))
            .min(avail_base);
        let max_w = avail_base
            .min(piano_card_w_for_h_base(PIANO_MAX_H))
            .max(min_w);
        let w_base = state.w.unwrap_or(avail_base).clamp(min_w, max_w);
        let h_base = piano_card_h_for_w_base(w_base).min(PIANO_MAX_H).max(1.0);
        (w_base, h_base)
    }

    /// Main-docked card geometries in base units for the current canvas size.
    pub(super) fn main_card_geoms(
        &self,
        s: f32,
        avail_w: f32,
        avail_h: f32,
    ) -> [Option<CardGeom>; 4] {
        let avail_base = (avail_w / s).max(1.0);
        let canvas_base = (avail_h / s).max(1.0);
        let mut out = [None; 4];

        // Stage.
        let mut stage_bottom = 0.0;
        if self.show_stage && self.stage_card.docked {
            let (w, h) = self.card_dims_base(
                &self.stage_card,
                avail_base,
                STAGE_H,
                STAGE_MIN_W,
                STAGE_MIN_H,
                STAGE_MAX_H,
            );
            let x = self.stage_card.x.unwrap_or(0.0);
            let y = self.stage_card.y.unwrap_or(0.0);
            out[CardKind::Stage.index()] = Some(CardGeom { x, y, w, h });
            stage_bottom = y + h + CARD_GAP_BASE;
        }

        // Piano size is needed to compute the default layout height.
        let piano_visible = self.show_piano && self.piano_card.docked;
        let piano_dims = if piano_visible {
            Some(self.piano_dims_base(avail_base))
        } else {
            None
        };

        // Layout.
        let mut layout_bottom = stage_bottom;
        if self.show_layout && self.layout_card.docked {
            let reserved = if let Some((_, ph)) = piano_dims {
                CARD_GAP_BASE + ph
            } else {
                0.0
            };
            let default_lh = (canvas_base - stage_bottom - reserved)
                .max(LAYOUT_MIN_H)
                .min(LAYOUT_FIT_H);
            let (w, h) = self.card_dims_base(
                &self.layout_card,
                avail_base,
                default_lh,
                LAYOUT_MIN_W,
                LAYOUT_MIN_H,
                LAYOUT_MAX_H,
            );
            let x = self.layout_card.x.unwrap_or(0.0);
            let y = self.layout_card.y.unwrap_or(stage_bottom);
            out[CardKind::Layout.index()] = Some(CardGeom { x, y, w, h });
            layout_bottom = y + h + CARD_GAP_BASE;
        }

        // Piano: default bottom-aligned in the canvas, but never above the
        // default layout slot.
        if let Some((w, h)) = piano_dims {
            let def_y = (canvas_base - h).max(layout_bottom).max(0.0);
            let x = self.piano_card.x.unwrap_or(0.0);
            let y = self.piano_card.y.unwrap_or(def_y);
            out[CardKind::Piano.index()] = Some(CardGeom { x, y, w, h });
        }

        // Staff notation: compact floating card, centered in the canvas by
        // default so adding it never puts it off-screen.
        if self.show_staff && self.staff_card.docked {
            let staff_avail = if self.staff_card.w.is_some() {
                avail_base
            } else {
                STAFF_DEFAULT_W.min(avail_base)
            };
            let (w, h) = self.card_dims_base(
                &self.staff_card,
                staff_avail,
                STAFF_DEFAULT_H,
                STAFF_MIN_W,
                STAFF_MIN_H,
                STAFF_MAX_H,
            );
            let def_x = ((canvas_base - w) * 0.5).max(0.0);
            let def_y = ((canvas_base - h) * 0.5).max(0.0);
            let x = self.staff_card.x.unwrap_or(def_x);
            let y = self.staff_card.y.unwrap_or(def_y);
            out[CardKind::Staff.index()] = Some(CardGeom { x, y, w, h });
        }
        out
    }

    pub(super) fn card_geom_rect(&self, geom: CardGeom, origin: Pos2, s: f32) -> Rect {
        geom.to_rect(origin, s)
    }

    pub(super) fn persist_card_sizes(&self) {
        let st = self.stage_card;
        let la = self.layout_card;
        let pi = self.piano_card;
        let sf = self.staff_card;
        crate::config::update(|c| {
            c.stage_card_x = st.x;
            c.stage_card_y = st.y;
            c.stage_card_w = st.w;
            c.stage_card_h = st.h;
            c.stage_card_aspect = st.aspect;
            c.stage_aspect_lock = Some(st.aspect_lock);
            c.stage_docked = Some(st.docked);

            c.layout_card_x = la.x;
            c.layout_card_y = la.y;
            c.layout_card_w = la.w;
            c.layout_card_h = la.h;
            c.layout_card_aspect = la.aspect;
            c.layout_aspect_lock = Some(la.aspect_lock);
            c.layout_docked = Some(la.docked);

            c.piano_card_x = pi.x;
            c.piano_card_y = pi.y;
            c.piano_card_w = pi.w;
            c.piano_card_h = pi.h;
            c.piano_card_aspect = pi.aspect;
            c.piano_aspect_lock = Some(pi.aspect_lock);
            c.piano_docked = Some(pi.docked);

            c.staff_card_x = sf.x;
            c.staff_card_y = sf.y;
            c.staff_card_w = sf.w;
            c.staff_card_h = sf.h;
            c.staff_card_aspect = sf.aspect;
            c.staff_aspect_lock = Some(sf.aspect_lock);
            c.staff_docked = Some(sf.docked);
        });
    }

    pub(super) fn reset_card_sizes(&mut self) {
        for kind in CardKind::ALL {
            let state = self.card_state_mut(kind);
            state.x = None;
            state.y = None;
            state.w = None;
            state.h = None;
            state.aspect = None;
        }
        self.persist_card_sizes();
        crate::log::log("cards: sizes/positions reset to defaults");
    }

    pub(super) fn reset_card_size(&mut self, kind: CardKind) {
        let state = self.card_state_mut(kind);
        state.x = None;
        state.y = None;
        state.w = None;
        state.h = None;
        state.aspect = None;
        self.persist_card_sizes();
        crate::log::log(format!("cards: {} size/position reset", kind.key()));
    }

    /// Apply a cards_set MCP patch (flat keys: `{card}_{w,h,x,y,docked,
    /// aspect_lock}`, `reset` = true to reset sizes/positions).
    pub(super) fn apply_card_sizes_json(&mut self, patch_json: &str) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(patch_json) else {
            crate::log::log("cards: bad MCP patch JSON");
            return;
        };
        let Some(obj) = v.as_object() else {
            crate::log::log("cards: MCP patch must be an object");
            return;
        };
        if obj.get("reset").and_then(|x| x.as_bool()).unwrap_or(false) {
            self.reset_card_sizes();
            return;
        }
        let mut changed = false;
        for kind in CardKind::ALL {
            let k = kind.key();
            // Size/position numbers or null.
            for (suffix, field) in [("_w", "w"), ("_h", "h"), ("_x", "x"), ("_y", "y")] {
                let key = format!("{k}{suffix}");
                let Some(value) = obj.get(&key) else {
                    continue;
                };
                let state = self.card_state_mut(kind);
                let slot = match field {
                    "w" => &mut state.w,
                    "h" => &mut state.h,
                    "x" => &mut state.x,
                    _ => &mut state.y,
                };
                if value.is_null() {
                    *slot = None;
                    changed = true;
                } else if let Some(num) = value.as_f64() {
                    let n = num as f32;
                    *slot = Some(if field == "w" {
                        n.clamp(200.0, 4000.0)
                    } else if field == "h" {
                        n.clamp(60.0, 3000.0)
                    } else {
                        n.clamp(-4000.0, 4000.0)
                    });
                    if field == "x" || field == "y" {
                        // Position is explicit.
                    }
                    changed = true;
                }
            }
            for (suffix, field) in [
                ("_docked", "docked"),
                ("_aspect_lock", "aspect_lock"),
                ("_visible", "visible"),
            ] {
                let key = format!("{k}{suffix}");
                if let Some(on) = obj.get(&key).and_then(|x| x.as_bool()) {
                    let state = self.card_state_mut(kind);
                    match field {
                        "docked" => state.docked = on,
                        "visible" => {
                            match kind {
                                CardKind::Stage => {
                                    self.show_stage = on;
                                    crate::config::update(|c| c.show_stage = Some(on));
                                }
                                CardKind::Layout => {
                                    self.show_layout = on;
                                    crate::config::update(|c| c.show_layout = Some(on));
                                }
                                CardKind::Piano => {
                                    self.show_piano = on;
                                    crate::config::update(|c| c.show_piano = Some(on));
                                }
                                CardKind::Staff => {
                                    self.show_staff = on;
                                    crate::config::update(|c| c.show_staff = Some(on));
                                }
                            }
                            self.card_window_open[kind.index()] = false;
                            if on {
                                self.current_card = kind;
                            }
                            crate::log::log(format!("card {} visible: {on} (MCP)", kind.key()));
                        }
                        _ => {
                            if on && !state.aspect_lock {
                                state.aspect = None;
                            }
                            state.aspect_lock = on;
                        }
                    }
                    if field == "docked" {
                        self.card_window_open[kind.index()] = false;
                        if !on {
                            // Freeze current effective size when undocking so
                            // the separate window opens at the same size.
                            let s = self.ui_scale.max(0.01);
                            let canvas = self.last_canvas_size;
                            let geoms = self.main_card_geoms(s, canvas.x, canvas.y);
                            if let Some(g) = geoms[kind.index()] {
                                let st = self.card_state_mut(kind);
                                st.x = Some(g.x);
                                st.y = Some(g.y);
                                st.w = Some(g.w);
                                st.h = Some(g.h);
                                if st.aspect_lock && kind != CardKind::Piano && st.aspect.is_none()
                                {
                                    st.aspect = Some((g.w / g.h).max(0.01));
                                }
                            }
                        }
                    }
                    changed = true;
                }
            }
        }
        if changed {
            self.persist_card_sizes();
            crate::log::log("cards: state updated (MCP)");
        }
    }

    /// Freeze every docked visible card's current geometry so that moving/
    /// resizing one free canvas card never reflows the others.
    fn freeze_main_cards(&mut self, s: f32, canvas_base: Vec2) {
        let geoms = self.main_card_geoms(s, canvas_base.x * s, canvas_base.y * s);
        for kind in CardKind::ALL {
            if let Some(g) = geoms[kind.index()] {
                let st = self.card_state_mut(kind);
                st.x = Some(g.x);
                st.y = Some(g.y);
                st.w = Some(g.w);
                st.h = Some(g.h);
            }
        }
    }

    /// Full main-canvas card interaction: top drag moves position, all four
    /// edges/corners resize, optional aspect-ratio lock constrains the resize.
    pub(super) fn card_resize_handles(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        s: f32,
        kind: CardKind,
        geom: CardGeom,
        canvas_base: Vec2,
    ) {
        let key = kind.key();
        let edge = 6.0 * s;
        let corner = 14.0 * s;
        if rect.width() < corner * 2.0 || rect.height() < corner * 2.0 {
            return;
        }
        let lang = self.lang;

        // ---- Top move handle (inside the top edge, away from the corner
        // resize zones). Stage's top-center/right hosts controls; its move
        // strip stays on the left over the non-interactive tuning text.
        let move_h = 14.0 * s;
        let move_top = rect.top() + edge;
        let move_rect = if kind == CardKind::Stage {
            Rect::from_min_max(
                Pos2::new(rect.left() + edge, move_top),
                Pos2::new(
                    (rect.left() + 222.0 * s).min(rect.right() - corner),
                    move_top + move_h,
                ),
            )
        } else {
            Rect::from_min_max(
                Pos2::new(rect.left() + corner, move_top),
                Pos2::new(rect.right() - corner, move_top + move_h),
            )
        };
        let move_resp = if move_rect.width() > 12.0 * s {
            ui.interact(
                move_rect,
                egui::Id::unique(("kwp-card-move", key)),
                Sense::drag(),
            )
            .on_hover_cursor(egui::CursorIcon::Grab)
            .on_hover_text(lang.pick(
                "拖动顶部移动卡片位置；右键打开卡片菜单",
                "Drag top to move the card; right-click for the card menu",
            ))
        } else {
            ui.interact(
                Rect::NOTHING,
                egui::Id::unique(("kwp-card-move-none", key)),
                Sense::hover(),
            )
        };
        if move_resp.drag_started() {
            self.bring_card_to_front(kind);
            self.current_card = kind;
            self.freeze_main_cards(s, canvas_base);
            ui.data_mut(|d| {
                d.insert_temp(
                    egui::Id::unique(("kwp-card-move-start", key)),
                    [geom.x, geom.y],
                )
            });
        }
        if move_resp.dragged() {
            if let Some(start) =
                ui.data(|d| d.get_temp::<[f32; 2]>(egui::Id::unique(("kwp-card-move-start", key))))
            {
                let d = move_resp.total_drag_delta().unwrap_or(Vec2::ZERO);
                let max_x = (canvas_base.x - geom.w).max(0.0);
                let max_y = (canvas_base.y - geom.h).max(0.0);
                let x = (start[0] + d.x / s).clamp(0.0, max_x);
                let y = (start[1] + d.y / s).clamp(0.0, max_y);
                let state = self.card_state_mut(kind);
                state.x = Some(x);
                state.y = Some(y);
                ui.ctx().request_repaint();
            }
        }
        if move_resp.drag_stopped() {
            self.persist_card_sizes();
        }
        let _ = move_resp.context_menu(|ui| self.card_context_menu(ui, kind));

        // ---- Eight resize zones (four edges + four corners).
        let handle_rects: [(ResizeDir, Rect); 8] = [
            (
                ResizeDir::Left,
                Rect::from_min_max(
                    Pos2::new(rect.left() - 2.0 * s, rect.top() + corner),
                    Pos2::new(rect.left() + edge, rect.bottom() - corner),
                ),
            ),
            (
                ResizeDir::Right,
                Rect::from_min_max(
                    Pos2::new(rect.right() - edge, rect.top() + corner),
                    Pos2::new(rect.right() + 2.0 * s, rect.bottom() - corner),
                ),
            ),
            (
                ResizeDir::Top,
                Rect::from_min_max(
                    Pos2::new(rect.left() + corner, rect.top() - 2.0 * s),
                    Pos2::new(rect.right() - corner, rect.top() + edge),
                ),
            ),
            (
                ResizeDir::Bottom,
                Rect::from_min_max(
                    Pos2::new(rect.left() + corner, rect.bottom() - edge),
                    Pos2::new(rect.right() - corner, rect.bottom() + 2.0 * s),
                ),
            ),
            (
                ResizeDir::TopLeft,
                Rect::from_min_max(
                    Pos2::new(rect.left() - 2.0 * s, rect.top() - 2.0 * s),
                    Pos2::new(rect.left() + corner, rect.top() + corner),
                ),
            ),
            (
                ResizeDir::TopRight,
                Rect::from_min_max(
                    Pos2::new(rect.right() - corner, rect.top() - 2.0 * s),
                    Pos2::new(rect.right() + 2.0 * s, rect.top() + corner),
                ),
            ),
            (
                ResizeDir::BottomLeft,
                Rect::from_min_max(
                    Pos2::new(rect.left() - 2.0 * s, rect.bottom() - corner),
                    Pos2::new(rect.left() + corner, rect.bottom() + 2.0 * s),
                ),
            ),
            (
                ResizeDir::BottomRight,
                Rect::from_min_max(
                    Pos2::new(rect.right() - corner, rect.bottom() - corner),
                    Pos2::new(rect.right() + 2.0 * s, rect.bottom() + 2.0 * s),
                ),
            ),
        ];

        let mut active: Option<(ResizeDir, Vec2)> = None;
        for (dir, hrect) in handle_rects {
            let resp = ui
                .interact(
                    hrect,
                    egui::Id::unique(("kwp-card-resize", key, dir.id_key())),
                    Sense::drag(),
                )
                .on_hover_cursor(dir.cursor());
            if resp.drag_started() {
                self.bring_card_to_front(kind);
                self.current_card = kind;
                self.freeze_main_cards(s, canvas_base);
                let start_id = egui::Id::unique(("kwp-card-resize-start", key));
                ui.data_mut(|d| d.insert_temp(start_id, [geom.x, geom.y, geom.w, geom.h]));
                let state = self.card_state_mut(kind);
                if state.aspect_lock && kind != CardKind::Piano && state.aspect.is_none() {
                    state.aspect = Some((geom.w / geom.h.max(1.0)).max(0.01));
                }
            }
            if resp.dragged() {
                active = Some((dir, resp.total_drag_delta().unwrap_or(Vec2::ZERO)));
            }
            if resp.drag_stopped() {
                self.persist_card_sizes();
            }
        }

        if let Some((dir, delta)) = active {
            let start_id = egui::Id::unique(("kwp-card-resize-start", key));
            if let Some(start) = ui.data(|d| d.get_temp::<[f32; 4]>(start_id)) {
                let start_geom = CardGeom {
                    x: start[0],
                    y: start[1],
                    w: start[2],
                    h: start[3],
                };
                let dx = delta.x / s;
                let dy = delta.y / s;
                let lock = self.card_state(kind).aspect_lock;
                let aspect = self.card_state(kind).aspect;
                let min_w = match kind {
                    CardKind::Stage => STAGE_MIN_W,
                    CardKind::Layout => LAYOUT_MIN_W,
                    CardKind::Piano if !lock => PIANO_MIN_W,
                    CardKind::Piano => 0.0, // handled below
                    CardKind::Staff => STAFF_MIN_W,
                };
                let min_h = match kind {
                    CardKind::Stage => STAGE_MIN_H,
                    CardKind::Layout => LAYOUT_MIN_H,
                    CardKind::Piano => PIANO_MIN_H,
                    CardKind::Staff => STAFF_MIN_H,
                };
                let max_h = match kind {
                    CardKind::Stage => STAGE_MAX_H,
                    CardKind::Layout => LAYOUT_MAX_H,
                    CardKind::Piano => PIANO_MAX_H,
                    CardKind::Staff => STAFF_MAX_H,
                };
                let max_w_pos = if dir.left() {
                    start_geom.x + start_geom.w
                } else {
                    canvas_base.x - start_geom.x
                }
                .max(1.0);
                let max_h_pos = if dir.top() {
                    start_geom.y + start_geom.h
                } else {
                    canvas_base.y - start_geom.y
                }
                .max(1.0);
                let has_h = dir.left() || dir.right();
                let has_v = dir.top() || dir.bottom();

                let (new_w, mut new_h);
                if kind == CardKind::Piano && lock {
                    // Keybed-locked piano: outer padding makes the relation
                    // affine rather than a constant outer ratio.
                    let min_w_p = PIANO_MIN_W.max(piano_card_w_for_h_base(PIANO_MIN_H));
                    let max_h_allowed = max_h.min(max_h_pos);
                    let max_w_allowed = max_w_pos.min(piano_card_w_for_h_base(max_h_allowed));
                    let min_w_allowed = min_w_p.min(max_w_allowed).max(1.0);
                    let min_h_allowed = piano_card_h_for_w_base(min_w_allowed)
                        .max(min_h)
                        .min(max_h_allowed.max(min_h));
                    let want_w = if dir.left() {
                        start_geom.w - dx
                    } else if dir.right() {
                        start_geom.w + dx
                    } else {
                        start_geom.w
                    };
                    let want_h = if dir.top() {
                        start_geom.h - dy
                    } else if dir.bottom() {
                        start_geom.h + dy
                    } else {
                        start_geom.h
                    };
                    let use_width = if has_h && has_v {
                        (want_w / start_geom.w.max(1.0) - 1.0).abs()
                            >= (want_h / start_geom.h.max(1.0) - 1.0).abs()
                    } else {
                        has_h
                    };
                    if use_width {
                        new_w = want_w.clamp(min_w_allowed, max_w_allowed);
                        new_h = piano_card_h_for_w_base(new_w)
                            .clamp(min_h_allowed, max_h_allowed.max(min_h_allowed));
                    } else {
                        new_h = want_h.clamp(min_h_allowed, max_h_allowed.max(min_h_allowed));
                        new_w = piano_card_w_for_h_base(new_h).clamp(min_w_allowed, max_w_allowed);
                        new_h = piano_card_h_for_w_base(new_w);
                    }
                } else if lock && kind != CardKind::Piano {
                    let r = aspect.unwrap_or((start_geom.w / start_geom.h.max(1.0)).max(0.01));
                    let want_w = if dir.left() {
                        start_geom.w - dx
                    } else if dir.right() {
                        start_geom.w + dx
                    } else {
                        start_geom.w
                    };
                    let want_h = if dir.top() {
                        start_geom.h - dy
                    } else if dir.bottom() {
                        start_geom.h + dy
                    } else {
                        start_geom.h
                    };
                    let use_width = if has_h && has_v {
                        (want_w / start_geom.w.max(1.0) - 1.0).abs()
                            >= (want_h / start_geom.h.max(1.0) - 1.0).abs()
                    } else {
                        has_h
                    };
                    if use_width {
                        let lo = min_w.max(min_h * r);
                        let hi = max_w_pos.min(max_h_pos.min(max_h).max(min_h) * r);
                        new_w = want_w.clamp(lo, hi.max(lo));
                        new_h = new_w / r;
                    } else {
                        let lo = min_h.max(min_w / r);
                        let hi = max_h_pos.min(max_h).max(min_h).min(max_w_pos / r);
                        new_h = want_h.clamp(lo, hi.max(lo));
                        new_w = new_h * r;
                    }
                } else {
                    let want_w = if dir.left() {
                        start_geom.w - dx
                    } else if dir.right() {
                        start_geom.w + dx
                    } else {
                        start_geom.w
                    };
                    let want_h = if dir.top() {
                        start_geom.h - dy
                    } else if dir.bottom() {
                        start_geom.h + dy
                    } else {
                        start_geom.h
                    };
                    if has_h {
                        new_w = want_w.clamp(min_w.min(max_w_pos), max_w_pos);
                    } else {
                        new_w = start_geom.w;
                    }
                    if has_v {
                        new_h = want_h.clamp(min_h.min(max_h_pos.min(max_h)), max_h_pos.min(max_h));
                    } else {
                        new_h = start_geom.h;
                    }
                }

                let x = if dir.left() {
                    (start_geom.x + start_geom.w - new_w).max(0.0)
                } else {
                    start_geom.x
                };
                let y = if dir.top() {
                    (start_geom.y + start_geom.h - new_h).max(0.0)
                } else {
                    start_geom.y
                };
                let state = self.card_state_mut(kind);
                state.x = Some(x);
                state.y = Some(y);
                state.w = Some(new_w);
                state.h = Some(new_h);
                ui.ctx().request_repaint();
            }
        }

        // ---- Visible affordances: move grip dots + bottom-right corner lines.
        let pal = self.pal;
        let hovered_move = move_resp.hovered() || move_resp.dragged();
        let move_col = if hovered_move { pal.text } else { pal.dim };
        let p = ui.painter();
        let gx = move_rect.left().min(rect.right() - 16.0 * s) + 3.0 * s;
        let gy = move_rect.center().y;
        for i in 0..3 {
            p.circle_filled(
                Pos2::new(gx + i as f32 * 3.4 * s, gy),
                1.0 * s,
                rgba(move_col, if hovered_move { 190 } else { 90 }),
            );
        }
        let hovered_resize = active.is_some();
        let (col, alpha) = if hovered_resize {
            (pal.accent, 220u8)
        } else {
            (pal.dim, 80u8)
        };
        for i in 0..3 {
            let off = (4.0 + i as f32 * 3.2) * s;
            p.line_segment(
                [
                    Pos2::new(rect.right() - off, rect.bottom() - 4.0 * s),
                    Pos2::new(rect.right() - 4.0 * s, rect.bottom() - off),
                ],
                Stroke::new(1.0 * s, rgba(col, alpha)),
            );
        }
    }
}
