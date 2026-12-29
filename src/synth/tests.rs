use super::*;

const SR: u32 = 48_000;

/// Serialises the heavy Nocturne instrument builds with the Prelude
/// render-budget timing test so CPU contention cannot fail the budget.
static HEAVY_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn synth(preset: Preset) -> (Synth, Arc<SynthShared>) {
    let shared = SynthShared::new();
    let s = Synth::new(SR, shared.clone(), preset);
    (s, shared)
}

/// Render `secs` of stereo audio in CHUNK_FRAMES blocks.
fn render(s: &mut Synth, secs: f32) -> Vec<f32> {
    let frames = (SR as f32 * secs).round() as usize;
    let mut out = vec![0f32; frames * 2];
    let mut pos = 0;
    while pos < frames {
        let n = (frames - pos).min(CHUNK_FRAMES);
        s.render(&mut out[pos * 2..(pos + n) * 2]);
        pos += n;
    }
    out
}

fn peak(buf: &[f32]) -> f32 {
    buf.iter().fold(0f32, |m, x| m.max(x.abs()))
}

fn mono(buf: &[f32]) -> Vec<f32> {
    buf.chunks_exact(2)
        .map(|fr| 0.5 * (fr[0] + fr[1]))
        .collect()
}

/// Magnitude of a Hann-windowed DFT at frequency `f` (signal sampled at `sr`).
fn dft_mag_sr(x: &[f32], f: f32, sr: u32) -> f32 {
    let w = std::f32::consts::TAU * f / sr as f32;
    let n = x.len() as f32;
    let mut acc = 0f32;
    for (i, &v) in x.iter().enumerate() {
        let hann = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (n - 1.0)).cos();
        let ph = w * i as f32;
        acc += v * hann * ph.cos();
    }
    acc.abs()
}

fn dft_mag(x: &[f32], f: f32) -> f32 {
    dft_mag_sr(x, f, SR)
}

fn dominant_freq_sr(x: &[f32], lo: f32, hi: f32, sr: u32) -> f32 {
    let mut best = (lo, f32::MIN);
    let mut f = lo;
    while f <= hi {
        let m = dft_mag_sr(x, f, sr);
        if m > best.1 {
            best = (f, m);
        }
        f += 0.5;
    }
    best.0
}

fn dominant_freq(x: &[f32], lo: f32, hi: f32) -> f32 {
    dominant_freq_sr(x, lo, hi, SR)
}

#[test]
fn piano_a4_tuner_pitch_lands_on_440() {
    // Inharmonic partials stretch the waveform period; too much
    // inharmonicity makes tuner-style (autocorrelation) detectors read A4
    // sharp (~444 Hz). Keep the piano voicings close to 440 Hz.
    for preset in [Preset::Grand, Preset::Upright] {
        let (mut s, sh) = synth(preset);
        sh.send(SynthMsg::NoteOn { note: 69, vel: 100 });
        let buf = render(&mut s, 0.8);
        let m = mono(&buf);
        let x = &m[SR as usize / 2..];
        let mut best = (0.0f32, f32::MIN);
        let mut lag = SR as f32 / 445.0;
        while lag <= SR as f32 / 435.0 {
            let li = lag.floor() as usize;
            let fr = lag - li as f32;
            let mut num = 0.0f64;
            let mut d1 = 0.0f64;
            let mut d2 = 0.0f64;
            let n = x.len() - li - 2;
            for i in 0..n {
                let a = x[i] as f64;
                let b = (x[i + li] as f32 * (1.0 - fr) + x[i + li + 1] as f32 * fr) as f64;
                num += a * b;
                d1 += a * a;
                d2 += b * b;
            }
            let r = (num / (d1 * d2).sqrt().max(1e-12)) as f32;
            if r > best.1 {
                best = (SR as f32 / lag, r);
            }
            lag += 0.1;
        }
        assert!(
            (best.0 - 440.0).abs() < 1.2,
            "{preset:?}: tuner pitch {:.2} Hz",
            best.0
        );
    }
}

