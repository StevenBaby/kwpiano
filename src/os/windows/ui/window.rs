//! Secondary-window raise behaviour: Windows focuses + flicks always-on-top
//! so the window comes to the front even over a fullscreen app.

pub fn raise_existing_window(
    _show: &mut bool,
    _reopen: &mut Option<&'static str>,
    ctx: &eframe::egui::Context,
    key: &str,
    name: &'static str,
) {
    let _ = name;
    raise_viewport(ctx, key);
}

/// Bring an already-visible immediate viewport window to the foreground.
/// Toggling always-on-top briefly makes Windows raise it above other apps even
/// when SetForegroundWindow alone would be ignored.
fn raise_viewport(ctx: &eframe::egui::Context, key: &str) {
    let id = eframe::egui::ViewportId::from_hash_of(key);
    ctx.send_viewport_cmd_to(id, eframe::egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd_to(
        id,
        eframe::egui::ViewportCommand::WindowLevel(eframe::egui::WindowLevel::AlwaysOnTop),
    );
    ctx.send_viewport_cmd_to(
        id,
        eframe::egui::ViewportCommand::WindowLevel(eframe::egui::WindowLevel::Normal),
    );
    ctx.send_viewport_cmd_to(id, eframe::egui::ViewportCommand::Focus);
}

/// Scale for secondary windows/dialogs. On Windows keep the original fixed
/// 1x layout in auto mode (matching v0.3.0); when the user picks an explicit
/// UI scale, scale dialogs with the main UI too.
pub fn dialog_scale(main_ui_scale: f32, manual: bool) -> f32 {
    if manual { main_ui_scale } else { 1.0 }
}
