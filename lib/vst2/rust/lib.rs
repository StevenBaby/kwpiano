//! Minimal VST2.4 ABI + host wrapper.
//!
//! Used by the 64-bit in-process VST2 host and by the 32-bit bridge worker.
//! The ABI declarations follow the public VST2 SDK layout (as translated in
//! the BSD-3-Clause `vst-audio-worker-sys` crate, itself based on Xaymar's
//! vst2sdk `include/vst.h`).

#![allow(non_snake_case)]

use std::ffi::{CString, c_void};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use windows_sys::Win32::Foundation::FreeLibrary;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW};

pub mod bridge;
pub mod editor;

pub const MAGIC: i32 = i32::from_be_bytes(*b"VstP");
pub const FLAG_HAS_EDITOR: i32 = 1;
pub const FLAG_PROGRAM_CHUNKS: i32 = 1 << 5;
pub const FLAG_CAN_REPLACING: i32 = 1 << 4;
pub const FLAG_CAN_DOUBLE_REPLACING: i32 = 1 << 12;
pub const FLAG_IS_SYNTH: i32 = 1 << 8;

// dispatcher opcodes
pub const OP_OPEN: i32 = 0;
pub const OP_CLOSE: i32 = 1;
pub const OP_SET_PROGRAM: i32 = 2;
pub const OP_GET_PROGRAM: i32 = 3;
pub const OP_SET_SAMPLE_RATE: i32 = 10;
pub const OP_SET_BLOCK_SIZE: i32 = 11;
pub const OP_MAINS_CHANGED: i32 = 12;
pub const OP_EDIT_GET_RECT: i32 = 13;
pub const OP_EDIT_OPEN: i32 = 14;
pub const OP_EDIT_CLOSE: i32 = 15;
pub const OP_EDIT_IDLE: i32 = 19;
pub const OP_GET_CHUNK: i32 = 23;
pub const OP_SET_CHUNK: i32 = 24;
pub const OP_PROCESS_EVENTS: i32 = 25;
pub const OP_GET_EFFECT_NAME: i32 = 45;
pub const OP_GET_VENDOR_STRING: i32 = 47;

// audioMaster callback opcodes
pub const MASTER_AUTOMATE: i32 = 0;
pub const MASTER_VERSION: i32 = 1;
pub const MASTER_CURRENT_ID: i32 = 2;
pub const MASTER_GET_TIME: i32 = 7;
pub const MASTER_PROCESS_EVENTS: i32 = 8;
pub const MASTER_IO_CHANGED: i32 = 13;
pub const MASTER_SIZE_WINDOW: i32 = 15;
pub const MASTER_SAMPLE_RATE: i32 = 16;
pub const MASTER_BLOCK_SIZE: i32 = 17;
pub const MASTER_PROCESS_LEVEL: i32 = 23;
pub const MASTER_VENDOR: i32 = 32;
pub const MASTER_PRODUCT: i32 = 33;
pub const MASTER_VENDOR_VERSION: i32 = 34;
pub const MASTER_CAN_DO: i32 = 37;
pub const MASTER_GET_DIRECTORY: i32 = 41;
pub const MASTER_UPDATE_DISPLAY: i32 = 42;
pub const MASTER_BEGIN_EDIT: i32 = 43;
pub const MASTER_END_EDIT: i32 = 44;

pub type Callback = unsafe extern "C" fn(*mut AEffect, i32, i32, isize, *mut c_void, f32) -> isize;
pub type Process = unsafe extern "C" fn(*mut AEffect, *const *const f32, *mut *mut f32, i32);
pub type Process64 = unsafe extern "C" fn(*mut AEffect, *const *const f64, *mut *mut f64, i32);
pub type SetParameter = unsafe extern "C" fn(*mut AEffect, u32, f32);
pub type GetParameter = unsafe extern "C" fn(*mut AEffect, u32) -> f32;
pub type Entry = unsafe extern "C" fn(Callback) -> *mut AEffect;

