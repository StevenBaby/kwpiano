//! Playback thread, transport controller, seeking and progress reporting.

use super::format::{MidiInfo, PlayAction, SongFormat, SongMeta, compile_song};
use super::recording::{PLAYING, is_playing};
use super::state::{
    clear_song_display, clear_song_keymap, clear_song_keys, set_song_display, set_song_key,
    set_song_keymap,
};
use crate::keymap::KeyMap;
use crate::synth::SynthMsg;
use crate::synth::SynthShared;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Monotonic revision for FPM metadata changes (used to refresh open editors).
static META_REVISION: AtomicU64 = AtomicU64::new(0);

/// Current metadata revision; changes whenever loaded FPM metadata is edited/saved.
pub fn meta_revision() -> u64 {
    META_REVISION.load(Ordering::Relaxed)
}

fn bump_meta_revision() {
    META_REVISION.fetch_add(1, Ordering::Relaxed);
}

/// Playback progress shown in the dedicated progress card.
#[derive(Clone, Debug)]
pub struct SongProgress {
    pub title: String,
    pub position_ms: f64,
    pub duration_ms: f64,
    /// True while the timeline is actively advancing.
    pub playing: bool,
    /// True when a playback session is parked mid-song.
    pub paused: bool,
    /// Metadata header of the loaded `.fpm` file (empty for MIDI files).
    pub meta: SongMeta,
    /// MIDI-only metadata (time signature, tempo, key signature, tracks, PPQN).
    pub midi_info: Option<MidiInfo>,
    /// True when the loaded song is a FreePiano `.fpm` file.
    pub is_fpm: bool,
    /// True when metadata was edited in memory but not saved to disk yet.
    pub meta_dirty: bool,
}

/// Progress of the current/last song, if a song has been loaded.
pub fn song_progress() -> Option<SongProgress> {
    let Ok(st) = playback_lock().lock() else {
        return None;
    };
    let _path = st.path.as_ref()?;
    let is_fpm = st
        .path
        .as_ref()
        .and_then(|p| p.extension())
        .is_some_and(|e| e.eq_ignore_ascii_case("fpm"));
    let offline_pos = super::offline::position_ms();
    let raw_duration = st.duration_ms.max(0.0);
    let scale = if !is_fpm && offline_pos.is_none() {
        tempo_scale() as f64
    } else {
        1.0
    };
    let duration_ms = raw_duration / scale;
    let position_ms = if let Some(p) = offline_pos {
        p.clamp(0.0, raw_duration)
    } else if st.playing || st.finished {
        (load_position() / scale).clamp(0.0, duration_ms)
    } else {
        0.0
    };
    Some(SongProgress {
        title: st.title.clone(),
        position_ms,
        duration_ms,
        playing: offline_pos.is_some() || (st.playing && !st.paused),
        paused: offline_pos.is_none() && st.playing && st.paused,
        meta: st.meta.clone(),
        midi_info: st.midi_info.clone(),
        is_fpm,
        meta_dirty: st.meta_dirty,
    })
}

struct PlaybackState {
    stop: Option<Arc<AtomicBool>>,
    pause: Option<Arc<AtomicBool>>,
    handle: Option<JoinHandle<()>>,
    /// A session is loaded and can be paused/stopped (playing or paused).
    playing: bool,
    paused: bool,
    finished: bool,
    title: String,
    path: Option<PathBuf>,
    duration_ms: f64,
    events: usize,
    meta: SongMeta,
    midi_info: Option<MidiInfo>,
    /// Tempo (BPM) of the compiled MIDI file before any in-memory MIDI info edits.
    orig_tempo_bpm: Option<f64>,
    /// Initial tempo (BPM) currently stored in the MIDI file on disk.
    disk_tempo_bpm: Option<f64>,
    /// Footer root semitone of the MIDI file as opened in this session.
    midi_base_footer: i32,
    /// Transpose already baked into the file on disk since the session opened.
    midi_baked_offset: i32,
    /// Transpose baked into the events loaded by the current playback thread.
    midi_compiled_offset: i32,
    meta_dirty: bool,
}

static PLAYBACK: OnceLock<Mutex<PlaybackState>> = OnceLock::new();
static PLAY_POS_BITS: AtomicU64 = AtomicU64::new(0);
static LOOP_PLAYBACK: AtomicBool = AtomicBool::new(false);
static PLAY_RATE_BITS: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
static TEMPO_SCALE_BITS: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
/// Footer key root semitone of the MIDI file as opened in this session.
static LIVE_MIDI_BASE_FOOTER: AtomicI32 = AtomicI32::new(0);
/// Transpose already baked into the events loaded by the current thread.
static LIVE_MIDI_COMPILED: AtomicI32 = AtomicI32::new(0);
/// Current live keyboard key-signature code (kept in sync by the UI).
static UI_KEY_SIG_CODE: AtomicI32 = AtomicI32::new(0);

/// Update the current live keyboard key-signature code (used when baking MIDI
/// Key transposition on save).
pub fn set_ui_key_sig_code(code: i32) {
    UI_KEY_SIG_CODE.store(code.rem_euclid(15), Ordering::Relaxed);
}

/// Wrap a semitone delta into the nearest interval (-6..=6).
fn wrap_midi_transpose(delta: i32) -> i32 {
    let mut d = delta.rem_euclid(12);
    if d > 6 {
        d -= 12;
    }
    d
}

/// Transpose needed when compiling the current MIDI file from disk (e.g.
/// export) to match the footer root Key and any already-baked notes.
pub fn midi_output_transpose(snap: Option<&crate::keys::LiveKeySnapshot>) -> i32 {
    let Ok(st) = playback_lock().lock() else {
        return 0;
    };
    let f_cur = midi_transpose_delta(snap);
    wrap_midi_transpose(f_cur - st.midi_base_footer) - st.midi_baked_offset
}

/// Current MIDI tempo override factor (edited BPM / compiled BPM). FPM songs
/// always use 1.0.
fn tempo_scale() -> f32 {
    f32::from_bits(TEMPO_SCALE_BITS.load(Ordering::Relaxed)).clamp(0.05, 20.0)
}

