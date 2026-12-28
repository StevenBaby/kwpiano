use super::*;

// ----- VST3 instance -----

/// A loaded VST3 instance shared by the audio thread and the editor window.
pub struct VstInstance {
    pub info: PluginInfo,
    pub path: PathBuf,
    pub sample_rate: u32,
    plugin: Arc<Mutex<Plugin>>,
    control: Option<ControlLink>,
}

impl VstInstance {
    pub fn load(
        path: &Path,
        sample_rate: u32,
        restore_state: bool,
        state_override: Option<&[u8]>,
    ) -> Result<Arc<Self>, String> {
        let sr = sample_rate.max(8_000) as f64;
        let mut host = Vst3Host::builder()
            .sample_rate(sr)
            .block_size(CHUNK_FRAMES)
            .input_channels(2)
            .output_channels(2)
            .build()
            .map_err(|e| e.to_string())?;
        let mut plugin = host.load_plugin(path).map_err(|e| e.to_string())?;
        let info = plugin.info().clone();
        if !vst3_info_is_instrument(&info) {
            return Err(
                "not a VST instrument plug-in (effect plugins are not supported as sound sources)"
                    .to_string(),
            );
        }
        if let Some(blob) = state_override {
            match plugin.load_state(blob) {
                Ok(()) => crate::log::log(format!(
                    "vst: restored override state for {} ({} bytes)",
                    info.name,
                    blob.len()
                )),
                Err(e) => crate::log::log(format!(
                    "vst: failed to apply override state for {}: {e}",
                    info.name
                )),
            }
        } else if restore_state {
            let key = vst3_state_key(&info, path);
            match load_state_blob(&key, path) {
                Ok(Some(blob)) => match plugin.load_state(&blob) {
                    Ok(()) => crate::log::log(format!(
                        "vst: restored state for {} ({} bytes)",
                        info.name,
                        blob.len()
                    )),
                    Err(e) => crate::log::log(format!(
                        "vst: failed to restore state for {}: {e}",
                        info.name
                    )),
                },
                Ok(None) => {}
                Err(e) => crate::log::log(format!("vst: state restore skipped: {e}")),
            }
        } else {
            crate::log::log(format!(
                "vst: fresh load for {} (saved state not restored)",
                info.name
            ));
        }
        let control = plugin.control_link();
        plugin
            .start_processing()
            .map_err(|e| format!("start processing: {e}"))?;
        Ok(Arc::new(Self {
            info,
            path: path.to_path_buf(),
            sample_rate: sample_rate.max(8_000),
            plugin: Arc::new(Mutex::new(plugin)),
            control,
        }))
    }

    pub fn has_editor(&self) -> bool {
        self.info.has_gui
    }

    pub(super) fn open_plugin_window(&self) -> Result<PluginWindow, String> {
        let mut win = PluginWindow::with_link(
            self.plugin.clone(),
            self.control
                .clone()
                .map(|link| (link, self.info.name.clone())),
        );
        win.open().map_err(|e| e.to_string())?;
        set_vst3_window_icon(&self.info.name);
        Ok(win)
    }

    pub fn service_control(&self) -> bool {
        if let Some(link) = &self.control {
            let dirty = link.take_dirty();
            let _ = link.service();
            dirty
        } else {
            false
        }
    }

    pub(super) fn state_blob(&self) -> Result<Vec<u8>, String> {
        let plugin = self
            .plugin
            .lock()
            .map_err(|_| "plugin lock poisoned".to_string())?;
        plugin.save_state().map_err(|e| e.to_string())
    }

    pub(super) fn apply_state_blob(&self, blob: &[u8]) -> Result<(), String> {
        let mut plugin = self
            .plugin
            .lock()
            .map_err(|_| "plugin lock poisoned".to_string())?;
        plugin.load_state(blob).map_err(|e| e.to_string())
    }

