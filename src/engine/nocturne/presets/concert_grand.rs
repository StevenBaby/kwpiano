//! Compile-time integration of the Nocturne Concert Grand preset

use crate::engine::nocturne::params::PianoModel;

pub(crate) fn concert_grand_model() -> PianoModel {
    let mut m = PianoModel::default();
    m.hammer_mass_scale = 1.003f64;
    m.hammer_mass_slope = 0.00078f64;
    m.strike_ratio_top = 0.0625f64;
    m.strike_ratio = 0.1215f64;
    m.strike_ratio_spread = 0.0007f64;
    m.core_depth_bass = 0.3f64;
    m.core_depth_mid = 0.5f64;
    m.core_hardness = 8.0f64;
    m.shank_freq_mid = 460.0f64;
    m.hardness = 1.2f64;
    m.p_bass = -1.0f64;
    m.hardness_slope_bass = 0.0318f64;
    m.hardness_slope = -0.07f64;
    m.hardness_slope_top = 0.25f64;
    m.polarization.enabled = true;
    m.polarization.h_coupling = 0.03f64;
    m.polarization.cross = 0.1732f64;
    m.polarization.detune_cents = 0.03f64;
    m.polarization.radiation = 1.0f64;
    m.polarization.hammer_tilt = 0.06f64;
    m.polarization.smooth = 0.0f64;
    m.polarization.slope = 1.625f64;
    m.polarization.slope_from = 261.63f64;
    m.polarization.slope_to = 840.0f64;
    m.polarization.bass = true;
    m.polarization.bass_until = 40;
    m.polarization.bass_fade = 8;
    m.polarization.hammer_tilt_bass = 0.6f64;
    m.polarization.radiation_bass = 0.6f64;
    m.polarization.cross_bass = 0.02f64;
    m.inharmonicity.a_bass = -0.073f64;
    m.inharmonicity.b_bass = -6.901f64;
    m.inharmonicity.a_treble = 0.0903f64;
    m.inharmonicity.b_treble = -13.526f64;
    m.stretch.a_t = 0.917211f64;
    m.stretch.k_t = 0.0826f64;
    m.stretch.a_b = 0.265277f64;
    m.stretch.k_b = 0.077178f64;
    m.stretch.c = -1.402352f64;
    m.losses.b2 = 1e-07f64;
    m.losses.b2_top = 3e-07f64;
    m.losses.b2_high = 1.5e-07f64;
    m.losses.b2_high_from = 90;
    m.losses.b2_top_from = 60;
    m.losses.wound_until = 41;
    m.losses.b1_floor = 0.1f64;
    m.scale.wound_lengths_by_key = true;
    m.scale.tension_by_key = true;
    m.scale.len_c8 = 0.0494f64;
    m.scale.ratio_per_octave = 1.91f64;
    m.scale.break_note = 41;
    m.scale.len_a0 = 2.01f64;
    m.scale.tension = 750.0f64;
    m.unison.b_spread = 0.02f64;
    m.unison.hit_spread = 0.2f64;
    m.unison.strike_spread = 0.0003f64;
    m.unison.bichord_from = 29;
    m.unison.trichord_from = 34;
    m.unison.width_bass = 0.1f64;
    m.unison.width_treble = 2.3f64;
    m.unison.width_curve = 0.64f64;
    m.soundboard.as_mut().unwrap().exact_below = 6000.0f64;
    m.soundboard.as_mut().unwrap().loss_factor = 0.0245f64;
    m.soundboard.as_mut().unwrap().loss_corner = 5470.0f64;
    m.soundboard.as_mut().unwrap().a = 2.124f64;
    m.soundboard.as_mut().unwrap().b = 1.46f64;
    m.soundboard.as_mut().unwrap().outline = [
        (0.033f64, 0.0469f64),
        (0.1106f64, 0.0435f64),
        (0.286f64, 0.2972f64),
        (0.3684f64, 0.356f64),
        (0.5206f64, 0.3865f64),
        (0.9223f64, 0.454f64),
        (0.9735f64, 0.5841f64),
        (0.9808f64, 0.8799f64),
        (0.9423f64, 0.9727f64),
        (0.0687f64, 0.9796f64),
    ];
    m.soundboard.as_mut().unwrap().main_bridge_from = 41;
    m.soundboard.as_mut().unwrap().treble_bridge = [
        (0.0443f64, 0.048f64),
        (0.0809f64, 0.202f64),
        (0.1596f64, 0.38f64),
        (0.3441f64, 0.579f64),
        (0.8023f64, 0.842f64),
    ];
    m.soundboard.as_mut().unwrap().bass_bridge = [(0.5765f64, 0.562f64), (0.8707f64, 0.753f64)];
    m.soundboard.as_mut().unwrap().rho_h = 14.7f64;
    m.soundboard.as_mut().unwrap().crown_freq = 21.0f64;
    m.soundboard.as_mut().unwrap().case_field = true;
    m.soundboard.as_mut().unwrap().case_field_builds = true;
    m.soundboard.as_mut().unwrap().case_field_in_power = true;
    m.soundboard.as_mut().unwrap().loss_low_corner = 80.0f64;
    m.soundboard.as_mut().unwrap().back_depth = 1.0f64;
    m.soundboard.as_mut().unwrap().back_gain = 0.9f64;
    m.soundboard.as_mut().unwrap().bridge_yield = true;
    m.soundboard.as_mut().unwrap().yield_conductance = 0.002f64;
    m.soundboard.as_mut().unwrap().yield_corner = 3000.0f64;
    m.soundboard.as_mut().unwrap().edge_loss = 0.001f64;
    m.soundboard.as_mut().unwrap().piston_freq = 0.0f64;
    m.soundboard.as_mut().unwrap().bass_bridge_bow = 0.034f64;
    m.soundboard.as_mut().unwrap().main_string_slant = 0.0f64;
    m.soundboard.as_mut().unwrap().string_sections = [
        (41.0f64, 0.044f64),
        (56.0f64, 0.014f64),
        (74.0f64, 0.014f64),
        (92.0f64, 0.014f64),
    ];
    m.soundboard.as_mut().unwrap().bridge_keys = [
        (24.0f64, 0.854f64, 0.726f64),
        (27.0f64, 0.8258f64, 0.6849f64),
        (30.0f64, 0.774f64, 0.6438f64),
        (33.0f64, 0.7128f64, 0.6164f64),
        (36.0f64, 0.6516f64, 0.5959f64),
        (40.0f64, 0.581f64, 0.5753f64),
        (41.0f64, 0.8023f64, 0.8425f64),
        (43.0f64, 0.7222f64, 0.8151f64),
        (46.0f64, 0.6186f64, 0.7603f64),
        (50.0f64, 0.5056f64, 0.6918f64),
        (54.0f64, 0.4115f64, 0.6301f64),
        (58.0f64, 0.3409f64, 0.5753f64),
        (63.0f64, 0.2655f64, 0.5137f64),
        (68.0f64, 0.209f64, 0.4583f64),
        (73.0f64, 0.1667f64, 0.4115f64),
        (74.0f64, 0.1601f64, 0.3924f64),
        (78.0f64, 0.1384f64, 0.3542f64),
        (84.0f64, 0.1102f64, 0.2968f64),
        (91.0f64, 0.0831f64, 0.2294f64),
        (92.0f64, 0.0798f64, 0.2102f64),
        (96.0f64, 0.0678f64, 0.1715f64),
        (102.0f64, 0.0537f64, 0.1133f64),
        (107.0f64, 0.0443f64, 0.0646f64),
        (108.0f64, 0.0424f64, 0.0549f64),
    ];
    m.soundboard.as_mut().unwrap().structure.enabled = true;
    m.soundboard.as_mut().unwrap().structure.below = 6000.0f64;
    m.soundboard.as_mut().unwrap().structure.strings = true;
    m.soundboard.as_mut().unwrap().structure.strings_grip = true;
    m.soundboard.as_mut().unwrap().structure.grip_pin_stiffness = 1000000.0f64;
    m.soundboard.as_mut().unwrap().structure.clamped = true;
    m.soundboard.as_mut().unwrap().structure.edge_spring = 1500.0f64;
    m.soundboard.as_mut().unwrap().structure.ribs = [
        (
            0.0262f64, 0.1568f64, 0.0869f64, 0.047f64, 0.026f64, 0.026f64,
        ),
        (0.0316f64, 0.258f64, 0.1311f64, 0.078f64, 0.028f64, 0.028f64),
        (
            0.0376f64, 0.3698f64, 0.1688f64, 0.1325f64, 0.028f64, 0.028f64,
        ),
        (
            0.0434f64, 0.4777f64, 0.2051f64, 0.1851f64, 0.031f64, 0.031f64,
        ),
        (
            0.0494f64, 0.5898f64, 0.2429f64, 0.2397f64, 0.032f64, 0.032f64,
        ),
        (
            0.0556f64, 0.7041f64, 0.2814f64, 0.2954f64, 0.035f64, 0.035f64,
        ),
        (
            0.0623f64, 0.8292f64, 0.3349f64, 0.3358f64, 0.035f64, 0.035f64,
        ),
        (
            0.0691f64, 0.9562f64, 0.3961f64, 0.3645f64, 0.035f64, 0.035f64,
        ),
        (
            0.1368f64, 0.9764f64, 0.4671f64, 0.3787f64, 0.035f64, 0.035f64,
        ),
        (0.2178f64, 0.9758f64, 0.54f64, 0.3927f64, 0.035f64, 0.035f64),
        (
            0.2981f64, 0.9751f64, 0.6133f64, 0.405f64, 0.035f64, 0.035f64,
        ),
        (
            0.3858f64, 0.9744f64, 0.6931f64, 0.4184f64, 0.035f64, 0.035f64,
        ),
        (
            0.4729f64, 0.9738f64, 0.7725f64, 0.4317f64, 0.035f64, 0.035f64,
        ),
        (
            0.5594f64, 0.9731f64, 0.8512f64, 0.445f64, 0.035f64, 0.035f64,
        ),
        (
            0.644f64, 0.9724f64, 0.9242f64, 0.4653f64, 0.035f64, 0.035f64,
        ),
        (
            0.7236f64, 0.9718f64, 0.9572f64, 0.5491f64, 0.036f64, 0.036f64,
        ),
        (
            0.8068f64, 0.9711f64, 0.974f64, 0.6685f64, 0.036f64, 0.036f64,
        ),
        (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64),
        (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64),
        (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64),
    ];
    m.soundboard.as_mut().unwrap().structure.rib_feather = 0.15f64;
    m.soundboard.as_mut().unwrap().structure.rib_width_treble = 0.0215f64;
    m.soundboard.as_mut().unwrap().structure.rib_width_bass = 0.0255f64;
    m.soundboard.as_mut().unwrap().structure.bridge_ring = 0.1f64;
    m.soundboard
        .as_mut()
        .unwrap()
        .structure
        .main_bridge_thickness = [
        (41.0f64, 0.0465f64),
        (49.0f64, 0.0455f64),
        (57.0f64, 0.0445f64),
        (65.0f64, 0.044f64),
        (77.0f64, 0.042f64),
        (89.0f64, 0.0395f64),
        (99.0f64, 0.0385f64),
        (108.0f64, 0.038f64),
    ];
    m.soundboard
        .as_mut()
        .unwrap()
        .structure
        .bass_bridge_thickness = [
        (21.0f64, 0.069f64),
        (32.0f64, 0.069f64),
        (40.0f64, 0.069f64),
    ];
    m.frame.a = 2.324f64;
    m.frame.b = 1.46f64;
    m.frame.capo_bar = true;
    m.frame.capo_from = 74;
    m.frame.duplex = true;
    m.rim.follows_outline = true;
    m.rim.thickness = 0.083f64;
    m.damper.position = 0.14f64;
    m.damper.behind_strike = 0.0425f64;
    m.damper.width = 0.045f64;
    m.damper.width_bass = 0.1f64;
    m.damper.node_floor = 0.15f64;
    m.damper.strength = 0.2f64;
    m.damper.strength_slope = 1.0f64;
    m.damper.contact_exponent = 1.5f64;
    m.damper.horizontal = 0.3f64;
    m.damper.wedges = true;
    m.damper.wedge_until = 35;
    m.damper.wedge_strength = 0.06f64;
    m.damper.highest_note = 86;
    m.damper.dodge = true;
    m.damper.dodge_from = 39;
    m.damper.dodge_until = 42;
    m.damper.dodge_by = 0.015f64;
    m.damper.pedal_free = 0.3f64;
    m.damper.pedal_contact = 0.6f64;
    m.damper.pedal_curve = 1.2f64;
    m.damper.fall_time = 0.015f64;
    m.damper.lift_time = 0.005f64;
    m.sympathetic.brake = true;
    m.sympathetic.rear = true;
    m.nonlinear.coupling = 1.0f64;
    m.nonlinear.coupling_plain = 0.3f64;
    m.nonlinear.strike_stretch = true;
    m.nonlinear.strike_scale = 0.25f64;
    m.noise.case = 0.05f64;
    m.noise.key_return = 0.08f64;
    m.noise.damper_landing = 0.008f64;
    m.body.enabled = true;
    m.body.gain = 0.05f64;
    m.body.slope = -3.0f64;
    m.body.levels = [
        -7.0f64, 3.0f64, -1.0f64, -12.0f64, -21.0f64, -13.0f64, -18.5f64, -32.0f64,
    ];
    m.body.t60 = [
        1.6f64, 1.15f64, 0.9f64, 0.8f64, 0.8f64, 0.65f64, 0.3f64, 0.2f64,
    ];
    m.body.rise = 0.1f64;
    m.body.speed_ref = 2.76f64;
    m.body.speed_corner = 1300.0f64;
    m.body.speed_low = [0.0f64, 0.0f64, 0.45f64, 1.05f64];
    m.body.speed_high = [2.5f64, 1.5f64, 1.0f64, -0.4f64];
    m.body.speed_halo = [1.0f64, 0.25f64, 0.5f64, 0.3f64];
    m.technician.strike.set(84u8, -1.0f64);
    m.technician.strike.set(85u8, 2.0f64);
    m.technician.strike.set(86u8, 2.0f64);
    m.technician.strike.set(87u8, 2.0f64);
    m.technician.strike.set(88u8, 1.5f64);
    m.technician.strike.set(89u8, -1.0f64);
    m.technician.strike.set(90u8, -2.0f64);
    m.technician.strike.set(91u8, -2.0f64);
    m.technician.strike.set(93u8, -1.0f64);
    m.technician.strike.set(94u8, -1.0f64);
    m.technician.strike.set(95u8, 1.0f64);
    m.technician.strike.set(96u8, -1.0f64);
    m.technician.strike.set(97u8, -1.0f64);
    m.technician.strike.set(99u8, -1.0f64);
    m.technician.strike.set(100u8, 1.0f64);
    m.technician.strike.set(101u8, -0.5f64);
    m.technician.strike.set(102u8, 1.0f64);
    m.technician.strike.set(103u8, 0.5f64);
    m.technician.strike.set(104u8, 0.5f64);
    m.technician.strike.set(106u8, 1.0f64);
    m.technician.strike.set(108u8, 1.0f64);
    // Evaluation build: keep the FEM-built board but assemble it on a
    // coarser grid (2 cm / 3 kHz) and cap the board at 2.5 kHz; the full
    // 1 cm / 6 kHz Steinway D board (1104 modes) takes ~53 s to build here.
    if let Some(sb) = m.soundboard.as_mut() {
        sb.structure.enabled = true;
        sb.structure.step = 0.02;
        sb.structure.below = 3000.0;
        sb.f_max = sb.f_max.min(2500.0);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_concert_grand_matches_preset_values() {
        let m = concert_grand_model();
        assert_eq!(m.hardness, 1.2);
        assert_eq!(m.strike_ratio, 0.1215);
        assert_eq!(m.strike_ratio_top, 0.0625);
        assert_eq!(m.inharmonicity.a_bass, -0.073);
        assert_eq!(m.inharmonicity.b_bass, -6.901);
        assert_eq!(m.stretch.a_t, 0.917211);
        assert_eq!(m.losses.b2, 1.0e-7);
        assert_eq!(m.losses.b2_top, 3.0e-7);
        assert_eq!(m.polarization.h_coupling, 0.03);
        assert_eq!(m.unison.width_treble, 2.3);
        assert_eq!(m.damper.pedal_free, 0.3);
        assert_eq!(m.damper.pedal_contact, 0.6);
        assert_eq!(m.sympathetic.brake, true);
        assert_eq!(m.technician.strike.at(84), -1.0);
        let sb = m.soundboard.expect("default soundboard");
        assert!(sb.structure.enabled);
        assert_eq!(sb.structure.step, 0.02);
        assert_eq!(sb.f_max, 2500.0);
        // The saved model goes through JSON in config.json.
        let json = serde_json::to_string(&m).expect("serialize model");
        let back: PianoModel = serde_json::from_str(&json).expect("deserialize model");
        assert_eq!(back, m);
    }
}