fn set_tempo_scale(scale: f32) {
    TEMPO_SCALE_BITS.store(scale.clamp(0.05, 20.0).to_bits(), Ordering::Relaxed);
}

/// Playback speed multiplier (1.0 = normal speed).
pub fn playback_speed() -> f32 {
    f32::from_bits(PLAY_RATE_BITS.load(Ordering::Relaxed))
}

/// Set playback speed multiplier (clamped to 0.25×–4×).
pub fn set_playback_speed(rate: f32) {
    PLAY_RATE_BITS.store(rate.clamp(0.25, 4.0).to_bits(), Ordering::Relaxed);
}

/// Whether song playback loops back to the start at the end.
pub fn loop_enabled() -> bool {
    LOOP_PLAYBACK.load(Ordering::Relaxed)
}

pub fn set_loop_enabled(on: bool) {
    LOOP_PLAYBACK.store(on, Ordering::Relaxed);
}

fn store_position(ms: f64) {
    PLAY_POS_BITS.store(ms.max(0.0).to_bits(), Ordering::Relaxed);
}

fn load_position() -> f64 {
    f64::from_bits(PLAY_POS_BITS.load(Ordering::Relaxed))
}

fn playback_lock() -> &'static Mutex<PlaybackState> {
    PLAYBACK.get_or_init(|| {
        Mutex::new(PlaybackState {
            stop: None,
            pause: None,
            handle: None,
            playing: false,
            paused: false,
            finished: false,
            title: String::new(),
            path: None,
            duration_ms: 0.0,
            events: 0,
            meta: SongMeta::default(),
            midi_info: None,
            orig_tempo_bpm: None,
            disk_tempo_bpm: None,
            midi_base_footer: 0,
            midi_baked_offset: 0,
            midi_compiled_offset: 0,
            meta_dirty: false,
        })
    })
}

/// Path/title/duration of the last loaded song (kept after playback ends).
pub fn last_song() -> Option<(PathBuf, String, f64)> {
    let Ok(st) = playback_lock().lock() else {
        return None;
    };
    st.path
        .clone()
        .map(|p| (p, st.title.clone(), st.duration_ms))
}

/// Update the loaded `.fpm` metadata in memory (not yet written to disk).
pub fn update_song_meta(meta: SongMeta) -> Result<(), String> {
    let Ok(mut st) = playback_lock().lock() else {
        return Err("playback lock poisoned".to_string());
    };
    let Some(path) = st.path.as_ref() else {
        return Err("no song loaded".to_string());
    };
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("fpm"))
    {
        return Err("current song is not a .fpm file".to_string());
    }
    if !meta.title.trim().is_empty() {
        st.title = meta.title.clone();
    }
    st.meta = meta;
    st.meta_dirty = true;
    drop(st);
    bump_meta_revision();
    crate::log::log("song: fpm metadata edited in memory (not saved yet)");
    Ok(())
}

/// Path + in-memory metadata of the loaded `.fpm` song, if any.
pub fn fpm_meta_state() -> Option<(PathBuf, SongMeta)> {
    let st = playback_lock().lock().ok()?;
    let path = st.path.clone()?;
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("fpm"))
    {
        return None;
    }
    Some((path, st.meta.clone()))
}

/// Update the loaded MIDI file's metadata (title, tempo, time signature, key
/// signature) in memory; call `save_song_meta` to persist it.
pub fn update_midi_info(meta: SongMeta, info: MidiInfo) -> Result<(), String> {
    let Ok(mut st) = playback_lock().lock() else {
        return Err("playback lock poisoned".to_string());
    };
    let Some(path) = st.path.as_ref() else {
        return Err("no song loaded".to_string());
    };
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("mid") || e.eq_ignore_ascii_case("midi"))
    {
        return Err("current song is not a .mid/.midi file".to_string());
    }
    if !meta.title.trim().is_empty() {
        st.title = meta.title.clone();
    }
    st.meta = meta;
    let new_bpm = info.tempo_bpm;
    st.midi_info = Some(info);
    st.meta_dirty = true;
    let base = st.orig_tempo_bpm;
    let scale = match (base, new_bpm) {
        (Some(old), Some(new)) if old > 0.0 && new > 0.0 => (new / old) as f32,
        _ => 1.0,
    };
    set_tempo_scale(scale);
    drop(st);
    bump_meta_revision();
    crate::log::log("song: midi info edited in memory (not saved yet)");
    Ok(())
}

/// Path + current song metadata/MIDI info of the loaded MIDI file, if any.
pub fn midi_info_state() -> Option<(PathBuf, SongMeta, MidiInfo)> {
    let st = playback_lock().lock().ok()?;
    let path = st.path.clone()?;
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("mid") || e.eq_ignore_ascii_case("midi"))
    {
        return None;
    }
    Some((path, st.meta.clone(), st.midi_info.clone()?))
}

