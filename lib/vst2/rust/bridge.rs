//! Shared-memory audio bridge + stdin/stdout control protocol between the
//! 64-bit app and the 32-bit VST2 worker process.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
const SYNCHRONIZE: u32 = 0x0010_0000;
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_ALL_ACCESS, MapViewOfFile, OpenFileMappingW, PAGE_READWRITE,
    UnmapViewOfFile,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, EVENT_MODIFY_STATE, OpenEventW, SetEvent, WaitForSingleObject,
};

use crate::Vst2Info;

pub const BLOCK_FRAMES: usize = 256;
pub const AUDIO_CAPACITY: usize = 16;
pub const MAX_AHEAD: u32 = 3;
pub const EVENT_CAPACITY: usize = 512;

pub const HEADER_SIZE: usize = 64;
pub const OFF_MAGIC: usize = 0;
pub const OFF_VERSION: usize = 4;
pub const OFF_BLOCK_FRAMES: usize = 8;
pub const OFF_SAMPLE_RATE: usize = 12;
pub const OFF_CAPACITY: usize = 16;
pub const OFF_MAX_AHEAD: usize = 20;
pub const OFF_WRITE_SEQ: usize = 24;
pub const OFF_READ_SEQ: usize = 28;
pub const OFF_EV_WRITE: usize = 32;
pub const OFF_EV_READ: usize = 36;
pub const OFF_EDITOR_OPEN: usize = 40;
pub const OFF_WORKER_ALIVE: usize = 44;
pub const OFF_REQ_W: usize = 48;
pub const OFF_REQ_H: usize = 52;
pub const AUDIO_OFF: usize = HEADER_SIZE;
pub const AUDIO_BYTES: usize = AUDIO_CAPACITY * BLOCK_FRAMES * 2 * 4;
pub const EVENT_OFF: usize = AUDIO_OFF + AUDIO_BYTES;
pub const EVENT_BYTES: usize = EVENT_CAPACITY * 4;
pub const SHM_SIZE: usize = EVENT_OFF + EVENT_BYTES;

const SHM_MAGIC: u32 = 0x4B57_5632;
const SHM_VERSION: u32 = 1;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// One mapping + the "block consumed" auto-reset event.
pub struct SharedMemory {
    mapping: HANDLE,
    view: *mut u8,
    space_event: HANDLE,
}
unsafe impl Send for SharedMemory {}
unsafe impl Sync for SharedMemory {}

