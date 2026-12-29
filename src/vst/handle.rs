use super::*;
use crate::os::vst::vst2::{Vst2EditorHandle, Vst2Plugin, Vst2RenderScratch};

/// Convert one piano event into 1–2 raw 3-byte MIDI messages (channel 1).
pub fn msg_to_midi3(msg: SynthMsg) -> ([Midi3; 2], usize) {
    match msg {
        SynthMsg::NoteOn { note, vel } => {
            if vel == 0 {
                ([[0x80, note, 0], [0; 3]], 1)
            } else {
                ([[0x90, note & 0x7F, vel.clamp(1, 127)], [0; 3]], 1)
            }
        }
        SynthMsg::NoteOff { note } => ([[0x80, note, 0], [0; 3]], 1),
        SynthMsg::Sustain(on) => ([[0xB0, 64, if on { 127 } else { 0 }], [0; 3]], 1),
        SynthMsg::SustainLevel(level) => {
            let lv = (level.clamp(0.0, 1.0) * 127.0).round() as u8;
            ([[0xB0, 64, lv], [0; 3]], 1)
        }
        SynthMsg::PitchBend(semi) => {
            let v = (8192.0 + semi.clamp(-2.0, 2.0) * 4096.0)
                .round()
                .clamp(0.0, 16383.0) as u16;
            (
                [[0xE0, (v & 0x7F) as u8, ((v >> 7) & 0x7F) as u8], [0; 3]],
                1,
            )
        }
        SynthMsg::ControlChange { cc, val } => ([[0xB0, cc & 0x7F, val & 0x7F], [0; 3]], 1),
        SynthMsg::ProgramChange(p) => ([[0xC0, p & 0x7F, 0], [0; 3]], 1),
        SynthMsg::ChannelAftertouch(p) => ([[0xD0, p & 0x7F, 0], [0; 3]], 1),
        SynthMsg::PolyAftertouch { note, pressure } => {
            ([[0xA0, note & 0x7F, pressure & 0x7F], [0; 3]], 1)
        }
        SynthMsg::AllNotesOff => ([[0xB0, 123, 0], [0; 3]], 1),
        SynthMsg::AllSoundOff => ([[0xB0, 120, 0], [0xB0, 123, 0]], 2),
        SynthMsg::SetPreset(_) => ([[0; 3]; 2], 0),
    }
}

// ----- unified plug-in handle -----

/// Per-audio-thread scratch storage for plug-in processing.
pub struct VstRenderScratch {
    v3_buffers: Option<AudioBuffers>,
    v2: Vst2RenderScratch,
    owner: usize,
}

impl Default for VstRenderScratch {
    fn default() -> Self {
        Self {
            v3_buffers: None,
            v2: Vst2RenderScratch::default(),
            owner: 0,
        }
    }
}

/// The loaded plug-in object itself. Cloned into the editor-host thread so it
/// can create/destroy the plug-in's GUI on the same thread that loaded the
/// plug-in (many plug-ins, e.g. Ample Sound and Kontakt, require the editor to
/// live on the loader thread).
#[derive(Clone)]
enum VstInner {
    Vst3(Arc<VstInstance>),
    /// A VST2 plug-in (64-bit in-process, or the 32-bit bridge worker): the
    /// platform backend hides which one it is.
    Vst2(Arc<Vst2Plugin>),
}

enum EditorCmd {
    Open,
    Close,
    Raise,
    ApplyState {
        blob: Vec<u8>,
        done: std::sync::mpsc::Sender<Result<(), String>>,
    },
}

#[derive(Default)]
struct EditorHostState {
    open: AtomicBool,
    /// Whether the editor window is visible and not covered/minimized at its centre.
    in_front: AtomicBool,
    error: Mutex<Option<String>>,
}

/// UI-thread side of the per-plug-in editor thread.
struct EditorHost {
    tx: Mutex<std::sync::mpsc::Sender<EditorCmd>>,
    state: Arc<EditorHostState>,
    /// Linux has no editor thread: the plug-in is loaded and its editor is
    /// created/serviced on the UI thread itself (JUCE requires the main
    /// thread for its GUI). This holds that thread's editor state. On Windows
    /// the editor host thread owns the editor instead (None).
    local: Option<Mutex<LocalEditor>>,
}

/// Per-thread editor state for the single-threaded Linux path.
struct LocalEditor {
    inner: Option<VstInner>,
    win: Option<VstEditorWindow>,
}

