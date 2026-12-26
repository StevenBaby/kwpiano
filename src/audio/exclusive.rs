use super::*;

// ----- WASAPI exclusive stream ------------------------------------------------

pub(super) struct ExReady {
    pub(super) sample_rate: u32,
    pub(super) channels: u16,
    pub(super) frames: usize,
    pub(super) device_name: String,
    pub(super) fmt: &'static str,
}

pub(super) struct ExSession {
    client: AudioClient,
    render: AudioRenderClient,
    event: WasapiEvent,
    fmt_kind: ExFmt,
    fmt_tag: &'static str,
    sample_rate: u32,
    channels: usize,
    blockalign: usize,
    period_frames: usize,
    device_name: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ExFmt {
    F32,
    I32,
    I24,
    I16,
}

impl ExFmt {
    fn bytes(self) -> usize {
        match self {
            ExFmt::F32 | ExFmt::I32 => 4,
            ExFmt::I24 => 3,
            ExFmt::I16 => 2,
        }
    }
}

/// Open the render endpoint (by endpoint id, else default) and initialise an
/// event-driven exclusive-mode stream, picking the best supported format.
pub(super) fn ex_open(wanted_id: Option<&str>) -> Result<ExSession, String> {
    let en =
        DeviceEnumerator::new().map_err(|e| format!("Failed to initialize audio device: {e}"))?;
    let mut device = None;
    if let Some(id) = wanted_id {
        if let Ok(col) = en.get_device_collection(Direction::Render) {
            for d in &col {
                if let Ok(d) = d {
                    if d.get_id().ok().as_deref() == Some(id) {
                        device = Some(d);
                        break;
                    }
                }
            }
        }
    }
    let device = match device {
        Some(d) => d,
        None => en
            .get_default_device(Direction::Render)
            .map_err(|e| format!("Default output device not found: {e}"))?,
    };
    let name = device
        .get_friendlyname()
        .unwrap_or_else(|_| "Unknown output device".to_string());
    let probe = device
        .get_iaudioclient()
        .map_err(|e| format!("Cannot get audio client: {e}"))?;
    let mix = probe
        .get_mixformat()
        .map_err(|e| format!("Cannot read mix format: {e}"))?;
    let mix_sr = mix.get_samplespersec() as usize;
    let mix_ch = (mix.get_nchannels() as usize).clamp(1, 8);

    // Prefer the mix format's rate/channels, then 48 kHz stereo.
    let mut chosen: Option<(WaveFormat, ExFmt, &'static str)> = None;
    'outer: for (sr, ch) in [(mix_sr, mix_ch), (48_000, 2)] {
        for (store, valid, st, kind, tag) in [
            (32usize, 32usize, SampleType::Float, ExFmt::F32, "F32"),
            (24, 24, SampleType::Int, ExFmt::I24, "I24"),
            (16, 16, SampleType::Int, ExFmt::I16, "I16"),
            (32, 32, SampleType::Int, ExFmt::I32, "I32"),
        ] {
            let want = WaveFormat::new(store, valid, st, sr, ch, None);
            if let Ok(got) = probe.is_supported_exclusive_with_quirks(&want) {
                if got.get_samplespersec() as usize == sr && got.get_nchannels() as usize == ch {
                    chosen = Some((got, kind, tag));
                    break 'outer;
                }
            }
        }
    }
    let (fmt, fmt_kind, fmt_tag) = chosen.ok_or_else(|| {
        "Device does not support common exclusive-mode formats (F32/I24/I16/I32)".to_string()
    })?;
    let sr = fmt.get_samplespersec() as usize;
    let channels = fmt.get_nchannels() as usize;
    let blockalign = fmt.get_blockalign() as usize;

    let (def_period, min_period) = probe
        .get_device_period()
        .map_err(|e| format!("Cannot read device period: {e}"))?;

    // Period candidates from the device minimum upward: smaller = lower latency.
    // The minimum itself is sometimes rejected (buffer alignment quirks), so
    // walk up through a few aligned frame targets before the device default.
    let mut candidates: Vec<i64> = Vec::new();
    if let Ok(p) = probe.calculate_aligned_period_near(min_period, None, &fmt) {
        candidates.push(p);
    }
    for target_frames in [128i64, 144, 160, 192, 256, 384, 480] {
        let target = wasapi::calculate_period_100ns(target_frames, sr as i64);
        if let Ok(p) = probe.calculate_aligned_period_near(target, None, &fmt) {
            if !candidates.contains(&p) {
                candidates.push(p);
            }
        }
    }
    if let Ok(p) = probe.calculate_aligned_period_near(def_period, Some(128), &fmt) {
        if !candidates.contains(&p) {
            candidates.push(p);
        }
    }

    let mut opened: Option<(AudioClient, i64)> = None;
    let mut last_err = String::new();
    for period in candidates {
        let Ok(mut c) = device.get_iaudioclient() else {
            break;
        };
        match c.initialize_client(
            &fmt,
            Direction::Render,
            StreamMode::EventsExclusive { period_hns: period },
            None,
        ) {
            Ok(()) => {
                opened = Some((c, period));
                break;
            }
            Err(e) => {
                last_err = e.to_string();
                // MS docs: on AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED retry with the
                // period derived from the buffer size the device reports.
                if let Ok(buf_frames) = c.get_buffer_size() {
                    let aligned = wasapi::calculate_period_100ns(buf_frames as i64, sr as i64);
                    if c.initialize_client(
                        &fmt,
                        Direction::Render,
                        StreamMode::EventsExclusive {
                            period_hns: aligned,
                        },
                        None,
                    )
                    .is_ok()
                    {
                        opened = Some((c, aligned));
                        break;
                    }
                }
            }
        }
    }
    let (client, period) =
        opened.ok_or_else(|| format!("Exclusive-mode init failed: {last_err}"))?;
    let period_frames = ((sr as i64 * period + 5_000_000) / 10_000_000).max(1) as usize;

    let event = client
        .set_get_eventhandle()
        .map_err(|e| format!("Cannot get event handle: {e}"))?;
    let render = client
        .get_audiorenderclient()
        .map_err(|e| format!("Cannot get render client: {e}"))?;

    Ok(ExSession {
        client,
        render,
        event,
        fmt_kind,
        fmt_tag,
        sample_rate: sr as u32,
        channels,
        blockalign,
        period_frames,
        device_name: name,
    })
}

pub(super) fn run_exclusive(
    session: ExSession,
    shared: Arc<SynthShared>,
    preset: Preset,
    stop: Arc<AtomicBool>,
    err_slot: Arc<Mutex<Option<String>>>,
    tx: mpsc::Sender<Result<ExReady, String>>,
) {
    let ExSession {
        client,
        render,
        event,
        fmt_kind,
        fmt_tag,
        sample_rate,
        channels,
        blockalign,
        period_frames,
        device_name,
    } = session;
    ensure_pro_audio_thread();
    let mut synth = Synth::new(sample_rate, shared, preset);
    let mut scratch = vec![0f32; CHUNK_FRAMES * 2];

    // Fill the whole buffer before starting so playback begins with sound.
    let first_space = match client.get_available_space_in_frames() {
        Ok(n) if n > 0 => n as usize,
        _ => period_frames,
    };
    let max_frames = first_space;
    let mut bytes = vec![0u8; max_frames * blockalign];
    write_exclusive_frames(
        &mut synth,
        &mut scratch,
        &mut bytes,
        max_frames,
        fmt_kind,
        channels,
    );
    if let Err(e) = render.write_to_device(&bytes[..max_frames * blockalign], None) {
        let _ = tx.send(Err(format!("Failed to write audio buffer: {e}")));
        return;
    }
    if let Err(e) = client.start_stream() {
        let _ = tx.send(Err(format!("Failed to start playback: {e}")));
        return;
    }
    let ready = ExReady {
        sample_rate,
        channels: channels as u16,
        frames: max_frames,
        device_name,
        fmt: fmt_tag,
    };
    if tx.send(Ok(ready)).is_err() {
        let _ = client.stop_stream();
        return;
    }

    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        match event.wait_for_event(50) {
            Ok(()) => {}
            Err(WasapiError::EventTimeout) => continue,
            Err(e) => {
                report(&err_slot, format!("Exclusive output stream error: {e}"));
                break;
            }
        }
        let space = match client.get_available_space_in_frames() {
            Ok(n) => (n as usize).min(max_frames),
            Err(e) => {
                report(&err_slot, format!("Exclusive output stream error: {e}"));
                break;
            }
        };
        if space == 0 {
            continue;
        }
        write_exclusive_frames(
            &mut synth,
            &mut scratch,
            &mut bytes,
            space,
            fmt_kind,
            channels,
        );
        if let Err(e) = render.write_to_device(&bytes[..space * blockalign], None) {
            report(
                &err_slot,
                format!("Exclusive output stream write failed: {e}"),
            );
            break;
        }
    }
    let _ = client.stop_stream();
}