/// Save the current song's metadata under a new path (FPM metadata or MIDI
/// meta/tempo map), and continue using that new file as the current song.
pub fn save_song_meta_as(path: &Path) -> Result<(), String> {
    let (old_path, meta, midi_info, transpose_bake, baked_after) = {
        let Ok(st) = playback_lock().lock() else {
            return Err("playback lock poisoned".to_string());
        };
        let old_path = st
            .path
            .clone()
            .ok_or_else(|| "no song loaded".to_string())?;
        let target = wrap_midi_transpose(
            crate::keys::key_sig_semitone(UI_KEY_SIG_CODE.load(Ordering::Relaxed))
                - st.midi_base_footer,
        );
        (
            old_path,
            st.meta.clone(),
            st.midi_info.clone(),
            target - st.midi_baked_offset,
            target,
        )
    };
    let is_fpm = old_path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("fpm"));
    let is_midi = old_path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("mid") || e.eq_ignore_ascii_case("midi"));
    if is_fpm {
        let mut file = super::freepiano::load_fpm(&old_path)?;
        file.title = meta.title.clone();
        file.author = meta.author.clone();
        file.comment = meta.comment.clone();
        file.instrument = meta.instrument.clone();
        super::freepiano::save_fpm(path, &file)?;
    } else if is_midi {
        let info = midi_info
            .clone()
            .ok_or_else(|| "no MIDI info loaded".to_string())?;
        super::midi::save_midi_meta_as(&old_path, path, &meta.title, &info, transpose_bake)?;
    } else {
        return Err("current song is not a supported file format".to_string());
    }
    if let Ok(mut st) = playback_lock().lock()
        && st.path.as_ref() == Some(&old_path)
    {
        st.path = Some(path.to_path_buf());
        st.meta = meta.clone();
        if is_midi {
            st.midi_info = midi_info.clone();
            st.midi_baked_offset = baked_after;
            st.disk_tempo_bpm = midi_info.as_ref().and_then(|m| m.tempo_bpm);
        }
        if !meta.title.trim().is_empty() {
            st.title = meta.title.clone();
        }
        st.meta_dirty = false;
    }
    bump_meta_revision();
    crate::log::log(format!(
        "song: saved {} copy to {}",
        if is_fpm { "fpm" } else { "midi" },
        path.display()
    ));
    Ok(())
}

/// Persist the current song's metadata header/meta events back to its file.
pub fn save_song_meta() -> Result<(), String> {
    let (path, meta, midi_info, transpose_bake, baked_after) = {
        let Ok(st) = playback_lock().lock() else {
            return Err("playback lock poisoned".to_string());
        };
        let path = st
            .path
            .clone()
            .ok_or_else(|| "no song loaded".to_string())?;
        let target = wrap_midi_transpose(
            crate::keys::key_sig_semitone(UI_KEY_SIG_CODE.load(Ordering::Relaxed))
                - st.midi_base_footer,
        );
        (
            path,
            st.meta.clone(),
            st.midi_info.clone(),
            target - st.midi_baked_offset,
            target,
        )
    };
    let is_fpm = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("fpm"));
    let is_midi = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("mid") || e.eq_ignore_ascii_case("midi"));
    if is_fpm {
        let mut file = super::freepiano::load_fpm(&path)?;
        file.title = meta.title.clone();
        file.author = meta.author.clone();
        file.comment = meta.comment.clone();
        file.instrument = meta.instrument.clone();
        super::freepiano::save_fpm(&path, &file)?;
    } else if is_midi {
        let info = midi_info
            .clone()
            .ok_or_else(|| "no MIDI info loaded".to_string())?;
        super::midi::save_midi_meta(&path, &meta.title, &info, transpose_bake)?;
    } else {
        return Err("current song is not a supported file format".to_string());
    }
    if let Ok(mut st) = playback_lock().lock()
        && st.path.as_ref() == Some(&path)
    {
        st.meta = meta.clone();
        if is_midi {
            st.midi_info = midi_info.clone();
            st.midi_baked_offset = baked_after;
            st.disk_tempo_bpm = midi_info.as_ref().and_then(|m| m.tempo_bpm);
        }
        if !meta.title.trim().is_empty() {
            st.title = meta.title.clone();
        }
        st.meta_dirty = false;
    }
    bump_meta_revision();
    crate::log::log(format!(
        "song: saved {} metadata to {}",
        if is_fpm { "fpm" } else { "midi" },
        path.display()
    ));
    Ok(())
}

/// True when playback is parked mid-song.
pub fn is_paused() -> bool {
    playback_lock()
        .lock()
        .map(|st| st.playing && st.paused)
        .unwrap_or(false)
}

/// Pause / resume the current playback session. Returns the new paused state,
/// or `None` when there is no active session.
pub fn toggle_pause(shared: &Arc<SynthShared>) -> Option<bool> {
    let new_paused = {
        let Ok(mut st) = playback_lock().lock() else {
            return None;
        };
        if !st.playing {
            return None;
        }
        let Some(flag) = st.pause.as_ref().cloned() else {
            return None;
        };
        let new = !st.paused;
        st.paused = new;
        flag.store(new, Ordering::SeqCst);
        new
    };
    if new_paused {
        // Park with a clean keyboard/pedal state; the thread keeps the
        // timeline position and restores the current pedal on resume.
        shared.send_playback(SynthMsg::SustainLevel(0.0));
        shared.send_playback(SynthMsg::AllNotesOff);
        clear_song_keys();
        crate::log::log("song: paused");
    } else {
        crate::log::log("song: resumed");
    }
    Some(new_paused)
}

pub fn stop_playback(shared: &Arc<SynthShared>) {
    let (handle, was_active) = {
        let Ok(mut st) = playback_lock().lock() else {
            return;
        };
        if let Some(flag) = st.stop.take() {
            flag.store(true, Ordering::SeqCst);
        }
        if let Some(p) = st.pause.take() {
            p.store(false, Ordering::SeqCst);
        }
        let was = st.playing;
        st.playing = false;
        st.paused = false;
        st.finished = false;
        (st.handle.take(), was)
    };
    PLAYING.store(false, Ordering::SeqCst);
    store_position(0.0);
    if let Some(h) = handle {
        let _ = h.join();
    }
    clear_song_keys();
    clear_song_display();
    clear_song_keymap();
    if was_active {
        shared.send_playback(SynthMsg::SustainLevel(0.0));
        shared.send_playback(SynthMsg::AllNotesOff);
        crate::log::log("song: playback stopped");
    }
}

