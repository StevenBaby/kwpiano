//! Secondary-window raise behaviour on Linux (Wayland): an existing surface
//! cannot be raised — `focus_window` is a no-op, `set_visible` and
//! un-minimize are unsupported and there is no always-on-top. Close it and
//! re-open it next frame instead: a fresh surface is activated by the
//! compositor.

pub fn raise_existing_window(
    show: &mut bool,
    reopen: &mut Option<&'static str>,
    _ctx: &eframe::egui::Context,
    _key: &str,
    name: &'static str,
) {
    *show = false;
    *reopen = Some(name);
}

/// Scale for secondary windows/dialogs. On Linux scale them with the main UI
/// window (unlike Windows, which keeps the fixed 1x layout).
pub fn dialog_scale(main_ui_scale: f32) -> f32 {
    main_ui_scale
}
