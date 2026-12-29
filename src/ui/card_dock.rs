use super::card_resize::{
    STAFF_DEFAULT_H, STAFF_DEFAULT_W, STAFF_MAX_H, STAFF_MIN_H, STAFF_MIN_W,
    piano_card_h_for_w_base, piano_card_w_for_h_base,
};
use super::*;

impl kwp {
    /// Title for an undocked card's OS window.
    pub(super) fn card_window_title(&self, kind: CardKind) -> &'static str {
        match kind {
            CardKind::Stage => self.lang.pick("演奏卡片", "Performance card"),
            CardKind::Layout => self.lang.pick("电脑键盘布局", "Keyboard layout"),
            CardKind::Piano => self.lang.pick("钢琴键盘", "Piano keyboard"),
            CardKind::Staff => self.lang.pick("五线谱", "Staff notation"),
        }
    }

    /// Topmost docked card under a screen-space pointer position.
    pub(super) fn main_card_at(&self, pos: Pos2) -> Option<CardKind> {
        let order = self.card_order;
        for kind in order.iter().rev() {
            if self.card_rects[kind.index()].contains(pos) {
                return Some(*kind);
            }
        }
        None
    }

    /// Default/determined size of an undocked card in base units.
    pub(super) fn card_window_dims_base(&self, kind: CardKind) -> (f32, f32) {
        // Preserve stored widths above the main canvas width (manual scale /
        // pasted configs); only fall back to the canonical 1208 width when no
        // width was frozen.
        let avail = if self.card_state(kind).w.is_some() {
            4000.0
        } else {
            1208.0
        };
        match kind {
            CardKind::Stage => self.card_dims_base(
                &self.stage_card,
                avail,
                STAGE_H,
                STAGE_MIN_W,
                STAGE_MIN_H,
                STAGE_MAX_H,
            ),
            CardKind::Layout => self.card_dims_base(
                &self.layout_card,
                avail,
                LAYOUT_FIT_H,
                LAYOUT_MIN_W,
                LAYOUT_MIN_H,
                LAYOUT_MAX_H,
            ),
            CardKind::Piano => self.piano_dims_base(avail),
            CardKind::Staff => {
                let staff_avail = if self.staff_card.w.is_some() {
                    4000.0
                } else {
                    STAFF_DEFAULT_W.min(1208.0)
                };
                self.card_dims_base(
                    &self.staff_card,
                    staff_avail,
                    STAFF_DEFAULT_H,
                    STAFF_MIN_W,
                    STAFF_MIN_H,
                    STAFF_MAX_H,
                )
            }
        }
    }

    pub(super) fn card_viewport_id(kind: CardKind) -> egui::ViewportId {
        match kind {
            CardKind::Stage => egui::ViewportId::from_hash_of("kwpiano-card-stage"),
            CardKind::Layout => egui::ViewportId::from_hash_of("kwpiano-card-layout"),
            CardKind::Piano => egui::ViewportId::from_hash_of("kwpiano-card-piano"),
            CardKind::Staff => egui::ViewportId::from_hash_of("kwpiano-card-staff"),
        }
    }

    /// Pop a docked card out into its own OS window, freezing its current
    /// geometry so the window opens at the same size.
    pub(super) fn undock_card(&mut self, kind: CardKind, ctx: &egui::Context) {
        if !self.card_state(kind).docked {
            return;
        }
        let idx = kind.index();
        let s = self.ui_scale.max(0.01);
        let canvas = self.last_canvas_size;
        let geoms = self.main_card_geoms(s, canvas.x, canvas.y);
        if let Some(g) = geoms[idx] {
            let st = self.card_state_mut(kind);
            st.x = Some(g.x);
            st.y = Some(g.y);
            st.w = Some(g.w);
            st.h = Some(g.h);
            if st.aspect_lock && kind != CardKind::Piano && st.aspect.is_none() {
                st.aspect = Some((g.w / g.h.max(1.0)).max(0.01));
            }
        }
        let st = self.card_state_mut(kind);
        st.docked = false;
        self.card_window_open[idx] = false;
        self.card_window_dirty = false;
        self.card_window_save_at = None;
        self.persist_card_sizes();
        crate::log::log(format!(
            "card: {} popped out to separate window",
            kind.key()
        ));
        ctx.request_repaint();
    }

    /// Dock an undocked card back into the main canvas.
    pub(super) fn dock_card(&mut self, kind: CardKind, ctx: &egui::Context) {
        if self.card_state(kind).docked {
            return;
        }
        let idx = kind.index();
        let st = self.card_state_mut(kind);
        st.docked = true;
        self.card_window_open[idx] = false;
        self.card_window_dirty = false;
        self.card_window_save_at = None;
        self.persist_card_sizes();
        crate::log::log(format!("card: {} docked into main window", kind.key()));
        ctx.request_repaint();
    }

    /// Per-card right-click menu (each card configures itself).
    pub(super) fn card_context_menu(&mut self, ui: &mut egui::Ui, kind: CardKind) {
        let lang = self.lang;
        ui.label(egui::RichText::new(self.card_window_title(kind)).strong());
        ui.separator();

        let st = self.card_state(kind);
        let mut lock = st.aspect_lock;
        if ui
            .checkbox(
                &mut lock,
                lang.pick("保持宽高比", "Lock aspect ratio"),
            )
            .on_hover_text(lang.pick(
                "拖动卡片四边/四角缩放时保持当前宽高比（钢琴按真实琴键比例）",
                "Keep the current aspect ratio while resizing from any edge/corner (piano uses the real keybed ratio)",
            ))
            .changed()
        {
            let state = self.card_state_mut(kind);
            state.aspect_lock = lock;
            if lock {
                state.aspect = None;
            }
            self.persist_card_sizes();
            crate::log::log(format!("card {} aspect lock: {lock}", kind.key()));
            ui.ctx().request_repaint();
        }

        if st.docked {
            if ui
                .button(lang.pick("弹出为独立窗口", "Open in separate window"))
                .clicked()
            {
                let ctx = ui.ctx().clone();
                self.undock_card(kind, &ctx);
                ui.close();
            }
        } else if ui
            .button(lang.pick("停靠到主界面", "Dock into main window"))
            .clicked()
        {
            let ctx = ui.ctx().clone();
            self.dock_card(kind, &ctx);
            ui.close();
        }

        ui.separator();
        if ui
            .button(lang.pick("重置大小和位置", "Reset size && position"))
            .clicked()
        {
            let ctx = ui.ctx().clone();
            let was_docked = self.card_state(kind).docked;
            self.reset_card_size(kind);
            if !was_docked {
                let (wb, hb) = self.card_window_dims_base(kind);
                let s = self.ui_scale.max(0.01);
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(wb * s, hb * s)));
            }
            ui.close();
        }
        ui.separator();
        if ui.button(lang.pick("关闭卡片", "Close card")).clicked() {
            let ctx = ui.ctx().clone();
            self.close_card(kind, &ctx);
            ui.close();
        }
    }

    /// Keep an undocked card's stored size in sync with native OS resizing,
    /// enforcing the per-card aspect lock when enabled.
    fn sync_card_window_size(&mut self, ctx: &egui::Context, kind: CardKind, inner: Vec2, s: f32) {
        if inner.x < 20.0 || inner.y < 20.0 {
            return;
        }
        let (old_w, old_h) = self.card_window_dims_base(kind);
        let new_w = (inner.x / s).max(1.0);
        let new_h = (inner.y / s).max(1.0);
        if (new_w - old_w).abs() < 0.75 && (new_h - old_h).abs() < 0.75 {
            return;
        }
        let lock = self.card_state(kind).aspect_lock;
        let mut out_w = new_w;
        let mut out_h = new_h;
        let mut send = false;
        if lock {
            let rel_w = (new_w / old_w.max(1.0) - 1.0).abs();
            let rel_h = (new_h / old_h.max(1.0) - 1.0).abs();
            let use_w = rel_w >= rel_h;
            if kind == CardKind::Piano {
                let min_w = PIANO_MIN_W.max(piano_card_w_for_h_base(PIANO_MIN_H));
                let max_w = piano_card_w_for_h_base(PIANO_MAX_H);
                if use_w {
                    out_w = new_w.clamp(min_w, max_w);
                    out_h = piano_card_h_for_w_base(out_w).clamp(PIANO_MIN_H, PIANO_MAX_H);
                } else {
                    out_h = new_h.clamp(PIANO_MIN_H, PIANO_MAX_H);
                    out_w = piano_card_w_for_h_base(out_h).clamp(min_w, max_w);
                    out_h = piano_card_h_for_w_base(out_w);
                }
            } else {
                let state = self.card_state(kind);
                let r = state.aspect.unwrap_or((old_w / old_h.max(1.0)).max(0.01));
                if state.aspect.is_none() {
                    self.card_state_mut(kind).aspect = Some(r);
                }
                let (min_w, min_h, max_h) = match kind {
                    CardKind::Stage => (STAGE_MIN_W, STAGE_MIN_H, STAGE_MAX_H),
                    CardKind::Layout => (LAYOUT_MIN_W, LAYOUT_MIN_H, LAYOUT_MAX_H),
                    CardKind::Piano => unreachable!(),
                    CardKind::Staff => (STAFF_MIN_W, STAFF_MIN_H, STAFF_MAX_H),
                };
                if use_w {
                    out_w = new_w.clamp(min_w, max_w_for_card(kind));
                    out_h = (out_w / r).clamp(min_h, max_h);
                    out_w = out_h * r;
                } else {
                    out_h = new_h.clamp(min_h, max_h);
                    out_w = (out_h * r).clamp(min_w, max_w_for_card(kind));
                    out_h = out_w / r;
                }
            }
            send = (out_w - new_w).abs() > 0.01 || (out_h - new_h).abs() > 0.01;
        }
        let state = self.card_state_mut(kind);
        state.w = Some(out_w);
        state.h = Some(out_h);
        if send {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                out_w * s,
                out_h * s,
            )));
        }
        self.card_window_dirty = true;
        self.card_window_save_at = Some(Instant::now() + Duration::from_millis(450));
    }

    /// Body of an undocked card's independent OS window.
    pub(super) fn card_window_ui(&mut self, ui: &mut egui::Ui, kind: CardKind) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dock_card(kind, &ctx);
            return;
        }
        let s = self.ui_scale.max(0.01);
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, self.pal.bg);

        // Sync native window resizing into the card's stored size (and snap
        // back to the locked aspect ratio when needed).
        let inner = ctx
            .input(|i| i.viewport().inner_rect.map(|r| (r.width(), r.height())))
            .map(|(w, h)| Vec2::new(w, h))
            .unwrap_or_else(|| full.size());
        self.sync_card_window_size(&ctx, kind, inner, s);

        // Background right-click menu for this card.
        let bg = ui.interact(
            full,
            egui::Id::unique(("kwp-card-window-bg", kind.key())),
            Sense::click(),
        );
        let _ = bg.context_menu(|ui| self.card_context_menu(ui, kind));

        let snap = self.card_window_snap;
        match kind {
            CardKind::Stage => self.paint_stage(ui, s, &snap, 1.0 / 60.0, full),
            CardKind::Layout => self.paint_layout(ui, s, full),
            CardKind::Piano => self.paint_piano(ui, s, &snap, full),
            CardKind::Staff => self.paint_staff_card(ui, s, &snap, full),
        }

        // Top strip: drag moves the OS window; right-click opens the card menu.
        let top = Rect::from_min_max(
            full.min,
            Pos2::new(full.right(), (full.top() + 6.0 * s).min(full.bottom())),
        );
        let top_resp = ui
            .interact(
                top,
                egui::Id::unique(("kwp-card-window-top", kind.key())),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(egui::CursorIcon::Grab)
            .on_hover_text(self.lang.pick(
                "拖动顶部移动窗口；右键打开卡片菜单",
                "Drag top to move the window; right-click for the card menu",
            ));
        if top_resp.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let _ = top_resp.context_menu(|ui| self.card_context_menu(ui, kind));
    }

    /// Open/update OS viewports for all undocked cards. Called once per main
    /// update pass.
    pub(super) fn card_windows(&mut self, ctx: &egui::Context) {
        let s = self.ui_scale.max(0.01);
        for kind in CardKind::ALL {
            let idx = kind.index();
            let state = self.card_state(kind);
            if state.docked || !self.card_visible(kind) {
                if state.docked {
                    self.card_window_open[idx] = false;
                }
                continue;
            }
            let (wb, hb) = self.card_window_dims_base(kind);
            let w = wb * s;
            let h = hb * s;
            let title = format!("kwpiano · {}", self.card_window_title(kind));
            let (min_w, min_h) = match kind {
                CardKind::Stage => (STAGE_MIN_W, STAGE_MIN_H),
                CardKind::Layout => (LAYOUT_MIN_W, LAYOUT_MIN_H),
                CardKind::Piano => (PIANO_MIN_W, PIANO_MIN_H),
                CardKind::Staff => (STAFF_MIN_W, STAFF_MIN_H),
            };
            let mut builder = egui::ViewportBuilder::default()
                .with_title(title)
                .with_icon(app_icon())
                .with_transparent(false)
                .with_inner_size([w, h])
                .with_min_inner_size([min_w * s, min_h * s]);
            if !self.card_window_open[idx] {
                self.card_window_open[idx] = true;
                if let Some(pos) = centered_viewport_pos(ctx, w, h) {
                    builder = builder.with_position(pos);
                }
            }
            let vid = Self::card_viewport_id(kind);
            ctx.show_viewport_deferred(vid, builder, move |ui, _class| {
                crate::ui::app_ptr::with_app(|app| app.card_window_ui(ui, kind));
            });
        }
        if self.card_window_dirty
            && self
                .card_window_save_at
                .is_some_and(|t| Instant::now() >= t)
        {
            self.card_window_dirty = false;
            self.card_window_save_at = None;
            self.persist_card_sizes();
        }
    }
}

fn max_w_for_card(kind: CardKind) -> f32 {
    match kind {
        CardKind::Stage => 4000.0,
        CardKind::Layout => 4000.0,
        CardKind::Piano => 4000.0,
        CardKind::Staff => 4000.0,
    }
}