impl SharedMemory {
    pub fn create(name: &str, event_name: &str) -> Result<Arc<Self>, String> {
        let name_w = wide(name);
        let ev_w = wide(event_name);
        let mapping = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                SHM_SIZE as u32,
                name_w.as_ptr(),
            )
        };
        if mapping.is_null() {
            let e = std::io::Error::last_os_error();
            log_worker(&format!("parent CreateFileMappingW failed for {name}: {e}"));
            return Err(format!("CreateFileMappingW failed for {name}: {e}"));
        }
        let view_addr = unsafe { MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, SHM_SIZE) };
        let view = view_addr.Value as *mut u8;
        if view.is_null() {
            unsafe { CloseHandle(mapping) };
            return Err("MapViewOfFile failed".to_string());
        }
        // Zero the header region so atomics start defined.
        unsafe { std::ptr::write_bytes(view, 0, HEADER_SIZE) };
        let space_event = unsafe { CreateEventW(std::ptr::null(), 0, 0, ev_w.as_ptr()) };
        if space_event.is_null() {
            unsafe {
                UnmapViewOfFile(view_addr);
                CloseHandle(mapping);
            }
            return Err("CreateEventW failed".to_string());
        }
        let shm = Self {
            mapping,
            view,
            space_event,
        };
        unsafe {
            shm.atomic(OFF_MAGIC).store(SHM_MAGIC, Ordering::Relaxed);
            shm.atomic(OFF_VERSION)
                .store(SHM_VERSION, Ordering::Relaxed);
            shm.atomic(OFF_BLOCK_FRAMES)
                .store(BLOCK_FRAMES as u32, Ordering::Relaxed);
            shm.atomic(OFF_CAPACITY)
                .store(AUDIO_CAPACITY as u32, Ordering::Relaxed);
            shm.atomic(OFF_MAX_AHEAD)
                .store(MAX_AHEAD, Ordering::Relaxed);
        }
        Ok(Arc::new(shm))
    }

    pub fn open(name: &str, event_name: &str) -> Result<Arc<Self>, String> {
        let name_w = wide(name);
        let ev_w = wide(event_name);
        let mapping = unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, name_w.as_ptr()) };
        if mapping.is_null() {
            let e = std::io::Error::last_os_error();
            log_worker(&format!("worker OpenFileMappingW failed for {name}: {e}"));
            return Err(format!("OpenFileMappingW failed for {name}: {e}"));
        }
        let view_addr = unsafe { MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, SHM_SIZE) };
        let view = view_addr.Value as *mut u8;
        if view.is_null() {
            unsafe { CloseHandle(mapping) };
            return Err("MapViewOfFile failed".to_string());
        }
        let space_event = unsafe { OpenEventW(EVENT_MODIFY_STATE | SYNCHRONIZE, 0, ev_w.as_ptr()) };
        if space_event.is_null() {
            unsafe {
                UnmapViewOfFile(view_addr);
                CloseHandle(mapping);
            }
            return Err("OpenEventW failed".to_string());
        }
        let shm = Self {
            mapping,
            view,
            space_event,
        };
        let header_ok = unsafe {
            shm.atomic(OFF_MAGIC).load(Ordering::Relaxed) == SHM_MAGIC
                && shm.atomic(OFF_VERSION).load(Ordering::Relaxed) == SHM_VERSION
        };
        if !header_ok {
            return Err("shared memory header mismatch".to_string());
        }
        Ok(Arc::new(shm))
    }

    unsafe fn atomic(&self, off: usize) -> &AtomicU32 {
        unsafe { &*(self.view.add(off) as *const AtomicU32) }
    }

    pub fn set_sample_rate(&self, sr: u32) {
        unsafe { self.atomic(OFF_SAMPLE_RATE).store(sr, Ordering::Relaxed) };
    }

    pub fn sample_rate(&self) -> u32 {
        unsafe { self.atomic(OFF_SAMPLE_RATE).load(Ordering::Relaxed) }
    }

    pub fn block_frames(&self) -> usize {
        unsafe { self.atomic(OFF_BLOCK_FRAMES).load(Ordering::Relaxed) as usize }
    }

    fn max_ahead(&self) -> u32 {
        unsafe { self.atomic(OFF_MAX_AHEAD).load(Ordering::Relaxed) }
    }

    pub fn editor_open(&self) -> bool {
        unsafe { self.atomic(OFF_EDITOR_OPEN).load(Ordering::Acquire) != 0 }
    }

    pub fn set_editor_open(&self, open: bool) {
        unsafe {
            self.atomic(OFF_EDITOR_OPEN)
                .store(u32::from(open), Ordering::Release)
        };
    }

    pub fn set_worker_alive(&self, alive: bool) {
        unsafe {
            self.atomic(OFF_WORKER_ALIVE)
                .store(u32::from(alive), Ordering::Release)
        };
    }

    pub fn signal_space(&self) {
        unsafe {
            SetEvent(self.space_event);
        }
    }

    pub fn wait_space(&self, ms: u32) -> bool {
        unsafe { WaitForSingleObject(self.space_event, ms) == WAIT_OBJECT_0 }
    }

    // ----- audio ring (worker producer / main consumer) -----

    pub fn worker_write_available(&self) -> bool {
        unsafe {
            let w = self.atomic(OFF_WRITE_SEQ).load(Ordering::Relaxed);
            let r = self.atomic(OFF_READ_SEQ).load(Ordering::Acquire);
            w.wrapping_sub(r) < self.max_ahead()
        }
    }

    pub fn worker_push_block(&self, samples: &[f32]) {
        debug_assert_eq!(samples.len(), BLOCK_FRAMES * 2);
        unsafe {
            let w = self.atomic(OFF_WRITE_SEQ).load(Ordering::Relaxed);
            let slot = (w as usize) % AUDIO_CAPACITY;
            let dst = self
                .view
                .add(AUDIO_OFF + slot * BLOCK_FRAMES * 2 * 4)
                .cast::<f32>();
            std::ptr::copy_nonoverlapping(samples.as_ptr(), dst, samples.len());
            self.atomic(OFF_WRITE_SEQ)
                .store(w.wrapping_add(1), Ordering::Release);
        }
    }

    pub fn main_read_block(&self, dst: &mut [f32]) -> bool {
        if dst.len() < BLOCK_FRAMES * 2 {
            return false;
        }
        unsafe {
            let w = self.atomic(OFF_WRITE_SEQ).load(Ordering::Acquire);
            let r = self.atomic(OFF_READ_SEQ).load(Ordering::Relaxed);
            if w == r {
                return false;
            }
            let slot = (r as usize) % AUDIO_CAPACITY;
            let src = self
                .view
                .add(AUDIO_OFF + slot * BLOCK_FRAMES * 2 * 4)
                .cast::<f32>();
            std::ptr::copy_nonoverlapping(src, dst.as_mut_ptr(), BLOCK_FRAMES * 2);
            self.atomic(OFF_READ_SEQ)
                .store(r.wrapping_add(1), Ordering::Release);
        }
        self.signal_space();
        true
    }

    // ----- MIDI event ring (main producer / worker consumer) -----

    pub fn main_push_event(&self, msg: [u8; 3]) -> bool {
        unsafe {
            let w = self.atomic(OFF_EV_WRITE).load(Ordering::Relaxed);
            let r = self.atomic(OFF_EV_READ).load(Ordering::Acquire);
            if (w.wrapping_sub(r) as usize) >= EVENT_CAPACITY {
                return false;
            }
            let slot = (w as usize) % EVENT_CAPACITY;
            let packed = (msg[0] as u32) | ((msg[1] as u32) << 8) | ((msg[2] as u32) << 16);
            let dst = self.view.add(EVENT_OFF + slot * 4).cast::<u32>();
            std::ptr::write_unaligned(dst, packed);
            self.atomic(OFF_EV_WRITE)
                .store(w.wrapping_add(1), Ordering::Release);
            true
        }
    }

    pub fn worker_drain_events(&self, out: &mut [[u8; 3]]) -> usize {
        unsafe {
            let mut r = self.atomic(OFF_EV_READ).load(Ordering::Relaxed);
            let w = self.atomic(OFF_EV_WRITE).load(Ordering::Acquire);
            let mut n = 0usize;
            while r != w && n < out.len() {
                let slot = (r as usize) % EVENT_CAPACITY;
                let src = self.view.add(EVENT_OFF + slot * 4).cast::<u32>();
                let packed = std::ptr::read_unaligned(src);
                out[n] = [
                    (packed & 0xFF) as u8,
                    ((packed >> 8) & 0xFF) as u8,
                    ((packed >> 16) & 0xFF) as u8,
                ];
                n += 1;
                r = r.wrapping_add(1);
            }
            self.atomic(OFF_EV_READ).store(r, Ordering::Release);
            n
        }
    }
}