pub(super) fn report(slot: &Arc<Mutex<Option<String>>>, msg: String) {
    if let Ok(mut g) = slot.lock() {
        if g.is_none() {
            *g = Some(msg);
        }
    }
}

pub(super) fn write_sample(dst: &mut [u8], s: f32, fmt: ExFmt) {
    let s = s.clamp(-1.0, 1.0);
    match fmt {
        ExFmt::F32 => dst[..4].copy_from_slice(&s.to_le_bytes()),
        ExFmt::I16 => {
            let v = (s * 32767.0) as i16;
            dst[..2].copy_from_slice(&v.to_le_bytes());
        }
        ExFmt::I24 => {
            let v = (s * 8_388_607.0) as i32;
            let b = (v << 8).to_le_bytes();
            dst[..3].copy_from_slice(&b[1..4]);
        }
        ExFmt::I32 => {
            let v = (s as f64 * 2_147_483_647.0) as i32;
            dst[..4].copy_from_slice(&v.to_le_bytes());
        }
    }
}

pub(super) fn write_exclusive_frames(
    synth: &mut Synth,
    scratch: &mut [f32],
    dst: &mut [u8],
    frames: usize,
    fmt: ExFmt,
    channels: usize,
) {
    let bps = fmt.bytes();
    let stride = bps * channels;
    let mut done = 0usize;
    while done < frames {
        let n = (frames - done).min(CHUNK_FRAMES);
        synth.render(&mut scratch[..n * 2]);
        for i in 0..n {
            let l = scratch[2 * i];
            let r = scratch[2 * i + 1];
            let base = (done + i) * stride;
            if channels == 1 {
                write_sample(&mut dst[base..], (l + r) * 0.5, fmt);
            } else {
                write_sample(&mut dst[base..], l, fmt);
                write_sample(&mut dst[base + bps..], r, fmt);
                for c in 2..channels {
                    write_sample(&mut dst[base + c * bps..], 0.0, fmt);
                }
            }
        }
        done += n;
    }
}

