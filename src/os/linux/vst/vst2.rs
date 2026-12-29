//! VST2 plug-in hosting on Linux: not supported (VST2 plug-ins are Windows
//! only — `kwp-vst2` is Windows-only). All constructors return an error; the
//! type only exists so the shared `vst` module can name it unconditionally.

use std::path::Path;
use std::sync::Arc;

use crate::vst::VstKind;

/// One VST2 plug-in (never constructed on Linux).
pub struct Vst2Plugin;

impl Vst2Plugin {
    pub fn load_64(
        _path: &Path,
        _sample_rate: u32,
        _block_frames: usize,
    ) -> Result<Arc<Self>, String> {
        Err("VST2 plug-ins are only supported on Windows".to_string())
    }

    pub fn load_32(_path: &Path, _sample_rate: u32) -> Result<Arc<Self>, String> {
        Err("VST2 plug-ins are only supported on Windows".to_string())
    }

    pub fn start(&self) -> Result<(), String> {
        Ok(())
    }

    pub fn has_editor(&self) -> bool {
        false
    }

    pub fn is_remote_32(&self) -> bool {
        false
    }

    pub fn remote_editor_open(&self) -> bool {
        false
    }

    pub fn open_remote_editor(&self) -> Result<(), String> {
        Ok(())
    }

    pub fn close_remote_editor(&self) -> Result<(), String> {
        Ok(())
    }

    // ----- API parity with os::windows::vst::vst2 (never constructed here) ----

    pub fn info(&self) -> &Vst2Info {
        unreachable!("VST2 plug-ins are not supported on Linux")
    }

    pub fn path(&self) -> &Path {
        Path::new("")
    }

    pub fn sample_rate(&self) -> u32 {
        0
    }

    pub fn kind_badge(&self) -> &'static str {
        "VST2"
    }

    pub fn id(&self) -> usize {
        0
    }

    pub fn service_control(&self) -> bool {
        false
    }

    pub fn save_state(&self) -> Result<Vec<u8>, String> {
        Err("VST2 plug-ins are only supported on Windows".to_string())
    }

    pub fn load_state(&self, _blob: &[u8]) -> Result<(), String> {
        Err("VST2 plug-ins are only supported on Windows".to_string())
    }

    pub fn render(
        &self,
        _scratch: &mut Vst2RenderScratch,
        _out: &mut [f32],
        _frames: usize,
        _events: &[[u8; 3]],
    ) -> Result<(), String> {
        Err("VST2 plug-ins are only supported on Windows".to_string())
    }

    pub fn open_editor_window(self: &Arc<Self>) -> Result<Vst2EditorHandle, String> {
        Err("VST2 plug-ins are only supported on Windows".to_string())
    }
}

/// VST2 plug-in metadata (name/vendor/state key); shape shared with Windows.
pub struct Vst2Info {
    pub name: String,
    pub vendor: String,
    pub has_editor: bool,
}

impl Vst2Info {
    pub fn state_key(&self) -> String {
        String::new()
    }
}

/// Per-audio-thread scratch storage for VST2 processing (Linux: unused).
pub struct Vst2RenderScratch;

impl Default for Vst2RenderScratch {
    fn default() -> Self {
        Self
    }
}

impl Vst2RenderScratch {
    pub fn reset(&mut self) {}
}

/// The VST2 editor window (never constructed on Linux).
pub struct Vst2EditorHandle;

impl Vst2EditorHandle {
    pub fn tick(&mut self) {}
    pub fn is_open(&self) -> bool {
        false
    }
    pub fn closed_by_user(&self) -> bool {
        false
    }
    pub fn close(&mut self) {}
    pub fn hwnd(&self) -> isize {
        0
    }
}

/// Probe a 64-bit VST2 DLL: not supported on Linux (never called).
pub fn probe_64(_path: &Path) -> Option<(VstKind, String, String)> {
    None
}

/// Linux has no 32-bit VST2 bridge helper (VST2 is Windows-only).
pub fn bridge_worker_path() -> std::path::PathBuf {
    std::path::PathBuf::new()
}