impl Drop for SharedMemory {
    fn drop(&mut self) {
        unsafe {
            if !self.view.is_null() {
                let addr = windows_sys::Win32::System::Memory::MEMORY_MAPPED_VIEW_ADDRESS {
                    Value: self.view.cast(),
                };
                UnmapViewOfFile(addr);
            }
            if !self.mapping.is_null() {
                CloseHandle(self.mapping);
            }
            if !self.space_event.is_null() {
                CloseHandle(self.space_event);
            }
        }
    }
}

// ----- control protocol -----

pub const CMD_OPEN_EDITOR: u32 = 1;
pub const CMD_CLOSE_EDITOR: u32 = 2;
pub const CMD_SAVE_STATE: u32 = 3;
pub const CMD_LOAD_STATE: u32 = 4;
pub const CMD_START: u32 = 5;
pub const CMD_QUIT: u32 = 6;
pub const RES_OK: u32 = 100;
pub const RES_ERR: u32 = 101;
pub const RES_STATE: u32 = 102;
pub const RES_INFO: u32 = 103;

const MAX_MSG: usize = 64 * 1024 * 1024;

pub fn write_msg(w: &mut impl Write, tag: u32, payload: &[u8]) -> io::Result<()> {
    w.write_all(&tag.to_le_bytes())?;
    w.write_all(&(payload.len() as u32).to_le_bytes())?;
    w.write_all(payload)?;
    w.flush()
}