// SAFETY: `LocalEditor` is only ever created on platforms whose editor lives on
// the UI thread (Linux, where `VstEditorWindow` is `Send`). On Windows the
// `local` slot is always `None` (the editor window has a raw HWND and is owned
// by the plug-in's editor thread), so its handle is never shared cross-thread.
unsafe impl Send for LocalEditor {}

impl EditorHost {
    fn send_cmd(&self, cmd: EditorCmd) -> bool {
        // Linux runs editor commands on this (UI/main) thread synchronously
        // (JUCE plug-in GUIs assert when attached from a worker thread);
        // Windows hands them to the plug-in's editor thread.
        if let Some(local) = self.local.as_ref() {
            if let Ok(mut local) = local.lock() {
                Self::local_cmd(&mut local, &self.state, cmd);
                return true;
            }
            return false;
        }
        if let Ok(tx) = self.tx.lock() {
            tx.send(cmd).is_ok()
        } else {
            false
        }
    }

    fn send(&self, cmd: EditorCmd) {
        let _ = self.send_cmd(cmd);
    }

    /// Single-threaded (Linux) editor command handling.
    fn local_cmd(local: &mut LocalEditor, state: &EditorHostState, cmd: EditorCmd) {
        match cmd {
            EditorCmd::Open => {
                if local.win.is_none()
                    && let Some(inner) = local.inner.as_ref()
                {
                    match open_inner_editor(inner) {
                        Ok(w) => {
                            local.win = Some(w);
                            state.open.store(true, Ordering::Release);
                            if let Some(win) = local.win.as_mut() {
                                win.service();
                            }
                        }
                        Err(e) => {
                            state.open.store(false, Ordering::Release);
                            if let Ok(mut g) = state.error.lock() {
                                *g = Some(e);
                            }
                        }
                    }
                }
            }
            EditorCmd::Close => {
                if let Some(mut w) = local.win.take() {
                    w.close();
                }
                state.open.store(false, Ordering::Release);
                state.in_front.store(false, Ordering::Release);
            }
            EditorCmd::Raise => {}
            EditorCmd::ApplyState { blob, done } => {
                // Linux keeps the plug-in on this thread, so the state is
                // applied inline; the caller still gets its reply channel.
                let res = match local.inner.as_ref() {
                    Some(inner) => apply_state_inner(inner, &blob),
                    None => Err("plug-in not loaded".to_string()),
                };
                let _ = done.send(res);
            }
        }
    }

    /// Per-frame editor service: on Linux the UI thread pumps the plug-in's
    /// own window events; on Windows the editor thread services its window, so
    /// there is nothing to do here.
    fn service(&self) {
        let Some(local) = self.local.as_ref() else {
            return;
        };
        if let Ok(mut local) = local.lock() {
            // JUCE / VSTGUI editors only paint while the IRunLoop is being
            // serviced: pump it every frame on this (UI) thread.
            if let Some(VstInner::Vst3(v)) = local.inner.as_ref() {
                v.service_run_loop();
            }
            if let Some(w) = local.win.as_mut() {
                w.service();
            }
            let still_open = local
                .win
                .as_ref()
                .is_some_and(|w| w.is_open() && !w.closed_by_user());
            if !still_open {
                if let Some(mut w) = local.win.take() {
                    w.close();
                }
                self.state.open.store(false, Ordering::Release);
                self.state.in_front.store(false, Ordering::Release);
            } else {
                self.state.in_front.store(true, Ordering::Release);
            }
        }
    }

    fn is_open(&self) -> bool {
        self.state.open.load(Ordering::Acquire)
    }

    fn in_front(&self) -> bool {
        self.state.open.load(Ordering::Acquire) && self.state.in_front.load(Ordering::Acquire)
    }

    fn take_error(&self) -> Option<String> {
        self.state.error.lock().ok().and_then(|mut g| g.take())
    }
}

/// Loaded plug-in handle (VST3, VST2 64-bit, or VST2 32-bit bridge).
pub struct VstHandle {
    inner: VstInner,
    editor: Option<EditorHost>,
}

impl VstHandle {
    pub fn name(&self) -> &str {
        match &self.inner {
            VstInner::Vst3(v) => &v.info.name,
            VstInner::Vst2(v) => &v.info().name,
        }
    }

