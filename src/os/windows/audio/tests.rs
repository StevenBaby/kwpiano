//! Sample-conversion / exclusive-writer tests for the WASAPI exclusive path.

use crate::os::audio::exclusive::{ExFmt, write_exclusive_frames, write_sample};
use crate::synth::{CHUNK_FRAMES, Preset, Synth, SynthMsg, SynthShared};

#[test]
fn sample_conversions_are_correct() {
    let mut b = [0u8; 4];
    write_sample(&mut b, 1.0, ExFmt::F32);
    assert_eq!(f32::from_le_bytes(b), 1.0);
    write_sample(&mut b, -1.0, ExFmt::F32);
    assert_eq!(f32::from_le_bytes(b), -1.0);

    write_sample(&mut b, 1.0, ExFmt::I16);
    assert_eq!(i16::from_le_bytes([b[0], b[1]]), 32767);
    write_sample(&mut b, -1.0, ExFmt::I16);
    assert_eq!(i16::from_le_bytes([b[0], b[1]]), -32767);

    write_sample(&mut b, 1.0, ExFmt::I24);
    assert_eq!(&b[..3], &[0xFF, 0xFF, 0x7F]);
    write_sample(&mut b, -1.0, ExFmt::I24);
    assert_eq!(&b[..3], &[0x01, 0x00, 0x80]);

    write_sample(&mut b, 1.0, ExFmt::I32);
    assert_eq!(i32::from_le_bytes(b), 2_147_483_647);
    write_sample(&mut b, -1.0, ExFmt::I32);
    assert_eq!(i32::from_le_bytes(b), -2_147_483_647);

    // Out-of-range input is clamped.
    write_sample(&mut b, 2.5, ExFmt::F32);
    assert_eq!(f32::from_le_bytes(b), 1.0);
}

#[test]
fn exclusive_writer_produces_audio() {
    let shared = SynthShared::new();
    shared.set_master(1.0);
    shared.send(SynthMsg::NoteOn { note: 60, vel: 110 });
    let mut synth = Synth::new(48_000, shared, Preset::Grand);
    let mut scratch = vec![0f32; CHUNK_FRAMES * 2];
    let mut stereo = vec![0u8; 256 * 6];
    write_exclusive_frames(&mut synth, &mut scratch, &mut stereo, 256, ExFmt::I24, 2);
    assert!(
        stereo.iter().any(|&b| b != 0),
        "stereo I24 exclusive output should contain audio"
    );
    let mut mono = vec![0u8; 256 * 3];
    write_exclusive_frames(&mut synth, &mut scratch, &mut mono, 256, ExFmt::I24, 1);
    assert!(
        mono.iter().any(|&b| b != 0),
        "mono I24 exclusive output should contain audio"
    );
    let mut quad = vec![0u8; 256 * 4 * 2];
    write_exclusive_frames(&mut synth, &mut scratch, &mut quad, 256, ExFmt::I16, 4);
    assert!(quad.iter().any(|&b| b != 0));
}
