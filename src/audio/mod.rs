//! Audio output: cpal output stream (WASAPI shared / ASIO) or a WASAPI
//! exclusive stream (via the `wasapi` crate), all feeding the same synth.
//!
//! The user picks the output API and device in the settings window; the choice
//! is persisted in `config.json` (`audio_host` / `audio_device`). WASAPI shared
//! requests a 256-frame buffer, ASIO uses the driver's own fixed buffer size
//! and WASAPI exclusive uses an event-driven shared/exclusive period; every
//! path falls back to the device default (or a fallback error message) if
//! refused.

use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, HostId, StreamConfig};

use crate::log;
use crate::synth::{Preset, SynthShared};

/// Default fixed output buffer (frames) for cpal-backed hosts.
///
/// Windows shared-mode WASAPI is happy with 256 frames (5.3 ms at 48 kHz).
/// On Linux the audio goes ALSA -> PulseAudio/PipeWire -> (RDP audio), and a
/// 5 ms buffer underruns constantly — use 2048 frames there.
pub(crate) fn default_buffer_frames() -> u32 {
    crate::os::audio::default_buffer_frames()
}

/// Config key / api name for cpal's WASAPI (shared mode) host.
pub const API_WASAPI: &str = "WASAPI";
/// Config key for the event-driven WASAPI exclusive stream.
pub const API_WASAPI_EX: &str = "WASAPI-EX";
/// Config key for cpal's ASIO host.
pub const API_ASIO: &str = "ASIO";

/// Strip cpal's `wasapi:` prefix so shared/exclusive ids can be compared.
fn endpoint_id(id: &str) -> &str {
    id.strip_prefix("wasapi:").unwrap_or(id)
}

#[derive(Clone)]
pub struct OutputDeviceInfo {
    pub name: String,
    /// Stable device id: cpal id (`asio:KoordASIO` / `wasapi:{...}`) or the
    /// WASAPI endpoint id for exclusive devices.
    pub id: String,
}

pub struct OutputHostInfo {
    pub api: String,
    /// cpal host id for cpal-backed APIs; `None` for WASAPI exclusive.
    pub cpal_id: Option<HostId>,
    pub devices: Vec<OutputDeviceInfo>,
    pub default_device: Option<String>,
}

/// Handle for the background ASIO host probe. It can be spawned as early as
/// `main()` so its slow (hundreds of ms) driver enumeration overlaps window
/// creation, first frame and the other deferred startup stages.
pub struct AsioProbe {
    rx: mpsc::Receiver<(Option<OutputHostInfo>, f64)>,
}

/// Spawn the ASIO host enumeration on a worker thread immediately.
pub fn spawn_asio_probe() -> AsioProbe {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let t0 = std::time::Instant::now();
        let info = cpal::available_hosts()
            .into_iter()
            .find(|h| h.name() == "ASIO")
            .and_then(|id| cpal_host_info(id, API_ASIO));
        let _ = tx.send((info, t0.elapsed().as_secs_f64() * 1000.0));
    });
    AsioProbe { rx }
}

pub struct AudioEngine {
    pub shared: Arc<SynthShared>,
    pub hosts: Vec<OutputHostInfo>,
    pub host_idx: usize,
    pub dev_idx: usize,
    pub sample_rate: u32,
    pub channels: u16,
    pub device_name: String,
    /// Device buffer / period in frames (0 when unknown); latency hint for the UI.
    pub buffer_frames: u32,
    pub running: bool,
    /// Why the last start attempt failed (shown in the settings window).
    pub error_text: String,
    error: Arc<Mutex<Option<String>>>,
    stream: Option<Box<dyn Send>>,
    /// Background ASIO enumeration: (host info, elapsed ms).
    asio_rx: Option<mpsc::Receiver<(Option<OutputHostInfo>, f64)>>,
    /// Saved API/device not available yet (async ASIO host).
    pending_host: Option<String>,
    pending_device: Option<String>,
    /// Result code of an open ASIO control panel worker thread.
    asio_panel_rx: Option<mpsc::Receiver<i32>>,
    /// Background direct ASIO stream build (config knows the saved driver).
    direct_asio_rx: Option<mpsc::Receiver<Result<host::DirectAsioStream, String>>>,
    direct_asio_started: std::time::Instant,
    direct_asio_device: Option<String>,
    prebuilt_rx: Option<mpsc::Receiver<Result<host::PrebuiltShared, String>>>,
    prebuilt_started: std::time::Instant,
    initialized: bool,
}

