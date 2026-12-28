//! VST plug-in hosting: VST3 (64-bit, in-process via vst3-host), VST2 64-bit
//! (in-process via `kwp-vst2`) and VST2 32-bit (out-of-process bridge
//! worker `lib/vst2/host32` (`kwpiano-vst2-host32-v<version>.exe`) over shared memory + stdio control).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crossbeam_queue::ArrayQueue;
use kwp_vst2::Vst2Instance;
use kwp_vst2::Vst2Scratch;
use kwp_vst2::bridge::{BLOCK_FRAMES as V2_BLOCK_FRAMES, Vst2Bridge};
use kwp_vst2::editor::Vst2EditorWindow;
use vst3_host::Vst3Host;
use vst3_host::audio::AudioBuffers;
use vst3_host::midi::{MidiChannel, MidiEvent};
use vst3_host::plugin::{ControlLink, Plugin, PluginInfo};
use vst3_host::window::PluginWindow;

use crate::synth::{CHUNK_FRAMES, SynthMsg};

const QUEUE_CAP: usize = 512;
pub type Midi3 = [u8; 3];

/// VST format + bitness of a plug-in file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum VstFormat {
    Vst3,
    Vst2_64,
    Vst2_32,
}

impl VstFormat {
    pub fn badge(self) -> &'static str {
        match self {
            VstFormat::Vst3 => "VST3",
            VstFormat::Vst2_64 => "VST2",
            VstFormat::Vst2_32 => "VST2 32",
        }
    }
}

/// Whether a scanned plug-in is an instrument or an effect. VST3 bundles with
/// `moduleinfo.json` can be classified without loading code; VST2/unknown
/// entries stay Unknown until loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum VstKind {
    Instrument,
    Effect,
    Unknown,
}

/// One discovered plug-in (path scan only — the plug-in is not loaded).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VstEntry {
    pub name: String,
    pub vendor: String,
    pub path: PathBuf,
    pub format: VstFormat,
    pub kind: VstKind,
}

