//! Windows audio backends: ASIO control panel + WASAPI exclusive stream.

pub mod asio;
pub mod exclusive;
#[cfg(test)]
mod tests;

/// Default fixed output buffer (frames) for cpal-backed hosts on this platform.
pub fn default_buffer_frames() -> u32 {
    256
}
