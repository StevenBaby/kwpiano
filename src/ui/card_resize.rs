use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CardKind {
    Stage,
    Layout,
    Piano,
}

impl CardKind {
    fn key(self) -> &'static str {
        match self {
            Self::Stage => "stage",
            Self::Layout => "layout",
            Self::Piano => "piano",
        }
    }
}

impl kwp {
    fn card_size(&self, kind: CardKind) -> CardSize {
        match kind {
            CardKind::Stage => self.stage_card_size,
            CardKind::Layout => self.layout_card_size,
            CardKind::Piano => self.piano_card_size,
        }
    }

    fn card_size_mut(&mut self, kind: CardKind) -> &mut CardSize {
        match kind {
            CardKind::Stage => &mut self.stage_card_size,
            CardKind::Layout => &mut self.layout_card_size,
            CardKind::Piano => &mut self.piano_card_size,
        }
    }

    /// Effective card width in egui points. None width means full content
    /// width; stored widths use UI base units (scaled by `s`).
    pub(super) fn card_width(&self, kind: CardKind, s: f32, avail_w: f32, min_base: f32) -> f32 {
        let avail_base = (avail_w / s).max(1.0);
        let min_base = min_base.min(avail_base);
        let base = self
            .card_size(kind)
            .w
            .unwrap_or(avail_base)
            .clamp(min_base, avail_base);
        base * s
    }

    /// Effective card height in egui points.
    pub(super) fn card_height(
        &self,
        kind: CardKind,
        default_base: f32,
        min_base: f32,
        max_base: f32,
        s: f32,
    ) -> f32 {
        let base = self
            .card_size(kind)
            .h
            .unwrap_or(default_base)
            .clamp(min_base, max_base.max(min_base));
        base * s
    }

    pub(super) fn persist_card_sizes(&self) {
        let stage = self.stage_card_size;
        let layout = self.layout_card_size;
        let piano = self.piano_card_size;
        crate::config::update(|c| {
            c.stage_card_w = stage.w;
            c.stage_card_h = stage.h;
            c.layout_card_w = layout.w;
            c.layout_card_h = layout.h;
            c.piano_card_w = piano.w;
            c.piano_card_h = piano.h;
        });
    }

    pub(super) fn reset_card_sizes(&mut self) {
        self.stage_card_size = CardSize::default();
        self.layout_card_size = CardSize::default();
        self.piano_card_size = CardSize::default();
        self.persist_card_sizes();
        crate::log::log("cards: sizes reset to defaults");
    }

    fn reset_card_size(&mut self, kind: CardKind) {
        *self.card_size_mut(kind) = CardSize::default();
        self.persist_card_sizes();
        crate::log::log(format!("cards: {} size reset", kind.key()));
    }