/// For bundles nested in a vendor subfolder of a standard scan root, use the
/// vendor folder name as a last-resort vendor (e.g. `.../VST3/downspout/x.vst3`).
fn nested_parent_vendor(path: &Path) -> String {
    let Some(parent) = path.parent() else {
        return String::new();
    };
    let pkey = path_key(parent);
    let mut nested = false;
    for root in all_standard_scan_dirs() {
        let rk = path_key(&root);
        if pkey == rk {
            return String::new();
        }
        if pkey.starts_with(&format!("{rk}\\")) {
            nested = true;
            break;
        }
    }
    if !nested {
        return String::new();
    }
    parent
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Classify a VST3 bundle and read its vendor using its static
/// `moduleinfo.json` when available.
fn vst3_metadata(path: &Path) -> (VstKind, String) {
    let Ok(Some(info)) = vst3_host::discovery::read_module_info(path) else {
        let mut vendor = if path.is_file() {
            file_vendor(path)
        } else {
            vst3_host::discovery::get_vst3_binary_path(path)
                .map(|b| file_vendor(&b))
                .unwrap_or_default()
        };
        if vendor.is_empty() {
            vendor = nested_parent_vendor(path);
        }
        return (VstKind::Unknown, vendor);
    };
    let mut vendor = info.factory.vendor.trim().to_string();
    let pairs: Vec<(&str, &[String])> = info
        .classes
        .iter()
        .map(|c| (c.category.as_str(), c.sub_categories.as_slice()))
        .collect();
    let kind = classify_vst3_classes(&pairs);
    if vendor.is_empty() {
        for class in &info.classes {
            if !class.vendor.trim().is_empty() {
                vendor = class.vendor.trim().to_string();
                break;
            }
        }
    }
    if vendor.is_empty() {
        if path.is_file() {
            vendor = file_vendor(path);
        } else if let Ok(binary) = vst3_host::discovery::get_vst3_binary_path(path) {
            vendor = file_vendor(&binary);
        }
    }
    if vendor.is_empty() {
        vendor = nested_parent_vendor(path);
    }
    (kind, vendor)
}

/// Classify VST3 classes using their (category, sub-categories) pairs.
///
/// Only `Audio Module Class` entries describe the actual audio component (a
/// bundle also exports `Component Controller Class` etc.); an instrument wins
/// over effects inside the same bundle. Unknown/empty sub-categories stay
/// `Unknown`.
pub(crate) fn classify_vst3_classes(classes: &[(&str, &[String])]) -> VstKind {
    let mut saw_fx = false;
    let mut audio_seen = false;
    for audio_only in [true, false] {
        if !audio_only && audio_seen {
            break;
        }
        for (cat_raw, subs_raw) in classes {
            let cat = cat_raw.to_ascii_lowercase();
            let is_audio = cat.contains("audio module") || cat.is_empty();
            if audio_only && !is_audio {
                continue;
            }
            if audio_only {
                audio_seen = true;
            }
            let mut is_inst = false;
            let mut is_fx = false;
            for sub in *subs_raw {
                let s = sub.to_ascii_lowercase();
                if s.contains("instrument") {
                    is_inst = true;
                }
                if s == "fx"
                    || s.starts_with("fx")
                    || s.contains("effect")
                    || s.contains("analyzer")
                {
                    is_fx = true;
                }
            }
            if is_inst || cat.contains("instrument") {
                return VstKind::Instrument;
            }
            if is_fx || cat.contains("fx") || cat.contains("effect") {
                saw_fx = true;
            }
        }
    }
    if saw_fx {
        VstKind::Effect
    } else {
        VstKind::Unknown
    }
}

/// Result of probing a plug-in in a helper process.
#[derive(Clone, Debug)]
pub struct ProbeResult {
    pub kind: VstKind,
    pub vendor: String,
    pub name: String,
}

fn parse_probe_line(line: &str) -> ProbeResult {
    let mut parts = line.trim().splitn(3, '\t');
    let kind = match parts.next().unwrap_or("") {
        "instrument" => VstKind::Instrument,
        "effect" => VstKind::Effect,
        _ => VstKind::Unknown,
    };
    let vendor = parts.next().unwrap_or("").to_string();
    let name = parts.next().unwrap_or("").to_string();
    ProbeResult { kind, vendor, name }
}

fn clean_field(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ").trim().to_string()
}

/// CLI mode used by the scanner: probe one plug-in and print
/// `kind\tvendor\tname` to stdout, then exit. Runs in a child process so a
/// crashing/hanging plug-in cannot take down the main app.
pub fn probe_cli(path: &Path) {
    let format = match detect_format(path) {
        Ok(f) => f,
        Err(_) => {
            println!("unknown\t\t");
            return;
        }
    };
    let result = match format {
        VstFormat::Vst3 => match vst3_host::discovery::list_plugin_classes(path) {
            Ok(fc) => {
                let pairs: Vec<(&str, &[String])> = fc
                    .classes
                    .iter()
                    .map(|c| (c.category.as_str(), c.sub_categories.as_slice()))
                    .collect();
                let kind = classify_vst3_classes(&pairs);
                let mut vendor = fc.factory.vendor.trim().to_string();
                if vendor.is_empty() {
                    for c in &fc.classes {
                        if !c.vendor.trim().is_empty() {
                            vendor = c.vendor.trim().to_string();
                            break;
                        }
                    }
                }
                let name = fc
                    .classes
                    .iter()
                    .find(|c| c.category.to_ascii_lowercase().contains("audio module"))
                    .or_else(|| fc.classes.first())
                    .map(|c| c.name.clone())
                    .unwrap_or_default();
                ProbeResult { kind, vendor, name }
            }
            Err(_) => ProbeResult {
                kind: VstKind::Unknown,
                vendor: String::new(),
                name: String::new(),
            },
        },
        VstFormat::Vst2_64 => match kwp_vst2::Vst2Instance::load(path, 48_000, 512) {
            Ok(inst) => {
                let info = inst.info();
                let kind = if info.is_instrument() {
                    VstKind::Instrument
                } else {
                    VstKind::Effect
                };
                let res = ProbeResult {
                    kind,
                    vendor: info.vendor.clone(),
                    name: info.name.clone(),
                };
                drop(inst);
                res
            }
            Err(e) if e.contains("not a VST instrument") => ProbeResult {
                kind: VstKind::Effect,
                vendor: String::new(),
                name: String::new(),
            },
            Err(_) => ProbeResult {
                kind: VstKind::Unknown,
                vendor: String::new(),
                name: String::new(),
            },
        },
        VstFormat::Vst2_32 => ProbeResult {
            kind: VstKind::Unknown,
            vendor: String::new(),
            name: String::new(),
        },
    };
    println!(
        "{}\t{}\t{}",
        match result.kind {
            VstKind::Instrument => "instrument",
            VstKind::Effect => "effect",
            VstKind::Unknown => "unknown",
        },
        clean_field(&result.vendor),
        clean_field(&result.name)
    );
}

/// Probe one plug-in in an isolated child process with a timeout. VST2 32-bit
/// plug-ins are probed through the 32-bit helper's `--probe` mode.
pub fn probe_plugin_process(
    main_exe: &Path,
    worker_exe: &Path,
    path: &Path,
    format: VstFormat,
    timeout: std::time::Duration,
) -> Option<ProbeResult> {
    use std::process::{Command, Stdio};
    let mut cmd = if format == VstFormat::Vst2_32 && worker_exe.exists() {
        let mut c = Command::new(worker_exe);
        c.arg("--probe").arg(path);
        c
    } else {
        let mut c = Command::new(main_exe);
        c.arg("--vst-probe").arg(path);
        c
    };
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
            Err(_) => return None,
        }
    }
    use std::io::Read as _;
    let mut raw = Vec::new();
    let _ = stdout.read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw);
    // Plug-ins or log frameworks may print to stdout before our result line;
    // find the final probe protocol line instead of trusting the first line.
    let line = text.lines().rev().find(|l| {
        l.starts_with("instrument\t") || l.starts_with("effect\t") || l.starts_with("unknown")
    })?;
    let res = parse_probe_line(line);
    if res.kind == VstKind::Unknown && res.vendor.is_empty() {
        return None;
    }
    Some(res)
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct CachedMeta {
    #[serde(default)]
    mtime: u64,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    vendor: String,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct MetaCacheFile {
    #[serde(default)]
    cache_version: u32,
    #[serde(default)]
    entries: std::collections::HashMap<String, CachedMeta>,
}

/// Persistent cache of probed plug-in kinds/vendors, keyed by path + file
/// mtime/size so updating a plug-in re-probes it automatically.
pub struct VstMetaCache {
    entries: std::collections::HashMap<String, CachedMeta>,
    dirty: bool,
}

fn entry_fingerprint(path: &Path) -> (u64, u64) {
    let Ok(md) = std::fs::metadata(path) else {
        return (0, 0);
    };
    let mtime = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    (mtime, md.len())
}

impl VstMetaCache {
    pub fn load() -> Self {
        let mut entries = std::collections::HashMap::new();
        if let Ok(text) = std::fs::read_to_string(crate::paths::vst_meta_cache_file())
            && let Ok(file) = serde_json::from_str::<MetaCacheFile>(&text)
        {
            if file.cache_version == 1 {
                entries = file.entries;
            }
        }
        Self {
            entries,
            dirty: false,
        }
    }

    pub fn get(&self, path: &Path) -> Option<(VstKind, String)> {
        let key = path_key(path);
        let c = self.entries.get(&key)?;
        let (mtime, size) = entry_fingerprint(path);
        if c.mtime == mtime && c.size == size {
            let kind = match c.kind.as_str() {
                "instrument" => VstKind::Instrument,
                "effect" => VstKind::Effect,
                _ => VstKind::Unknown,
            };
            Some((kind, c.vendor.clone()))
        } else {
            None
        }
    }

    pub fn insert(&mut self, path: &Path, kind: VstKind, vendor: &str) {
        let (mtime, size) = entry_fingerprint(path);
        let kind_s = match kind {
            VstKind::Instrument => "instrument",
            VstKind::Effect => "effect",
            VstKind::Unknown => "unknown",
        };
        self.entries.insert(
            path_key(path),
            CachedMeta {
                mtime,
                size,
                kind: kind_s.to_string(),
                vendor: vendor.to_string(),
            },
        );
        self.dirty = true;
    }

    pub fn save(&self) {
        if !self.dirty {
            return;
        }
        let file = MetaCacheFile {
            cache_version: 1,
            entries: self.entries.clone(),
        };
        if let Ok(json) = serde_json::to_string_pretty(&file) {
            let path = crate::paths::vst_meta_cache_file();
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, &json).is_ok() {
                if std::fs::rename(&tmp, &path).is_err() {
                    let _ = std::fs::remove_file(&path);
                    let _ = std::fs::rename(&tmp, &path);
                }
            }
        }
    }
}

