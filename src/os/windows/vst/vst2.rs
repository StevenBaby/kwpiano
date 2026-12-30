//! VST2 plug-in hosting (Windows): 64-bit in-process `kwp-vst2` instances and
//! the 32-bit out-of-process bridge worker (`kwpiano-vst2-host32.exe`).
//!
//! The shared `vst` module talks to VST2 plug-ins only through this module, so
//! it has no platform conditionals.

use std::path::PathBuf;

use std::path::Path;
use std::sync::Arc;

use kwp_vst2::bridge::{BLOCK_FRAMES as V2_BLOCK_FRAMES, Vst2Bridge};
use kwp_vst2::editor::Vst2EditorWindow;
use kwp_vst2::{Vst2Info, Vst2Instance, Vst2Scratch};

use crate::vst::VstKind;

/// One VST2 plug-in: 64-bit in-process, or the 32-bit bridge worker.
pub struct Vst2Plugin {
    kind: Vst2Kind,
}

enum Vst2Kind {
    InProcess(Arc<Vst2Instance>),
    Remote32(Arc<Vst2Bridge>),
}

impl Vst2Plugin {
    /// Load a 64-bit VST2 DLL in-process.
    pub fn load_64(
        path: &Path,
        sample_rate: u32,
        block_frames: usize,
    ) -> Result<Arc<Self>, String> {
        let inst = Vst2Instance::load(path, sample_rate, block_frames)?;
        Ok(Arc::new(Self {
            kind: Vst2Kind::InProcess(inst),
        }))
    }

    /// Load a 32-bit VST2 DLL through the bridge worker (spawns the helper).
    pub fn load_32(path: &Path, sample_rate: u32) -> Result<Arc<Self>, String> {
        let worker = bridge_worker_path();
        if !worker.exists() {
            return Err(format!(
                "32-bit VST2 plug-ins are unavailable: {} not found next to kwpiano.exe (expected kwpiano-vst2-host32-v*.exe or kwpiano-vst2-host32.exe)",
                worker.display()
            ));
        }
        let worker_name = worker.file_name().and_then(|s| s.to_str()).unwrap_or("?");
        if worker_name != BRIDGE_VERSIONED {
            crate::log::log(format!(
                "vst2: using bridge worker {worker_name} (app version {})",
                env!("CARGO_PKG_VERSION")
            ));
        }
        let br = Vst2Bridge::load(&worker, path, sample_rate)?;
        Ok(Arc::new(Self {
            kind: Vst2Kind::Remote32(br),
        }))
    }

    /// Start the plug-in's audio processing (bridge worker: after its state
    /// was restored; in-process plug-ins need nothing).
    pub fn start(&self) -> Result<(), String> {
        match &self.kind {
            Vst2Kind::InProcess(_) => Ok(()),
            Vst2Kind::Remote32(v) => v.start(),
        }
    }

    pub fn info(&self) -> &Vst2Info {
        match &self.kind {
            Vst2Kind::InProcess(v) => v.info(),
            Vst2Kind::Remote32(v) => v.info(),
        }
    }

    pub fn path(&self) -> &Path {
        match &self.kind {
            Vst2Kind::InProcess(v) => v.path(),
            Vst2Kind::Remote32(v) => v.path(),
        }
    }

    pub fn sample_rate(&self) -> u32 {
        match &self.kind {
            Vst2Kind::InProcess(v) => v.sample_rate(),
            Vst2Kind::Remote32(v) => v.sample_rate(),
        }
    }

    pub fn has_editor(&self) -> bool {
        match &self.kind {
            Vst2Kind::InProcess(v) => v.has_editor(),
            Vst2Kind::Remote32(v) => v.info().has_editor,
        }
    }