#[repr(C)]
pub struct AEffect {
    pub magic: i32,
    pub dispatcher: Option<Callback>,
    pub process: Option<Process>,
    pub set_parameter: Option<SetParameter>,
    pub get_parameter: Option<GetParameter>,
    pub num_programs: i32,
    pub num_params: i32,
    pub num_inputs: i32,
    pub num_outputs: i32,
    pub flags: i32,
    pub resvd1: *mut c_void,
    pub resvd2: *mut c_void,
    pub initial_delay: i32,
    pub real_qualities: i32,
    pub off_qualities: i32,
    pub io_ratio: f32,
    pub object: *mut c_void,
    pub user: *mut c_void,
    pub unique_id: i32,
    pub version: i32,
    pub process_replacing: Option<Process>,
    pub process_double: Option<Process64>,
    pub future: [u8; 56],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ERect {
    pub top: i16,
    pub left: i16,
    pub bottom: i16,
    pub right: i16,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VstMidiEvent {
    kind: i32,
    size: i32,
    offset: i32,
    flags: i32,
    note_length: i32,
    note_offset: i32,
    midi_data: [u8; 4],
    detune: i8,
    note_off_velocity: u8,
    reserved: [u8; 2],
}

impl Default for VstMidiEvent {
    fn default() -> Self {
        Self {
            kind: 1,
            size: std::mem::size_of::<Self>() as i32,
            offset: 0,
            flags: 0,
            note_length: 0,
            note_offset: 0,
            midi_data: [0; 4],
            detune: 0,
            note_off_velocity: 0,
            reserved: [0; 2],
        }
    }
}

#[repr(C)]
struct VstEvents<const N: usize> {
    count: i32,
    reserved: isize,
    events: [*const c_void; N],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct TimeInfo {
    pub sample_pos: f64,
    pub sample_rate: f64,
    pub nanos: f64,
    pub ppq_pos: f64,
    pub tempo: f64,
    pub bar_start_pos: f64,
    pub cycle_start_pos: f64,
    pub cycle_end_pos: f64,
    pub time_sig_numerator: i32,
    pub time_sig_denominator: i32,
    pub smpte_offset: i32,
    pub smpte_frame_rate: i32,
    pub samples_to_next_clock: i32,
    pub flags: i32,
}

/// State reachable from the plug-in's audioMaster callback. Only atomics and
/// immutable data so callbacks may run from the audio thread without locks.
pub(crate) struct HostShared {
    sample_rate: AtomicU32,
    block_frames: AtomicU32,
    editor_open: AtomicBool,
    sample_pos_bits: AtomicU64,
    pub req_width: AtomicU32,
    pub req_height: AtomicU32,
    directory: Option<CString>,
    time: std::cell::UnsafeCell<TimeInfo>,
}
unsafe impl Sync for HostShared {}

thread_local! {
    static LOADING_HOST: std::cell::Cell<*const HostShared> = const { std::cell::Cell::new(std::ptr::null()) };
    static PROCESS_LEVEL: std::cell::Cell<isize> = const { std::cell::Cell::new(1) };
}

struct ProcessGuard;
impl ProcessGuard {
    fn enter() -> Self {
        PROCESS_LEVEL.with(|c| c.set(2));
        Self
    }
}
impl Drop for ProcessGuard {
    fn drop(&mut self) {
        PROCESS_LEVEL.with(|c| c.set(1));
    }
}

unsafe extern "C" fn host_callback(
    effect: *mut AEffect,
    opcode: i32,
    index: i32,
    value: isize,
    ptr: *mut c_void,
    _opt: f32,
) -> isize {
    if opcode == MASTER_VERSION {
        return 2400;
    }
    if opcode == MASTER_CURRENT_ID {
        return 0;
    }
    let state = if !effect.is_null() {
        unsafe {
            let p = (*effect).resvd1 as *const HostShared;
            if !p.is_null() {
                p
            } else {
                LOADING_HOST.with(|c| c.get())
            }
        }
    } else {
        LOADING_HOST.with(|c| c.get())
    };
    if state.is_null() {
        return 0;
    }
    unsafe {
        let state = &*state;
        match opcode {
            MASTER_PROCESS_LEVEL => PROCESS_LEVEL.with(|c| c.get()),
            MASTER_SAMPLE_RATE => state.sample_rate.load(Ordering::Relaxed) as isize,
            MASTER_BLOCK_SIZE => state.block_frames.load(Ordering::Relaxed) as isize,
            MASTER_GET_TIME => {
                let t = state.time.get();
                (*t).sample_rate = state.sample_rate.load(Ordering::Relaxed) as f64;
                (*t).sample_pos = f64::from_bits(state.sample_pos_bits.load(Ordering::Relaxed));
                (*t).tempo = 120.0;
                (*t).time_sig_numerator = 4;
                (*t).time_sig_denominator = 4;
                (*t).flags = 0;
                let _ = value;
                t as isize
            }
            MASTER_VENDOR | MASTER_PRODUCT => {
                if ptr.is_null() {
                    return 0;
                }
                let text = if opcode == MASTER_VENDOR {
                    b"kwpiano\0".as_slice()
                } else {
                    b"kwpiano VST2 host\0".as_slice()
                };
                std::ptr::copy_nonoverlapping(text.as_ptr(), ptr.cast(), text.len());
                1
            }
            MASTER_VENDOR_VERSION => 100,
            MASTER_CAN_DO => {
                if ptr.is_null() {
                    return 0;
                }
                let mut bytes = [0u8; 128];
                for (i, b) in bytes.iter_mut().enumerate() {
                    *b = *ptr.cast::<u8>().add(i);
                    if *b == 0 {
                        let s = &bytes[..i];
                        return isize::from(matches!(
                            s,
                            b"sendVstEvents"
                                | b"sendVstMidiEvent"
                                | b"receiveVstEvents"
                                | b"receiveVstMidiEvent"
                                | b"sendVstTimeInfo"
                                | b"sizeWindow"
                                | b"startStopProcess"
                                | b"shellCategory"
                        ));
                    }
                }
                0
            }
            MASTER_GET_DIRECTORY => state.directory.as_ref().map_or(0, |d| d.as_ptr() as isize),
            MASTER_UPDATE_DISPLAY => 1,
            MASTER_BEGIN_EDIT | MASTER_END_EDIT => 1,
            MASTER_AUTOMATE => 1,
            MASTER_PROCESS_EVENTS => 0,
            MASTER_IO_CHANGED => 1,
            MASTER_SIZE_WINDOW => {
                if state.editor_open.load(Ordering::Acquire)
                    && index > 0
                    && value > 0
                    && index <= 8192
                    && value <= 8192
                {
                    state.req_width.store(index as u32, Ordering::Release);
                    state.req_height.store(value as u32, Ordering::Release);
                    1
                } else {
                    0
                }
            }
            _ => 0,
        }
    }
}

#[derive(Clone)]
pub struct Vst2Info {
    pub name: String,
    pub vendor: String,
    pub unique_id: i32,
    pub inputs: usize,
    pub outputs: usize,
    pub num_params: i32,
    pub num_programs: i32,
    pub flags: i32,
    pub has_editor: bool,
    pub has_chunk: bool,
    pub initial_delay: i32,
}

impl Vst2Info {
    /// True when the plug-in is a sound-generating instrument (not an audio
    /// effect). Instruments set `effFlagsIsSynth`; a few old ones rely only on
    /// having no audio inputs.
    pub fn is_instrument(&self) -> bool {
        self.outputs > 0 && (self.flags & FLAG_IS_SYNTH != 0 || self.inputs == 0)
    }

    /// Stable state-file key: unique id + sanitized effect name.
    pub fn state_key(&self) -> String {
        format!(
            "VST2_{:08x}_{}",
            self.unique_id as u32,
            sanitize_name(&self.name)
        )
    }
}

pub fn sanitize_name(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(40)
        .collect();
    if out.is_empty() {
        out.push_str("plugin");
    }
    out
}

struct Library(isize);
unsafe impl Send for Library {}
unsafe impl Sync for Library {}
impl Drop for Library {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                FreeLibrary(self.0 as _);
            }
        }
    }
}