#[test]
fn note_on_produces_tone_at_c4() {
    let (mut s, sh) = synth(Preset::Grand);
    sh.send(SynthMsg::NoteOn { note: 60, vel: 100 });
    let buf = render(&mut s, 1.0);
    let pk = peak(&buf);
    assert!(pk > 0.03 && pk <= 1.0, "peak {pk}");
    assert!(buf.iter().all(|v| v.is_finite()));
    let m = mono(&buf);
    let tail = &m[SR as usize / 2..];
    let f = dominant_freq(tail, 250.0, 275.0);
    assert!((f - 261.63).abs() < 1.5, "dominant {f} Hz");
    let snap = sh.status.snapshot();
    assert!(snap.is_on(60));
    assert!(snap.voices >= 1);
    assert_eq!(snap.last_note, 60);
    assert_eq!(snap.last_vel, 100);
    assert!(snap.last_seq >= 1);
}

#[test]
fn pitch_is_correct_at_44k1() {
    // The synth must render natively at whatever rate the output device
    // runs at (e.g. the 44.1 kHz Realtek speakers in WASAPI exclusive).
    let sr = 44_100u32;
    let shared = SynthShared::new();
    let mut s = Synth::new(sr, shared.clone(), Preset::Grand);
    shared.send(SynthMsg::NoteOn { note: 60, vel: 100 });
    let frames = sr as usize;
    let mut out = vec![0f32; frames * 2];
    let mut pos = 0;
    while pos < frames {
        let n = (frames - pos).min(CHUNK_FRAMES);
        s.render(&mut out[pos * 2..(pos + n) * 2]);
        pos += n;
    }
    assert!(out.iter().all(|v| v.is_finite()));
    let m = mono(&out);
    let tail = &m[sr as usize / 2..];
    let f = dominant_freq_sr(tail, 250.0, 275.0, sr);
    assert!(
        (f - 261.63).abs() < 1.5,
        "C4 at 44.1 kHz came out as {f} Hz"
    );
}

#[test]
fn note_off_damps_the_voice() {
    let (mut s, sh) = synth(Preset::Grand);
    sh.send(SynthMsg::NoteOn { note: 60, vel: 100 });
    let on = render(&mut s, 0.4);
    assert!(peak(&on) > 0.03);
    sh.send(SynthMsg::NoteOff { note: 60 });
    let _ = render(&mut s, 0.1);
    let tail = render(&mut s, 1.0);
    let last = &tail[tail.len() - SR as usize / 5..];
    assert!(peak(last) < 0.001, "tail peak {}", peak(last));
    assert!(!sh.status.snapshot().is_on(60));
}

#[test]
fn sustain_pedal_holds_released_keys() {
    let (mut s, sh) = synth(Preset::Grand);
    sh.send(SynthMsg::Sustain(true));
    sh.send(SynthMsg::NoteOn { note: 64, vel: 100 });
    let _ = render(&mut s, 0.2);
    sh.send(SynthMsg::NoteOff { note: 64 });
    let held = render(&mut s, 0.6);
    let tail = &held[held.len() - SR as usize / 5..];
    assert!(peak(tail) > 0.01, "sustained peak {}", peak(tail));
    assert!(sh.status.snapshot().is_on(64));
    sh.send(SynthMsg::Sustain(false));
    let _ = render(&mut s, 0.1);
    let after = render(&mut s, 1.5);
    let last = &after[after.len() - SR as usize / 10..];
    assert!(peak(last) < 0.001, "after pedal up {}", peak(last));
}

#[test]
fn pitch_bend_shifts_frequency() {
    let (mut s, sh) = synth(Preset::Grand);
    sh.send(SynthMsg::NoteOn { note: 69, vel: 100 });
    let _ = render(&mut s, 0.33);
    sh.send(SynthMsg::PitchBend(1.0));
    let _ = render(&mut s, 0.1);
    let buf = render(&mut s, 0.5);
    let m = mono(&buf);
    let f = dominant_freq(&m[SR as usize / 4..], 450.0, 480.0);
    assert!((f - 466.16).abs() < 2.0, "bent dominant {f} Hz");
}