    pub fn vendor(&self) -> &str {
        match &self.inner {
            VstInner::Vst3(v) => &v.info.vendor,
            VstInner::Vst2(v) => &v.info().vendor,
        }
    }

    pub fn path(&self) -> &Path {
        match &self.inner {
            VstInner::Vst3(v) => &v.path,
            VstInner::Vst2(v) => v.path(),
        }
    }

    pub fn kind_badge(&self) -> &'static str {
        match &self.inner {
            VstInner::Vst3(_) => "VST3",
            VstInner::Vst2(v) => v.kind_badge(),
        }
    }

    pub fn sample_rate(&self) -> u32 {
        match &self.inner {
            VstInner::Vst3(v) => v.sample_rate,
            VstInner::Vst2(v) => v.sample_rate(),
        }
    }

    pub fn has_editor(&self) -> bool {
        match &self.inner {
            VstInner::Vst3(v) => v.has_editor(),
            VstInner::Vst2(v) => v.has_editor(),
        }
    }

    pub fn is_vst2_family(&self) -> bool {
        matches!(self.inner, VstInner::Vst2(_))
    }

    pub fn id(&self) -> usize {
        match &self.inner {
            VstInner::Vst3(v) => Arc::as_ptr(v) as usize,
            VstInner::Vst2(v) => v.id(),
        }
    }

    pub fn service_control(&self) -> bool {
        match &self.inner {
            VstInner::Vst3(v) => v.service_control(),
            VstInner::Vst2(v) => v.service_control(),
        }
    }

    /// Pump the editor's platform events (Linux: run on the UI thread per
    /// frame — the plug-in GUI lives there). No-op on Windows, where the
    /// editor thread services itself.
    pub fn service_editor(&self) {
        if crate::os::vst::editor_needs_ui_service()
            && let Some(host) = self.editor.as_ref()
        {
            host.service();
        }
    }

    /// Whether the plug-in editor (local thread-hosted or 32-bit remote) is open.
    pub fn editor_is_open(&self) -> bool {
        if let VstInner::Vst2(v) = &self.inner
            && v.is_remote_32()
        {
            return v.remote_editor_open();
        }
        self.editor.as_ref().is_some_and(|h| h.is_open())
    }

    /// True when the editor is open and visible on screen (not minimized or
    /// covered at its centre). 32-bit bridge editors are always treated as
    /// visible so their toggle keeps closing them.
    pub fn editor_is_in_front(&self) -> bool {
        if let VstInner::Vst2(v) = &self.inner
            && v.is_remote_32()
        {
            return v.remote_editor_open();
        }
        self.editor.as_ref().is_some_and(|h| h.in_front())
    }

    /// Open the plug-in editor asynchronously; if it is already open the
    /// editor thread brings it to the foreground instead. In-process editors
    /// are created on the plug-in's own loader thread; errors are reported via
    /// [`Self::take_editor_error`]. 32-bit bridge editors open in the helper.
    pub fn open_editor(&self) -> Result<(), String> {
        if let VstInner::Vst2(v) = &self.inner
            && v.is_remote_32()
        {
            return v.open_remote_editor();
        }
        let host = self
            .editor
            .as_ref()
            .ok_or_else(|| "plug-in editor host is unavailable".to_string())?;
        host.send(EditorCmd::Open);
        Ok(())
    }

    pub fn raise_editor(&self) -> Result<(), String> {
        if let VstInner::Vst2(v) = &self.inner
            && v.is_remote_32()
        {
            return Ok(());
        }
        if let Some(host) = &self.editor {
            host.send(EditorCmd::Raise);
        }
        Ok(())
    }

    pub fn close_editor(&self) -> Result<(), String> {
        if let VstInner::Vst2(v) = &self.inner
            && v.is_remote_32()
        {
            return v.close_remote_editor();
        }
        if let Some(host) = &self.editor {
            host.send(EditorCmd::Close);
        }
        Ok(())
    }

    pub fn take_editor_error(&self) -> Option<String> {
        self.editor.as_ref().and_then(|h| h.take_error())
    }

    /// Delete this plug-in's saved configuration/state file.
    pub fn clear_saved_state(&self) -> Result<bool, String> {
        let key = match &self.inner {
            VstInner::Vst3(v) => vst3_state_key(&v.info, &v.path),
            VstInner::Vst2(v) => v.info().state_key(),
        };
        remove_state_blob(&key)
    }

    fn base_state_key(&self) -> String {
        match &self.inner {
            VstInner::Vst3(v) => vst3_state_key(&v.info, &v.path),
            VstInner::Vst2(v) => v.info().state_key(),
        }
    }

    /// Whether a saved state file currently exists on disk for this plug-in.
    pub fn has_saved_state(&self) -> bool {
        let key = self.base_state_key();
        state_path_for_key(&key).is_some_and(|p| p.exists())
    }

    /// Read the plug-in's base saved-state blob from disk (if any).
    pub fn read_saved_state_blob(&self) -> Result<Option<Vec<u8>>, String> {
        load_state_blob(&self.base_state_key(), self.path())
    }

    /// Save the current state to the plug-in's base slot and, when loaded via
    /// a favourite state slot, mirror it into that independent favourite slot.
    pub fn save_state_to_slot(&self, favorite_id: Option<&str>) -> Result<usize, String> {
        let blob = self.state_blob()?;
        let key = self.base_state_key();
        let n = save_state_blob(&key, self.path(), &blob)?;
        if let Some(id) = favorite_id {
            save_state_blob(&super::favorite_state_key(id), self.path(), &blob)?;
        }
        Ok(n)
    }

    /// Capture the live plug-in's full parameter/state blob in memory.
    pub fn state_blob(&self) -> Result<Vec<u8>, String> {
        match &self.inner {
            VstInner::Vst3(v) => v.state_blob(),
            VstInner::Vst2(v) => v.save_state(),
        }
    }

    pub fn apply_state_blob(&self, blob: &[u8]) -> Result<(), String> {
        match &self.inner {
            VstInner::Vst3(v) => v.apply_state_blob(blob),
            VstInner::Vst2(v) => v.load_state(blob),
        }
    }

    /// Apply a state blob asynchronously on the plug-in's editor/loader thread.
    /// Some plug-ins (e.g. Kontakt) block forever when setState/setComponentState
    /// is called from the UI thread, while they accept it on the thread that
    /// loaded the plug-in.
    pub fn apply_state_blob_async(
        &self,
        blob: Vec<u8>,
    ) -> Option<std::sync::mpsc::Receiver<Result<(), String>>> {
        let editor = self.editor.as_ref()?;
        let (tx, rx) = std::sync::mpsc::channel();
        if editor.send_cmd(EditorCmd::ApplyState { blob, done: tx }) {
            Some(rx)
        } else {
            None
        }
    }

    /// Render one block; returns whether audio processing ran successfully.
    fn render(
        &self,
        scratch: &mut VstRenderScratch,
        out: &mut [f32],
        sample_rate: f32,
        events: &[Midi3],
    ) -> Result<(), String> {
        out.fill(0.0);
        let frames = out.len() / 2;
        if frames == 0 || self.sample_rate() as f32 != sample_rate.round() {
            return Ok(());
        }
        match &self.inner {
            VstInner::Vst3(v) => v.render(&mut scratch.v3_buffers, out, sample_rate, events),
            VstInner::Vst2(v) => v.render(&mut scratch.v2, out, frames, events),
        }
    }
}

