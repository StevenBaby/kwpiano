//! Prelude: kwpiano's built-in additive/modal synthesizer engine (kwp-core1).

use crate::synth::reverb::Reverb;
use crate::synth::*;
use crate::vst::VstRenderScratch;
use std::sync::Arc;
use std::sync::atomic::Ordering;

impl Synth {
    pub fn new(sample_rate: u32, shared: Arc<SynthShared>, preset: Preset) -> Self {
        let sr = sample_rate.max(8000) as f32;
        Self {
            sr,
            inv_sr: 1.0 / sr,
            voices: [Voice::inactive(); MAX_VOICES],
            shared,
            preset,
            sustain: false,
            bend_target: 0.0,
            bend_cur: 0.0,
            clock: 0,
            // Force table construction here (not on the audio thread).
            table: sin_table(),
            reverb: Reverb::new(sr, preset_reverb(preset)),
            vst_scratch: VstRenderScratch::default(),
            builtin_muted: false,
            active_builtin: BuiltinEngine::Prelude,
            nocturne_host: None,
            nocturne_rx: None,
        }
    }

    fn clear_builtin_state(&mut self) {
        for v in self.voices.iter_mut() {
            v.active = false;
        }
        self.sustain = false;
        self.reverb.clear();
        if let Some(e) = self.nocturne_host.as_mut() {
            e.reset();
        }
        self.builtin_muted = false;
    }

    // ----- event handling -------------------------------------------------

    fn handle_msg(&mut self, msg: SynthMsg) {
        match msg {
            SynthMsg::NoteOn { note, vel } => {
                if vel == 0 {
                    self.note_off(note);
                } else {
                    self.note_on(note, vel);
                }
                let st = &self.shared.status;
                st.last_note.store(note as u32, Ordering::Relaxed);
                st.last_vel.store(vel as u32, Ordering::Relaxed);
                if vel > 0 {
                    st.note_vel[(note as usize) & 127].store(vel.min(127) as u8, Ordering::Relaxed);
                }
                st.last_note_seq.fetch_add(1, Ordering::Release);
            }
            SynthMsg::NoteOff { note } => self.note_off(note),
            SynthMsg::Sustain(on) => self.set_sustain(on),
            SynthMsg::SustainLevel(level) => self.set_sustain(level >= 0.5),
            SynthMsg::PitchBend(semi) => self.bend_target = semi.clamp(-2.0, 2.0),
            SynthMsg::ControlChange { .. }
            | SynthMsg::ProgramChange(_)
            | SynthMsg::ChannelAftertouch(_)
            | SynthMsg::PolyAftertouch { .. } => {}
            SynthMsg::AllNotesOff => self.all_notes_off(),
            SynthMsg::AllSoundOff => self.all_sound_off(),
            SynthMsg::SetPreset(p) => {
                self.preset = p;
            }
        }
    }

    fn note_on(&mut self, note: u8, vel: u8) {
        let vel = vel.clamp(1, 127);
        let sr = self.sr;
        // Same-pitch retrigger interrupts the previous voice(s) of that pitch
        // quickly (also when Sustain holds them) instead of stacking copies.
        for v in self.voices.iter_mut() {
            if v.active && v.note == note {
                v.key_down = false;
                v.sustained = false;
                start_release(v, 0.025, sr);
            }
        }

        // Keep pedal-held tails from piling up into a wash: when many released
        // notes are still ringing under Sustain, fade the oldest tails (never
        // keys that are physically held).
        let sustain_voices = self
            .shared
            .prelude_params()
            .sustain_voices
            .round()
            .clamp(4.0, 32.0) as usize;
        let mut ringing = self
            .voices
            .iter()
            .filter(|v| v.active && !v.key_down && !v.releasing)
            .count();
        while ringing >= sustain_voices {
            let mut oldest: Option<(usize, u64)> = None;
            for (i, v) in self.voices.iter().enumerate() {
                if v.active
                    && !v.key_down
                    && !v.releasing
                    && oldest.is_none_or(|(_, age)| v.age < age)
                {
                    oldest = Some((i, v.age));
                }
            }
            let Some((i, _)) = oldest else {
                break;
            };
            start_release(&mut self.voices[i], 0.10, sr);
            ringing -= 1;
        }

        let p = ((note as f32 - 21.0) / 87.0).clamp(0.0, 1.0);
        let v01 = vel as f32 / 127.0;
        let f0 = self.shared.note_freq(note);

        // Per-sound complete voicing patch (Prelude / kwp-core1).
        let patch = self.shared.prelude_patch(self.preset).clamped();
        let tilt = (patch.tilt_base - patch.tilt_vel * v01).max(0.05);
        let inharm = patch.inharm_base + patch.inharm_pitch * p.powf(3.0);
        let pitch_rate = patch.decay_base + patch.decay_pitch * p.powf(patch.decay_exp);
        let edge_base = patch.edge_base;
        let edge_extra = patch.edge_extra;
        let edge_exp = patch.edge_exp;
        let att_tau = patch.attack_base + patch.attack_vel * (1.0 - v01);
        let rel_tau = patch.release_base + patch.release_pitch * (1.0 - p);
        let detune = patch.detune_base + patch.detune_pitch * (1.0 - p);
        let strike = patch.strike;
        let slow_mix = patch.slow_mix;
        let slow_rate = patch.slow_rate;
        let hammer = patch.hammer;
        let hammer_hz = patch.hammer_hz;
        let level = patch.level_gain
            * (patch.level_floor + (1.0 - patch.level_floor) * v01).powf(patch.level_exp);
        // Modal presets use fixed inharmonic ratios (bars / bells) instead of
        // harmonic partials.
        const MODES_BOX: [f32; 5] = [1.0, 2.756, 5.404, 8.933, 13.34];
        const MODES_MALLET: [f32; 4] = [1.0, 3.99, 9.2, 15.0];
        let modal: Option<&'static [f32]> = match self.preset {
            Preset::Marimba => Some(&MODES_MALLET),
            Preset::MusicBox => Some(&MODES_BOX),
            _ => None,
        };
        let core_partials = (patch.partials.round() as usize).clamp(1, PARTIALS);