/// Read the CompanyName (fallback ProductName) from a DLL's version resource
/// without loading the DLL. Empty when the file has no version info.
#[cfg(windows)]
fn file_vendor(path: &Path) -> String {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "version")]
    unsafe extern "system" {
        fn GetFileVersionInfoSizeW(filename: *const u16, handle: *mut u32) -> u32;
        fn GetFileVersionInfoW(
            filename: *const u16,
            handle: u32,
            len: u32,
            data: *mut c_void,
        ) -> i32;
        fn VerQueryValueW(
            block: *const c_void,
            sub_block: *const u16,
            out: *mut *mut c_void,
            len: *mut u32,
        ) -> i32;
    }
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mut handle = 0u32;
        let size = GetFileVersionInfoSizeW(wide.as_ptr(), &mut handle);
        if size == 0 {
            return String::new();
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(wide.as_ptr(), 0, size, data.as_mut_ptr() as *mut c_void) == 0 {
            return String::new();
        }
        let translation: Vec<u16> = "\\VarFileInfo\\Translation\0".encode_utf16().collect();
        let mut ptr: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        if VerQueryValueW(
            data.as_ptr() as *const c_void,
            translation.as_ptr(),
            &mut ptr,
            &mut len,
        ) == 0
            || ptr.is_null()
            || len < 4
        {
            return String::new();
        }
        let lang = *(ptr as *const u16);
        let cp = *(ptr as *const u16).add(1);
        for field in ["CompanyName", "ProductName"] {
            let sub = format!("\\StringFileInfo\\{lang:04x}{cp:04x}\\{field}\0");
            let sub_w: Vec<u16> = sub.encode_utf16().collect();
            let mut p: *mut c_void = std::ptr::null_mut();
            let mut l = 0u32;
            if VerQueryValueW(
                data.as_ptr() as *const c_void,
                sub_w.as_ptr(),
                &mut p,
                &mut l,
            ) != 0
                && !p.is_null()
                && l > 0
            {
                let slice = std::slice::from_raw_parts(p as *const u16, l as usize);
                let text = String::from_utf16_lossy(slice);
                let text = text.trim_matches('\0').trim().to_string();
                if !text.is_empty() {
                    return text;
                }
            }
        }
        String::new()
    }
}