impl AudioEngine {
    /// The shared error slot filled by stream callbacks (used by os backends).
    pub(crate) fn error_slot(&self) -> Arc<Mutex<Option<String>>> {
        self.error.clone()
    }

    /// Replace the active output stream. The previous one is dropped here.
    pub(crate) fn replace_stream(&mut self, stream: Box<dyn Send>) {
        self.stream = Some(stream);
    }
}

/// Platform output backend: one object per API that can produce a stream.
///
/// Everything platform-specific (WASAPI exclusive on Windows, ASIO, ALSA /
/// PulseAudio through cpal) is hidden behind this trait; `AudioEngine::start`
/// only asks a backend to open a device and never names a Windows API itself.
pub(crate) trait OutputBackend {
    /// Build and start the output stream for `device`, filling in the
    /// engine's `sample_rate` / `channels` / `device_name` / `buffer_frames` /
    /// `stream` on success. Returns an error message on failure.
    fn start(
        &self,
        engine: &mut AudioEngine,
        preset: Preset,
        device: &OutputDeviceInfo,
    ) -> Result<(), String>;
}

/// The cpal-backed backend (WASAPI shared, ASIO, ALSA, …): always available.
pub(crate) struct CpalBackend;

impl OutputBackend for CpalBackend {
    fn start(
        &self,
        engine: &mut AudioEngine,
        preset: Preset,
        device: &OutputDeviceInfo,
    ) -> Result<(), String> {
        let api = engine.api().unwrap_or_default().to_string();
        let cpal_id = engine
            .hosts
            .get(engine.host_idx)
            .and_then(|h| h.cpal_id)
            .ok_or_else(|| format!("{api}: no cpal backend available"))?;
        let is_asio = api == API_ASIO;
        let host = cpal::host_from_id(cpal_id).map_err(|e| {
            engine.device_name = device.name.clone();
            log::log(format!("audio host {api} unavailable: {e}"));
            format!("Cannot open audio system {api}: {e}")
        })?;
        engine.start_cpal(preset, device, &host, &api, is_asio)
    }
}

impl AudioEngine {
    /// Backend for a host API name, or `None` when the API is unavailable on
    /// this platform.
    fn backend_for(&self, api: &str) -> Option<&'static dyn OutputBackend> {
        if api == API_WASAPI_EX {
            return crate::os::audio::exclusive::exclusive_backend();
        }
        static CPAL: CpalBackend = CpalBackend;
        let _ = api;
        Some(&CPAL)
    }
}

/// True when config already identifies an ASIO driver/device we can try
/// starting directly, without enumerating every ASIO driver first.
pub fn want_direct_asio(saved_host: Option<&str>, saved_device: Option<&str>) -> bool {
    saved_host.is_some_and(|h| h.eq_ignore_ascii_case(API_ASIO))
        && saved_device.is_some_and(|d| d.to_ascii_lowercase().starts_with("asio:"))
}