        // Partial ratios + amplitudes, cut off below Nyquist.
        let max_partials = match modal {
            Some(m) => m.len().min(core_partials),
            None => core_partials,
        };
        let mut ratios = [0.0f32; PARTIALS];
        let mut raw = [0.0f32; PARTIALS];
        let mut n = 0usize;
        for k in 0..max_partials {
            let kf = (k + 1) as f32;
            let ratio = match modal {
                Some(m) => m[k],
                None => kf * (1.0 + inharm * kf * kf).sqrt(),
            };
            if f0 * ratio > 0.40 * self.sr {
                break;
            }
            ratios[k] = ratio;
            let mut rv = 1.0 / kf.powf(tilt);
            if modal.is_none() && strike > 0.0 {
                // Hammer strikes the string at ~1/7–1/8 of its length: partial
                // amplitudes follow |sin(k·π·strike)|.
                rv *= (std::f32::consts::PI * kf * strike).sin().abs().max(0.05);
            }
            raw[k] = rv;
            n += 1;
        }
        if n == 0 {
            return;
        }
        let norm: f32 = raw[..n].iter().sum::<f32>().max(1e-6);
        let amp_scale = VOICE_LEVEL * level / norm;

        let idx = alloc_voice(&mut self.voices);
        let age = self.clock;
        self.clock = self.clock.wrapping_add(1);
        let sr = self.sr;

