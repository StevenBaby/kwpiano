use super::*;

/// Output hosts in display order: WASAPI shared (cpal), WASAPI exclusive
/// (`wasapi` crate), then any other cpal host except ASIO. ASIO is enumerated
/// in the background (loading ASIO drivers can take seconds) and merged in by
/// `AudioEngine::poll_hosts`.
pub(super) fn enumerate_hosts() -> Vec<OutputHostInfo> {
    let t0 = std::time::Instant::now();
    let avail = cpal::available_hosts();
    let mut hosts = Vec::new();
    if let Some(id) = avail.iter().find(|h| h.name() == "WASAPI") {
        if let Some(h) = cpal_host_info(*id, API_WASAPI) {
            hosts.push(h);
        }
    }
    if let Some(h) = exclusive_host_info() {
        hosts.push(h);
    }
    for id in &avail {
        let name = id.name();
        if name != "WASAPI" && name != "ASIO" {
            if let Some(h) = cpal_host_info(*id, name) {
                hosts.push(h);
            }
        }
    }
    log::log(format!(
        "audio hosts enumerated ({}) in {:.0} ms",
        hosts
            .iter()
            .map(|h| h.api.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        t0.elapsed().as_secs_f64() * 1000.0
    ));
    hosts
}

pub(super) fn cpal_host_info(id: HostId, api: &str) -> Option<OutputHostInfo> {
    let host = match cpal::host_from_id(id) {
        Ok(h) => h,
        Err(e) => {
            log::log(format!("audio host {api} unavailable: {e}"));
            return None;
        }
    };
    let default_device = host
        .default_output_device()
        .and_then(|d| d.id().ok())
        .map(|d| d.to_string());
    let mut devices = Vec::new();
    match host.output_devices() {
        Ok(it) => {
            for d in it {
                let name = d
                    .description()
                    .map(|x| x.name().to_string())
                    .unwrap_or_else(|_| "Unknown device".to_string());
                let did = d.id().map(|x| x.to_string()).unwrap_or_default();
                devices.push(OutputDeviceInfo { name, id: did });
            }
        }
        Err(e) => log::log(format!("audio host {api}: listing devices failed: {e}")),
    }
    log::log(format!(
        "audio host {api}: {} output device(s)",
        devices.len()
    ));
    if devices.is_empty() {
        return None;
    }
    Some(OutputHostInfo {
        api: api.to_string(),
        cpal_id: Some(id),
        devices,
        default_device,
    })
}

/// Enumerate active render endpoints for the WASAPI exclusive host. Runs on a
/// short-lived worker thread so COM is initialised in an MTA on that thread.
pub(super) fn exclusive_host_info() -> Option<OutputHostInfo> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = initialize_mta();
        let mut devices = Vec::new();
        let mut default_device = None;
        if let Ok(en) = DeviceEnumerator::new() {
            if let Ok(def) = en.get_default_device(Direction::Render) {
                default_device = def.get_id().ok();
            }
            if let Ok(col) = en.get_device_collection(Direction::Render) {
                for d in &col {
                    let Ok(d) = d else { continue };
                    if !matches!(d.get_state(), Ok(DeviceState::Active)) {
                        continue;
                    }
                    let (Ok(name), Ok(id)) = (d.get_friendlyname(), d.get_id()) else {
                        continue;
                    };
                    devices.push(OutputDeviceInfo { name, id });
                }
            }
        }
        let _ = tx.send((devices, default_device));
    });
    let (devices, default_device) = rx.recv_timeout(Duration::from_secs(3)).ok()?;
    log::log(format!(
        "audio host {API_WASAPI_EX}: {} output device(s)",
        devices.len()
    ));
    if devices.is_empty() {
        return None;
    }
    Some(OutputHostInfo {
        api: API_WASAPI_EX.to_string(),
        cpal_id: None,
        devices,
        default_device,
    })
}

/// Find the device matching `wanted_id`, else by index, else the host default.
pub(super) fn resolve_device(
    host: &cpal::Host,
    wanted_id: Option<&str>,
    idx: usize,
) -> Option<cpal::Device> {
    if let Ok(it) = host.output_devices() {
        // Iterate lazily: ASIO device enumeration loads each driver, so stop as
        // soon as the saved device is found instead of collecting every driver.
        let mut fallback: Option<cpal::Device> = None;
        let mut seen = 0usize;
        for d in it {
            let did = d.id().map(|x| x.to_string()).unwrap_or_default();
            if let Some(id) = wanted_id {
                if did == id {
                    return Some(d);
                }
            }
            if fallback.is_none() && idx == seen {
                fallback = Some(d.clone());
            }
            if wanted_id.is_none() && idx == seen {
                return Some(d);
            }
            seen += 1;
        }
        if let Some(d) = fallback {
            return Some(d);
        }
    }
    host.default_output_device()
}

/// Result of building an ASIO output stream on a background thread. The
/// cpal stream is Send + Sync, so it can be handed back to the UI thread and
/// started there once the WASAPI fallback stream is stopped.
pub(super) struct DirectAsioStream {
    pub stream: cpal::Stream,
    pub sample_rate: u32,
    pub channels: u16,
    pub frames: u32,
    pub fmt_desc: String,
    pub device_name: String,
    pub device_id: String,
    pub requested: String,
}

