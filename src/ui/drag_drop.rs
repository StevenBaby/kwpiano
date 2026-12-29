use super::*;

enum DropKind {
    Song,
    Keymap,
}

impl kwp {
    /// Handle files dropped onto the main window: `.fpm` / `.mid` / `.midi`
    /// songs open through the same path as File → Open, and `.map` files load
    /// as a keyboard mapping. Unsupported files are only logged.
    pub(super) fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        if self.offline_video.is_some() {
            return;
        }
        let files = ctx.input(|i| i.raw.dropped_files.clone());
        if files.is_empty() {
            return;
        }
        let paths: Vec<PathBuf> = files.iter().map(|f| f.path().to_path_buf()).collect();
        self.handle_dropped_paths(paths);
    }

    /// Shared implementation for real drag-and-drop and the MCP `file_drop`
    /// tool (so agents exercise the exact same open flow).
    pub(super) fn handle_dropped_paths(&mut self, paths: Vec<PathBuf>) {
        if self.offline_video.is_some() {
            crate::log::log("drop: ignored while offline export is running");
            return;
        }
        if paths.is_empty() {
            return;
        }
        let mut chosen: Option<(PathBuf, DropKind)> = None;
        let mut ignored = 0usize;
        for path in paths {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let kind = match ext.as_str() {
                "fpm" | "mid" | "midi" => DropKind::Song,
                "map" => DropKind::Keymap,
                _ => {
                    ignored += 1;
                    continue;
                }
            };
            if chosen.is_none() {
                chosen = Some((path, kind));
            } else {
                ignored += 1;
            }
        }
        if let Some((path, kind)) = chosen {
            match kind {
                DropKind::Song => {
                    crate::log::log(format!("drop: open song {}", path.display()));
                    self.song_open_path(&path);
                }
                DropKind::Keymap => {
                    crate::log::log(format!("drop: load keymap {}", path.display()));
                    if let Err(e) = self.load_keymap_path(&path) {
                        crate::log::log(format!("drop: keymap load failed: {e}"));
                    }
                }
            }
        }
        if ignored > 0 {
            crate::log::log(format!("drop: ignored {ignored} unsupported/extra file(s)"));
        }
    }

    /// Translucent drop hint while a file is dragged over the main window.
    pub(super) fn drop_overlay(&mut self, ctx: &egui::Context) {
        if self.offline_video.is_some() {
            return;
        }
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if !hovering {
            return;
        }
        let s = self.ui_scale;
        let pal = self.pal;
        let lang = self.lang;
        egui::Area::new(egui::Id::unique("kwpiano-drop-overlay"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(rgba(pal.bg, 235))
                    .stroke(Stroke::new(1.5 * s, pal.accent))
                    .corner_radius(cr(8.0 * s))
                    .inner_margin(egui::Margin::same((18.0 * s).round() as i8))
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new(
                                    lang.pick("松开以打开文件", "Drop to open file"),
                                )
                                .size(16.0 * s)
                                .strong()
                                .color(pal.text),
                            );
                            ui.add_space(4.0 * s);
                            ui.label(
                                egui::RichText::new(lang.pick(
                                    ".fpm / .mid / .midi 歌曲 · .map 键盘映射",
                                    ".fpm / .mid / .midi songs · .map keymaps",
                                ))
                                .size(11.0 * s)
                                .color(pal.dim),
                            );
                        });
                    });
            });
    }
}