pub fn read_msg(r: &mut impl Read) -> io::Result<(u32, Vec<u8>)> {
    let mut head = [0u8; 8];
    r.read_exact(&mut head)?;
    let tag = u32::from_le_bytes(head[..4].try_into().unwrap());
    let len = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
    if len > MAX_MSG {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "message too large",
        ));
    }
    let mut payload = vec![0u8; len];
    if len > 0 {
        r.read_exact(&mut payload)?;
    }
    Ok((tag, payload))
}

pub fn encode_info(info: &Vst2Info) -> Vec<u8> {
    let name = info.name.as_bytes();
    let vendor = info.vendor.as_bytes();
    let mut out = Vec::with_capacity(40 + name.len() + vendor.len());
    out.extend_from_slice(&info.unique_id.to_le_bytes());
    out.extend_from_slice(&(info.inputs as u32).to_le_bytes());
    out.extend_from_slice(&(info.outputs as u32).to_le_bytes());
    out.extend_from_slice(&info.flags.to_le_bytes());
    out.extend_from_slice(&info.num_params.to_le_bytes());
    out.extend_from_slice(&info.num_programs.to_le_bytes());
    out.extend_from_slice(&info.initial_delay.to_le_bytes());
    out.extend_from_slice(&(name.len() as u32).to_le_bytes());
    out.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    out.extend_from_slice(name);
    out.extend_from_slice(vendor);
    out
}

pub fn decode_info(data: &[u8]) -> Option<Vst2Info> {
    if data.len() < 36 {
        return None;
    }
    let i32_at = |o: usize| i32::from_le_bytes(data[o..o + 4].try_into().unwrap());
    let u32_at = |o: usize| u32::from_le_bytes(data[o..o + 4].try_into().unwrap());
    let unique_id = i32_at(0);
    let inputs = u32_at(4) as usize;
    let outputs = u32_at(8) as usize;
    let flags = i32_at(12);
    let num_params = i32_at(16);
    let num_programs = i32_at(20);
    let initial_delay = i32_at(24);
    let name_len = u32_at(28) as usize;
    let vendor_len = u32_at(32) as usize;
    let off = 36;
    if data.len() < off + name_len + vendor_len {
        return None;
    }
    let name = String::from_utf8_lossy(&data[off..off + name_len]).to_string();
    let vendor =
        String::from_utf8_lossy(&data[off + name_len..off + name_len + vendor_len]).to_string();
    Some(Vst2Info {
        name,
        vendor,
        unique_id,
        inputs,
        outputs,
        num_params,
        num_programs,
        flags,
        has_editor: flags & crate::FLAG_HAS_EDITOR != 0,
        has_chunk: flags & crate::FLAG_PROGRAM_CHUNKS != 0,
        initial_delay,
    })
}

// ----- 64-bit client side of the 32-bit bridge -----

static SHM_COUNTER: AtomicU32 = AtomicU32::new(1);

fn shm_object_names(pid: u32, id: u32) -> (String, String) {
    (
        format!("Local\\kwpiano_v2_{pid}_{id}"),
        format!("Local\\kwpiano_v2_ev_{pid}_{id}"),
    )
}