impl AudioEngine {
    /// Cheap placeholder with no device/host enumeration and no stream — lets
    /// the window appear before any audio IO happens. Call [`Self::init`] once
    /// the first frame is on screen.
    pub fn new_deferred(
        shared: Arc<SynthShared>,
        asio_probe: Option<AsioProbe>,
        preset: Preset,
        saved_host: Option<String>,
        saved_device: Option<String>,
    ) -> Self {
        let mut engine = Self {
            shared,
            hosts: Vec::new(),
            host_idx: 0,
            dev_idx: 0,
            sample_rate: 48_000,
            channels: 2,
            device_name: "No output device".to_string(),
            buffer_frames: 0,
            running: false,
            error_text: String::new(),
            error: Arc::new(Mutex::new(None)),
            stream: None,
            asio_rx: asio_probe.map(|p| p.rx),
            pending_host: None,
            pending_device: None,
            asio_panel_rx: None,
            direct_asio_rx: None,
            direct_asio_started: std::time::Instant::now(),
            direct_asio_device: None,
            prebuilt_rx: None,
            prebuilt_started: std::time::Instant::now(),
            initialized: false,
        };
        if want_direct_asio(saved_host.as_deref(), saved_device.as_deref())
            && let Some(dev) = saved_device.clone()
        {
            log::log(format!(
                "ASIO: prebuilding saved device {dev} in background (skipping probe)"
            ));
            let (tx, rx) = mpsc::channel();
            let sh = engine.shared.clone();
            let err_slot = engine.error.clone();
            let wanted = Some(dev.clone());
            let worker_start = std::time::Instant::now();
            thread::spawn(move || {
                let res = host::start_direct_asio_stream(sh, err_slot, preset, wanted);
                log::log(format!(
                    "ASIO: direct prebuild worker finished in {:.1} ms ({})",
                    worker_start.elapsed().as_secs_f64() * 1000.0,
                    match &res {
                        Ok(_) => "stream built".to_string(),
                        Err(e) => format!("error: {e}"),
                    }
                ));
                let _ = tx.send(res);
            });
            engine.direct_asio_rx = Some(rx);
            engine.direct_asio_started = std::time::Instant::now();
            engine.direct_asio_device = Some(dev.clone());
            engine.pending_host = Some(API_ASIO.to_string());
            engine.pending_device = Some(dev);
        }
        // On non-Windows the default cpal host (ALSA / PulseAudio / …) is used
        // instead of WASAPI, so the shared-mode prebuild is Windows-only.
        let wasapi_wanted = match saved_host.as_deref() {
            None => Some(saved_device.clone()),
            Some(h) if h.eq_ignore_ascii_case(API_WASAPI) => Some(saved_device.clone()),
            Some(h) if h.eq_ignore_ascii_case(API_ASIO) => Some(None),
            _ => None,
        };
        if let Some(wanted_device) = wasapi_wanted {
            log::log("audio: prebuilding WASAPI shared output in background");
            let (tx, rx) = mpsc::channel();
            let sh = engine.shared.clone();
            let err_slot = engine.error.clone();
            let worker_start = std::time::Instant::now();
            thread::spawn(move || {
                let res = host::prebuild_wasapi_shared(sh, err_slot, preset, wanted_device);
                log::log(format!(
                    "audio: WASAPI prebuild worker finished in {:.1} ms ({})",
                    worker_start.elapsed().as_secs_f64() * 1000.0,
                    match &res {
                        Ok(r) => format!(
                            "{} @ {} Hz, {} ch, buffer {} frames",
                            r.device_name, r.sample_rate, r.channels, r.frames
                        ),
                        Err(e) => format!("error: {e}"),
                    }
                ));
                let _ = tx.send(res);
            });
            engine.prebuilt_rx = Some(rx);
            engine.prebuilt_started = std::time::Instant::now();
        }
        engine
    }

