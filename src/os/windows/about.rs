//! "About" tab platform info lines.

pub fn audio_stack() -> &'static str {
    "cpal · WASAPI (shared / exclusive) · ASIO"
}

pub fn midi_stack() -> &'static str {
    "midir · WinMM"
}

pub fn has_gs_wavetable() -> bool {
    true
}

/// Display name for the GS Wavetable sound source (Windows MIDI port name).
pub fn gs_display_name() -> &'static str {
    "Microsoft GS Wavetable Synth"
}