pub(crate) struct Vst2Core {
    _lib: Library,
    pub(crate) effect: *mut AEffect,
    pub(crate) host: Arc<HostShared>,
    pub(crate) sample_rate: u32,
    pub(crate) block_frames: usize,
}
unsafe impl Send for Vst2Core {}

impl Drop for Vst2Core {
    fn drop(&mut self) {
        unsafe {
            if let Some(disp) = (*self.effect).dispatcher {
                disp(self.effect, OP_CLOSE, 0, 0, std::ptr::null_mut(), 0.0);
            }
        }
    }
}

#[derive(Default)]
pub struct Vst2Scratch {
    inputs: Vec<Vec<f32>>,
    outputs: Vec<Vec<f32>>,
}
unsafe impl Send for Vst2Scratch {}

/// Loaded VST2 plug-in (64-bit in-process or inside the 32-bit worker).
pub struct Vst2Instance {
    core: Mutex<Vst2Core>,
    info: Vst2Info,
    path: std::path::PathBuf,
}

unsafe impl Send for Vst2Instance {}
unsafe impl Sync for Vst2Instance {}

fn read_dispatch_string(effect: *mut AEffect, opcode: i32, max: usize) -> String {
    let mut buf = vec![0u8; max];
    unsafe {
        if let Some(disp) = (*effect).dispatcher {
            disp(effect, opcode, 0, 0, buf.as_mut_ptr() as *mut c_void, 0.0);
        }
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).trim().to_string()
}