/// Install the transport metadata for deterministic offline playback.
pub(super) fn install_offline_session(
    path: &Path,
    compiled: &super::format::CompiledSong,
) -> Result<(), String> {
    let mut st = playback_lock()
        .lock()
        .map_err(|_| "playback lock poisoned".to_string())?;
    if let Some(flag) = st.stop.take() {
        flag.store(true, Ordering::SeqCst);
    }
    if let Some(p) = st.pause.take() {
        p.store(false, Ordering::SeqCst);
    }
    let handle = st.handle.take();
    st.playing = true;
    st.paused = false;
    st.finished = false;
    st.stop = None;
    st.pause = None;
    st.handle = None;
    st.title = compiled.title.clone();
    st.path = Some(path.to_path_buf());
    st.duration_ms = compiled.duration_ms.max(0.0);
    st.events = compiled.events.len();
    st.meta = compiled.meta.clone();
    st.midi_info = compiled.midi_info.clone();
    st.orig_tempo_bpm = compiled.midi_info.as_ref().and_then(|m| m.tempo_bpm);
    st.disk_tempo_bpm = st.orig_tempo_bpm;
    st.meta_dirty = false;
    drop(st);
    set_tempo_scale(1.0);
    if let Some(h) = handle {
        let _ = h.join();
    }
    store_position(0.0);
    super::recording::set_playing(true);
    Ok(())
}

/// End the offline transport session, leaving the loaded song in the finished
/// state like natural real-time playback.
pub(super) fn finish_offline_session(shared: &Arc<SynthShared>, duration: Option<f64>) {
    if let Ok(mut st) = playback_lock().lock() {
        st.playing = false;
        st.paused = false;
        st.finished = duration.is_some();
        st.stop = None;
        st.pause = None;
        st.handle = None;
    }
    super::recording::set_playing(false);
    if let Some(d) = duration {
        store_position(d);
        shared.send_playback(SynthMsg::SustainLevel(0.0));
        shared.send_playback(SynthMsg::AllNotesOff);
    }
}

/// Stop playback and unload the current song file (transport returns to the
/// gray idle state). Recording, if active, is left untouched.
pub fn close_song(shared: &Arc<SynthShared>) {
    let (handle, was_active) = {
        let Ok(mut st) = playback_lock().lock() else {
            return;
        };
        if let Some(flag) = st.stop.take() {
            flag.store(true, Ordering::SeqCst);
        }
        if let Some(p) = st.pause.take() {
            p.store(false, Ordering::SeqCst);
        }
        let was = st.playing;
        st.playing = false;
        st.paused = false;
        st.finished = false;
        st.path = None;
        st.title.clear();
        st.duration_ms = 0.0;
        st.events = 0;
        st.meta = SongMeta::default();
        st.midi_info = None;
        st.orig_tempo_bpm = None;
        st.disk_tempo_bpm = None;
        st.midi_base_footer = 0;
        st.midi_baked_offset = 0;
        st.midi_compiled_offset = 0;
        st.meta_dirty = false;
        (st.handle.take(), was)
    };
    set_tempo_scale(1.0);
    LIVE_MIDI_BASE_FOOTER.store(0, Ordering::Relaxed);
    LIVE_MIDI_COMPILED.store(0, Ordering::Relaxed);
    PLAYING.store(false, Ordering::SeqCst);
    store_position(0.0);
    if let Some(h) = handle {
        let _ = h.join();
    }
    clear_song_keys();
    clear_song_display();
    clear_song_keymap();
    if was_active {
        shared.send_playback(SynthMsg::SustainLevel(0.0));
        shared.send_playback(SynthMsg::AllNotesOff);
    }
    crate::log::log("song: file closed");
}

/// Seek the current/last song to `position_ms` and continue (or remain paused
/// if the session was paused). If nothing is loaded yet, returns an error.
pub fn seek_playback(position_ms: f64, shared: &Arc<SynthShared>) -> Result<(), String> {
    let (path, was_paused, factor) = {
        let Ok(st) = playback_lock().lock() else {
            return Err("playback lock poisoned".to_string());
        };
        let path = st
            .path
            .clone()
            .ok_or_else(|| "no song loaded".to_string())?;
        let midi = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("mid") || e.eq_ignore_ascii_case("midi"));
        let factor = if midi {
            match (
                st.midi_info.as_ref().and_then(|m| m.tempo_bpm),
                st.disk_tempo_bpm,
            ) {
                (Some(info_bpm), Some(disk_bpm)) if info_bpm > 0.0 && disk_bpm > 0.0 => {
                    info_bpm / disk_bpm
                }
                _ => 1.0,
            }
        } else {
            1.0
        };
        (path, st.playing && st.paused, factor)
    };
    if crate::song::is_recording() {
        return Err("stop recording before seeking".to_string());
    }
    // Seeking (including dragging the progress bar back to 0) is not an
    // "open": keep the live keyboard layout/key signature edits intact.
    // Displayed position is tempo-scaled for edited MIDI files; internal
    // playback positions stay on the file's compiled timeline.
    start_playback_internal(
        &path,
        shared,
        position_ms.max(0.0) * factor,
        was_paused,
        false,
    )
}

/// Load a song file and play it from the beginning.
pub fn start_playback(path: &Path, shared: Arc<SynthShared>) -> Result<(), String> {
    start_playback_internal(path, &shared, 0.0, false, true)
}

/// Replay the already-loaded song from the beginning without re-applying its
/// embedded keymap / initial setting group (replay is not the same as opening
/// a file, so live keyboard layout edits are preserved).
pub fn replay_playback(path: &Path, shared: Arc<SynthShared>) -> Result<(), String> {
    start_playback_internal(path, &shared, 0.0, false, false)
}

/// Load a song file without starting playback (opened paused at position 0).
pub fn load_playback(path: &Path, shared: Arc<SynthShared>) -> Result<(), String> {
    start_playback_internal(path, &shared, 0.0, true, true)
}

/// Apply a FreePiano setting-group config snapshot to a live keyboard state.
pub(crate) fn apply_fpm_group_config_to_snapshot(
    snap: &mut crate::keys::LiveKeySnapshot,
    cfg: &crate::song::SongDisplayConfig,
) {
    snap.key_sig = (cfg.key_sig as i32).rem_euclid(12);
    snap.octaves = [cfg.octave[0] as i32, cfg.octave[1] as i32];
    snap.velocities = [cfg.velocity[0] as i32, cfg.velocity[1] as i32];
}