#[test]
fn music_box_is_inharmonic_and_distinct() {
    let (mut s, sh) = synth(Preset::MusicBox);
    sh.send(SynthMsg::NoteOn { note: 72, vel: 100 });
    let buf = render(&mut s, 0.5);
    let pk = peak(&buf);
    assert!(pk > 0.01 && buf.iter().all(|v| v.is_finite()), "peak {pk}");
    let m = mono(&buf);
    let f = dominant_freq(&m[SR as usize / 4..], 515.0, 535.0);
    assert!((f - 523.25).abs() < 2.0, "music box fundamental {f}");
    // second mode at 2.756 * f0 should carry energy
    let m_fund = dft_mag(&m[SR as usize / 4..], 523.25);
    let m_mode = dft_mag(&m[SR as usize / 4..], 523.25 * 2.756);
    assert!(
        m_mode > 0.05 * m_fund,
        "mode2 {} vs fund {}",
        m_mode,
        m_fund
    );
}

#[test]
fn preset_keys_round_trip() {
    assert_eq!(Preset::ALL.len(), 10);
    for p in Preset::ALL {
        assert_eq!(Preset::from_key(p.key()), Some(p));
        assert!(!p.label().is_empty());
    }
    assert_eq!(Preset::from_key("custom"), Some(Preset::Custom));
    assert_eq!(Preset::from_key("nope"), None);
}

#[test]
fn reverb_scale_is_configurable() {
    let (mut s, sh) = synth(Preset::Grand);
    assert!((sh.reverb_scale() - 1.0).abs() < 1e-6);
    sh.set_reverb_scale(0.0);
    sh.send(SynthMsg::NoteOn { note: 60, vel: 100 });
    let _ = render(&mut s, 0.05);
    assert_eq!(s.reverb.wet_target, 0.0);
    sh.set_reverb_scale(1.5);
    let _ = render(&mut s, 0.05);
    let want = preset_reverb(Preset::Grand) * 1.5;
    assert!((s.reverb.wet_target - want).abs() < 1e-5);
    // Values outside 0..=2 are clamped.
    sh.set_reverb_scale(99.0);
    assert!((sh.reverb_scale() - 2.0).abs() < 1e-6);
    sh.set_reverb_scale(-5.0);
    assert_eq!(sh.reverb_scale(), 0.0);
}

#[test]
fn reverb_produces_stereo_tail_that_decays() {
    let mut rv = Reverb::new(SR as f32, 1.0);
    let mut buf = vec![0.0f32; 2 * 2048];
    buf[0] = 1.0;
    buf[1] = 1.0;
    rv.process(&mut buf, 2048);
    let tail_peak: f32 = buf[2048..].iter().map(|v| v.abs()).fold(0.0, f32::max);
    assert!(tail_peak > 1.0e-5, "no reverb tail (peak {tail_peak})");
    assert!(buf.iter().all(|v| v.is_finite()));
    // Left/right tails must differ (stereo spread).
    let diff: f32 = (0..2048).map(|i| (buf[2 * i] - buf[2 * i + 1]).abs()).sum();
    assert!(diff > 1.0e-6, "reverb is mono");
    // Feeding silence lets the tail die out.
    let mut silence = vec![0.0f32; 2 * 48_000];
    rv.process(&mut silence, 48_000);
    let late: f32 = silence[2 * 40_000..]
        .iter()
        .map(|v| v.abs())
        .fold(0.0, f32::max);
    assert!(late < 1.0e-3, "reverb tail does not decay (late {late})");
}