/// Local editor window for in-process plug-ins (VST3 / VST2 64-bit).
pub enum VstEditorWindow {
    Vst3(PluginWindow),
    Vst2(Vst2EditorHandle),
}

impl VstEditorWindow {
    pub fn service(&mut self) {
        match self {
            VstEditorWindow::Vst3(w) => {
                let _ = w.service_platform_events();
            }
            VstEditorWindow::Vst2(w) => w.tick(),
        }
    }

    pub fn is_open(&self) -> bool {
        match self {
            VstEditorWindow::Vst3(w) => w.is_open(),
            VstEditorWindow::Vst2(w) => w.is_open(),
        }
    }

    pub fn closed_by_user(&self) -> bool {
        match self {
            VstEditorWindow::Vst3(w) => w.closed_by_user(),
            VstEditorWindow::Vst2(w) => w.closed_by_user(),
        }
    }

    pub fn close(&mut self) {
        match self {
            VstEditorWindow::Vst3(w) => w.close(),
            VstEditorWindow::Vst2(w) => w.close(),
        }
    }
}

/// Saved editor outer size in logical pixels (DPI-normalised), keyed by path.
pub(super) fn saved_editor_size(path: &Path) -> Option<(f32, f32)> {
    let key = super::path_key(path);
    crate::config::load()
        .vst_editor_sizes
        .and_then(|m| m.get(&key).copied())
        .filter(|s| s[0].is_finite() && s[1].is_finite() && s[0] > 0.0 && s[1] > 0.0)
        .map(|s| (s[0], s[1]))
}