#[cfg(not(windows))]
fn file_vendor(_path: &Path) -> String {
    String::new()
}

/// Decide from loaded VST3 metadata whether it is a playable instrument.
/// Empty/unknown categories are accepted (older factories may not expose one).
fn vst3_info_is_instrument(info: &PluginInfo) -> bool {
    let cat = info.category.trim().to_ascii_lowercase();
    if cat.contains("instrument") {
        return true;
    }
    if cat.contains("fx")
        || cat.contains("effect")
        || cat.contains("analyzer")
        || cat.contains("reverb")
        || cat.contains("delay")
    {
        return false;
    }
    // Category unknown/empty: effects consume audio input without MIDI input;
    // instruments expose a MIDI input and usually no audio input.
    if !info.has_midi_input && info.audio_inputs > 0 {
        return false;
    }
    true
}

/// All standard VST3 + VST2 scan folders (for display in the settings tab).
pub fn all_standard_scan_dirs() -> Vec<PathBuf> {
    let mut dirs = scan_dirs();
    dirs.extend(vst2_scan_dirs());
    dirs.sort();
    dirs.dedup();
    dirs
}

/// Case-insensitive normalized key for comparing Windows folder paths.
pub fn path_key(p: &Path) -> String {
    p.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

/// Effective scan folder list: standard folders minus excluded ones, plus
/// user-added folders, de-duplicated (case-insensitive).
pub fn scan_folders(extra: &[PathBuf], excluded: &[PathBuf]) -> Vec<PathBuf> {
    use std::collections::HashSet;
    let ex: HashSet<String> = excluded.iter().map(|p| path_key(p)).collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut dirs: Vec<PathBuf> = Vec::new();
    for p in all_standard_scan_dirs() {
        let k = path_key(&p);
        if !ex.contains(&k) && seen.insert(k) {
            dirs.push(p);
        }
    }
    for p in extra {
        if p.as_os_str().is_empty() {
            continue;
        }
        let k = path_key(p);
        if !ex.contains(&k) && seen.insert(k) {
            dirs.push(p.clone());
        }
    }
    dirs
}

/// Directories scanned for VST3 plug-ins, besides the standard system ones.
pub fn scan_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        let pf = PathBuf::from(pf);
        dirs.push(pf.join("Common Files").join("VST3"));
        dirs.push(pf.join("Common Files").join("Steinberg").join("VST3"));
        dirs.push(pf.join("Steinberg").join("VSTPlugins"));
        dirs.push(pf.join("VstPlugins"));
        dirs.push(pf.join("VSTPlugins"));
    }
    if let Some(pf86) = std::env::var_os("ProgramFiles(x86)") {
        let pf86 = PathBuf::from(pf86);
        dirs.push(pf86.join("Common Files").join("VST3"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(
            PathBuf::from(local)
                .join("Programs")
                .join("Common")
                .join("VST3"),
        );
    }
    if let Some(dir) = user_vst_dir() {
        dirs.push(dir);
    }
    dirs
}

/// `<data dir>\vst3` — drop `.vst3` bundles/files here.
pub fn user_vst_dir() -> Option<PathBuf> {
    Some(crate::paths::vst3_dir())
}

/// `<data dir>\vst2` — drop `.dll` VST2 plug-ins here.
pub fn user_vst2_dir() -> Option<PathBuf> {
    Some(crate::paths::vst2_dir())
}

fn vst2_scan_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut add = |base: Option<std::ffi::OsString>, rel: &[&str]| {
        if let Some(base) = base {
            let mut p = PathBuf::from(base);
            for r in rel {
                p.push(r);
            }
            dirs.push(p);
        }
    };
    let pf = std::env::var_os("ProgramFiles");
    add(pf.clone(), &["Steinberg", "VSTPlugins"]);
    add(pf.clone(), &["Common Files", "Steinberg", "VSTPlugins"]);
    add(pf.clone(), &["Common Files", "VST2"]);
    add(pf.clone(), &["VstPlugins"]);
    add(pf.clone(), &["VSTPlugins"]);
    let pf86 = std::env::var_os("ProgramFiles(x86)");
    add(pf86.clone(), &["Steinberg", "VSTPlugins"]);
    add(pf86.clone(), &["Common Files", "Steinberg", "VSTPlugins"]);
    add(pf86.clone(), &["Common Files", "VST2"]);
    add(pf86.clone(), &["VstPlugins"]);
    add(pf86.clone(), &["VSTPlugins"]);
    if let Some(dir) = user_vst2_dir() {
        dirs.push(dir);
    }
    dirs
}