#[test]
fn upright_and_grand_differ_spectrally() {
    let spectrum = |p: Preset| -> [f32; 8] {
        let (mut s, sh) = synth(p);
        sh.send(SynthMsg::NoteOn { note: 60, vel: 96 });
        let buf = render(&mut s, 0.7);
        let m = mono(&buf);
        let seg = &m[SR as usize / 10..SR as usize * 6 / 10];
        let f0 = 261.6256;
        let mut mags = [0.0f32; 8];
        for (k, mg) in mags.iter_mut().enumerate() {
            *mg = dft_mag(seg, f0 * (k + 1) as f32);
        }
        let fund = mags[0].max(1e-6);
        for mg in mags.iter_mut() {
            *mg /= fund;
        }
        mags
    };
    let g = spectrum(Preset::Grand);
    let st = spectrum(Preset::Upright);
    let diff: f32 = (0..8).map(|k| (g[k] - st[k]).abs()).sum();
    assert!(
        diff > 0.15,
        "spectra too similar: grand {g:?} upright {st:?}"
    );
    // Hammer noise + two-stage decay must keep every voice finite and bounded.
    let (mut s2, sh2) = synth(Preset::Upright);
    sh2.send(SynthMsg::NoteOn { note: 21, vel: 127 });
    let buf2 = render(&mut s2, 0.3);
    assert!(buf2.iter().all(|v| v.is_finite()) && peak(&buf2) <= 1.0);
}

#[test]
fn all_presets_render_finite_sound() {
    for p in Preset::ALL {
        let (mut s, sh) = synth(p);
        sh.send(SynthMsg::NoteOn { note: 48, vel: 90 });
        sh.send(SynthMsg::NoteOn { note: 55, vel: 90 });
        sh.send(SynthMsg::NoteOn { note: 64, vel: 90 });
        let buf = render(&mut s, 0.6);
        assert!(peak(&buf) > 0.02, "{} silent", p.key());
        assert!(buf.iter().all(|v| v.is_finite()), "{} NaN", p.key());
        assert!(peak(&buf) <= 1.0, "{} clipped", p.key());
    }
}

#[test]
fn many_notes_are_voice_stolen_without_breaking() {
    let (mut s, sh) = synth(Preset::Grand);
    for n in 21u8..=108 {
        sh.send(SynthMsg::NoteOn { note: n, vel: 90 });
    }
    let buf = render(&mut s, 0.5);
    assert!(buf.iter().all(|v| v.is_finite()));
    assert!(peak(&buf) <= 1.0);
    let snap = sh.status.snapshot();
    assert!(snap.voices <= MAX_VOICES as u32 && snap.voices > 0);
    assert!(peak(&buf) > 0.05);
    sh.send(SynthMsg::AllNotesOff);
    // Give both the voice release and the reverb tail time to die out.
    let _ = render(&mut s, 4.5);
    let tail = render(&mut s, 0.2);
    assert!(
        peak(&tail) < 0.002,
        "not silent after all-notes-off: {}",
        peak(&tail)
    );
}

#[test]
fn all_sound_off_is_immediate() {
    let (mut s, sh) = synth(Preset::Pad);
    sh.send(SynthMsg::NoteOn { note: 60, vel: 100 });
    sh.send(SynthMsg::NoteOn { note: 64, vel: 100 });
    let _ = render(&mut s, 0.5);
    sh.send(SynthMsg::AllSoundOff);
    let buf = render(&mut s, 0.05);
    assert_eq!(peak(&buf), 0.0);
    assert_eq!(sh.status.snapshot().voices, 0);
}

#[test]
fn rapid_events_stay_finite() {
    let (mut s, sh) = synth(Preset::Upright);
    let mut x = 12345u32;
    for step in 0..200 {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        let note = 21 + (x % 88) as u8;
        match step % 7 {
            0 => {
                sh.send(SynthMsg::NoteOn {
                    note,
                    vel: 1 + (x >> 16) as u8 % 127,
                });
            }
            1 | 2 => {
                sh.send(SynthMsg::NoteOff { note });
            }
            3 => {
                sh.send(SynthMsg::Sustain(step % 14 == 3));
            }
            4 => {
                sh.send(SynthMsg::PitchBend(((x >> 8) % 401) as f32 / 100.0 - 2.0));
            }
            5 => {
                sh.send(SynthMsg::SetPreset(
                    Preset::ALL[(step / 7) % Preset::ALL.len()],
                ));
            }
            _ => {
                sh.send(SynthMsg::AllNotesOff);
            }
        }
        let buf = render(&mut s, 0.02);
        assert!(buf.iter().all(|v| v.is_finite()));
        assert!(peak(&buf) <= 1.0);
    }
    assert_eq!(sh.queue.len(), 0);
}