fn editor_logical_size(hwnd: isize) -> Option<(f32, f32)> {
    crate::os::vst::editor_logical_size(hwnd)
}

fn apply_editor_size(hwnd: isize, path: &Path) {
    if let Some((lw, lh)) = saved_editor_size(path) {
        crate::os::vst::apply_editor_size(hwnd, lw, lh);
    }
}

fn save_editor_size(hwnd: isize, path: &Path, name: &str) {
    let Some((w, h)) = editor_logical_size(hwnd) else {
        return;
    };
    let (rw, rh) = (w.round(), h.round());
    let key = super::path_key(path);
    crate::config::update(|c| {
        let map = c.vst_editor_sizes.get_or_insert_with(Default::default);
        map.insert(key, [rw, rh]);
    });
    crate::log::log(format!(
        "vst: saved editor size for {name} ({rw:.0}x{rh:.0})"
    ));
}

fn pump_thread_messages() {
    crate::os::vst::pump_thread_messages();
}

fn open_inner_editor(inner: &VstInner) -> Result<VstEditorWindow, String> {
    match inner {
        VstInner::Vst3(v) => v.open_plugin_window().map(VstEditorWindow::Vst3),
        VstInner::Vst2(v) => v.open_editor_window().map(VstEditorWindow::Vst2),
    }
}

fn inner_name(inner: &VstInner) -> &str {
    match inner {
        VstInner::Vst3(v) => &v.info.name,
        VstInner::Vst2(v) => &v.info().name,
    }
}

fn inner_path(inner: &VstInner) -> &Path {
    match inner {
        VstInner::Vst3(v) => &v.path,
        VstInner::Vst2(v) => v.path(),
    }
}

fn editor_hwnd_of(inner: &VstInner, win: &VstEditorWindow) -> Option<isize> {
    match win {
        VstEditorWindow::Vst2(w) => Some(w.hwnd()),
        VstEditorWindow::Vst3(_) => {
            crate::os::vst::find_vst3_window(&format!("{} - VST3", inner_name(inner)))
        }
    }
}

fn raise_editor_hwnd(hwnd: isize) {
    crate::os::vst::raise_window(hwnd);
}

fn editor_hwnd_in_front(hwnd: isize) -> bool {
    crate::os::vst::window_in_front(hwnd)
}

fn try_open_editor_host(
    inner: &VstInner,
    win: &mut Option<VstEditorWindow>,
    state: &EditorHostState,
) -> bool {
    if win.is_some() {
        return true;
    }
    match open_inner_editor(inner) {
        Ok(w) => {
            state.open.store(true, Ordering::Release);
            *win = Some(w);
            true
        }
        Err(e) => {
            state.open.store(false, Ordering::Release);
            state.in_front.store(false, Ordering::Release);
            if let Ok(mut g) = state.error.lock() {
                *g = Some(e);
            }
            false
        }
    }
}

fn apply_state_inner(inner: &VstInner, blob: &[u8]) -> Result<(), String> {
    match inner {
        VstInner::Vst3(v) => v.apply_state_blob(blob),
        VstInner::Vst2(v) => v.load_state(blob),
    }
}