impl Vst2Instance {
    pub fn load(path: &Path, sample_rate: u32, block_frames: usize) -> Result<Arc<Self>, String> {
        let sr = sample_rate.max(8000);
        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let module = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), 0x8) };
        if module.is_null() {
            return Err(format!("LoadLibrary failed for {}", path.display()));
        }
        let lib = Library(module as isize);
        let proc = unsafe {
            let p = GetProcAddress(module, c"VSTPluginMain".as_ptr() as *const u8);
            if p.is_some() {
                p
            } else {
                GetProcAddress(module, c"main".as_ptr() as *const u8)
            }
        };
        let Some(proc) = proc else {
            return Err("missing VSTPluginMain/main export".to_string());
        };
        let entry: Entry = unsafe { std::mem::transmute(proc) };
        let dir = path
            .parent()
            .and_then(|p| p.to_str())
            .and_then(|s| CString::new(s).ok());
        let host = Arc::new(HostShared {
            sample_rate: AtomicU32::new(sr),
            block_frames: AtomicU32::new(block_frames as u32),
            editor_open: AtomicBool::new(false),
            sample_pos_bits: AtomicU64::new(0),
            req_width: AtomicU32::new(0),
            req_height: AtomicU32::new(0),
            directory: dir,
            time: std::cell::UnsafeCell::new(TimeInfo::default()),
        });
        let prev = LOADING_HOST.with(|c| c.replace(Arc::as_ptr(&host)));
        let effect = unsafe { entry(host_callback) };
        LOADING_HOST.with(|c| c.set(prev));
        if effect.is_null() || !effect.is_aligned() {
            return Err("VSTPluginMain returned null".to_string());
        }
        let fields = unsafe { &*effect };
        if fields.magic != MAGIC
            || fields.dispatcher.is_none()
            || (fields.process_replacing.is_none() && fields.process_double.is_none())
            || !(0..=64).contains(&fields.num_inputs)
            || !(0..=64).contains(&fields.num_outputs)
            || !(0..=16384).contains(&fields.num_params)
        {
            if fields.magic == MAGIC {
                if let Some(disp) = fields.dispatcher {
                    unsafe { disp(effect, OP_CLOSE, 0, 0, std::ptr::null_mut(), 0.0) };
                }
            }
            return Err("not a valid VST2.4 plug-in".to_string());
        }
        unsafe {
            (*effect).resvd1 = Arc::as_ptr(&host) as *mut c_void;
        }
        let disp = fields.dispatcher.unwrap();
        unsafe {
            disp(effect, OP_OPEN, 0, 0, std::ptr::null_mut(), 0.0);
        }
        let fields = unsafe { &*effect };
        let inputs = fields.num_inputs.max(0) as usize;
        let outputs = fields.num_outputs.max(0) as usize;
        let num_params = fields.num_params;
        let num_programs = fields.num_programs;
        let flags = fields.flags;
        let unique_id = fields.unique_id;
        let initial_delay = fields.initial_delay.max(0);
        let name = read_dispatch_string(effect, OP_GET_EFFECT_NAME, 256);
        let vendor = read_dispatch_string(effect, OP_GET_VENDOR_STRING, 256);
        let name = if name.trim().is_empty() {
            path.file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "VST2 Plugin".to_string())
        } else {
            name
        };
        let info = Vst2Info {
            name,
            vendor,
            unique_id,
            inputs,
            outputs,
            num_params,
            num_programs,
            flags,
            has_editor: flags & FLAG_HAS_EDITOR != 0,
            has_chunk: flags & FLAG_PROGRAM_CHUNKS != 0,
            initial_delay,
        };
        if !info.is_instrument() {
            unsafe {
                disp(effect, OP_CLOSE, 0, 0, std::ptr::null_mut(), 0.0);
            }
            return Err(
                "not a VST instrument plug-in (effect plugins and other DLLs are not supported)"
                    .to_string(),
            );
        }
        unsafe {
            disp(
                effect,
                OP_SET_SAMPLE_RATE,
                0,
                0,
                std::ptr::null_mut(),
                sr as f32,
            );
            disp(
                effect,
                OP_SET_BLOCK_SIZE,
                0,
                block_frames as isize,
                std::ptr::null_mut(),
                0.0,
            );
            disp(effect, OP_MAINS_CHANGED, 0, 1, std::ptr::null_mut(), 0.0);
        }
        Ok(Arc::new(Self {
            core: Mutex::new(Vst2Core {
                _lib: lib,
                effect,
                host,
                sample_rate: sr,
                block_frames,
            }),
            info,
            path: path.to_path_buf(),
        }))
    }

    pub fn info(&self) -> &Vst2Info {
        &self.info
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn sample_rate(&self) -> u32 {
        self.core.lock().map(|c| c.sample_rate).unwrap_or(48_000)
    }

    pub fn has_editor(&self) -> bool {
        self.info.has_editor
    }

    /// Render `frames` stereo frames into `out` (interleaved). Inputs are
    /// silence (instrument use). `events` are 3-byte MIDI messages applied at
    /// the start of the block.
    pub fn process(
        &self,
        scratch: &mut Vst2Scratch,
        out: &mut [f32],
        frames: usize,
        events: &[[u8; 3]],
    ) -> Result<(), String> {
        let core = self.core.lock().map_err(|_| "vst2 lock poisoned")?;
        let effect = core.effect;
        let inputs = self.info.inputs;
        let outputs = self.info.outputs;
        // Prepare scratch channel vectors.
        if scratch.inputs.len() < inputs {
            scratch
                .inputs
                .resize_with(inputs, || vec![0.0; core.block_frames.max(frames)]);
        }
        if scratch.outputs.len() < outputs {
            scratch
                .outputs
                .resize_with(outputs, || vec![0.0; core.block_frames.max(frames)]);
        }
        for ch in &mut scratch.inputs {
            if ch.len() < frames {
                ch.resize(frames, 0.0);
            }
            ch[..frames].fill(0.0);
        }
        for ch in &mut scratch.outputs {
            if ch.len() < frames {
                ch.resize(frames, 0.0);
            }
            ch[..frames].fill(0.0);
        }
        let disp = unsafe { (*effect).dispatcher }.ok_or("missing dispatcher")?;
        // MIDI events: VST2 uses an array of VstMidiEvent pointers via
        // effProcessEvents. Call it on every block even with zero events:
        // some instruments (e.g. Pianissimo) queue notes generated by their
        // own GUI keyboard internally and only flush/render them when the host
        // calls effProcessEvents.
        {
            let n = events.len().min(64);
            let mut evs = [VstMidiEvent::default(); 64];
            let mut ptrs: [*const c_void; 64] = [std::ptr::null(); 64];
            for (i, bytes) in events.iter().take(n).enumerate() {
                evs[i].midi_data = [bytes[0], bytes[1], bytes[2], 0];
                ptrs[i] = (&evs[i] as *const VstMidiEvent).cast();
            }
            let list = VstEvents {
                count: n as i32,
                reserved: 0,
                events: ptrs,
            };
            unsafe {
                disp(
                    effect,
                    OP_PROCESS_EVENTS,
                    0,
                    0,
                    (&list as *const VstEvents<64>) as *mut c_void,
                    0.0,
                );
            }
        }
        // Build per-channel pointers.
        let mut in_ptrs: [*const f32; 64] = [std::ptr::null(); 64];
        let mut out_ptrs: [*mut f32; 64] = [std::ptr::null_mut(); 64];
        for ch in 0..inputs {
            in_ptrs[ch] = scratch.inputs[ch].as_ptr();
        }
        for ch in 0..outputs {
            out_ptrs[ch] = scratch.outputs[ch].as_mut_ptr();
        }
        let _guard = ProcessGuard::enter();
        unsafe {
            if let Some(pr) = (*effect).process_replacing {
                pr(
                    effect,
                    in_ptrs.as_ptr(),
                    out_ptrs.as_mut_ptr(),
                    frames as i32,
                );
            } else if let Some(pd) = (*effect).process_double {
                // Rare double-only plug-ins: convert through f64 scratch.
                let fin = vec![0.0f64; frames.max(1)];
                let mut fout = vec![0.0f64; frames.max(1)];
                let mut in64: [*const f64; 64] = [std::ptr::null(); 64];
                let mut out64: [*mut f64; 64] = [std::ptr::null_mut(); 64];
                let n = outputs.max(inputs).min(64);
                for ch in 0..inputs {
                    in64[ch] = fin.as_ptr();
                }
                for ch in 0..outputs {
                    out64[ch] = fout.as_mut_ptr();
                }
                let _ = n;
                pd(effect, in64.as_ptr(), out64.as_mut_ptr(), frames as i32);
                for i in 0..frames {
                    let l = fout[i] as f32;
                    out[2 * i] = l;
                    out[2 * i + 1] = l;
                }
                return Ok(());
            } else {
                return Err("plug-in has no process function".to_string());
            }
        }
        // Copy outputs to interleaved stereo.
        match outputs {
            0 => {
                for v in out[..frames * 2].iter_mut() {
                    *v = 0.0;
                }
            }
            1 => {
                let mono = &scratch.outputs[0];
                for i in 0..frames {
                    out[2 * i] = mono[i];
                    out[2 * i + 1] = mono[i];
                }
            }
            _ => {
                let l = &scratch.outputs[0];
                let r = &scratch.outputs[1];
                for i in 0..frames {
                    out[2 * i] = l[i];
                    out[2 * i + 1] = r[i];
                }
            }
        }
        let pos = f64::from_bits(core.host.sample_pos_bits.load(Ordering::Relaxed)) + frames as f64;
        core.host
            .sample_pos_bits
            .store(pos.to_bits(), Ordering::Relaxed);
        Ok(())
    }

    /// Save plug-in state: program chunk if supported, else program index +
    /// all normalized parameter values.
    pub fn save_state(&self) -> Result<Vec<u8>, String> {
        let core = self.core.lock().map_err(|_| "vst2 lock poisoned")?;
        let effect = core.effect;
        let disp = unsafe { (*effect).dispatcher }.ok_or("missing dispatcher")?;
        if self.info.flags & FLAG_PROGRAM_CHUNKS != 0 {
            let mut ptr: *mut c_void = std::ptr::null_mut();
            let size = unsafe {
                disp(
                    effect,
                    OP_GET_CHUNK,
                    0,
                    0,
                    (&mut ptr as *mut *mut c_void).cast(),
                    0.0,
                )
            };
            if size > 0 && !ptr.is_null() && size <= 64 * 1024 * 1024 {
                let bytes = unsafe { std::slice::from_raw_parts(ptr as *const u8, size as usize) };
                return Ok(bytes.to_vec());
            }
            if size < 0 {
                return Err("GetChunk failed".to_string());
            }
        }
        let mut out = Vec::new();
        let program = if self.info.num_programs > 0 {
            unsafe { disp(effect, OP_GET_PROGRAM, 0, 0, std::ptr::null_mut(), 0.0) as i32 }
        } else {
            0
        };
        out.extend_from_slice(&program.to_le_bytes());
        if let Some(get) = unsafe { (*effect).get_parameter } {
            for i in 0..self.info.num_params {
                let v = unsafe { get(effect, i as u32) };
                let v = if v.is_finite() {
                    v.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        Ok(out)
    }

    pub fn load_state(&self, blob: &[u8]) -> Result<(), String> {
        if blob.is_empty() {
            return Ok(());
        }
        let core = self.core.lock().map_err(|_| "vst2 lock poisoned")?;
        let effect = core.effect;
        let disp = unsafe { (*effect).dispatcher }.ok_or("missing dispatcher")?;
        if self.info.flags & FLAG_PROGRAM_CHUNKS != 0 {
            let mut data = blob.to_vec();
            let res = unsafe {
                disp(
                    effect,
                    OP_SET_CHUNK,
                    0,
                    blob.len() as isize,
                    data.as_mut_ptr() as *mut c_void,
                    0.0,
                )
            };
            let _ = res;
            return Ok(());
        }
        let expect = 4 + self.info.num_params.max(0) as usize * 4;
        if blob.len() != expect {
            return Err("invalid VST2 parameter state".to_string());
        }
        let program = i32::from_le_bytes(blob[..4].try_into().unwrap());
        if self.info.num_programs > 0 {
            unsafe {
                disp(
                    effect,
                    OP_SET_PROGRAM,
                    0,
                    program as isize,
                    std::ptr::null_mut(),
                    0.0,
                );
            }
        }
        if let Some(set) = unsafe { (*effect).set_parameter } {
            for (i, chunk) in blob[4..].chunks_exact(4).enumerate() {
                let v = f32::from_le_bytes(chunk.try_into().unwrap());
                unsafe { set(effect, i as u32, v) };
            }
        }
        Ok(())
    }

    pub fn parameter_count(&self) -> i32 {
        self.info.num_params
    }

    pub fn get_parameter(&self, index: u32) -> f32 {
        let Ok(core) = self.core.lock() else {
            return 0.0;
        };
        unsafe {
            (*core.effect)
                .get_parameter
                .map_or(0.0, |g| g(core.effect, index))
        }
    }

    pub fn set_parameter(&self, index: u32, value: f32) -> Result<(), String> {
        let core = self.core.lock().map_err(|_| "vst2 lock poisoned")?;
        let value = if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            0.0
        };
        unsafe {
            if let Some(set) = (*core.effect).set_parameter {
                set(core.effect, index, value);
            }
        }
        Ok(())
    }

    /// Open the plug-in editor window (must be called on the UI/worker main
    /// thread).
    pub fn open_editor(self: &Arc<Self>) -> Result<editor::Vst2EditorWindow, String> {
        editor::Vst2EditorWindow::open(self.clone())
    }

    /// Preferred editor size from `effEditGetRect`, if the plug-in reports one.
    pub fn editor_rect_size(&self) -> Option<(i32, i32)> {
        let Ok(core) = self.core.lock() else {
            return None;
        };
        let effect = core.effect;
        let mut rect: *mut ERect = std::ptr::null_mut();
        let ok = unsafe {
            (*effect)
                .dispatcher
                .map(|d| {
                    d(
                        effect,
                        OP_EDIT_GET_RECT,
                        0,
                        0,
                        (&mut rect as *mut *mut ERect).cast(),
                        0.0,
                    )
                })
                .unwrap_or(0)
        };
        if ok != 0 && !rect.is_null() {
            let r = unsafe { *rect };
            let w = (r.right as i32 - r.left as i32).max(0);
            let h = (r.bottom as i32 - r.top as i32).max(0);
            if w > 0 && h > 0 {
                return Some((w, h));
            }
        }
        None
    }

    pub fn editor_size(&self) -> (i32, i32) {
        self.editor_rect_size().unwrap_or((480, 320))
    }

    pub(crate) fn with_core<R>(&self, f: impl FnOnce(&mut Vst2Core) -> R) -> Result<R, String> {
        let mut core = self.core.lock().map_err(|_| "vst2 lock poisoned")?;
        Ok(f(&mut core))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(inputs: usize, outputs: usize, flags: i32) -> Vst2Info {
        Vst2Info {
            name: "Test".to_string(),
            vendor: String::new(),
            unique_id: 1,
            inputs,
            outputs,
            num_params: 0,
            num_programs: 0,
            flags,
            has_editor: false,
            has_chunk: false,
            initial_delay: 0,
        }
    }

    #[test]
    fn only_sound_generating_instruments_are_accepted() {
        // Effects with audio inputs and no isSynth flag are rejected.
        assert!(!info(2, 2, 0).is_instrument());
        assert!(!info(1, 2, FLAG_CAN_REPLACING).is_instrument());
        // Instruments set effFlagsIsSynth (even with audio inputs).
        assert!(info(2, 2, FLAG_IS_SYNTH).is_instrument());
        // Old instruments without the flag but with no audio inputs still work.
        assert!(info(0, 2, 0).is_instrument());
        // No outputs -> not usable.
        assert!(!info(0, 0, FLAG_IS_SYNTH).is_instrument());
    }
}
