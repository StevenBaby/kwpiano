//! cpal output stream builder (platform-independent: works for WASAPI shared,
//! ASIO, ALSA, PulseAudio / PipeWire — whichever cpal hosts exist).

use std::sync::{Arc, Mutex};

use cpal::traits::DeviceTrait;
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};

use crate::synth::{CHUNK_FRAMES, Preset, Synth, SynthShared};

pub(crate) fn build_stream(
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

pub(crate) fn build<T>(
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

/// Record the first audio error reported by a stream callback.
pub(crate) fn report(slot: &Arc<Mutex<Option<String>>>, msg: String) {
    if let Ok(mut g) = slot.lock() {
        if g.is_none() {
            *g = Some(msg);
        }
    }
}