/// Editor-host loop running on the plug-in's loader thread. Keeps the thread
/// that created the plug-in alive, creates/destroys its editor window on that
/// thread (essential for many VST3 GUIs), pumps its Win32 message queue and
/// tears the plug-in down here when the UI drops the last handle.
fn run_editor_host(
    inner: VstInner,
    rx: std::sync::mpsc::Receiver<EditorCmd>,
    state: Arc<EditorHostState>,
) {
    let mut win: Option<VstEditorWindow> = None;
    let mut hwnd: Option<isize> = None;
    let open_cmd = |win: &mut Option<VstEditorWindow>, hwnd: &mut Option<isize>| {
        if win.is_none() {
            if try_open_editor_host(&inner, win, &state)
                && let Some(w) = win.as_mut()
            {
                // Let the plug-in finish its own initial layout/resize requests
                // before applying the remembered user size over it.
                w.service();
                pump_thread_messages();
                *hwnd = editor_hwnd_of(&inner, w);
                if let Some(h) = *hwnd {
                    apply_editor_size(h, inner_path(&inner));
                }
            }
        }
        if let Some(h) = *hwnd {
            raise_editor_hwnd(h);
        }
    };
    loop {
        let mut disconnected = false;
        loop {
            match rx.try_recv() {
                Ok(EditorCmd::Open) => open_cmd(&mut win, &mut hwnd),
                Ok(EditorCmd::Raise) => {
                    if let Some(h) =
                        hwnd.or_else(|| win.as_ref().and_then(|w| editor_hwnd_of(&inner, w)))
                    {
                        hwnd = Some(h);
                        raise_editor_hwnd(h);
                    }
                }
                Ok(EditorCmd::Close) => {
                    if let Some(h) = hwnd {
                        save_editor_size(h, inner_path(&inner), inner_name(&inner));
                    }
                    if let Some(mut w) = win.take() {
                        w.close();
                    }
                    hwnd = None;
                    state.open.store(false, Ordering::Release);
                    state.in_front.store(false, Ordering::Release);
                }
                Ok(EditorCmd::ApplyState { blob, done }) => {
                    let res = apply_state_inner(&inner, &blob);
                    let _ = done.send(res);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            break;
        }
        if let Some(w) = win.as_mut() {
            w.service();
            pump_thread_messages();
            if w.closed_by_user() || !w.is_open() {
                if let Some(h) = hwnd {
                    save_editor_size(h, inner_path(&inner), inner_name(&inner));
                }
                w.close();
                win = None;
                hwnd = None;
                state.open.store(false, Ordering::Release);
                state.in_front.store(false, Ordering::Release);
            } else {
                if hwnd.is_none() {
                    hwnd = editor_hwnd_of(&inner, w);
                }
                let in_front = hwnd.is_some_and(editor_hwnd_in_front);
                state.in_front.store(in_front, Ordering::Release);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        } else {
            match rx.recv_timeout(std::time::Duration::from_millis(50)) {
                Ok(EditorCmd::Open) => open_cmd(&mut win, &mut hwnd),
                Ok(EditorCmd::Raise) => {
                    if let Some(h) = hwnd {
                        raise_editor_hwnd(h);
                    }
                }
                Ok(EditorCmd::Close) => {}
                Ok(EditorCmd::ApplyState { blob, done }) => {
                    let res = apply_state_inner(&inner, &blob);
                    let _ = done.send(res);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    }
    if let Some(h) = hwnd {
        save_editor_size(h, inner_path(&inner), inner_name(&inner));
    }
    if let Some(mut w) = win.take() {
        w.close();
    }
    state.open.store(false, Ordering::Release);
    state.in_front.store(false, Ordering::Release);
    // `inner` is dropped here on the loader/editor thread, so plug-in teardown
    // happens on the same thread that constructed it.
    drop(inner);
}

/// Load a VST3 / VST2 64-bit / VST2 32-bit plug-in and restore its saved state.
/// Handle for an in-flight background plug-in load. Can be created very early
/// (from config) so the slow load overlaps window creation and audio setup.
pub struct VstPreload {
    pub path: PathBuf,
    pub started: std::time::Instant,
    pub rx: std::sync::mpsc::Receiver<Result<Arc<VstHandle>, String>>,
}

/// Build a handle whose editor state lives on the UI thread (platforms where
/// `editor_runs_on_ui_thread()` is true).
fn make_ui_thread_handle(inner: VstInner) -> Arc<VstHandle> {
    let state = Arc::new(EditorHostState::default());
    let (etx, _erx) = std::sync::mpsc::channel();
    let host = Some(EditorHost {
        tx: Mutex::new(etx),
        state,
        local: Some(Mutex::new(LocalEditor {
            inner: Some(inner.clone()),
            win: None,
        })),
    });
    Arc::new(VstHandle {
        inner,
        editor: host,
    })
}

pub fn spawn_preload(
    path: PathBuf,
    sample_rate: u32,
    restore_state: bool,
    state_override: Option<Vec<u8>>,
    async_load: bool,
) -> VstPreload {
    let started = std::time::Instant::now();
    let load_path = path.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    // `async_load` (Settings toggle) only matters on platforms where the
    // editor lives on the UI thread (Linux); elsewhere loading is always done
    // on the loader/editor thread.
    let ui_thread_editor = crate::os::vst::editor_runs_on_ui_thread();
    if !ui_thread_editor {
        std::thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                load_inner(
                    &load_path,
                    sample_rate,
                    restore_state,
                    state_override.as_deref(),
                )
            }));
            match res {
                Ok(Ok(inner)) => {
                    let has_local_editor = !matches!(&inner, VstInner::Vst2(v) if v.is_remote_32());
                    let (host, editor_rx) = if has_local_editor {
                        let (etx, erx) = std::sync::mpsc::channel();
                        let state = Arc::new(EditorHostState::default());
                        (
                            Some(EditorHost {
                                tx: Mutex::new(etx),
                                state: state.clone(),
                                local: None,
                            }),
                            Some((erx, state)),
                        )
                    } else {
                        (None, None)
                    };
                    let handle = Arc::new(VstHandle {
                        inner: inner.clone(),
                        editor: host,
                    });
                    if tx.send(Ok(handle)).is_err() {
                        return;
                    }
                    if let Some((erx, state)) = editor_rx {
                        run_editor_host(inner, erx, state);
                    }
                }
                Ok(Err(e)) => {
                    let _ = tx.send(Err(e));
                }
                Err(_) => {
                    let _ = tx.send(Err("plug-in loader panicked".to_string()));
                }
            }
        });
    } else if async_load {
        // Load on a worker thread (fast startup); the editor host itself
        // stays on the UI thread (LocalEditor is only touched from
        // EditorHost::send/service, which run on the UI thread).
        std::thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                load_inner(
                    &load_path,
                    sample_rate,
                    restore_state,
                    state_override.as_deref(),
                )
            }));
            let handle = match res {
                Ok(Ok(inner)) => Ok(make_ui_thread_handle(inner)),
                Ok(Err(e)) => Err(e),
                Err(_) => Err("plug-in loader panicked".to_string()),
            };
            let _ = tx.send(handle);
        });
    } else {
        // Synchronous load on the calling (UI) thread.
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            load_inner(
                &load_path,
                sample_rate,
                restore_state,
                state_override.as_deref(),
            )
        }));
        let handle = match res {
            Ok(Ok(inner)) => Ok(make_ui_thread_handle(inner)),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("plug-in loader panicked".to_string()),
        };
        let _ = tx.send(handle);
    }

    VstPreload { path, started, rx }
}

