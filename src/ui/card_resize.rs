use super::*;

/// Standard acoustic-piano keybed: 52 white keys × 23.5 mm pitch ≈ 1222 mm
/// wide, visible white-key length 150 mm → width/height ≈ 8.147.
pub(super) const PIANO_KEYBED_ASPECT: f32 = 52.0 * 23.5 / 150.0;
/// Horizontal padding inside the piano card (14 base units each side).
pub(super) const PIANO_CARD_PAD_X_BASE: f32 = 28.0;
/// Vertical overhead inside the piano card: pad_y×2 + strip 6 + gap 8.
pub(super) const PIANO_CARD_OVERHEAD_Y_BASE: f32 = 38.0;

/// Piano card height (base units) whose inner keybed matches the real ratio.
pub(super) fn piano_card_h_for_w_base(w_base: f32) -> f32 {
    ((w_base - PIANO_CARD_PAD_X_BASE).max(10.0) / PIANO_KEYBED_ASPECT) + PIANO_CARD_OVERHEAD_Y_BASE
}

/// Piano card width (base units) for a given real-ratio card height.
pub(super) fn piano_card_w_for_h_base(h_base: f32) -> f32 {
    ((h_base - PIANO_CARD_OVERHEAD_Y_BASE).max(10.0) * PIANO_KEYBED_ASPECT) + PIANO_CARD_PAD_X_BASE
}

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

    /// Effective piano card size in points, honoring the optional real-piano
    /// keybed aspect lock. When locked, height follows width (and width is
    /// clamped so the keybed stays between the height limits).
    pub(super) fn piano_card_effective_size(&self, s: f32, avail_w: f32) -> (f32, f32) {
        if !self.piano_aspect_lock {
            return (
                self.card_width(CardKind::Piano, s, avail_w, PIANO_MIN_W),
                self.card_height(CardKind::Piano, PIANO_H, PIANO_MIN_H, PIANO_MAX_H, s),
            );
        }
        let avail_base = (avail_w / s).max(1.0);
        let min_w = PIANO_MIN_W.max(piano_card_w_for_h_base(PIANO_MIN_H));
        let min_w = min_w.min(avail_base);
        let max_w = avail_base
            .min(piano_card_w_for_h_base(PIANO_MAX_H))
            .max(min_w);
        let w_base = self
            .piano_card_size
            .w
            .unwrap_or(avail_base)
            .clamp(min_w, max_w);
        let h_base = piano_card_h_for_w_base(w_base).min(PIANO_MAX_H).max(1.0);
        (w_base * s, h_base * s)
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
                let mut size = self.card_size(kind);
                let piano_locked = kind == CardKind::Piano && self.piano_aspect_lock;
                if piano_locked {
                    let min_w = min_w_base
                        .max(piano_card_w_for_h_base(min_h_base))
                        .min(avail_base);
                    let max_w = avail_base
                        .min(piano_card_w_for_h_base(max_h_base))
                        .max(min_w);
                    let dx = if right_resp.dragged() {
                        right_resp.total_drag_delta().map(|v| v.x).unwrap_or(0.0)
                    } else {
                        corner_resp.total_drag_delta().map(|v| v.x).unwrap_or(0.0)
                    };
                    let dy = if bottom_resp.dragged() {
                        bottom_resp.total_drag_delta().map(|v| v.y).unwrap_or(0.0)
                    } else {
                        corner_resp.total_drag_delta().map(|v| v.y).unwrap_or(0.0)
                    };
                    let use_width = if drag_w && drag_h {
                        dx.abs() >= dy.abs()
                    } else {
                        drag_w
                    };
                    if use_width {
                        let new_w = (start[0] + dx / s).clamp(min_w, max_w);
                        let new_h = piano_card_h_for_w_base(new_w)
                            .clamp(min_h_base, max_h_base.max(min_h_base));
                        size.w = Some(new_w);
                        size.h = Some(new_h);
                    } else {
                        let min_h = piano_card_h_for_w_base(min_w)
                            .max(min_h_base)
                            .min(max_h_base.max(min_h_base));
                        let new_h = (start[1] + dy / s).clamp(min_h, max_h_base.max(min_h_base));
                        let new_w = piano_card_w_for_h_base(new_h).clamp(min_w, max_w);
                        let final_h = piano_card_h_for_w_base(new_w)
                            .clamp(min_h_base, max_h_base.max(min_h_base));
                        size.w = Some(new_w);
                        size.h = Some(final_h);
                    }
                } else {
                    if drag_w {
                        let dx = if right_resp.dragged() {
                            right_resp.total_drag_delta().map(|v| v.x).unwrap_or(0.0)
                        } else {
                            corner_resp.total_drag_delta().map(|v| v.x).unwrap_or(0.0)
                        };
                        size.w =
                            Some((start[0] + dx / s).clamp(min_w_base.min(avail_base), avail_base));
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