#[test]
fn zero_volume_is_silent() {
    let (mut s, sh) = synth(Preset::Grand);
    sh.set_master(0.0);
    sh.send(SynthMsg::NoteOn { note: 60, vel: 127 });
    let buf = render(&mut s, 0.2);
    assert_eq!(peak(&buf), 0.0);
}

#[test]
fn render_budget_64_voices() {
    let _guard = HEAVY_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut s, sh) = synth(Preset::Grand);
    for n in 40u8..104 {
        sh.send(SynthMsg::NoteOn { note: n, vel: 80 });
    }
    let _ = render(&mut s, 0.05);
    let t0 = std::time::Instant::now();
    let buf = render(&mut s, 2.0);
    let ms = t0.elapsed().as_secs_f32() * 1000.0;
    println!(
        "64-voice stereo render: 2.0 s of audio in {:.1} ms ({:.0}x realtime), peak {:.3}",
        ms,
        2000.0 / ms,
        peak(&buf)
    );
    assert!(buf.iter().all(|v| v.is_finite()));
    if !cfg!(debug_assertions) {
        assert!(ms < 600.0, "render too slow: {ms} ms for 2 s");
    }
}

#[test]
fn muted_vst_source_skips_builtin_audio_but_keeps_ui_status() {
    let sh = SynthShared::new();
    let mut s = Synth::new(48_000, sh.clone(), Preset::Grand);
    sh.set_vst(true);
    sh.send(SynthMsg::NoteOn { note: 60, vel: 100 });
    let mut out = vec![0.0f32; 256]; // 128 stereo frames
    s.render(&mut out);
    let snap = sh.status.snapshot();
    assert!(snap.is_on(60), "note mask must be published for the UI");
    assert!(snap.is_held(60), "held mask must be published for the UI");
    assert!(snap.voices >= 1);
    assert!(
        out.iter().all(|&x| x == 0.0),
        "muted built-in synth must not generate audio"
    );
    sh.send(SynthMsg::NoteOff { note: 60 });
    s.render(&mut out);
    let snap = sh.status.snapshot();
    assert!(!snap.is_held(60));
    assert!(!snap.is_on(60));
}

#[test]
fn sustain_lock_tracks_active_and_ignores_off() {
    let shared = SynthShared::new();
    // Locking on emits Sustain(true) once, before any notes.
    shared.set_sustain_lock(true);
    assert!(matches!(shared.queue.pop(), Some(SynthMsg::Sustain(true))));
    assert!(shared.queue.is_empty());
    // Sustain-off from any source is ignored while the master latch is on.
    shared.send(SynthMsg::Sustain(false));
    assert!(shared.queue.is_empty());
    // Sustain is already active, so NoteOn does not resend Sustain(true).
    shared.send(SynthMsg::NoteOn { note: 60, vel: 100 });
    assert!(matches!(
        shared.queue.pop(),
        Some(SynthMsg::NoteOn { note: 60, vel: 100 })
    ));
    assert!(shared.queue.is_empty());
    // Turning the latch off lets a single Sustain-off through, and duplicates
    // are suppressed as well.
    shared.set_sustain_lock(false);
    shared.send(SynthMsg::Sustain(false));
    shared.send(SynthMsg::Sustain(false));
    assert!(matches!(shared.queue.pop(), Some(SynthMsg::Sustain(false))));
    assert!(shared.queue.is_empty());
    // Normal sustain on/off tracking deduplicates repeated values.
    shared.send(SynthMsg::Sustain(true));
    shared.send(SynthMsg::Sustain(true));
    shared.send(SynthMsg::Sustain(false));
    assert!(matches!(shared.queue.pop(), Some(SynthMsg::Sustain(true))));
    assert!(matches!(shared.queue.pop(), Some(SynthMsg::Sustain(false))));
    assert!(shared.queue.is_empty());
}