    /// Enumerate output hosts/devices and start the output stream.
    pub fn init(&mut self, preset: Preset, saved_host: Option<&str>, saved_device: Option<&str>) {
        self.initialized = true;
        if self.running {
            log::log("audio: already running from background prebuild; skipping deferred init");
            return;
        }
        if self.prebuilt_rx.is_some() {
            // The prebuild started at process launch; wait briefly for it
            // instead of starting a duplicate stream.
            let deadline = std::time::Instant::now() + Duration::from_millis(200);
            while self.prebuilt_rx.is_some()
                && !self.running
                && std::time::Instant::now() < deadline
            {
                self.poll_hosts(preset);
                if self.prebuilt_rx.is_some() && !self.running {
                    thread::sleep(Duration::from_millis(2));
                }
            }
            if self.running {
                log::log("audio: adopted prebuilt WASAPI stream");
                return;
            }
        }
        // Fast path: config remembers the ASIO driver (e.g. "asio:KoordASIO").
        // Skip the slow ASIO host enumeration entirely: keep WASAPI as an
        // immediate fallback and build the saved ASIO stream on a worker thread.
        // Only if that direct build fails do we spawn the normal ASIO probe.
        if self.asio_rx.is_none() && want_direct_asio(saved_host, saved_device) {
            let saved_dev = saved_device.unwrap_or_default().to_string();
            self.hosts = enumerate_hosts();
            self.host_idx = 0;
            self.dev_idx = 0;
            self.select_initial(Some("WASAPI"), None);
            let t0 = std::time::Instant::now();
            self.start(preset);
            log::log(format!(
                "audio engine started in {:.0} ms",
                t0.elapsed().as_secs_f64() * 1000.0
            ));
            if self.direct_asio_rx.is_none() {
                log::log(format!(
                    "ASIO: direct background start with saved device {saved_dev} (skipping probe)"
                ));
                let (tx, rx) = mpsc::channel();
                let shared = self.shared.clone();
                let err_slot = self.error.clone();
                let wanted = Some(saved_dev.clone());
                thread::spawn(move || {
                    let res = host::start_direct_asio_stream(shared, err_slot, preset, wanted);
                    let _ = tx.send(res);
                });
                self.direct_asio_rx = Some(rx);
                self.direct_asio_started = std::time::Instant::now();
                self.direct_asio_device = Some(saved_dev.clone());
            } else {
                log::log(format!(
                    "ASIO: using prebuilt background task for {saved_dev}; WASAPI fallback active meanwhile"
                ));
                self.direct_asio_device = Some(saved_dev.clone());
            }
            self.pending_host = Some(API_ASIO.to_string());
            self.pending_device = Some(saved_dev);
            self.initialized = true;
            return;
        }
        // ASIO driver enumeration can be slow (seconds), so it runs in the
        // background. The probe is normally started much earlier (main()), so
        // by now it may already be done; otherwise merge it when it finishes.
        if self.asio_rx.is_none() {
            self.asio_rx = Some(spawn_asio_probe().rx);
        }
        self.hosts = enumerate_hosts();
        self.host_idx = 0;
        self.dev_idx = 0;
        // Pick up an early ASIO result before selecting the initial host, so a
        // saved ASIO configuration can start directly without a WASAPI detour.
        self.poll_hosts(preset);
        self.select_initial(saved_host, saved_device);
        let t0 = std::time::Instant::now();
        self.start(preset);
        log::log(format!(
            "audio engine started in {:.0} ms",
            t0.elapsed().as_secs_f64() * 1000.0
        ));
        self.initialized = true;
    }

    pub fn api(&self) -> Option<&str> {
        self.hosts.get(self.host_idx).map(|h| h.api.as_str())
    }

    pub fn device(&self) -> Option<&OutputDeviceInfo> {
        self.hosts
            .get(self.host_idx)
            .and_then(|h| h.devices.get(self.dev_idx))
    }

    /// Switch between the WASAPI shared and exclusive streams, keeping the same
    /// physical endpoint when possible (cpal ids are `wasapi:{endpoint}`, the
    /// exclusive host uses the raw endpoint id).
    pub fn switch_wasapi(&mut self, exclusive: bool, preset: Preset) {
        let target = if exclusive { API_WASAPI_EX } else { API_WASAPI };
        let Some(idx) = self.hosts.iter().position(|h| h.api == target) else {
            return;
        };
        if idx == self.host_idx {
            return;
        }
        let cur_api = self.api().unwrap_or("").to_string();
        let cur_dev = self.device().map(|d| d.id.clone());
        self.host_idx = idx;
        let h = &self.hosts[idx];
        let mut dev_idx = None;
        if cur_api == API_WASAPI || cur_api == API_WASAPI_EX {
            if let Some(cur) = cur_dev.as_deref() {
                let key = endpoint_id(cur);
                dev_idx = h
                    .devices
                    .iter()
                    .position(|x| endpoint_id(&x.id).eq_ignore_ascii_case(key));
            }
        }
        self.dev_idx = dev_idx
            .or_else(|| {
                h.default_device
                    .as_deref()
                    .and_then(|d| h.devices.iter().position(|x| x.id == d))
            })
            .unwrap_or(0);
        self.start(preset);
    }