/// Load the saved ASIO driver directly (no full ASIO host enumeration) and
/// build a paused stream on a worker thread. The caller starts it with
/// `stream.play()` after stopping any fallback stream.
pub(super) fn start_direct_asio_stream(
    shared: Arc<SynthShared>,
    error: Arc<Mutex<Option<String>>>,
    preset: Preset,
    wanted_id: Option<String>,
) -> Result<DirectAsioStream, String> {
    ensure_pro_audio_thread();
    let host_id = cpal::available_hosts()
        .into_iter()
        .find(|h| h.name() == "ASIO")
        .ok_or_else(|| "ASIO host is not available".to_string())?;
    let host = cpal::host_from_id(host_id).map_err(|e| format!("ASIO host unavailable: {e}"))?;
    let device = resolve_device(&host, wanted_id.as_deref(), 0).ok_or_else(|| {
        format!(
            "ASIO device not found: {}",
            wanted_id.as_deref().unwrap_or("")
        )
    })?;
    let name = device
        .description()
        .map(|d| d.name().to_string())
        .unwrap_or_else(|_| "Unknown ASIO device".to_string());
    let device_id = device.id().map(|x| x.to_string()).unwrap_or_default();
    let supported = device
        .default_output_config()
        .map_err(|e| format!("Failed to read default format: {e}"))?;
    let fmt = supported.sample_format();
    let cfg: StreamConfig = supported.config();
    let attempts: Vec<(Option<u32>, String)> = match supported.buffer_size() {
        cpal::SupportedBufferSize::Range { min, .. } if (32..=4096).contains(min) => {
            vec![
                (Some(*min), format!("fixed {min}")),
                (None, "default".into()),
            ]
        }
        _ => vec![(None, "default".into())],
    };
    let mut last_err = String::new();
    for (fixed, label) in attempts {
        let mut c = cfg.clone();
        if let Some(f) = fixed {
            c.buffer_size = BufferSize::Fixed(f);
        }
        match build_stream(&device, &c, fmt, shared.clone(), preset, error.clone()) {
            Ok(stream) => {
                let frames = stream
                    .buffer_size()
                    .ok()
                    .filter(|n| *n > 0)
                    .or(fixed)
                    .unwrap_or(0);
                return Ok(DirectAsioStream {
                    stream,
                    sample_rate: c.sample_rate,
                    channels: c.channels,
                    frames,
                    fmt_desc: format!("{fmt:?}"),
                    device_name: name,
                    device_id,
                    requested: label,
                });
            }
            Err(e) => {
                last_err = e;
            }
        }
    }
    Err(last_err)
}

/// Result of a background WASAPI-shared stream prebuild.
pub(super) struct PrebuiltShared {
    pub hosts: Vec<OutputHostInfo>,
    pub host_idx: usize,
    pub dev_idx: usize,
    pub stream: cpal::Stream,
    pub sample_rate: u32,
    pub channels: u16,
    pub frames: u32,
    pub fmt_desc: String,
    pub device_name: String,
    pub requested: String,
}

/// Enumerate hosts and build (paused) the WASAPI shared output stream on a
/// worker thread, using the saved device when it exists.
pub(super) fn prebuild_wasapi_shared(
    shared: Arc<SynthShared>,
    error: Arc<Mutex<Option<String>>>,
    preset: Preset,
    wanted_id: Option<String>,
) -> Result<PrebuiltShared, String> {
    let hosts = enumerate_hosts();
    let host_idx = hosts
        .iter()
        .position(|h| h.api == API_WASAPI)
        .ok_or_else(|| "WASAPI host unavailable".to_string())?;
    let info = &hosts[host_idx];
    let cpal_id = info
        .cpal_id
        .ok_or_else(|| "WASAPI cpal backend unavailable".to_string())?;
    let dev_idx = wanted_id
        .as_deref()
        .and_then(|id| info.devices.iter().position(|d| d.id == id))
        .or_else(|| {
            info.default_device
                .as_deref()
                .and_then(|d| info.devices.iter().position(|x| x.id == d))
        })
        .unwrap_or(0);
    let fallback_name = info
        .devices
        .get(dev_idx)
        .map(|d| d.name.clone())
        .unwrap_or_default();
    let host = cpal::host_from_id(cpal_id).map_err(|e| e.to_string())?;
    let wanted = info.devices.get(dev_idx).map(|d| d.id.clone());
    let device = resolve_device(&host, wanted.as_deref(), dev_idx)
        .ok_or_else(|| format!("WASAPI device unavailable ({fallback_name})"))?;
    let name = device
        .description()
        .map(|d| d.name().to_string())
        .unwrap_or(fallback_name);
    let supported = device
        .default_output_config()
        .map_err(|e| format!("WASAPI default output config failed: {e}"))?;
    let fmt = supported.sample_format();
    let cfg: StreamConfig = supported.config();
    let attempts: Vec<(Option<u32>, String)> =
        vec![(Some(256), "fixed 256".into()), (None, "default".into())];
    let mut last_err = String::new();
    for (fixed, label) in attempts {
        let mut c = cfg.clone();
        if let Some(f) = fixed {
            c.buffer_size = BufferSize::Fixed(f);
        }
        match build_stream(&device, &c, fmt, shared.clone(), preset, error.clone()) {
            Ok(stream) => {
                let frames = stream
                    .buffer_size()
                    .ok()
                    .filter(|n| *n > 0)
                    .or(fixed)
                    .unwrap_or(0);
                return Ok(PrebuiltShared {
                    hosts,
                    host_idx,
                    dev_idx,
                    stream,
                    sample_rate: c.sample_rate,
                    channels: c.channels,
                    frames,
                    fmt_desc: format!("{fmt:?}"),
                    device_name: name,
                    requested: label,
                });
            }
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}