#[test]
fn resync_sustain_replays_active_pedal_to_new_sources() {
    let shared = SynthShared::new();
    // Inactive: nothing to re-send.
    shared.resync_sustain();
    assert!(shared.queue.is_empty());

    // Full sustain: re-sent as Sustain(true).
    shared.send(SynthMsg::Sustain(true));
    assert!(matches!(shared.queue.pop(), Some(SynthMsg::Sustain(true))));
    shared.resync_sustain();
    assert!(matches!(shared.queue.pop(), Some(SynthMsg::Sustain(true))));
    assert!(shared.queue.is_empty());

    // Half pedal: re-sent with its level, not just a boolean.
    shared.send(SynthMsg::SustainLevel(0.5));
    assert!(matches!(
        shared.queue.pop(),
        Some(SynthMsg::SustainLevel(_))
    ));
    shared.resync_sustain();
    assert!(matches!(
        shared.queue.pop(),
        Some(SynthMsg::SustainLevel(l)) if (l - 0.5).abs() < 1e-4
    ));
    assert!(shared.queue.is_empty());

    // After pedal up, a source switch sends nothing.
    shared.send(SynthMsg::Sustain(false));
    let _ = shared.queue.pop();
    shared.resync_sustain();
    assert!(shared.queue.is_empty());

    // Master latch forces full sustain even after a pedal-up.
    shared.set_sustain_lock(true);
    let _ = shared.queue.pop();
    shared.resync_sustain();
    assert!(matches!(shared.queue.pop(), Some(SynthMsg::Sustain(true))));
}

#[test]
fn prelude_patches_and_global_params_roundtrip() {
    let g = PreludePatch::factory(Preset::Grand);
    assert_eq!(g.tilt_base, 1.65);
    assert_eq!(g.partials, PARTIALS as f32);
    assert_ne!(PreludePatch::factory(Preset::Upright).slow_mix, g.slow_mix);
    assert_ne!(
        PreludePatch::factory(Preset::Pad).attack_base,
        g.attack_base
    );
    let c = PreludePatch {
        tilt_base: -9.0,
        partials: 99.0,
        strike: 9.0,
        ..g
    }
    .clamped();
    assert_eq!(c.tilt_base, 0.1);
    assert_eq!(c.partials, 12.0);
    assert_eq!(c.strike, 0.45);
    let sh = SynthShared::new();
    assert_eq!(sh.prelude_patch(Preset::Grand), g);
    assert_eq!(
        sh.prelude_patch(Preset::Upright),
        PreludePatch::factory(Preset::Upright)
    );
    let p = PreludePatch {
        strike: 0.2,
        partials: 7.0,
        ..g
    };
    sh.set_prelude_patch(Preset::Grand, &p);
    assert_eq!(sh.prelude_patch(Preset::Grand), p);
    assert_eq!(
        sh.prelude_patch(Preset::Upright),
        PreludePatch::factory(Preset::Upright)
    );
    let gp = PreludeParams {
        tune_cents: -25.0,
        width: 80.0,
        sustain_voices: 12.0,
    };
    sh.set_prelude_params(&gp);
    assert_eq!(sh.prelude_params(), gp);
}

#[test]
fn sustain_polyphony_fades_oldest_tails() {
    let (mut s, sh) = synth(Preset::Grand);
    let gp = PreludeParams {
        sustain_voices: 6.0,
        ..PreludeParams::default()
    };
    sh.set_prelude_params(&gp);
    sh.send(SynthMsg::Sustain(true));
    for note in 48u8..72 {
        sh.send(SynthMsg::NoteOn { note, vel: 90 });
        let _ = render(&mut s, 0.02);
        sh.send(SynthMsg::NoteOff { note });
        let _ = render(&mut s, 0.01);
    }
    let _ = render(&mut s, 1.2);
    let ringing = s
        .voices
        .iter()
        .filter(|v| v.active && !v.key_down && !v.releasing)
        .count();
    assert!(
        ringing <= 6,
        "pedal tails should be capped at 6, got {ringing}"
    );
}