    /// Switch to the host whose API name is `api` (first matching host), using
    /// its default output device. Generic counterpart of `switch_wasapi` /
    /// `switch_asio` — used by the settings UI for cpal hosts such as ALSA.
    pub fn switch_host(&mut self, api: &str, preset: Preset) {
        let Some(idx) = self.hosts.iter().position(|h| h.api == api) else {
            return;
        };
        if idx == self.host_idx {
            return;
        }
        self.host_idx = idx;
        let h = &self.hosts[idx];
        self.dev_idx = h
            .default_device
            .as_deref()
            .and_then(|d| h.devices.iter().position(|x| x.id == d))
            .unwrap_or(0);
        self.start(preset);
    }

    /// Switch to the ASIO host (default ASIO driver).
    pub fn switch_asio(&mut self, preset: Preset) {
        let Some(idx) = self.hosts.iter().position(|h| h.api == API_ASIO) else {
            return;
        };
        if idx == self.host_idx {
            return;
        }
        self.host_idx = idx;
        let h = &self.hosts[idx];
        self.dev_idx = h
            .default_device
            .as_deref()
            .and_then(|d| h.devices.iter().position(|x| x.id == d))
            .unwrap_or(0);
        self.start(preset);
    }

    pub fn switch_device(&mut self, idx: usize, preset: Preset) {
        let Some(h) = self.hosts.get(self.host_idx) else {
            return;
        };
        if idx < h.devices.len() && idx != self.dev_idx {
            self.dev_idx = idx;
            self.start(preset);
        }
    }