// ----- cpal output stream (WASAPI shared / ASIO) ------------------------------

pub(super) fn build_stream(
    device: &cpal::Device,
    cfg: &StreamConfig,
    fmt: SampleFormat,
    shared: Arc<SynthShared>,
    preset: Preset,
    error: Arc<Mutex<Option<String>>>,
) -> Result<cpal::Stream, String> {
    match fmt {
        SampleFormat::F32 => build::<f32>(device, cfg, shared, preset, error),
        SampleFormat::F64 => build::<f64>(device, cfg, shared, preset, error),
        SampleFormat::I16 => build::<i16>(device, cfg, shared, preset, error),
        SampleFormat::U16 => build::<u16>(device, cfg, shared, preset, error),
        SampleFormat::I32 => build::<i32>(device, cfg, shared, preset, error),
        SampleFormat::I8 => build::<i8>(device, cfg, shared, preset, error),
        SampleFormat::U8 => build::<u8>(device, cfg, shared, preset, error),
        other => Err(format!("unsupported output sample format {other:?}")),
    }
}

pub(super) fn build<T>(
    device: &cpal::Device,
    cfg: &StreamConfig,
    shared: Arc<SynthShared>,
    preset: Preset,
    error: Arc<Mutex<Option<String>>>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let sample_rate = cfg.sample_rate;
    let channels = (cfg.channels as usize).max(1);
    let mut synth = Synth::new(sample_rate, shared, preset);
    // Allocated once here, never inside the callback.
    let mut scratch = vec![0f32; CHUNK_FRAMES * 2];
    let err_slot = error;
    device
        .build_output_stream(
            cfg.clone(),
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                let frames = data.len() / channels;
                let mut done = 0usize;
                while done < frames {
                    let n = (frames - done).min(CHUNK_FRAMES);
                    let buf = &mut scratch[..n * 2];
                    synth.render(buf);
                    for i in 0..n {
                        let l = buf[2 * i];
                        let r = buf[2 * i + 1];
                        let base = (done + i) * channels;
                        if channels == 1 {
                            data[base] = T::from_sample((l + r) * 0.5);
                        } else {
                            data[base] = T::from_sample(l);
                            data[base + 1] = T::from_sample(r);
                            for c in 2..channels {
                                data[base + c] = T::from_sample(0.0f32);
                            }
                        }
                    }
                    done += n;
                }
            },
            move |err: cpal::Error| {
                // Xruns are transient and recoverable; reroute/realtime notices
                // do not stop playback either.
                if matches!(
                    err.kind(),
                    cpal::ErrorKind::Xrun
                        | cpal::ErrorKind::DeviceChanged
                        | cpal::ErrorKind::RealtimeDenied
                ) {
                    return;
                }
                report(&err_slot, err.to_string());
            },
            None,
        )
        .map_err(|e| e.to_string())
}