    pub(super) fn render(
        &self,
        buffers: &mut Option<AudioBuffers>,
        out: &mut [f32],
        sample_rate: f32,
        events: &[Midi3],
    ) -> Result<(), String> {
        let frames = out.len() / 2;
        if frames == 0 || self.sample_rate as f32 != sample_rate.round() {
            return Ok(());
        }
        let bufs = buffers
            .get_or_insert_with(|| AudioBuffers::new(2, 2, CHUNK_FRAMES, sample_rate as f64));
        if bufs.inputs.len() < 2 || bufs.outputs.len() < 2 {
            return Ok(());
        }
        for v in bufs.inputs.iter_mut().chain(bufs.outputs.iter_mut()) {
            if v.len() != frames {
                v.resize(frames, 0.0);
            }
        }
        bufs.block_size = frames;
        bufs.sample_rate = sample_rate as f64;
        bufs.clear();
        let mut plugin = self
            .plugin
            .lock()
            .map_err(|_| "plugin lock poisoned".to_string())?;
        for bytes in events {
            if let Some(ev) = vst3_event_from_midi3(*bytes) {
                let _ = plugin.send_midi_event(ev);
            }
        }
        plugin.process_audio(bufs).map_err(|e| e.to_string())?;
        let l = &bufs.outputs[0];
        let r = &bufs.outputs[1];
        for i in 0..frames {
            out[2 * i] = l[i];
            out[2 * i + 1] = r[i];
        }
        Ok(())
    }
}

/// vst3-host creates its Win32 window with a class that has no icons; give the
/// new editor window the same application icon as the rest of kwpiano.
#[cfg(windows)]
fn set_vst3_window_icon(plugin_name: &str) {
    use std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowExW(
            parent: *mut c_void,
            after: *mut c_void,
            class: *const u16,
            title: *const u16,
        ) -> *mut c_void;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
        fn SendMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn LoadIconW(hinst: *mut c_void, name: *const u16) -> *mut c_void;
        fn LoadImageW(
            hinst: *mut c_void,
            name: *const u16,
            kind: u32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> *mut c_void;
        fn GetSystemMetrics(index: i32) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetCurrentProcessId() -> u32;
    }
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain(std::iter::once(0)).collect() };
    let class = wide("VST3PluginWindow");
    let title = wide(&format!("{plugin_name} - VST3"));
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let mut big = LoadIconW(hinst, 1usize as *const u16);
        if big.is_null() {
            big = LoadIconW(std::ptr::null_mut(), 32512usize as *const u16); // IDI_APPLICATION
        }
        let mut small = LoadImageW(
            hinst,
            1usize as *const u16,
            1,                    // IMAGE_ICON
            GetSystemMetrics(49), // SM_CXSMICON
            GetSystemMetrics(50), // SM_CYSMICON
            0,
        );
        if small.is_null() {
            small = big;
        }
        let our_pid = GetCurrentProcessId();
        let mut after: *mut c_void = std::ptr::null_mut();
        loop {
            let hwnd = FindWindowExW(std::ptr::null_mut(), after, class.as_ptr(), title.as_ptr());
            if hwnd.is_null() {
                break;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == our_pid {
                // WM_SETICON: ICON_BIG = 1, ICON_SMALL = 0
                SendMessageW(hwnd, 0x0080, 1, big as isize);
                SendMessageW(hwnd, 0x0080, 0, small as isize);
                break;
            }
            after = hwnd;
        }
    }
}

#[cfg(not(windows))]
fn set_vst3_window_icon(_plugin_name: &str) {}

pub(super) fn vst3_event_from_midi3(b: Midi3) -> Option<MidiEvent> {
    let channel = MidiChannel::Ch1;
    match b[0] & 0xF0 {
        0x90 if b[2] > 0 => Some(MidiEvent::NoteOn {
            channel,
            note: b[1] & 0x7F,
            velocity: b[2] & 0x7F,
        }),
        0x90 | 0x80 => Some(MidiEvent::NoteOff {
            channel,
            note: b[1] & 0x7F,
            velocity: 0,
        }),
        0xB0 => Some(MidiEvent::ControlChange {
            channel,
            controller: b[1] & 0x7F,
            value: b[2] & 0x7F,
        }),
        0xE0 => {
            let value = ((b[2] as u16 & 0x7F) << 7) | (b[1] as u16 & 0x7F);
            Some(MidiEvent::PitchBend { channel, value })
        }
        0xC0 => Some(MidiEvent::ProgramChange {
            channel,
            program: b[1] & 0x7F,
        }),
        0xD0 => Some(MidiEvent::ChannelAftertouch {
            channel,
            pressure: b[1] & 0x7F,
        }),
        0xA0 => Some(MidiEvent::PolyAftertouch {
            channel,
            note: b[1] & 0x7F,
            pressure: b[2] & 0x7F,
        }),
        _ => None,
    }
}