fn pe_machine(path: &Path) -> Option<u16> {
    let mut f = File::open(path).ok()?;
    let mut mz = [0u8; 2];
    f.read_exact(&mut mz).ok()?;
    if &mz != b"MZ" {
        return None;
    }
    f.seek(SeekFrom::Start(0x3c)).ok()?;
    let mut off = [0u8; 4];
    f.read_exact(&mut off).ok()?;
    let pe_off = u32::from_le_bytes(off) as u64;
    f.seek(SeekFrom::Start(pe_off)).ok()?;
    let mut pe = [0u8; 6];
    f.read_exact(&mut pe).ok()?;
    if &pe[..4] != b"PE\0\0" {
        return None;
    }
    Some(u16::from_le_bytes([pe[4], pe[5]]))
}

/// Detect format + architecture from the file extension / PE header.
pub fn detect_format(path: &Path) -> Result<VstFormat, String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "vst3" => Ok(VstFormat::Vst3),
        "dll" => match pe_machine(path) {
            Some(0x014c) => Ok(VstFormat::Vst2_32),
            Some(0x8664) => Ok(VstFormat::Vst2_64),
            Some(m) => Err(format!("unsupported DLL architecture 0x{m:04x}")),
            None => Err("not a valid PE DLL".to_string()),
        },
        _ => Err("unsupported plug-in file (expected .vst3 or .dll)".to_string()),
    }
}

fn walk_vst2_dlls(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() {
            walk_vst2_dlls(&path, depth - 1, out);
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("dll"))
        {
            out.push(path);
        }
    }
}

/// Whether the optional 32-bit VST2 helper exists next to the app.
pub fn vst2_32_supported() -> bool {
    bridge_worker_path().exists()
}