#[test]
fn same_note_retrigger_interrupts_old_voice() {
    let (mut s, sh) = synth(Preset::Grand);
    sh.set_prelude_params(&PreludeParams {
        sustain_voices: 16.0,
        ..PreludeParams::default()
    });
    sh.send(SynthMsg::Sustain(true));
    sh.send(SynthMsg::NoteOn { note: 60, vel: 100 });
    let _ = render(&mut s, 0.08);
    sh.send(SynthMsg::NoteOff { note: 60 });
    let _ = render(&mut s, 0.2);
    assert_eq!(
        s.voices
            .iter()
            .filter(|v| v.active && v.note == 60 && !v.releasing)
            .count(),
        1
    );
    // Retrigger while the previous note is only held by Sustain.
    sh.send(SynthMsg::NoteOn { note: 60, vel: 100 });
    let _ = render(&mut s, 0.35);
    let active = s.voices.iter().filter(|v| v.active && v.note == 60).count();
    assert_eq!(
        active, 1,
        "sustained same-note retrigger stacked {active} voices"
    );
    // Retrigger while the key is still physically held and Sustain is on.
    sh.send(SynthMsg::NoteOn { note: 60, vel: 100 });
    let _ = render(&mut s, 0.35);
    let active = s.voices.iter().filter(|v| v.active && v.note == 60).count();
    assert_eq!(
        active, 1,
        "held same-note retrigger stacked {active} voices"
    );
}

#[test]
fn nocturne_presets_use_nocturne_models() {
    let concert = crate::engine::nocturne::presets::factory(NocturnePreset::Concert);
    let studio = crate::engine::nocturne::presets::factory(NocturnePreset::Studio);
    let warm = crate::engine::nocturne::presets::factory(NocturnePreset::Warm);
    assert_ne!(concert, studio);
    assert_ne!(concert, warm);
    assert_ne!(studio, warm);
    assert!(warm.hardness < concert.hardness && concert.hardness < studio.hardness);
    assert_ne!(warm.macros, crate::engine::nocturne::macros::Macros::NONE);
    assert_ne!(studio.room, concert.room);
    assert_ne!(
        studio.soundboard.unwrap().mics,
        concert.soundboard.unwrap().mics
    );
    let json = serde_json::to_string(&warm).expect("serialize Nocturne model");
    let back: crate::engine::nocturne::params::PianoModel =
        serde_json::from_str(&json).expect("deserialize Nocturne model");
    assert_eq!(back, warm);
}

#[test]
#[ignore = "builds the full Nocturne instrument; run with --ignored in release"]
fn nocturne_engine_renders_via_nocturne_backend() {
    let _guard = HEAVY_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let shared = SynthShared::new();
    shared.set_builtin_engine(BuiltinEngine::Nocturne);
    shared.set_nocturne_model(crate::engine::nocturne::presets::factory(
        NocturnePreset::Concert,
    ));
    let mut s = Synth::new(SR, shared.clone(), Preset::Grand);
    let _ = render(&mut s, 0.05);
    let mut waited = 0u32;
    while s.nocturne_host.is_none() && waited < 300 {
        let _ = render(&mut s, 0.01);
        std::thread::sleep(std::time::Duration::from_millis(50));
        waited += 1;
    }
    assert!(s.nocturne_host.is_some(), "Nocturne backend did not build");
    shared.send(SynthMsg::NoteOn { note: 60, vel: 100 });
    let buf = render(&mut s, 0.4);
    assert!(buf.iter().all(|v| v.is_finite()));
    let p = peak(&buf);
    assert!(p > 0.005 && p <= 1.0, "nocturne peak {p}");
    assert!(shared.status.snapshot().is_on(60));
    shared.send(SynthMsg::NoteOff { note: 60 });
    let _ = render(&mut s, 0.2);
}