/// Handle to a VST2 plug-in hosted in the 32-bit helper process.
pub struct Vst2Bridge {
    shm: Arc<SharedMemory>,
    child: Mutex<Option<Child>>,
    stdin: Mutex<ChildStdin>,
    stdout: Mutex<io::BufReader<ChildStdout>>,
    info: Vst2Info,
    path: PathBuf,
    sample_rate: u32,
    closed: AtomicBool,
}

unsafe impl Send for Vst2Bridge {}
unsafe impl Sync for Vst2Bridge {}

impl Vst2Bridge {
    /// Spawn the helper process and load `plugin` (audio rendering starts once
    /// [`Self::start`] is called, after any saved state has been restored).
    pub fn load(worker_exe: &Path, plugin: &Path, sample_rate: u32) -> Result<Arc<Self>, String> {
        if !worker_exe.exists() {
            return Err(format!(
                "32-bit VST2 support unavailable: host helper not found: {}",
                worker_exe.display()
            ));
        }
        let id = SHM_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let (shm_name, ev_name) = shm_object_names(pid, id);
        let shm = SharedMemory::create(&shm_name, &ev_name)?;
        shm.set_sample_rate(sample_rate.max(8000));
        let mut cmd = Command::new(worker_exe);
        cmd.arg("--shm")
            .arg(&shm_name)
            .arg("--event")
            .arg(&ev_name)
            .arg("--plugin")
            .arg(plugin)
            .arg("--sr")
            .arg(sample_rate.max(8000).to_string())
            .arg("--frames")
            .arg(BLOCK_FRAMES.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("cannot spawn 32-bit VST2 helper: {e}"))?;
        let stdin = child.stdin.take().ok_or("helper stdin unavailable")?;
        let stdout = child.stdout.take().ok_or("helper stdout unavailable")?;
        let mut bridge = Self {
            shm,
            child: Mutex::new(Some(child)),
            stdin: Mutex::new(stdin),
            stdout: Mutex::new(io::BufReader::new(stdout)),
            info: Vst2Info {
                name: plugin
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default(),
                vendor: String::new(),
                unique_id: 0,
                inputs: 0,
                outputs: 2,
                num_params: 0,
                num_programs: 0,
                flags: 0,
                has_editor: false,
                has_chunk: false,
                initial_delay: 0,
            },
            path: plugin.to_path_buf(),
            sample_rate: sample_rate.max(8000),
            closed: AtomicBool::new(false),
        };
        // Handshake: worker sends RES_INFO (or RES_ERR) after loading the plug-in.
        let (tag, payload) = bridge.read_reply()?;
        match tag {
            RES_INFO => {
                bridge.info = decode_info(&payload).ok_or("bad info payload from helper")?;
            }
            RES_ERR => {
                let _ = bridge.shutdown_inner();
                return Err(String::from_utf8_lossy(&payload).to_string());
            }
            other => {
                let _ = bridge.shutdown_inner();
                return Err(format!("unexpected helper handshake tag {other}"));
            }
        }
        Ok(Arc::new(bridge))
    }

    /// Start the worker's audio rendering thread (after state restore).
    pub fn start(&self) -> Result<(), String> {
        let (tag, payload) = self.request(CMD_START, &[])?;
        if tag == RES_ERR {
            Err(String::from_utf8_lossy(&payload).to_string())
        } else {
            Ok(())
        }
    }