fn scan_vst2_plugins_in(dirs: &[PathBuf]) -> Vec<VstEntry> {
    let has_32 = vst2_32_supported();
    let mut dlls: Vec<PathBuf> = Vec::new();
    for dir in dirs {
        if dir.is_dir() {
            walk_vst2_dlls(dir, 5, &mut dlls);
        }
    }
    dlls.sort();
    dlls.dedup();
    let mut entries = Vec::new();
    for path in dlls {
        let Ok(format) = detect_format(&path) else {
            continue;
        };
        if !matches!(format, VstFormat::Vst2_64 | VstFormat::Vst2_32) {
            continue;
        }
        if format == VstFormat::Vst2_32 && !has_32 {
            continue;
        }
        let Some(name) = path.file_stem() else {
            continue;
        };
        let name = name.to_string_lossy().trim().to_string();
        if name.is_empty() {
            continue;
        }
        let vendor = file_vendor(&path);
        entries.push(VstEntry {
            name,
            vendor,
            path,
            format,
            kind: VstKind::Unknown,
        });
    }
    entries
}

/// Scan exactly the given folders (for both VST3 bundles and VST2 `.dll`s).
/// Returns path metadata only (does not load any plug-in code).
pub fn scan_plugins_in(dirs: &[PathBuf]) -> Vec<VstEntry> {
    let mut paths = vst3_host::discovery::scan_directories(dirs).unwrap_or_default();
    paths.sort();
    paths.dedup();
    let mut entries: Vec<VstEntry> = paths
        .into_iter()
        .filter_map(|path| {
            let name = path.file_stem()?.to_string_lossy().trim().to_string();
            if name.is_empty() {
                return None;
            }
            let (kind, vendor) = vst3_metadata(&path);
            Some(VstEntry {
                name,
                vendor,
                path,
                format: VstFormat::Vst3,
                kind,
            })
        })
        .collect();
    entries.extend(scan_vst2_plugins_in(dirs));
    entries.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.format.badge().cmp(b.format.badge()))
            .then_with(|| a.path.cmp(&b.path))
    });
    entries.dedup_by(|a, b| a.path == b.path && a.format == b.format);
    entries
}

/// Path of the 32-bit bridge helper next to the app (or in the cargo target
/// directory when running a debug build).
pub fn bridge_worker_path() -> PathBuf {
    const VERSIONED: &str = concat!("kwpiano-vst2-host32-v", env!("CARGO_PKG_VERSION"), ".exe");
    const LEGACY: &str = "kwpiano-vst2-host32.exe";
    let Ok(exe) = std::env::current_exe() else {
        return PathBuf::from(VERSIONED);
    };
    let dir = exe.parent().unwrap_or(Path::new("."));
    // Prefer the versioned helper, then keep accepting an old unversioned copy.
    for name in [VERSIONED, LEGACY] {
        let direct = dir.join(name);
        if direct.exists() {
            return direct;
        }
    }
    // Walk up to a cargo `target` directory (handles debug/release runs and
    // test binaries) and look for the i686 worker built by build.ps1 / cargo.
    for anc in dir.ancestors().take(10) {
        if anc.file_name().and_then(|s| s.to_str()) == Some("target") {
            for prof in ["release", "debug"] {
                let worker_dir = anc.join("i686-pc-windows-msvc").join(prof);
                for name in [VERSIONED, LEGACY] {
                    let p = worker_dir.join(name);
                    if p.exists() {
                        return p;
                    }
                }
                let p = worker_dir.join(LEGACY);
                if p.exists() {
                    return p;
                }
            }
        }
    }
    dir.join(VERSIONED)
}

mod handle;
mod instance;
mod state;

/// State key prefix used for independent favourite-state slots.
pub fn favorite_state_key(id: &str) -> String {
    let clean: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(64)
        .collect();
    format!("fav_{clean}")
}

pub fn read_favorite_state_blob(id: &str) -> Result<Option<Vec<u8>>, String> {
    state::load_state_blob(&favorite_state_key(id), Path::new(""))
}

pub fn save_favorite_state_blob(id: &str, path: &Path, blob: &[u8]) -> Result<usize, String> {
    state::save_state_blob(&favorite_state_key(id), path, blob)
}

pub fn copy_favorite_state_blob(from_id: &str, to_id: &str, path: &Path) -> Result<bool, String> {
    let Some(blob) = read_favorite_state_blob(from_id)? else {
        return Ok(false);
    };
    save_favorite_state_blob(to_id, path, &blob)?;
    Ok(true)
}

pub fn remove_favorite_state_blob(id: &str) -> Result<bool, String> {
    state::remove_state_blob(&favorite_state_key(id))
}
#[cfg(test)]
mod tests;

pub use handle::*;
pub use instance::*;
use state::*;

/// `<data dir>\vst_state` — one saved parameter-state file per plug-in.
pub fn state_dir() -> Option<PathBuf> {
    Some(crate::paths::vst_state_dir())
}
