//! Linux audio: everything goes through cpal's ALSA / PulseAudio / PipeWire
//! hosts; there is no WASAPI-exclusive stream and no ASIO control panel.

/// Default fixed output buffer (frames) for cpal-backed hosts on Linux: the
/// audio goes ALSA -> PulseAudio/PipeWire -> (RDP audio), and a 256-frame
/// buffer underruns constantly, so use 2048 frames (~43 ms at 48 kHz).
pub fn default_buffer_frames() -> u32 {
    2048
}

/// No WASAPI-exclusive host on Linux.
pub mod exclusive {
    use crate::audio::OutputBackend;

    pub(crate) fn exclusive_host_info() -> Option<crate::audio::OutputHostInfo> {
        None
    }

    /// No WASAPI exclusive backend on this platform.
    pub(crate) fn exclusive_backend() -> Option<&'static dyn OutputBackend> {
        None
    }
}

/// No ASIO driver on Linux: there is no control panel to open.
pub mod asio {
    pub(crate) fn asio_control_panel() -> i32 {
        -1
    }

    /// No MMCSS on Linux; scheduling hints are a no-op.
    pub(crate) fn ensure_pro_audio_thread() {}
}
