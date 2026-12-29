//! "About" tab platform info lines.

pub fn audio_stack() -> &'static str {
    "cpal · ALSA / PipeWire"
}

pub fn midi_stack() -> &'static str {
    "midir · ALSA seq"
}

pub fn has_gs_wavetable() -> bool {
    false
}

/// Display name for the GS Wavetable sound source (generic form off Windows).
pub fn gs_display_name() -> &'static str {
    "GS Wavetable Synth"
}