    /// "VST2" or "VST2 32" badge for the UI.
    pub fn kind_badge(&self) -> &'static str {
        match &self.kind {
            Vst2Kind::InProcess(_) => "VST2",
            Vst2Kind::Remote32(_) => "VST2 32",
        }
    }

    /// True for the 32-bit bridge worker (editor lives in the helper process).
    pub fn is_remote_32(&self) -> bool {
        matches!(self.kind, Vst2Kind::Remote32(_))
    }

    /// Identity pointer used by the UI to tell handles apart.
    pub fn id(&self) -> usize {
        match &self.kind {
            Vst2Kind::InProcess(v) => Arc::as_ptr(v) as usize,
            Vst2Kind::Remote32(v) => Arc::as_ptr(v) as usize,
        }
    }

    /// Engine control link service — VST2 plug-ins channel their editor's
    /// control messages from their own editor thread, so nothing to do here.
    pub fn service_control(&self) -> bool {
        false
    }

    pub fn save_state(&self) -> Result<Vec<u8>, String> {
        match &self.kind {
            Vst2Kind::InProcess(v) => v.save_state(),
            Vst2Kind::Remote32(v) => v.save_state(),
        }
    }

    pub fn load_state(&self, blob: &[u8]) -> Result<(), String> {
        match &self.kind {
            Vst2Kind::InProcess(v) => v.load_state(blob),
            Vst2Kind::Remote32(v) => v.load_state(blob),
        }
    }

    /// Render `frames` stereo frames into `out` (interleaved), applying MIDI
    /// `events` at the start of the block.
    pub fn render(
        &self,
        scratch: &mut Vst2RenderScratch,
        out: &mut [f32],
        frames: usize,
        events: &[[u8; 3]],
    ) -> Result<(), String> {
        match &self.kind {
            Vst2Kind::InProcess(v) => {
                let ev: Vec<[u8; 3]> = events.to_vec();
                v.process(&mut scratch.in_process, out, frames, &ev)
            }
            Vst2Kind::Remote32(v) => {
                for e in events {
                    v.push_midi(*e);
                }
                let mut filled = 0usize;
                while filled < frames {
                    if scratch.bridge_pos >= scratch.bridge_len {
                        if v.read_block(&mut scratch.bridge_buf[..]) {
                            scratch.bridge_len = V2_BLOCK_FRAMES;
                            scratch.bridge_pos = 0;
                        } else {
                            break;
                        }
                    }
                    let avail = scratch.bridge_len - scratch.bridge_pos;
                    let n = avail.min(frames - filled);
                    let src =
                        &scratch.bridge_buf[scratch.bridge_pos * 2..(scratch.bridge_pos + n) * 2];
                    out[filled * 2..(filled + n) * 2].copy_from_slice(src);
                    scratch.bridge_pos += n;
                    filled += n;
                }
                Ok(())
            }
        }
    }

    // ----- editor (32-bit bridge exposes remote open/close; 64-bit returns a
    // local window through `open_editor_window`) ---------------------------------

    /// Whether the remote (32-bit bridge) editor window is open in the helper.
    pub fn remote_editor_open(&self) -> bool {
        match &self.kind {
            Vst2Kind::InProcess(_) => false,
            Vst2Kind::Remote32(v) => v.editor_open(),
        }
    }

    pub fn open_remote_editor(&self) -> Result<(), String> {
        match &self.kind {
            Vst2Kind::InProcess(_) => Ok(()),
            Vst2Kind::Remote32(v) => v.open_editor(),
        }
    }

    pub fn close_remote_editor(&self) -> Result<(), String> {
        match &self.kind {
            Vst2Kind::InProcess(_) => Ok(()),
            Vst2Kind::Remote32(v) => v.close_editor(),
        }
    }

    pub fn open_editor_window(self: &Arc<Self>) -> Result<Vst2EditorHandle, String> {
        match &self.kind {
            Vst2Kind::InProcess(v) => v.clone().open_editor().map(|w| Vst2EditorHandle { win: w }),
            Vst2Kind::Remote32(_) => Err("32-bit plug-in editor is remote".to_string()),
        }
    }
}

/// Per-audio-thread scratch storage for VST2 processing (in-process block
/// buffers, or the home of the bridge's block buffer).
pub struct Vst2RenderScratch {
    in_process: Vst2Scratch,
    bridge_buf: Box<[f32; V2_BLOCK_FRAMES * 2]>,
    bridge_len: usize,
    bridge_pos: usize,
}

impl Default for Vst2RenderScratch {
    fn default() -> Self {
        Self {
            in_process: Vst2Scratch::default(),
            bridge_buf: Box::new([0.0; V2_BLOCK_FRAMES * 2]),
            bridge_len: 0,
            bridge_pos: 0,
        }
    }
}

impl Vst2RenderScratch {
    /// Reset per-plug-in streaming state (called when the active plug-in changes).
    pub fn reset(&mut self) {
        self.bridge_len = 0;
        self.bridge_pos = 0;
    }
}

/// The VST2 editor window (64-bit in-process editor).
pub struct Vst2EditorHandle {
    win: Vst2EditorWindow,
}

impl Vst2EditorHandle {
    pub fn tick(&mut self) {
        self.win.tick();
    }

    pub fn is_open(&self) -> bool {
        self.win.is_open()
    }

    pub fn closed_by_user(&self) -> bool {
        self.win.closed_by_user()
    }

    pub fn close(&mut self) {
        self.win.close();
    }