    pub fn info(&self) -> &Vst2Info {
        &self.info
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn editor_open(&self) -> bool {
        self.shm.editor_open()
    }

    pub fn push_midi(&self, msg: [u8; 3]) {
        let _ = self.shm.main_push_event(msg);
    }

    pub fn read_block(&self, dst: &mut [f32]) -> bool {
        self.shm.main_read_block(dst)
    }

    pub fn open_editor(&self) -> Result<(), String> {
        let (tag, payload) = self.request(CMD_OPEN_EDITOR, &[])?;
        if tag == RES_OK {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&payload).to_string())
        }
    }

    pub fn close_editor(&self) -> Result<(), String> {
        let (tag, payload) = self.request(CMD_CLOSE_EDITOR, &[])?;
        if tag == RES_OK {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&payload).to_string())
        }
    }

    pub fn save_state(&self) -> Result<Vec<u8>, String> {
        let (tag, payload) = self.request(CMD_SAVE_STATE, &[])?;
        if tag == RES_STATE || tag == RES_OK {
            Ok(payload)
        } else {
            Err(String::from_utf8_lossy(&payload).to_string())
        }
    }

    pub fn load_state(&self, blob: &[u8]) -> Result<(), String> {
        let (tag, payload) = self.request(CMD_LOAD_STATE, blob)?;
        if tag == RES_OK {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&payload).to_string())
        }
    }

    fn write_request(&self, tag: u32, payload: &[u8]) -> Result<(), String> {
        let mut stdin = self
            .stdin
            .lock()
            .map_err(|_| "helper stdin lock poisoned")?;
        write_msg(&mut *stdin, tag, payload).map_err(|e| format!("helper write failed: {e}"))
    }

    fn read_reply(&self) -> Result<(u32, Vec<u8>), String> {
        let mut stdout = self
            .stdout
            .lock()
            .map_err(|_| "helper stdout lock poisoned")?;
        let res = read_msg(&mut *stdout);
        res.map_err(|e| format!("helper read failed: {e}"))
    }

    fn request(&self, tag: u32, payload: &[u8]) -> Result<(u32, Vec<u8>), String> {
        self.write_request(tag, payload)?;
        self.read_reply()
    }

    fn shutdown_inner(&self) -> Result<(), String> {
        if self.closed.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        self.shm.signal_space();
        let _ = self.write_request(CMD_QUIT, &[]);
        // Best effort: let the worker exit, then kill it if it hangs.
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut child) = guard.take() {
                let deadline = Instant::now() + Duration::from_millis(600);
                loop {
                    match child.try_wait() {
                        Ok(Some(_)) => break,
                        Ok(None) if Instant::now() < deadline => {
                            std::thread::sleep(Duration::from_millis(10));
                        }
                        _ => {
                            let _ = child.kill();
                            let _ = child.wait();
                            break;
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

impl Drop for Vst2Bridge {
    fn drop(&mut self) {
        let _ = self.shutdown_inner();
    }
}

fn worker_log_path() -> Option<PathBuf> {
    // Prefer <program dir>/log; fall back to %APPDATA%\kwpiano\log when the
    // program directory is not writable.
    if let Ok(exe) = std::env::current_exe()
        && let Some(prog) = exe.parent()
    {
        let log_dir = prog.join("log");
        if std::fs::create_dir_all(&log_dir).is_ok() {
            let probe = log_dir.join(format!(".kwpiano_write_test_{}", std::process::id()));
            let ok = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&probe)
                .is_ok();
            if ok {
                let _ = std::fs::remove_file(&probe);
                return Some(log_dir.join("vst2-bridge.log"));
            }
        }
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))?;
    Some(base.join("kwpiano").join("log").join("vst2-bridge.log"))
}

pub fn log_worker(line: &str) {
    let Some(path) = worker_log_path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "[worker32] {line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_protocol_roundtrip() {
        let mut buf = Vec::new();
        write_msg(&mut buf, CMD_START, &[]).unwrap();
        write_msg(&mut buf, CMD_LOAD_STATE, b"abc").unwrap();
        let mut r: &[u8] = &buf;
        let (tag, payload) = read_msg(&mut r).unwrap();
        assert_eq!(tag, CMD_START);
        assert!(payload.is_empty());
        let (tag, payload) = read_msg(&mut r).unwrap();
        assert_eq!(tag, CMD_LOAD_STATE);
        assert_eq!(payload, b"abc");
        assert!(read_msg(&mut r).is_err());
    }

    #[test]
    fn shm_object_names_are_single_local_prefix() {
        let (shm, ev) = shm_object_names(123, 7);
        assert_eq!(shm, r"Local\kwpiano_v2_123_7");
        assert_eq!(ev, r"Local\kwpiano_v2_ev_123_7");
        assert_eq!(shm.matches('\\').count(), 1);
        assert_eq!(ev.matches('\\').count(), 1);
    }
}
