//! Linux splash pre-window: there is no native pre-window, so showing and
//! closing it are no-ops (the shared startup code logs the skip).

pub struct Options {
    pub title: String,
    pub dark: bool,
    pub saved: Option<(i32, i32, u32, u32)>,
    pub maximized: bool,
    pub started: std::time::Instant,
}

pub fn init_process_dpi() {}

pub fn show(_opts: Options) {}

pub fn close() {}