/// Apply a FreePiano embedded keymap snapshot to a live keyboard state while
/// keeping its current key signature / octaves / velocities / hand channels.
pub(crate) fn apply_fpm_group_keymap_to_snapshot(
    snap: &mut crate::keys::LiveKeySnapshot,
    km: &KeyMap,
) {
    *snap = crate::keys::LiveKeySnapshot::build(
        km,
        snap.key_sig,
        snap.octaves,
        snap.velocities,
        snap.hand_channels,
    );
}

fn fpm_group_config_to_shared(shared: &SynthShared, cfg: &crate::song::SongDisplayConfig) {
    if let Some(mut snap) = shared.live_keys() {
        apply_fpm_group_config_to_snapshot(&mut snap, cfg);
        shared.set_live_keys(snap);
    }
}

fn fpm_group_keymap_to_shared(shared: &SynthShared, km: &KeyMap) {
    if let Some(mut snap) = shared.live_keys() {
        apply_fpm_group_keymap_to_snapshot(&mut snap, km);
        shared.set_live_keys(snap);
    }
}

/// Resolve an FPM key event through the live keyboard snapshot: current keymap
/// offset + hand, live octave/velocity/hand-channel mapping and live key
/// signature transposition. Returns `(note, velocity, display_channel)`.
pub(crate) fn live_fpm_note(snap: &crate::keys::LiveKeySnapshot, vk: u16) -> Option<(u8, u8, i8)> {
    let (off, hand) = snap.notes.get(vk as usize).copied().flatten()?;
    let hand = hand as usize;
    let mapped = if hand < 2 {
        snap.hand_channels[hand] as usize
    } else {
        hand.min(1)
    };
    let key_semi = crate::keys::key_sig_semitone(snap.key_sig);
    let note = 60 + snap.octaves.get(mapped).copied().unwrap_or(0) * 12 + off + key_semi;
    if !(crate::synth::NOTE_MIN as i32..=crate::synth::NOTE_MAX as i32).contains(&note) {
        return None;
    }
    let vel = snap
        .velocities
        .get(mapped)
        .copied()
        .unwrap_or(100)
        .clamp(1, 127) as u8;
    let channel = if mapped == 0 {
        crate::synth::channel_notes::LEFT_HAND_CHANNEL
    } else {
        crate::synth::channel_notes::RIGHT_HAND_CHANNEL
    };
    Some((note as u8, vel, channel))
}

/// Live MIDI transposition delta from a keyboard snapshot's key signature.
pub(crate) fn midi_transpose_delta(snap: Option<&crate::keys::LiveKeySnapshot>) -> i32 {
    snap.map(|s| crate::keys::key_sig_semitone(s.key_sig))
        .unwrap_or(0)
}

/// Transpose a constant-offset MIDI export/offline note message.
pub(crate) fn transpose_midi_export_msg(msg: SynthMsg, delta: i32) -> Option<SynthMsg> {
    if delta == 0 {
        return Some(msg);
    }
    match msg {
        SynthMsg::NoteOn { note, vel } if vel > 0 => Some(SynthMsg::NoteOn {
            note: transpose_midi_note(note, delta)?,
            vel,
        }),
        SynthMsg::NoteOff { note } => Some(SynthMsg::NoteOff {
            note: transpose_midi_note(note, delta)?,
        }),
        SynthMsg::NoteOn { note, .. } => Some(SynthMsg::NoteOff {
            note: transpose_midi_note(note, delta)?,
        }),
        SynthMsg::PolyAftertouch { note, pressure } => Some(SynthMsg::PolyAftertouch {
            note: transpose_midi_note(note, delta)?,
            pressure,
        }),
        other => Some(other),
    }
}

/// Transpose a MIDI note by a signed semitone offset, dropping out-of-range notes.
fn transpose_midi_note(note: u8, delta: i32) -> Option<u8> {
    let n = note as i32 + delta;
    (0..=127).contains(&n).then_some(n as u8)
}

fn release_midi_active(
    active: &mut HashMap<(i8, u8), Vec<u8>>,
    channel: i8,
    note: u8,
) -> Option<u8> {
    let stack = active.get_mut(&(channel, note))?;
    let out = stack.pop();
    if stack.is_empty() {
        active.remove(&(channel, note));
    }
    out
}

/// Map a MIDI file event through live channel-note tracking and live key
/// transposition. FPM raw MIDI events pass through unchanged (their notes are
/// already resolved by `PlayAction::FpmKey`).
fn process_midi_playback_msg(
    shared: &SynthShared,
    is_midi_song: bool,
    channel: i8,
    msg: SynthMsg,
    midi_active: &mut HashMap<(i8, u8), Vec<u8>>,
) -> Option<SynthMsg> {
    if !is_midi_song {
        return Some(msg);
    }
    match msg {
        SynthMsg::NoteOn { note, vel } if vel > 0 => {
            let snap = shared.live_keys();
            let f_cur = midi_transpose_delta(snap.as_ref());
            let target = wrap_midi_transpose(f_cur - LIVE_MIDI_BASE_FOOTER.load(Ordering::Relaxed));
            let delta = target - LIVE_MIDI_COMPILED.load(Ordering::Relaxed);
            let n = transpose_midi_note(note, delta)?;
            crate::synth::channel_notes::note_on(channel, n);
            midi_active.entry((channel, note)).or_default().push(n);
            Some(SynthMsg::NoteOn { note: n, vel })
        }
        SynthMsg::NoteOff { note } => {
            let n = release_midi_active(midi_active, channel, note)?;
            crate::synth::channel_notes::note_off(channel, n);
            Some(SynthMsg::NoteOff { note: n })
        }
        SynthMsg::NoteOn { note, .. } => {
            let n = release_midi_active(midi_active, channel, note)?;
            crate::synth::channel_notes::note_off(channel, n);
            Some(SynthMsg::NoteOff { note: n })
        }
        SynthMsg::PolyAftertouch { note, pressure } => {
            let snap = shared.live_keys();
            let f_cur = midi_transpose_delta(snap.as_ref());
            let target = wrap_midi_transpose(f_cur - LIVE_MIDI_BASE_FOOTER.load(Ordering::Relaxed));
            let delta = target - LIVE_MIDI_COMPILED.load(Ordering::Relaxed);
            let n = transpose_midi_note(note, delta)?;
            Some(SynthMsg::PolyAftertouch { note: n, pressure })
        }
        SynthMsg::AllNotesOff | SynthMsg::AllSoundOff => {
            midi_active.clear();
            Some(msg)
        }
        other => Some(other),
    }
}