    pub fn hwnd(&self) -> isize {
        self.win.hwnd()
    }
}

/// Probe a 64-bit VST2 DLL for its kind/vendor/name (loads the DLL briefly).
pub fn probe_64(path: &Path) -> Option<(VstKind, String, String)> {
    match Vst2Instance::load(path, 48_000, 512) {
        Ok(inst) => {
            let info = inst.info();
            let kind = if info.is_instrument() {
                VstKind::Instrument
            } else {
                VstKind::Effect
            };
            Some((kind, info.vendor.clone(), info.name.clone()))
        }
        Err(e) if e.contains("not a VST instrument") => {
            Some((VstKind::Effect, String::new(), String::new()))
        }
        Err(_) => None,
    }
}

/// Path of the 32-bit bridge helper next to the app (or in the cargo target
/// directory when running a debug build).
pub fn bridge_worker_path() -> PathBuf {
    let Ok(exe) = std::env::current_exe() else {
        return PathBuf::from(BRIDGE_VERSIONED);
    };
    let dir = exe.parent().unwrap_or(Path::new("."));
    // Prefer the helper matching the app version, then accept any versioned
    // helper (the helper is version-independent), then the old unversioned name.
    if let Some(path) = resolve_bridge_worker_in(dir) {
        return path;
    }
    // Walk up to a cargo `target` directory (handles debug/release runs and
    // test binaries) and look for the i686 worker built by build.ps1 / cargo.
    for anc in dir.ancestors().take(10) {
        if anc.file_name().and_then(|s| s.to_str()) == Some("target") {
            for prof in ["release", "debug"] {
                let worker_dir = anc.join("i686-pc-windows-msvc").join(prof);
                if let Some(path) = resolve_bridge_worker_in(&worker_dir) {
                    return path;
                }
            }
        }
    }
    dir.join(BRIDGE_VERSIONED)
}

const BRIDGE_VERSIONED: &str = concat!("kwpiano-vst2-host32-v", env!("CARGO_PKG_VERSION"), ".exe");
const BRIDGE_LEGACY: &str = "kwpiano-vst2-host32.exe";

/// Resolve an existing helper in one directory: exact app-version helper, then
/// any other `kwpiano-vst2-host32-v<version>.exe` (highest version preferred),
/// then the legacy unversioned name.
fn resolve_bridge_worker_in(dir: &Path) -> Option<PathBuf> {
    let exact = dir.join(BRIDGE_VERSIONED);
    if exact.is_file() {
        return Some(exact);
    }
    if let Some(versioned) = find_any_versioned_worker_in(dir) {
        return Some(versioned);
    }
    let legacy = dir.join(BRIDGE_LEGACY);
    if legacy.is_file() {
        return Some(legacy);
    }
    None
}

/// Parse the numeric version from `kwpiano-vst2-host32-v<version>.exe`.
fn helper_version(name: &str) -> Option<Vec<u64>> {
    let rest = name
        .strip_prefix("kwpiano-vst2-host32-v")?
        .strip_suffix(".exe")?;
    if rest.is_empty() {
        return None;
    }
    rest.split('.')
        .map(|part| part.parse::<u64>().ok())
        .collect()
}

fn find_any_versioned_worker_in(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut best: Option<(Vec<u64>, std::time::SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(version) = helper_version(name) else {
            continue;
        };
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        let better = match &best {
            None => true,
            Some((best_version, best_modified, _)) => {
                version > *best_version || (version == *best_version && modified > *best_modified)
            }
        };
        if better {
            best = Some((version, modified, path));
        }
    }
    best.map(|(_, _, path)| path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn bridge_worker_accepts_mismatched_versions() {
        let dir =
            std::env::temp_dir().join(format!("kwpiano-vst2-worker-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        assert!(resolve_bridge_worker_in(&dir).is_none());

        let legacy = dir.join(BRIDGE_LEGACY);
        fs::write(&legacy, b"").unwrap();
        assert_eq!(resolve_bridge_worker_in(&dir), Some(legacy.clone()));

        let old = dir.join("kwpiano-vst2-host32-v0.0.1.exe");
        let newer = dir.join("kwpiano-vst2-host32-v0.0.2.exe");
        fs::write(&old, b"").unwrap();
        fs::write(&newer, b"").unwrap();
        assert_eq!(resolve_bridge_worker_in(&dir), Some(newer.clone()));

        let exact = dir.join(BRIDGE_VERSIONED);
        if exact != old && exact != newer {
            fs::write(&exact, b"").unwrap();
            assert_eq!(resolve_bridge_worker_in(&dir), Some(exact));
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