/// Load a private VST instance for offline audio rendering (no editor host).
pub fn load_offline(path: &Path, sample_rate: u32) -> Result<Arc<VstHandle>, String> {
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        load_inner(path, sample_rate, false, None)
    }));
    match res {
        Ok(Ok(inner)) => Ok(Arc::new(VstHandle {
            inner,
            editor: None,
        })),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("plug-in loader panicked".to_string()),
    }
}

/// Apply the saved (or override) state to a freshly loaded VST2 plug-in.
fn restore_vst2_state(
    inst: &Vst2Plugin,
    path: &Path,
    restore_state: bool,
    state_override: Option<&[u8]>,
    tag: &str,
) -> Result<(), String> {
    let name = &inst.info().name;
    if let Some(blob) = state_override {
        match inst.load_state(blob) {
            Ok(()) => crate::log::log(format!(
                "{tag}: restored override state for {name} ({} bytes)",
                blob.len()
            )),
            Err(e) => crate::log::log(format!(
                "{tag}: failed to apply override state for {name}: {e}"
            )),
        }
    } else if restore_state {
        let key = inst.info().state_key();
        match load_state_blob(&key, path) {
            Ok(Some(blob)) => match inst.load_state(&blob) {
                Ok(()) => crate::log::log(format!(
                    "{tag}: restored state for {name} ({} bytes)",
                    blob.len()
                )),
                Err(e) => {
                    crate::log::log(format!("{tag}: failed to restore state for {name}: {e}"))
                }
            },
            Ok(None) => {}
            Err(e) => crate::log::log(format!("{tag}: state restore skipped: {e}")),
        }
    } else {
        crate::log::log(format!(
            "{tag}: fresh load for {name} (saved state not restored)"
        ));
    }
    Ok(())
}