    /// Apply a cards_set MCP patch (flat keys: `stage_w`, `stage_h`,
    /// `layout_w`, `layout_h`, `piano_w`, `piano_h`, `reset`).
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
        for (key, kind) in [
            ("stage", CardKind::Stage),
            ("layout", CardKind::Layout),
            ("piano", CardKind::Piano),
        ] {
            for (suffix, is_w) in [("_w", true), ("_h", false)] {
                let field = format!("{key}{suffix}");
                let Some(value) = obj.get(&field) else {
                    continue;
                };
                let target = self.card_size_mut(kind);
                if value.is_null() {
                    if is_w {
                        target.w = None;
                    } else {
                        target.h = None;
                    }
                    changed = true;
                } else if let Some(num) = value.as_f64() {
                    let n = num as f32;
                    if is_w {
                        target.w = Some(n.clamp(200.0, 4000.0));
                    } else {
                        target.h = Some(n.clamp(60.0, 3000.0));
                    }
                    changed = true;
                }
            }
        }
        if changed {
            self.persist_card_sizes();
            crate::log::log("cards: sizes updated (MCP)");
        }
    }

    /// Draw resize handles for one main card: right edge = width, bottom edge
    /// = height, bottom-right corner = both (double-click corner resets).
    pub(super) fn card_resize_handles(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        s: f32,
        kind: CardKind,
        avail_w: f32,
        min_w_base: f32,
        min_h_base: f32,
        max_h_base: f32,
    ) {
        let key = kind.key();
        let edge = 7.0 * s;
        let corner = 15.0 * s;
        if rect.width() < corner * 2.0 || rect.height() < corner * 2.0 {
            return;
        }
        let right_rect = Rect::from_min_max(
            Pos2::new(rect.right() - edge, rect.top() + corner),
            Pos2::new(rect.right() + 2.0 * s, rect.bottom() - corner),
        );
        let bottom_rect = Rect::from_min_max(
            Pos2::new(rect.left() + corner, rect.bottom() - edge),
            Pos2::new(rect.right() - corner, rect.bottom() + 2.0 * s),
        );
        let corner_rect = Rect::from_min_max(
            Pos2::new(rect.right() - corner, rect.bottom() - corner),
            Pos2::new(rect.right() + 2.0 * s, rect.bottom() + 2.0 * s),
        );
        let lang = self.lang;
        let right_resp = ui
            .interact(
                right_rect,
                egui::Id::unique(("kwp-card-resize-r", key)),
                Sense::drag(),
            )
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
            .on_hover_text(lang.pick("拖动调整卡片宽度", "Drag to resize card width"));
        let bottom_resp = ui
            .interact(
                bottom_rect,
                egui::Id::unique(("kwp-card-resize-b", key)),
                Sense::drag(),
            )
            .on_hover_cursor(egui::CursorIcon::ResizeVertical)
            .on_hover_text(lang.pick("拖动调整卡片高度", "Drag to resize card height"));
        let corner_resp = ui
            .interact(
                corner_rect,
                egui::Id::unique(("kwp-card-resize-br", key)),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(egui::CursorIcon::ResizeNwSe)
            .on_hover_text(lang.pick(
                "拖动调整卡片宽高；双击恢复默认",
                "Drag to resize card width/height; double-click to reset",
            ));

        let start_id = egui::Id::unique(("kwp-card-drag-start", key));
        if right_resp.drag_started() || bottom_resp.drag_started() || corner_resp.drag_started() {
            let size = self.card_size(kind);
            let start = [
                size.w.unwrap_or(rect.width() / s),
                size.h.unwrap_or(rect.height() / s),
            ];
            ui.data_mut(|d| d.insert_temp(start_id, start));
        }

        let drag_w = right_resp.dragged() || corner_resp.dragged();
        let drag_h = bottom_resp.dragged() || corner_resp.dragged();
        if drag_w || drag_h {
            let start = ui.data(|d| d.get_temp::<[f32; 2]>(start_id));
            if let Some(start) = start {
                let avail_base = (avail_w / s).max(1.0);
                let min_w = min_w_base.min(avail_base);
                let mut size = self.card_size(kind);
                if drag_w {
                    let dx = if right_resp.dragged() {
                        right_resp.total_drag_delta().map(|v| v.x).unwrap_or(0.0)
                    } else {
                        corner_resp.total_drag_delta().map(|v| v.x).unwrap_or(0.0)
                    };
                    size.w = Some((start[0] + dx / s).clamp(min_w, avail_base));
                }
                if drag_h {
                    let dy = if bottom_resp.dragged() {
                        bottom_resp.total_drag_delta().map(|v| v.y).unwrap_or(0.0)
                    } else {
                        corner_resp.total_drag_delta().map(|v| v.y).unwrap_or(0.0)
                    };
                    size.h =
                        Some((start[1] + dy / s).clamp(min_h_base, max_h_base.max(min_h_base)));
                }
                *self.card_size_mut(kind) = size;
                ui.ctx().request_repaint();
            }
        }

        if corner_resp.double_clicked() {
            self.reset_card_size(kind);
            ui.ctx().request_repaint();
        }
        if right_resp.drag_stopped() || bottom_resp.drag_stopped() || corner_resp.drag_stopped() {
            self.persist_card_sizes();
        }

        // Subtle bottom-right grip indicator.
        let active = right_resp.dragged() || bottom_resp.dragged() || corner_resp.dragged();
        let hovered = right_resp.hovered() || bottom_resp.hovered() || corner_resp.hovered();
        let pal = self.pal;
        let (col, alpha) = if active {
            (pal.accent, 220u8)
        } else if hovered {
            (pal.text, 150u8)
        } else {
            (pal.dim, 80u8)
        };
        let p = ui.painter();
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
