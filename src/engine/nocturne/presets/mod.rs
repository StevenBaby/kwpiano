//! Nocturne presets for the full physical-modelling backend.
//!
//! Nocturne is the physical-modelling engine with the Nocturne preset set:
//! Concert = the embedded Concert Grand model, Studio = a treated studio with
//! close microphones, Warm = a softer/feltier and more intimate voicing using
//! the engine's musician's controls, Custom is user-editable.

pub(crate) mod concert_grand;

pub(crate) use concert_grand::concert_grand_model;

use crate::engine::nocturne::mics::Mics;
use crate::engine::nocturne::params::PianoModel;
use crate::engine::nocturne::room::RoomParams;
use crate::engine::nocturne::soundboard::SoundboardParams;
use crate::synth::NocturnePreset;

pub(crate) fn factory(preset: NocturnePreset) -> PianoModel {
    match preset {
        NocturnePreset::Concert => concert_grand_model(),
        NocturnePreset::Studio => {
            let mut m = concert_grand_model();
            m.hardness = 1.32;
            m.hardness_slope = -0.062;
            m.strike_ratio = 0.104;
            m.strike_ratio_top = 0.056;
            m.unison.hit_spread = 0.16;
            m.polarization.radiation = 1.08;
            // Treated studio room and close microphones (Nocturne's
            // listening presets Studio + Close).
            m.room = RoomParams {
                enabled: true,
                size: [8.0, 6.0, 3.5],
                piano: [2.5, 2.0, 0.9],
                absorption_low: 0.45,
                absorption_high: 0.6,
                ..m.room
            };
            if let Some(sb) = m.soundboard.as_mut() {
                sb.loss_factor *= 1.08;
                sb.mics = Mics::new(&SoundboardParams::CLOSE_MICS);
                sb.mics_relative = true;
                sb.mic_gain_db = -9.6;
                sb.lid_angle = 35.0;
                sb.lid_removed = false;
            }
            m.body.gain *= 0.82;
            m.output_gain_db += 0.4;
            m
        }
        NocturnePreset::Warm => {
            let mut m = concert_grand_model();
            m.hardness = 1.04;
            m.hardness_slope = -0.082;
            m.core_hardness = 6.4;
            m.strike_ratio = 0.138;
            m.strike_ratio_top = 0.068;
            m.polarization.hammer_tilt = 0.075;
            if let Some(sb) = m.soundboard.as_mut() {
                sb.loss_factor *= 0.93;
            }
            m.body.gain *= 1.24;
            m.noise.damper_landing *= 1.15;
            // Musician's controls: softer felt, longer ring, gentler release,
            // slightly closed lid and a more intimate room.
            m.macros.tone = -0.5;
            m.macros.sustain = 0.35;
            m.macros.release = 0.2;
            m.macros.lid = -0.2;
            m.macros.space = -0.15;
            m.output_gain_db -= 0.4;
            m
        }
        NocturnePreset::Custom => concert_grand_model(),
    }
}
