//! Windows keyboard backends: low-level keyboard hook, Raw Input, Win32 keys,
//! and the 1 ms `GetAsyncKeyState` polling thread.

pub mod hook;
pub mod raw_input;
pub mod runtime;
pub mod win;

pub use hook::install;
pub(crate) use raw_input::unregister_raw_keyboard;

/// Windows keyboard platform state: the 1 ms `GetAsyncKeyState` polling
/// thread does everything itself, so there is no per-frame UI-thread state.
pub struct Platform;

impl Platform {
    /// Create the platform state (nothing to set up on Windows).
    pub fn new(_keymap: &crate::keymap::KeyMap, _state: &crate::keys::PlayState) -> Self {
        Self
    }

    /// Start the Windows keyboard polling thread.
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &self,
        shared: std::sync::Arc<crate::synth::SynthShared>,
        ctx: eframe::egui::Context,
        state: std::sync::Arc<crate::keys::PlayState>,
        enabled: std::sync::Arc<std::sync::atomic::AtomicBool>,
        background_play: std::sync::Arc<std::sync::atomic::AtomicBool>,
        block_system_hotkeys: std::sync::Arc<std::sync::atomic::AtomicBool>,
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
        pressed: std::sync::Arc<crate::keys::PressedKeys>,
        tx: std::sync::mpsc::Sender<crate::keys::KeyAction>,
        keymap: crate::keymap::KeyMap,
        map_rx: std::sync::mpsc::Receiver<crate::keymap::KeyMap>,
    ) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            runtime::run(
                shared,
                ctx,
                state,
                enabled,
                background_play,
                block_system_hotkeys,
                stop,
                pressed,
                tx,
                keymap,
                map_rx,
            )
        })
    }

    /// Keymap is swapped via the channel to the polling thread.
    pub fn set_keymap(&self, _map: crate::keymap::KeyMap) {}

    /// Windows doesn't need a per-frame UI-thread keyboard pump.
    pub fn poll(
        &self,
        _ctx: &eframe::egui::Context,
        _enabled: &std::sync::atomic::AtomicBool,
        _state: &crate::keys::PlayState,
        _shared: &crate::synth::SynthShared,
        _pressed: &crate::keys::PressedKeys,
    ) {
    }
}
