//! On-screen computer keyboard highlight and keymap state for song playback.

use super::format::SongDisplayConfig;
use crate::keymap::KeyMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

static GROUP_STATE_REV: AtomicU64 = AtomicU64::new(0);

/// Revision counter bumped whenever the playing song publishes a new
/// setting-group display config or embedded keymap.
pub fn group_state_revision() -> u64 {
    GROUP_STATE_REV.load(Ordering::Acquire)
}

static SONG_KEY_BITS: [AtomicU64; 4] = [
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
];

pub fn set_song_key(vk: u16, down: bool) {
    let idx = (vk >> 6) as usize;
    if idx >= 4 {
        return;
    }
    let bit = 1u64 << (vk & 63);
    if down {
        SONG_KEY_BITS[idx].fetch_or(bit, Ordering::Relaxed);
    } else {
        SONG_KEY_BITS[idx].fetch_and(!bit, Ordering::Relaxed);
    }
}

pub fn song_key_held(vk: u16) -> bool {
    let idx = (vk >> 6) as usize;
    if idx >= 4 {
        return false;
    }
    SONG_KEY_BITS[idx].load(Ordering::Relaxed) & (1u64 << (vk & 63)) != 0
}

pub fn clear_song_keys() {
    for b in &SONG_KEY_BITS {
        b.store(0, Ordering::Relaxed);
    }
}

static SONG_DISPLAY: OnceLock<Mutex<Option<SongDisplayConfig>>> = OnceLock::new();

fn display_lock() -> &'static Mutex<Option<SongDisplayConfig>> {
    SONG_DISPLAY.get_or_init(|| Mutex::new(None))
}

/// Current display config of the playing song, if any. While `Some`, the
/// footer and layout show the `.fpm` setting-group values instead of the live
/// computer-keyboard state.
pub fn display_config() -> Option<SongDisplayConfig> {
    display_lock().lock().ok().and_then(|g| *g)
}

pub fn set_song_display(cfg: SongDisplayConfig) {
    if let Ok(mut g) = display_lock().lock() {
        *g = Some(cfg);
    }
    GROUP_STATE_REV.fetch_add(1, Ordering::Release);
}

pub fn clear_song_display() {
    if let Ok(mut g) = display_lock().lock() {
        *g = None;
    }
    GROUP_STATE_REV.fetch_add(1, Ordering::Release);
}

static SONG_KEYMAP: OnceLock<Mutex<Option<Arc<KeyMap>>>> = OnceLock::new();

fn song_keymap_lock() -> &'static Mutex<Option<Arc<KeyMap>>> {
    SONG_KEYMAP.get_or_init(|| Mutex::new(None))
}

/// Embedded keyboard mapping of the playing song, if the format provided one.
/// While `Some`, the on-screen computer keyboard renders these bindings instead
/// of the user's live `.map` keymap.
pub fn display_keymap() -> Option<Arc<KeyMap>> {
    song_keymap_lock().lock().ok().and_then(|g| g.clone())
}

pub fn set_song_keymap(km: Arc<KeyMap>) {
    if let Ok(mut g) = song_keymap_lock().lock() {
        *g = Some(km);
    }
    GROUP_STATE_REV.fetch_add(1, Ordering::Release);
}

pub fn clear_song_keymap() {
    if let Ok(mut g) = song_keymap_lock().lock() {
        *g = None;
    }
    GROUP_STATE_REV.fetch_add(1, Ordering::Release);
}