        let v = &mut self.voices[idx];
        *v = Voice::inactive();
        v.active = true;
        v.note = note;
        v.vel = vel;
        v.key_down = true;
        v.age = age;
        v.att_coef = 1.0 - (-1.0 / (att_tau * sr)).exp();
        v.rel_tau = rel_tau;
        v.base_freq = f0;
        let pan = ((note as f32 - 64.0) / 48.0).clamp(-1.0, 1.0) * 0.32;
        v.pan = pan;
        v.n = n as u8;
        let dt = 2f32.powf(detune / 1200.0);
        v.det_a = dt;
        v.det_b = 1.0 / dt;
        let mut seed = (age as u32)
            .wrapping_mul(2_654_435_761)
            .wrapping_add((note as u32).wrapping_mul(40_503))
            .wrapping_add((vel as u32).wrapping_mul(17))
            | 1;
        for k in 0..n {
            let kf = (k + 1) as f32;
            let rate = pitch_rate * (edge_base + edge_extra * kf.powf(edge_exp));
            v.ratios[k] = ratios[k];
            let a = raw[k] * amp_scale;
            v.amps[k] = a * (1.0 - slow_mix);
            v.amps2[k] = a * slow_mix;
            v.dec[k] = (-rate / sr).exp();
            v.dec2[k] = (-rate * slow_rate / sr).exp();
            // Disperse partial starting phases so the attack is not an
            // unrealistic all-in-phase click; keep the fundamental at 0.
            if modal.is_none() && k > 0 {
                v.pa[k] = rand01(&mut seed);
                v.pb[k] = rand01(&mut seed);
            } else {
                v.pa[k] = 0.0;
                v.pb[k] = 0.0;
            }
        }
        // Short filtered-noise burst for the hammer/felt impact.
        if hammer > 0.0 {
            let vo = 0.45 + 0.55 * v01;
            v.noise_env = hammer * level * vo * 2.0;
            let tau = 0.0035 + 0.005 * (1.0 - v01);
            v.noise_dec = (-1.0 / (tau * sr)).exp();
            let cut = hammer_hz * (0.75 + 0.5 * v01);
            v.noise_coef = 1.0 - (-std::f32::consts::TAU * cut / sr).exp();
            v.noise_lp = 0.0;
            v.rng = seed | 1;
        }
    }

    fn note_off(&mut self, note: u8) {
        let sr = self.sr;
        let sustain = self.sustain;
        for v in self.voices.iter_mut() {
            if v.active && v.note == note && v.key_down {
                v.key_down = false;
                if sustain {
                    v.sustained = true;
                } else {
                    let tau = v.rel_tau;
                    start_release(v, tau, sr);
                }
            }
        }
    }

    fn set_sustain(&mut self, on: bool) {
        self.sustain = on;
        if !on {
            let sr = self.sr;
            for v in self.voices.iter_mut() {
                if v.active && v.sustained && !v.key_down {
                    v.sustained = false;
                    let tau = v.rel_tau;
                    start_release(v, tau, sr);
                }
            }
        }
    }

    fn all_notes_off(&mut self) {
        let sr = self.sr;
        for v in self.voices.iter_mut() {
            if v.active {
                v.key_down = false;
                v.sustained = false;
                start_release(v, 0.05, sr);
            }
        }
    }

    fn all_sound_off(&mut self) {
        for v in self.voices.iter_mut() {
            v.active = false;
        }
        self.sustain = false;
        self.reverb.clear();
    }

    // ----- audio rendering --------------------------------------------------

    /// Render `out.len() / 2` stereo frames (interleaved L, R) at the stream rate.
    pub fn render(&mut self, out: &mut [f32]) {
        let frames = out.len() / 2;
        if frames == 0 {
            return;
        }
        out.fill(0.0);

        // 1) Source / engine selection, then drain events since the last block.
        let gs_active = self.shared.gs_active();
        let vst_mode = self.shared.vst_active() && !gs_active;
        let muted = vst_mode || gs_active;
        let engine = self.shared.builtin_engine();
        if engine != self.active_builtin {
            self.clear_builtin_state();
            self.active_builtin = engine;
        }
        let use_nocturne = engine == BuiltinEngine::Nocturne && !muted;
        if use_nocturne {
            if self.nocturne_rx.is_none() {
                let pending = self.shared.take_nocturne_model();
                if pending.is_some() || self.nocturne_host.is_none() {
                    let model = pending
                        .unwrap_or_else(|| crate::engine::nocturne::presets::concert_grand_model());
                    let (tx, rx) = std::sync::mpsc::channel();
                    let sr = self.sr as u32;
                    let shared_for_warmup = self.shared.clone();
                    std::thread::spawn(move || {
                        let mut e = crate::engine::nocturne::NocturneHost::new(sr, model);
                        // Warm-up render on this background thread: the first
                        // block after a build costs ~250 ms (lazy init /
                        // allocation / first-touch faults). Do it here so the
                        // audio thread never eats that stall.
                        let t0 = std::time::Instant::now();
                        let mut warm = vec![0.0f32; 4096 * 2];
                        e.render(&mut warm, &shared_for_warmup);
                        crate::log::log(format!(
                            "Nocturne engine: warm-up render {:.0} ms",
                            t0.elapsed().as_secs_f32() * 1000.0
                        ));
                        let _ = tx.send(Box::new(e));
                    });
                    self.nocturne_rx = Some(rx);
                    if self.nocturne_host.is_none() {
                        crate::log::log(
                            "Nocturne engine: building in background (Concert Grand)...",
                        );
                    } else {
                        crate::log::log("Nocturne engine: rebuilding with edited model...");
                    }
                }
            }
            let mut ready = None;
            if let Some(rx) = self.nocturne_rx.as_ref() {
                match rx.try_recv() {
                    Ok(e) => ready = Some(e),
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.nocturne_rx = None;
                    }
                }
            }
            if let Some(mut e) = ready {
                // New engine state starts with the pedal up; restore sustain if
                // it is currently held/latched before draining queued events.
                let sustain = self.shared.current_sustain_level();
                if sustain > 0.0 {
                    let msg = if sustain >= 0.999 {
                        SynthMsg::Sustain(true)
                    } else {
                        SynthMsg::SustainLevel(sustain)
                    };
                    e.handle_msg(msg, &self.shared);
                }
                self.nocturne_host = Some(e);
                self.nocturne_rx = None;
                crate::log::log("Nocturne engine: ready");
            }
        }
        if use_nocturne && self.nocturne_host.is_none() {
            // Instrument still building: output silence and drop events.
            while self.shared.queue.pop().is_some() {}
            out.fill(0.0);
            let st = &self.shared.status;
            for m in st.note_mask.iter() {
                m.store(0, Ordering::Relaxed);
            }
            for m in st.held_mask.iter() {
                m.store(0, Ordering::Relaxed);
            }
            st.voices.store(0, Ordering::Relaxed);
            store_f32(&st.peak_l, 0.0);
            store_f32(&st.peak_r, 0.0);
            return;
        }
        while let Some(msg) = self.shared.queue.pop() {
            if use_nocturne {
                self.nocturne_host
                    .as_mut()
                    .unwrap()
                    .handle_msg(msg, &self.shared);
            } else {
                self.handle_msg(msg);
            }
        }
        if use_nocturne {
            self.nocturne_host
                .as_mut()
                .unwrap()
                .render(out, &self.shared);
            let master = self.shared.master();
            let mut peak_l = 0.0f32;
            let mut peak_r = 0.0f32;
            for i in 0..frames {
                let l = soft_clip(out[2 * i] * master);
                let r = soft_clip(out[2 * i + 1] * master);
                out[2 * i] = l;
                out[2 * i + 1] = r;
                peak_l = peak_l.max(l.abs());
                peak_r = peak_r.max(r.abs());
            }
            let st = &self.shared.status;
            store_f32(&st.peak_l, peak_l);
            store_f32(&st.peak_r, peak_r);
            return;
        }

        // 2) Smooth pitch bend slightly so wheel moves do not zipper.
        if self.bend_cur != self.bend_target {
            self.bend_cur += (self.bend_target - self.bend_cur) * 0.35;
            if (self.bend_target - self.bend_cur).abs() < 0.002 {
                self.bend_cur = self.bend_target;
            }
        }
        let bend_mul = 2f32.powf(self.bend_cur / 12.0);
        let c1 = self.shared.prelude_params().clamped();
        let tune_mul = 2f32.powf(c1.tune_cents / 1200.0);
        let width = (c1.width / 100.0).clamp(0.0, 2.0);
        let inv_sr = self.inv_sr;
        let table = self.table;

        // 2b) Publish key masks immediately after consuming events, before
        // the (potentially expensive) voice / plug-in rendering, so the UI's
        // on-screen keyboard reacts as soon as the audio thread sees a note.
        {
            let st = &self.shared.status;
            let mut masks = [0u32; 4];
            let mut held = [0u32; 4];
            for v in &self.voices {
                if !v.active {
                    continue;
                }
                let n = v.note as usize;
                if v.key_down || v.sustained {
                    masks[n >> 5] |= 1 << (n & 31);
                }
                if v.key_down {
                    held[n >> 5] |= 1 << (n & 31);
                }
            }
            for (i, m) in masks.iter().enumerate() {
                st.note_mask[i].store(*m, Ordering::Relaxed);
            }
            for (i, m) in held.iter().enumerate() {
                st.held_mask[i].store(*m, Ordering::Relaxed);
            }
            st.sustain.store(self.sustain as u32, Ordering::Relaxed);
            store_f32(&st.bend, self.bend_cur);
        }

        if muted != self.builtin_muted {
            // Drop any built-in reverb tail when entering/leaving a muted
            // source so old echoes cannot leak into the next source.
            self.reverb.clear();
            self.builtin_muted = muted;
        }

        // 3) Built-in synth voices. When VST / GS is the active source the
        // built-in audio is muted, so only advance envelopes/decays for status
        // (no oscillator synthesis, no reverb) to keep the audio callback free.
        if muted {
            for v in self.voices.iter_mut() {
                if v.active {
                    advance_voice_silent(v, frames);
                }
            }
        } else {
            for v in self.voices.iter_mut() {
                if !v.active {
                    continue;
                }
                let np = (v.n as usize).min(PARTIALS);
                let mut step_a = [0f32; PARTIALS];
                let mut step_b = [0f32; PARTIALS];
                let base = v.base_freq * bend_mul * tune_mul * inv_sr;
                for k in 0..np {
                    let s = base * v.ratios[k];
                    step_a[k] = s * v.det_a;
                    step_b[k] = s * v.det_b;
                }
                let pan = (v.pan * width).clamp(-1.0, 1.0);
                let pl = 1.0 - pan.max(0.0);
                let pr = 1.0 + pan.min(0.0);
                let att = v.att_coef;
                let releasing = v.releasing;
                let rel_mul = v.rel_mul;
                let mut env = v.env;
                let mut rel = v.rel;
                // The detuned second string only matters for the low partials
                // (it produces the slow beating / chorus); above partial 4 the two
                // strings are acoustically fused, so render a single oscillator.
                let nb = np.min(4);
                for i in 0..frames {
                    let mut s = 0.0f32;
                    for k in 0..nb {
                        let a = v.amps[k] + v.amps2[k];
                        v.amps[k] *= v.dec[k];
                        v.amps2[k] *= v.dec2[k];
                        let mut x = v.pa[k] + step_a[k];
                        if x >= 1.0 {
                            x -= 1.0;
                        }
                        v.pa[k] = x;
                        let mut y = v.pb[k] + step_b[k];
                        if y >= 1.0 {
                            y -= 1.0;
                        }
                        v.pb[k] = y;
                        s += a * (STRING_A * sin_lut(table, x) + STRING_B * sin_lut(table, y));
                    }
                    for k in nb..np {
                        let a = v.amps[k] + v.amps2[k];
                        v.amps[k] *= v.dec[k];
                        v.amps2[k] *= v.dec2[k];
                        let mut x = v.pa[k] + step_a[k];
                        if x >= 1.0 {
                            x -= 1.0;
                        }
                        v.pa[k] = x;
                        s += a * sin_lut(table, x);
                    }
                    if v.noise_env > 1.0e-5 {
                        let n = rand01(&mut v.rng) * 2.0 - 1.0;
                        v.noise_lp += (n - v.noise_lp) * v.noise_coef;
                        s += v.noise_lp * v.noise_env;
                        v.noise_env *= v.noise_dec;
                    }
                    env += (1.0 - env) * att;
                    if releasing {
                        rel *= rel_mul;
                    }
                    let g = env * rel;
                    out[2 * i] += s * g * pl;
                    out[2 * i + 1] += s * g * pr;
                }
                v.env = env;
                v.rel = rel;
                if (releasing && rel < 1.0e-4)
                    || (!releasing
                        && v.amps[0] < 1.0e-5
                        && v.amps2[0] < 1.0e-5
                        && v.noise_env < 1.0e-5)
                {
                    v.active = false;
                }
            }

            // 3b) Stereo reverb tail: the preset's wet amount scaled by the global
            // configurable reverb multiplier, gliding smoothly on changes.
            let patch = self.shared.prelude_patch(self.preset);
            self.reverb.wet_target = patch.reverb * self.shared.reverb_scale();
            self.reverb.process(out, frames);
        }

        // 3c) VST3 instrument source: replace the built-in synth's (silent)
        // output with the loaded plug-in's audio.
        if vst_mode {
            let scratch = &mut self.vst_scratch;
            self.shared.vst.render(scratch, out, self.sr);
        }

        // 4) Master volume + soft limiter, measure peaks. While the GS Wavetable
        // Synth source is selected the built-in synth outputs silence.
        let master = if gs_active { 0.0 } else { self.shared.master() };
        let mut peak_l = 0.0f32;
        let mut peak_r = 0.0f32;
        for i in 0..frames {
            let l = soft_clip(out[2 * i] * master);
            let r = soft_clip(out[2 * i + 1] * master);
            out[2 * i] = l;
            out[2 * i + 1] = r;
            peak_l = peak_l.max(l.abs());
            peak_r = peak_r.max(r.abs());
        }

        // 5) Publish the remaining lock-free status fields for the UI.
        let st = &self.shared.status;
        let mut voices = 0u32;
        for v in &self.voices {
            if v.active && v.env * v.rel > 0.002 {
                voices += 1;
            }
        }
        st.voices.store(voices, Ordering::Relaxed);
        st.voice_cap.store(MAX_VOICES as u32, Ordering::Relaxed);
        store_f32(&st.peak_l, peak_l);
        store_f32(&st.peak_r, peak_r);
    }
}

/// Transparent below the knee, smoothly saturating towards ±1 above it.
#[inline(always)]
fn soft_clip(x: f32) -> f32 {
    const KNEE: f32 = 0.82;
    let a = x.abs();
    if a <= KNEE {
        x
    } else {
        let t = (a - KNEE) / (1.0 - KNEE);
        x.signum() * (KNEE + (1.0 - KNEE) * t.tanh())
    }
}