    /// First unreported stream error (ignoring recoverable xruns / reroutes).
    pub fn take_error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|mut g| g.take())
    }

    /// True while the background ASIO host enumeration (or an ASIO control
    /// panel) is still pending.
    pub fn hosts_pending(&self) -> bool {
        self.asio_rx.is_some()
            || self.asio_panel_rx.is_some()
            || self.direct_asio_rx.is_some()
            || self.prebuilt_rx.is_some()
    }

    fn finish_prebuilt(&mut self, ready: host::PrebuiltShared) {
        if self.running {
            log::log(
                "audio: WASAPI prebuilt stream finished after another output became active; discarding",
            );
            return;
        }
        self.stream = None;
        if let Err(e) = ready.stream.play() {
            log::log(format!("audio: WASAPI prebuilt stream play failed: {e}"));
            self.error_text = e.to_string();
            return;
        }
        self.sample_rate = ready.sample_rate;
        self.channels = ready.channels;
        self.device_name = ready.device_name.clone();
        self.buffer_frames = ready.frames;
        self.stream = Some(Box::new(ready.stream));
        self.running = true;
        self.hosts = ready.hosts;
        self.host_idx = ready.host_idx;
        self.dev_idx = ready.dev_idx;
        let ms = ready.frames as f32 / ready.sample_rate.max(1) as f32 * 1000.0;
        let elapsed_ms = self.prebuilt_started.elapsed().as_secs_f64() * 1000.0;
        log::log(format!(
            "audio output: {} · {} @ {} Hz, {} ch, {}, buffer {} frames ({ms:.1} ms, requested {}) [prebuilt background start {:.0} ms]",
            API_WASAPI,
            ready.device_name,
            ready.sample_rate,
            ready.channels,
            ready.fmt_desc,
            ready.frames,
            ready.requested,
            elapsed_ms
        ));
    }

    /// Stop and restart the current output stream (same API / device).
    pub fn restart(&mut self, preset: Preset) {
        self.start(preset);
    }

    /// Open the active ASIO driver's configuration panel in a worker thread
    /// (the driver usually blocks there until its dialog is closed). When it
    /// returns successfully the ASIO output is restarted so buffer size /
    /// sample rate changes take effect.
    pub fn open_asio_control_panel(&mut self) -> bool {
        if self.asio_panel_rx.is_some()
            || !self.running
            || self.api() != Some(API_ASIO)
            || !self.hosts.iter().any(|h| h.api == API_ASIO)
        {
            return false;
        }
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let code = asio_control_panel();
            let _ = tx.send(code);
        });
        self.asio_panel_rx = Some(rx);
        true
    }

    /// Pick up a finished background ASIO enumeration / control panel
    /// (non-blocking). When the saved output API was ASIO, switches to it and
    /// restarts output.
    pub fn poll_hosts(&mut self, preset: Preset) {
        if let Some(rx) = self.prebuilt_rx.as_ref() {
            match rx.try_recv() {
                Ok(Ok(ready)) => {
                    self.prebuilt_rx = None;
                    self.finish_prebuilt(ready);
                }
                Ok(Err(e)) => {
                    self.prebuilt_rx = None;
                    log::log(format!(
                        "audio: WASAPI prebuild failed ({e}); deferred init will retry"
                    ));
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.prebuilt_rx = None;
                    log::log("audio: WASAPI prebuild worker exited unexpectedly");
                }
            }
        }
        if self.initialized
            && let Some(rx) = self.direct_asio_rx.as_ref()
        {
            match rx.try_recv() {
                Ok(Ok(ready)) => {
                    self.direct_asio_rx = None;
                    self.finish_direct_asio(ready, preset);
                }
                Ok(Err(e)) => {
                    self.direct_asio_rx = None;
                    log::log(format!(
                        "ASIO: direct background start failed ({e}); falling back to probe"
                    ));
                    if self.asio_rx.is_none() {
                        self.asio_rx = Some(spawn_asio_probe().rx);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.direct_asio_rx = None;
                    log::log(
                        "ASIO: direct start worker exited unexpectedly; falling back to probe",
                    );
                    if self.asio_rx.is_none() {
                        self.asio_rx = Some(spawn_asio_probe().rx);
                    }
                }
            }
        }
        if let Some(rx) = self.asio_panel_rx.as_ref() {
            match rx.try_recv() {
                Ok(code) => {
                    self.asio_panel_rx = None;
                    if code == 0 {
                        log::log("ASIO control panel closed; restarting ASIO output");
                        self.start(preset);
                    } else {
                        log::log(format!("ASIO control panel failed (code {code})"));
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.asio_panel_rx = None;
                }
            }
        }
        let Some(rx) = self.asio_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok((info, ms)) => {
                self.asio_rx = None;
                match info {
                    Some(h) => {
                        log::log(format!("audio host ASIO ready in {:.0} ms", ms));
                        self.hosts.push(h);
                        let idx = self.hosts.len() - 1;
                        if self.pending_host.as_deref() == Some(API_ASIO) {
                            self.pending_host = None;
                            self.host_idx = idx;
                            let h = &self.hosts[idx];
                            let by_saved = self
                                .pending_device
                                .take()
                                .and_then(|d| h.devices.iter().position(|x| x.id == d));
                            let by_default = h
                                .default_device
                                .as_deref()
                                .and_then(|d| h.devices.iter().position(|x| x.id == d));
                            self.dev_idx = by_saved.or(by_default).unwrap_or(0);
                            self.start(preset);
                        }
                    }
                    None => log::log("audio host ASIO unavailable"),
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.asio_rx = None;
            }
        }
    }

    /// Install a background-built ASIO stream: stop the WASAPI fallback,
    /// start the prepared ASIO stream and publish the ASIO host info.
    fn finish_direct_asio(&mut self, ready: host::DirectAsioStream, preset: Preset) {
        let elapsed_ms = self.direct_asio_started.elapsed().as_secs_f64() * 1000.0;
        self.stream = None;
        self.running = false;
        if let Err(e) = ready.stream.play() {
            log::log(format!(
                "ASIO: direct stream play failed ({e}); staying on WASAPI fallback"
            ));
            self.error_text = e.to_string();
            // Keep/restart the WASAPI fallback and run the probe in case the
            // driver works through the regular path.
            self.hosts.retain(|h| h.api != API_ASIO);
            self.select_initial(Some("WASAPI"), None);
            self.start(preset);
            if self.asio_rx.is_none() {
                self.asio_rx = Some(spawn_asio_probe().rx);
            }
            return;
        }
        self.sample_rate = ready.sample_rate;
        self.channels = ready.channels;
        self.device_name = ready.device_name.clone();
        self.buffer_frames = ready.frames;
        self.stream = Some(Box::new(ready.stream));
        self.running = true;
        self.hosts.retain(|h| h.api != API_ASIO);
        let asio_id = cpal::available_hosts()
            .into_iter()
            .find(|h| h.name() == "ASIO");
        let dev = OutputDeviceInfo {
            name: ready.device_name.clone(),
            id: ready.device_id.clone(),
        };
        let default_device = Some(ready.device_id.clone());
        self.hosts.push(OutputHostInfo {
            api: API_ASIO.to_string(),
            cpal_id: asio_id,
            devices: vec![dev],
            default_device,
        });
        self.host_idx = self.hosts.len() - 1;
        self.dev_idx = 0;
        self.pending_host = None;
        self.pending_device = None;
        let ms = ready.frames as f32 / ready.sample_rate.max(1) as f32 * 1000.0;
        log::log(format!(
            "audio output: ASIO · {} @ {} Hz, {} ch, {}, buffer {} frames ({ms:.1} ms, requested {}) [direct background start {:.0} ms]",
            ready.device_name,
            ready.sample_rate,
            ready.channels,
            ready.fmt_desc,
            ready.frames,
            ready.requested,
            elapsed_ms
        ));
    }

    fn select_initial(&mut self, saved_host: Option<&str>, saved_device: Option<&str>) {
        if let Some(want) = saved_host {
            let found = self
                .hosts
                .iter()
                .position(|h| h.api.eq_ignore_ascii_case(want));
            if found.is_none() {
                // e.g. ASIO: its enumeration runs in the background.
                self.pending_host = Some(want.to_string());
                self.pending_device = saved_device.map(str::to_string);
            }
        }
        if self.hosts.is_empty() {
            return;
        }
        let host_idx = saved_host
            .and_then(|want| {
                self.hosts
                    .iter()
                    .position(|h| h.api.eq_ignore_ascii_case(want))
            })
            .unwrap_or_else(|| {
                self.hosts
                    .iter()
                    .position(|h| h.api == API_WASAPI)
                    .unwrap_or(0)
            });
        self.host_idx = host_idx;
        let h = &self.hosts[host_idx];
        let by_saved = saved_device.and_then(|d| h.devices.iter().position(|x| x.id == d));
        let by_default = h
            .default_device
            .as_deref()
            .and_then(|d| h.devices.iter().position(|x| x.id == d));
        self.dev_idx = by_saved.or(by_default).unwrap_or(0);
    }

    fn start(&mut self, preset: Preset) {
        // Stop the previous stream first; the callback/thread owns the synth
        // and its queue consumer, so a fresh stream also gets a fresh synth.
        self.stream = None;
        self.running = false;
        self.error_text.clear();
        self.buffer_frames = 0;
        if let Ok(mut g) = self.error.lock() {
            *g = None;
        }

        let Some(info) = self.hosts.get(self.host_idx) else {
            self.device_name = "No output device".to_string();
            self.error_text = "No audio output device found".to_string();
            log::log("no audio output device found");
            return;
        };
        let api = info.api.clone();
        let wanted_id = info.devices.get(self.dev_idx).map(|d| d.id.clone());
        let fallback_name = info
            .devices
            .get(self.dev_idx)
            .map(|d| d.name.clone())
            .unwrap_or_default();

        // Pick the backend for this API. Everything platform-specific lives
        // behind the trait; this function never names a Windows API.
        if let Some(device) = info.devices.get(self.dev_idx).cloned()
            && api == API_WASAPI_EX
        {
            let backend = match self.backend_for(&api) {
                Some(b) => b,
                None => {
                    self.error_text = format!("{api} is unavailable on this platform");
                    return;
                }
            };
            if let Err(e) = backend.start(self, preset, &device) {
                self.error_text = e;
            }
            return;
        }
        let _ = (&fallback_name, &wanted_id);
        let device = OutputDeviceInfo {
            name: fallback_name.clone(),
            id: wanted_id.clone().unwrap_or_default(),
        };
        if let Err(e) = CpalBackend.start(self, preset, &device) {
            self.error_text = e;
        }
    }

    /// Build and start a cpal-backed stream (WASAPI shared / ASIO / ALSA / …).
    fn start_cpal(
        &mut self,
        preset: Preset,
        device_info: &OutputDeviceInfo,
        host: &cpal::Host,
        api: &str,
        is_asio: bool,
    ) -> Result<(), String> {
        let Some(device) = resolve_device(host, self.device_id_of(device_info), self.dev_idx)
        else {
            let msg = format!("No output devices available for {api}");
            self.device_name = device_info.name.clone();
            log::log(format!("audio output failed: no device for host {api}"));
            return Err(msg);
        };
        let name = device
            .description()
            .map(|d| d.name().to_string())
            .unwrap_or_else(|_| "Unknown output device".to_string());
        let supported = match device.default_output_config() {
            Ok(c) => c,
            Err(e) => {
                self.device_name = name.clone();
                log::log(format!("audio output config error ({api} · {name}): {e}"));
                return Err(format!("Failed to read default format: {e}"));
            }
        };
        let fmt = supported.sample_format();
        let cfg: StreamConfig = supported.config();
        self.sample_rate = cfg.sample_rate;
        self.channels = cfg.channels;
        self.device_name = name.clone();

        let attempts: Vec<(Option<u32>, String)> = if is_asio {
            match supported.buffer_size() {
                cpal::SupportedBufferSize::Range { min, .. } if (32..=4096).contains(min) => {
                    vec![
                        (Some(*min), format!("fixed {min}")),
                        (None, "default".into()),
                    ]
                }
                _ => vec![(None, "default".into())],
            }
        } else {
            vec![
                (
                    Some(default_buffer_frames()),
                    format!("fixed {}", default_buffer_frames()),
                ),
                (None, "default".into()),
            ]
        };

        let mut last_err = String::new();
        for (fixed, label) in attempts {
            let mut c = cfg.clone();
            if let Some(f) = fixed {
                c.buffer_size = BufferSize::Fixed(f);
            }
            match build_stream(
                &device,
                &c,
                fmt,
                self.shared.clone(),
                preset,
                self.error.clone(),
            ) {
                Ok(stream) => match stream.play() {
                    Ok(()) => {
                        let frames = stream
                            .buffer_size()
                            .ok()
                            .filter(|n| *n > 0)
                            .or(fixed)
                            .unwrap_or(0);
                        let ms = frames as f32 / c.sample_rate as f32 * 1000.0;
                        log::log(format!(
                            "audio output: {api} · {name} @ {} Hz, {} ch, {fmt:?}, buffer {frames} frames ({ms:.1} ms, requested {label})",
                            c.sample_rate, c.channels
                        ));
                        self.stream = Some(Box::new(stream));
                        self.running = true;
                        self.buffer_frames = frames;
                        return Ok(());
                    }
                    Err(e) => {
                        last_err = e.to_string();
                        if fixed.is_some() {
                            log::log(format!("{label} play failed ({e}); falling back"));
                        }
                    }
                },
                Err(e) => {
                    if fixed.is_some() {
                        log::log(format!("{label} rejected ({e}); falling back to default"));
                    }
                    last_err = e;
                }
            }
        }
        log::log(format!("audio output failed: {api} · {name}: {last_err}"));
        Err(last_err)
    }

    /// Device id to ask cpal for (the resolved id string).
    fn device_id_of<'a>(&self, device: &'a OutputDeviceInfo) -> Option<&'a str> {
        if device.id.is_empty() {
            None
        } else {
            Some(device.id.as_str())
        }
    }
}

mod host;
mod stream;

pub(crate) use crate::os::audio::asio::ensure_pro_audio_thread;
use crate::os::audio::asio::*;
use host::*;
use stream::*;