fn start_playback_internal(
    path: &Path,
    shared: &Arc<SynthShared>,
    start_ms: f64,
    start_paused: bool,
    apply_initial_group: bool,
) -> Result<(), String> {
    // Replay/seek of the same MIDI file keeps in-memory MIDI info edits.
    let kept_midi = if !apply_initial_group {
        playback_lock().lock().ok().and_then(|st| {
            if st.path.as_deref() == Some(path) {
                st.midi_info.clone().map(|mi| {
                    (
                        st.title.clone(),
                        st.meta.clone(),
                        mi,
                        st.meta_dirty,
                        st.midi_base_footer,
                        st.midi_baked_offset,
                    )
                })
            } else {
                None
            }
        })
    } else {
        None
    };
    // Stop any existing session first (also silences old held notes).
    if is_playing() {
        stop_playback(shared);
    }
    let compiled = compile_song(path)?;
    if compiled.events.is_empty() {
        return Err(format!("{}: no playable events", path.display()));
    }
    let is_midi = compiled.format == SongFormat::Midi;
    let mut title = compiled.title;
    let mut meta = compiled.meta;
    let mut midi_info = compiled.midi_info;
    let mut meta_dirty = false;
    let mut midi_base_footer = 0i32;
    let mut midi_baked_offset = 0i32;
    let orig_tempo_bpm = midi_info.as_ref().and_then(|m| m.tempo_bpm);
    let compiled_base_footer = midi_info
        .as_ref()
        .and_then(|m| {
            m.key_fifths.map(|sf| {
                let code = super::midi::midi_key_root_key_code(sf, m.key_minor);
                crate::keys::key_sig_semitone(code)
            })
        })
        .unwrap_or(0);
    if is_midi
        && let Some((kept_title, kept_meta, kept_info, kept_dirty, kept_base_footer, kept_baked)) =
            kept_midi
    {
        title = kept_title;
        meta = kept_meta;
        midi_info = Some(kept_info);
        meta_dirty = kept_dirty;
        midi_base_footer = kept_base_footer;
        midi_baked_offset = kept_baked;
    } else if is_midi {
        midi_base_footer = compiled_base_footer;
    }
    let midi_compiled_offset = if is_midi { midi_baked_offset } else { 0 };
    LIVE_MIDI_BASE_FOOTER.store(midi_base_footer, Ordering::Relaxed);
    LIVE_MIDI_COMPILED.store(midi_compiled_offset, Ordering::Relaxed);
    let tempo_scale_value = if is_midi {
        match (orig_tempo_bpm, midi_info.as_ref().and_then(|m| m.tempo_bpm)) {
            (Some(old), Some(new)) if old > 0.0 && new > 0.0 => (new / old) as f32,
            _ => 1.0,
        }
    } else {
        1.0
    };
    set_tempo_scale(tempo_scale_value);
    let duration_ms = compiled.duration_ms.max(0.0);
    let events = compiled.events;
    let start_ms = start_ms.clamp(0.0, duration_ms);

    // Reconstruct state immediately before the seek point so starting in the
    // middle of a song restores the right display config and pedal position.
    let mut initial_config = None;
    let mut initial_keymap: Option<Arc<KeyMap>> = None;
    let mut initial_sustain = 0.0f32;
    let mut initial_pitch: Option<f32> = None;
    let mut start_idx = 0usize;
    for (i, ev) in events.iter().enumerate() {
        if ev.time_ms >= start_ms {
            // Events at/after the seek point are played by the thread.
            break;
        }
        start_idx = i + 1;
        match &ev.action {
            PlayAction::Config(cfg) => initial_config = Some(*cfg),
            PlayAction::KeyMap(km) => initial_keymap = Some(km.clone()),
            PlayAction::Midi { msg, .. } => match *msg {
                SynthMsg::SustainLevel(l) => initial_sustain = l.clamp(0.0, 1.0),
                SynthMsg::Sustain(on) => initial_sustain = if on { 1.0 } else { 0.0 },
                SynthMsg::ControlChange { cc: 64, val } => {
                    initial_sustain = val as f32 / 127.0;
                }
                SynthMsg::PitchBend(s) => initial_pitch = Some(s),
                _ => {}
            },
            PlayAction::Key { .. } | PlayAction::FpmKey { .. } => {}
        }
    }
    if initial_config.is_none() {
        initial_config = events[start_idx..].iter().find_map(|e| match &e.action {
            PlayAction::Config(cfg) => Some(*cfg),
            _ => None,
        });
    }
    if initial_keymap.is_none() {
        initial_keymap = events[start_idx..].iter().find_map(|e| match &e.action {
            PlayAction::KeyMap(km) => Some(km.clone()),
            _ => None,
        });
    }

    let title_log = title.clone();
    let path_log = path.display().to_string();
    let stop = Arc::new(AtomicBool::new(false));
    let pause = Arc::new(AtomicBool::new(start_paused));
    let stop_thread = stop.clone();
    let pause_thread = pause.clone();
    let shared_thread = shared.clone();
    let count = events.len();
    let thread_title = title.clone();
    let thread_duration = duration_ms;
    let thread_start = start_ms;
    let apply_initial_group_thread = apply_initial_group;
    PLAYING.store(true, Ordering::SeqCst);
    store_position(start_ms);
    clear_song_keys();
    if apply_initial_group {
        if let Some(cfg) = initial_config {
            set_song_display(cfg);
            fpm_group_config_to_shared(&shared, &cfg);
        } else {
            clear_song_display();
        }
        if let Some(km) = initial_keymap.as_ref() {
            set_song_keymap(km.clone());
            fpm_group_keymap_to_shared(&shared, km);
        } else {
            clear_song_keymap();
        }
    }
    let loop_config = if apply_initial_group {
        initial_config
    } else {
        None
    };
    let loop_keymap = if apply_initial_group {
        initial_keymap
    } else {
        None
    };

    let handle = thread::Builder::new()
        .name("kwpiano-song-playback".to_string())
        .spawn(move || {
            let mut pos_ms = thread_start;
            let mut idx = start_idx;
            let mut current_sustain = initial_sustain;
            let mut current_pitch = initial_pitch;
            let mut live_active: HashMap<u16, Vec<(u8, i8)>> = HashMap::new();
            let mut midi_active: HashMap<(i8, u8), Vec<u8>> = HashMap::new();
            let mut need_restore = true;
            let mut last_tick = Instant::now();
            loop {
                if stop_thread.load(Ordering::Relaxed) {
                    break;
                }
                let paused_now = pause_thread.load(Ordering::Relaxed);
                let now = Instant::now();
                let dt_ms = now.duration_since(last_tick).as_secs_f64() * 1000.0;
                last_tick = now;
                if paused_now {
                    need_restore = true;
                    thread::sleep(Duration::from_millis(2));
                    continue;
                }
                if need_restore {
                    shared_thread.send_playback(SynthMsg::SustainLevel(current_sustain));
                    if let Some(semi) = current_pitch {
                        shared_thread.send_playback(SynthMsg::PitchBend(semi));
                    }
                    need_restore = false;
                }
                pos_ms += dt_ms
                    * playback_speed() as f64
                    * if is_midi { tempo_scale() as f64 } else { 1.0 };
                while idx < events.len() && events[idx].time_ms <= pos_ms {
                    match &events[idx].action {
                        PlayAction::FpmKey {
                            vk,
                            down,
                            note,
                            vel,
                            channel,
                        } => {
                            if *down {
                                if let Some(snap) = shared_thread.live_keys() {
                                    if let Some((n, v, ch)) = live_fpm_note(&snap, *vk) {
                                        crate::synth::channel_notes::note_on(ch, n);
                                        shared_thread
                                            .send_playback(SynthMsg::NoteOn { note: n, vel: v });
                                        live_active.entry(*vk).or_default().push((n, ch));
                                    }
                                } else {
                                    let n = *note;
                                    let v = (*vel).max(1);
                                    let ch = *channel;
                                    crate::synth::channel_notes::note_on(ch, n);
                                    shared_thread
                                        .send_playback(SynthMsg::NoteOn { note: n, vel: v });
                                    live_active.entry(*vk).or_default().push((n, ch));
                                }
                            } else if let Some(notes) = live_active.remove(vk) {
                                for (n, ch) in notes {
                                    crate::synth::channel_notes::note_off(ch, n);
                                    shared_thread.send_playback(SynthMsg::NoteOff { note: n });
                                }
                            }
                        }
                        PlayAction::Midi { msg, channel } => {
                            if let Some(out) = process_midi_playback_msg(
                                &shared_thread,
                                is_midi,
                                *channel,
                                *msg,
                                &mut midi_active,
                            ) {
                                match out {
                                    SynthMsg::NoteOn { note, vel } if !is_midi && vel > 0 => {
                                        crate::synth::channel_notes::note_on(*channel, note);
                                    }
                                    SynthMsg::NoteOff { note } if !is_midi => {
                                        crate::synth::channel_notes::note_off(*channel, note);
                                    }
                                    SynthMsg::NoteOn { note, vel: 0 } if !is_midi => {
                                        crate::synth::channel_notes::note_off(*channel, note);
                                    }
                                    _ => {}
                                }
                                match out {
                                    SynthMsg::SustainLevel(l) => {
                                        current_sustain = l.clamp(0.0, 1.0)
                                    }
                                    SynthMsg::Sustain(on) => {
                                        current_sustain = if on { 1.0 } else { 0.0 }
                                    }
                                    SynthMsg::ControlChange { cc: 64, val } => {
                                        current_sustain = val as f32 / 127.0;
                                    }
                                    SynthMsg::PitchBend(s) => current_pitch = Some(s),
                                    _ => {}
                                }
                                shared_thread.send_playback(out);
                            }
                        }
                        PlayAction::Key { vk, down } => set_song_key(*vk, *down),
                        PlayAction::Config(cfg) => {
                            if apply_initial_group_thread || events[idx].time_ms > 0.0 {
                                set_song_display(*cfg);
                                fpm_group_config_to_shared(&shared_thread, cfg);
                            }
                        }
                        PlayAction::KeyMap(km) => {
                            if apply_initial_group_thread || events[idx].time_ms > 0.0 {
                                set_song_keymap(km.clone());
                                fpm_group_keymap_to_shared(&shared_thread, km);
                            }
                        }
                    }
                    idx += 1;
                }
                store_position(pos_ms.min(thread_duration));
                if idx >= events.len() && pos_ms >= thread_duration {
                    if LOOP_PLAYBACK.load(Ordering::Relaxed) {
                        // Release the old pass, reset the timeline and loop back
                        // to the start with the song's initial display/keymap.
                        shared_thread.send_playback(SynthMsg::AllNotesOff);
                        shared_thread.send_playback(SynthMsg::SustainLevel(0.0));
                        if current_pitch.take().is_some() {
                            shared_thread.send_playback(SynthMsg::PitchBend(0.0));
                        }
                        current_sustain = 0.0;
                        pos_ms = 0.0;
                        idx = 0;
                        need_restore = false;
                        live_active.clear();
                        midi_active.clear();
                        clear_song_keys();
                        if let Some(cfg) = loop_config {
                            set_song_display(cfg);
                            fpm_group_config_to_shared(&shared_thread, &cfg);
                        } else {
                            clear_song_display();
                        }
                        if let Some(km) = loop_keymap.as_ref() {
                            set_song_keymap(km.clone());
                            fpm_group_keymap_to_shared(&shared_thread, km);
                        } else {
                            clear_song_keymap();
                        }
                        store_position(0.0);
                        last_tick = Instant::now();
                        continue;
                    }
                    break;
                }
                thread::sleep(Duration::from_millis(2));
            }
            let stopped = stop_thread.load(Ordering::Relaxed);
            if !stopped {
                // Natural end: release the pedal and let dampers terminate the
                // remaining voices, rather than cutting them with a panic.
                shared_thread.send_playback(SynthMsg::SustainLevel(0.0));
                store_position(thread_duration);
            }
            clear_song_keys();
            clear_song_display();
            clear_song_keymap();
            let finished_naturally = !stopped;
            if let Ok(mut st) = playback_lock().lock() {
                if st
                    .stop
                    .as_ref()
                    .map(|s| Arc::ptr_eq(s, &stop_thread))
                    .unwrap_or(false)
                {
                    st.playing = false;
                    st.paused = false;
                    st.stop = None;
                    st.pause = None;
                    st.finished = finished_naturally;
                }
            }
            PLAYING.store(false, Ordering::SeqCst);
            if finished_naturally {
                crate::log::log(format!("song: finished {}", thread_title));
            }
        })
        .map_err(|e| format!("spawn playback thread: {e}"))?;

    let mut st = playback_lock()
        .lock()
        .map_err(|_| "playback lock poisoned")?;
    st.playing = true;
    st.paused = start_paused;
    st.finished = false;
    st.stop = Some(stop);
    st.pause = Some(pause);
    st.handle = Some(handle);
    st.title = title.clone();
    st.path = Some(path.to_path_buf());
    st.duration_ms = duration_ms;
    st.events = count;
    st.meta = meta;
    st.midi_info = midi_info;
    st.orig_tempo_bpm = orig_tempo_bpm;
    st.disk_tempo_bpm = orig_tempo_bpm;
    st.midi_base_footer = midi_base_footer;
    st.midi_baked_offset = midi_baked_offset;
    st.midi_compiled_offset = midi_compiled_offset;
    st.meta_dirty = meta_dirty;
    drop(st);

    crate::log::log(format!("song: playback rate {:.2}x", playback_speed()));
    crate::log::log(format!(
        "song: playing {} ({} events, {:.1}s) from {}{}",
        title_log,
        count,
        duration_ms / 1000.0,
        path_log,
        if start_paused { " [paused]" } else { "" }
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{live_fpm_note, process_midi_playback_msg, transpose_midi_export_msg};
    use crate::keymap::KeyMap;
    use crate::keys::LiveKeySnapshot;
    use crate::synth::{SynthMsg, SynthShared};
    use std::collections::HashMap;

    #[test]
    fn midi_note_follows_live_key_and_releases_transposed_note() {
        let mut km = KeyMap::default();
        km.notes.insert(0x31, (0, 0));
        let shared = SynthShared::new();
        shared.set_live_keys(LiveKeySnapshot::build(&km, 2, [0, 0], [80, 100], [0, 1]));
        let mut active = HashMap::new();
        let on = process_midi_playback_msg(
            &shared,
            true,
            0,
            SynthMsg::NoteOn { note: 60, vel: 100 },
            &mut active,
        );
        assert!(matches!(on, Some(SynthMsg::NoteOn { note: 62, vel: 100 })));
        let off = process_midi_playback_msg(
            &shared,
            true,
            0,
            SynthMsg::NoteOff { note: 60 },
            &mut active,
        );
        assert!(matches!(off, Some(SynthMsg::NoteOff { note: 62 })));
        assert!(active.is_empty());
        // Out of range notes are dropped; FPM raw MIDI messages pass through.
        assert!(
            process_midi_playback_msg(
                &shared,
                true,
                0,
                SynthMsg::NoteOn {
                    note: 127,
                    vel: 100
                },
                &mut active,
            )
            .is_none()
        );
        let raw = SynthMsg::NoteOn {
            note: 127,
            vel: 100,
        };
        assert!(matches!(
            process_midi_playback_msg(&shared, false, 0, raw, &mut active),
            Some(SynthMsg::NoteOn {
                note: 127,
                vel: 100
            })
        ));
        assert!(matches!(
            transpose_midi_export_msg(SynthMsg::NoteOff { note: 60 }, -2),
            Some(SynthMsg::NoteOff { note: 58 })
        ));
        assert!(transpose_midi_export_msg(SynthMsg::NoteOn { note: 5, vel: 80 }, -7).is_none());
    }

    #[test]
    fn live_fpm_note_follows_keymap_key_sig_velocity() {
        let mut km = KeyMap::default();
        km.notes.insert(0x31, (0, 0)); // offset 0 (C), left hand

        let base = LiveKeySnapshot::build(&km, 0, [0, 1], [80, 100], [0, 1]);
        assert_eq!(live_fpm_note(&base, 0x31), Some((60, 80, 0)));

        // Live key D (+2 semitones) and velocity 55 both apply to playback.
        let d = LiveKeySnapshot::build(&km, 2, [0, 1], [55, 77], [0, 1]);
        assert_eq!(live_fpm_note(&d, 0x31), Some((62, 55, 0)));

        // Live keymap remap: offset 7 on right hand/octave 1 => 60+12+7+2.
        let mut km2 = km.clone();
        km2.notes.insert(0x31, (7, 1));
        let mapped = LiveKeySnapshot::build(&km2, 2, [0, 1], [55, 77], [0, 1]);
        assert_eq!(live_fpm_note(&mapped, 0x31), Some((81, 77, 1)));

        // Cb (code 13) transposes by -1 semitone (B pitch class, not +11).
        let cb = LiveKeySnapshot::build(&km, 13, [0, 1], [80, 100], [0, 1]);
        assert_eq!(live_fpm_note(&cb, 0x31), Some((59, 80, 0)));

        // Unmapped key in the live keymap produces no note.
        assert_eq!(live_fpm_note(&base, 0x32), None);
    }
}
