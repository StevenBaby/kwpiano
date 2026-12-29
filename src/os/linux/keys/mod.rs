//! Linux keyboard backend: evdev global keyboard (numpad-aware) with an egui
//! key-event fallback, and desktop-neutral stubs for the Win32-only helpers.

pub mod evdev;

pub use evdev::{LinuxKeyboard, egui_key_to_vk, evdev_thread};

/// Linux has no low-level keyboard hook: every entry point is a no-op stub so
/// the shared code compiles against the same surface as the Windows backend.
pub mod hook {
    #[allow(dead_code)]
    pub fn set_block(_system: bool, _win: bool) {}
    pub fn install() -> bool {
        false
    }
    #[allow(dead_code)]
    pub fn is_installed() -> bool {
        false
    }
    #[allow(dead_code)]
    pub fn enter_state(_vk: u16) -> Option<bool> {
        None
    }
}

/// Linux has no process-wide raw keyboard registration.
pub mod raw_input {
    pub(crate) fn unregister_raw_keyboard() {}
}

pub(crate) use hook::install;
pub(crate) use raw_input::unregister_raw_keyboard;

/// Linux keyboard platform state: the egui key-event fallback keyboard (used
/// when no `/dev/input` device is readable) plus the evdev-active flag.
pub struct Platform {
    linux: std::sync::Mutex<LinuxKeyboard>,
    evdev_active: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Action sender shared with the engine's `actions` receiver — the egui
    /// fallback sends octave/velocity/transport actions through it, exactly
    /// like the evdev thread does.
    actions: std::sync::Mutex<Option<std::sync::mpsc::Sender<crate::keys::KeyAction>>>,
}

impl Platform {
    /// Create the platform state (LinuxKeyboard starts with the given keymap).
    pub fn new(keymap: &crate::keymap::KeyMap, state: &crate::keys::PlayState) -> Self {
        Self {
            linux: std::sync::Mutex::new(LinuxKeyboard::new(keymap.clone(), state)),
            evdev_active: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            actions: std::sync::Mutex::new(None),
        }
    }

    /// Start the Linux keyboard thread (the evdev reader; egui key events are
    /// the fallback when no `/dev/input` device is readable).
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &self,
        shared: std::sync::Arc<crate::synth::SynthShared>,
        _ctx: eframe::egui::Context,
        state: std::sync::Arc<crate::keys::PlayState>,
        enabled: std::sync::Arc<std::sync::atomic::AtomicBool>,
        _background_play: std::sync::Arc<std::sync::atomic::AtomicBool>,
        _block_system_hotkeys: std::sync::Arc<std::sync::atomic::AtomicBool>,
        stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
        pressed: std::sync::Arc<crate::keys::PressedKeys>,
        tx: std::sync::mpsc::Sender<crate::keys::KeyAction>,
        keymap: crate::keymap::KeyMap,
        map_rx: std::sync::mpsc::Receiver<crate::keymap::KeyMap>,
    ) -> std::thread::JoinHandle<()> {
        if let Ok(mut g) = self.actions.lock() {
            *g = Some(tx.clone());
        }
        evdev_thread(
            stop,
            enabled,
            shared,
            state,
            pressed,
            tx,
            map_rx,
            self.evdev_active.clone(),
            keymap,
        )
    }

    /// Swap the keymap used by the egui key-event fallback.
    pub fn set_keymap(&self, map: crate::keymap::KeyMap) {
        if let Ok(mut l) = self.linux.lock() {
            l.set_keymap(map);
        }
    }

    /// Per-frame pump of `eframe::egui::Event::Key` events into notes (called once per
    /// UI frame from `kwp::update`). The evdev thread owns the keyboard when it
    /// is running (it reads the physical keyboard globally and separates the
    /// numpad from the number row); egui events are the fallback.
    pub fn poll(
        &self,
        ctx: &eframe::egui::Context,
        enabled: &std::sync::atomic::AtomicBool,
        state: &crate::keys::PlayState,
        shared: &crate::synth::SynthShared,
        pressed: &crate::keys::PressedKeys,
    ) {
        if self.evdev_active.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let Ok(mut l) = self.linux.lock() else {
            return;
        };
        let active =
            enabled.load(std::sync::atomic::Ordering::Relaxed) && !crate::song::input_locked();
        let tx = self
            .actions
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .unwrap_or_else(|| std::sync::mpsc::channel::<crate::keys::KeyAction>().0);
        let events: Vec<(u16, bool)> = ctx.input(|i| {
            let mut v = Vec::new();
            for ev in &i.events {
                if let eframe::egui::Event::Key {
                    key,
                    pressed,
                    repeat,
                    modifiers,
                    ..
                } = ev
                {
                    if *repeat {
                        continue;
                    }
                    if *pressed && (modifiers.ctrl || modifiers.alt) {
                        continue;
                    }
                    if let Some(vk) = egui_key_to_vk(*key) {
                        v.push((vk, *pressed));
                    }
                }
            }
            v
        });
        for (vk, down) in events {
            if down && !active {
                continue;
            }
            l.on_key(vk, down, state, shared, pressed, &tx);
        }
        if !active {
            l.release(shared);
        }
        l.flush_sustain(state, shared);
    }
}