fn load_inner(
    path: &Path,
    sample_rate: u32,
    restore_state: bool,
    state_override: Option<&[u8]>,
) -> Result<VstInner, String> {
    let fmt = detect_format(path)?;
    let sr = sample_rate.max(8_000);
    match fmt {
        VstFormat::Vst3 => {
            let inst = VstInstance::load(path, sr, restore_state, state_override)?;
            Ok(VstInner::Vst3(inst))
        }
        VstFormat::Vst2_64 => {
            let inst = Vst2Plugin::load_64(path, sr, CHUNK_FRAMES)?;
            restore_vst2_state(&inst, path, restore_state, state_override, "vst2")?;
            Ok(VstInner::Vst2(inst))
        }
        VstFormat::Vst2_32 => {
            let inst = Vst2Plugin::load_32(path, sr)?;
            restore_vst2_state(&inst, path, restore_state, state_override, "vst2(32)")?;
            inst.start()?;
            Ok(VstInner::Vst2(inst))
        }
    }
}

/// Shared VST state: the loaded handle, its MIDI queue and any audio-side
/// error string. Lives inside `SynthShared`.
pub struct VstShared {
    instance: Mutex<Option<Arc<VstHandle>>>,
    pub(super) queue: ArrayQueue<SynthMsg>,
    error: Mutex<Option<String>>,
    active: AtomicBool,
}

impl VstShared {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            instance: Mutex::new(None),
            queue: ArrayQueue::new(QUEUE_CAP),
            error: Mutex::new(None),
            active: AtomicBool::new(false),
        })
    }

    pub fn instance(&self) -> Option<Arc<VstHandle>> {
        self.instance.lock().ok().and_then(|g| g.clone())
    }

    pub fn has_instance(&self) -> bool {
        self.instance.lock().map(|g| g.is_some()).unwrap_or(false)
    }

    /// Install (or clear) the active plug-in. The previous handle is dropped
    /// here on the UI thread once the audio thread releases its block.
    pub fn set_instance(&self, inst: Option<Arc<VstHandle>>) {
        let old = match self.instance.lock() {
            Ok(mut g) => std::mem::replace(&mut *g, inst),
            Err(_) => None,
        };
        drop(old);
        if let Ok(mut g) = self.error.lock() {
            *g = None;
        }
        self.clear_queue();
    }

    pub fn active(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }

    pub fn set_active(&self, on: bool) {
        self.active.store(on, Ordering::Relaxed);
        if !on {
            self.clear_queue();
        }
    }

    pub fn push_msg(&self, msg: SynthMsg) {
        let _ = self.queue.push(msg);
    }

    pub fn clear_queue(&self) {
        while self.queue.pop().is_some() {}
    }

    pub fn panic(&self) {
        self.push_msg(SynthMsg::AllSoundOff);
        self.push_msg(SynthMsg::AllNotesOff);
    }

    pub fn take_error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|mut g| g.take())
    }

    fn set_error(&self, msg: String) {
        if let Ok(mut g) = self.error.lock() {
            if g.is_none() {
                *g = Some(msg);
            }
        }
    }

    /// Render one stereo block through the active plug-in into `out`.
    pub fn render(
        &self,
        scratch: &mut VstRenderScratch,
        out: &mut [f32],
        sample_rate: f32,
    ) -> bool {
        let frames = out.len() / 2;
        out.fill(0.0);
        if frames == 0 || !self.active() {
            return false;
        }
        // Clone the handle and drop the lock before rendering: the UI thread
        // calls `instance()` every frame to service controls, and holding the
        // mutex through a heavy plug-in render would stall UI frames.
        let handle = match self.instance.lock() {
            Ok(g) => g.clone(),
            Err(_) => return false,
        };
        let Some(handle) = handle else {
            return false;
        };
        if handle.sample_rate() as f32 != sample_rate.round() {
            return false;
        }
        if scratch.owner != handle.id() {
            scratch.owner = handle.id();
            scratch.v2.reset();
        }
        let mut events = [[0u8; 3]; 128];
        let mut n = 0usize;
        while n < events.len() {
            let Some(msg) = self.queue.pop() else {
                break;
            };
            let (msgs, count) = msg_to_midi3(msg);
            for m in msgs.into_iter().take(count) {
                if n < events.len() {
                    events[n] = m;
                    n += 1;
                }
            }
        }
        let res = handle.render(scratch, out, sample_rate, &events[..n]);
        match res {
            Ok(()) => true,
            Err(e) => {
                self.set_error(e);
                out.fill(0.0);
                false
            }
        }
    }
}