#[test]
fn temperament_frequencies_anchor_a4_and_follow_requested_temperaments() {
    // Equal temperament at the default and a shifted A4 reference.
    assert!((Temperament::Equal.freq_hz(440.0, 69) - 440.0).abs() < 1e-4);
    assert!((Temperament::Equal.freq_hz(442.0, 69) - 442.0).abs() < 1e-4);
    let c4_equal = 440.0 * 2f32.powf(-9.0 / 12.0);
    assert!((Temperament::Equal.freq_hz(440.0, 60) - c4_equal).abs() < 1e-3);

    // Pythagorean: A4 -> E5 is a pure 3:2 fifth.
    let e5 = Temperament::Pythagorean.freq_hz(440.0, 76);
    assert!((e5 / 440.0 - 1.5).abs() < 1e-4, "pythagorean fifth {e5}");

    // Just intonation: A4 -> C5 is a pure 6:5 minor third.
    let c5 = Temperament::Just.freq_hz(440.0, 72);
    assert!((c5 / 440.0 - 1.2).abs() < 1e-4, "just third {c5}");
    assert_eq!(Temperament::Just.nocturne_law().kind, 8);
    assert_eq!(Temperament::Pythagorean.nocturne_law().kind, 7);
    for t in Temperament::ALL {
        assert_eq!(Temperament::from_key(t.key()), Some(t));
        assert!((t.freq_hz(440.0, 69) - 440.0).abs() < 1e-4);
    }
}

#[test]
fn synth_shared_tuning_drives_note_frequency() {
    let shared = SynthShared::new();
    shared.set_tuning(442.0, Temperament::Equal);
    assert!((shared.note_freq(69) - 442.0).abs() < 1e-4);
    shared.set_tuning(440.0, Temperament::Just);
    assert!((shared.note_freq(72) - 528.0).abs() < 1e-3);
}

/// Compare the two built-in engines' render cost for the same chord.
/// Run with `cargo test nocturne_vs_prelude_render_cost -- --nocapture --ignored`.
#[test]
#[ignore]
fn nocturne_vs_prelude_render_cost() {
    fn bench(engine: BuiltinEngine) {
        let shared = SynthShared::new();
        shared.set_builtin_engine(engine);
        let mut s = Synth::new(SR, shared.clone(), Preset::Grand);
        if engine == BuiltinEngine::Nocturne {
            shared.set_nocturne_model(crate::engine::nocturne::presets::concert_grand_model());
        }
        // First block builds the Nocturne host (background thread); wait for it.
        let _ = render(&mut s, 0.1);
        let t_wait = std::time::Instant::now();
        while s.nocturne_host.is_none() && t_wait.elapsed().as_secs_f32() < 20.0 {
            let _ = render(&mut s, 0.05);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        for n in [48u8, 55, 60, 64, 67, 71, 76, 79] {
            shared.send(SynthMsg::NoteOn { note: n, vel: 100 });
        }
        let _ = render(&mut s, 0.05);
        // steady-state: 2.0 s of audio in CHUNK_FRAMES blocks, per-block timing
        let blocks = (SR as f32 * 2.0 / CHUNK_FRAMES as f32) as usize;
        let mut buf = vec![0f32; CHUNK_FRAMES * 2];
        let t0 = std::time::Instant::now();
        let mut worst = 0f32;
        let mut slow = 0usize;
        for _ in 0..blocks {
            let bt = std::time::Instant::now();
            s.render(&mut buf);
            let ms = bt.elapsed().as_secs_f32() * 1000.0;
            worst = worst.max(ms);
            if ms > 5.0 {
                slow += 1;
            }
        }
        let ms = t0.elapsed().as_secs_f32() * 1000.0;
        println!(
            "{:?}: 2.0 s audio in {:.0} ms ({:.0}x realtime) · block worst {:.1} ms · >5ms blocks {} / {}",
            engine,
            ms,
            2000.0 / ms,
            worst,
            slow,
            blocks
        );
    }
    let _guard = HEAVY_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    bench(BuiltinEngine::Prelude);
    bench(BuiltinEngine::Nocturne);
}
