use super::*;

fn vlq(mut v: u32) -> Vec<u8> {
    let mut bytes = vec![(v & 0x7F) as u8];
    v >>= 7;
    while v > 0 {
        bytes.push(0x80 | (v & 0x7F) as u8);
        v >>= 7;
    }
    bytes.reverse();
    bytes
}

fn track(events: &[u8]) -> Vec<u8> {
    let mut out = b"MTrk".to_vec();
    out.extend_from_slice(&(events.len() as u32).to_be_bytes());
    out.extend_from_slice(events);
    out
}

fn smf(division: u16, tracks: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"MThd".to_vec();
    out.extend_from_slice(&6u32.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    out.extend_from_slice(&(tracks.len() as u16).to_be_bytes());
    out.extend_from_slice(&division.to_be_bytes());
    for t in tracks {
        out.extend_from_slice(t);
    }
    out
}

#[test]
fn midi_tempo_and_running_status_parse() {
    let mut ev = Vec::new();
    // tempo 500000 at tick 0
    ev.extend_from_slice(&[0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20]);
    // note on 60 then running-status note on 64 after 480 ticks
    ev.extend_from_slice(&[0x00, 0x90, 60, 100]);
    ev.extend_from_slice(&vlq(480));
    ev.push(64);
    ev.push(90); // running status
    // note off 60 and 64 after 480 ticks, running status
    ev.extend_from_slice(&vlq(480));
    ev.extend_from_slice(&[0x80, 60, 0]);
    ev.extend_from_slice(&vlq(0));
    ev.extend_from_slice(&[64, 0]);
    ev.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);
    let data = smf(480, &[track(&ev)]);
    let song = parse_midi_bytes(&data, "fallback").unwrap();
    assert_eq!(song.duration_ms, 1000.0);
    assert_eq!(song.events.len(), 4);
    assert_eq!(song.events[0].time_ms, 0.0);
    assert_eq!(song.events[1].time_ms, 500.0);
    assert!(matches!(
        song.events[1].action,
        PlayAction::Midi {
            msg: SynthMsg::NoteOn { note: 64, vel: 90 },
            ..
        }
    ));
    assert_eq!(song.events[2].time_ms, 1000.0);
    assert_eq!(song.events[3].time_ms, 1000.0);
}

#[test]
fn midi_tempo_change_affects_later_ticks() {
    let mut ev = Vec::new();
    ev.extend_from_slice(&[0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20]); // 500000
    ev.extend_from_slice(&[0x00, 0x90, 60, 100]);
    ev.extend_from_slice(&vlq(480));
    ev.extend_from_slice(&[0xFF, 0x51, 0x03, 0x0F, 0x42, 0x40]); // 1000000
    ev.extend_from_slice(&[0x00, 0x80, 60, 0]);
    ev.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);
    let data = smf(480, &[track(&ev)]);
    let song = parse_midi_bytes(&data, "fallback").unwrap();
    assert_eq!(song.events.len(), 2);
    assert_eq!(song.events[1].time_ms, 500.0);
}

#[test]
fn rewrite_midi_meta_updates_info_and_preserves_notes() {
    let mut ev = Vec::new();
    ev.extend_from_slice(&[0x00, 0xFF, 0x03, 0x03, b'O', b'l', b'd']); // track name
    ev.extend_from_slice(&[0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20]); // 120 BPM
    ev.extend_from_slice(&[0x00, 0xFF, 0x58, 0x04, 4, 2, 24, 8]); // 4/4
    ev.extend_from_slice(&[0x00, 0xFF, 0x59, 0x02, 0, 0]); // C major
    ev.extend_from_slice(&[0x00, 0x90, 60, 100]);
    ev.extend_from_slice(&vlq(480));
    ev.push(64); // running status note on
    ev.push(90);
    ev.extend_from_slice(&vlq(480));
    ev.extend_from_slice(&[0x80, 60, 0]);
    ev.extend_from_slice(&[0x00, 64, 0]); // running status note off
    ev.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);
    let data = smf(480, &[track(&ev)]);
    let mut info = MidiInfo {
        time_sig: Some((3, 4)),
        tempo_bpm: Some(100.0),
        key_sig: Some(midi_key_name(1, false)),
        key_fifths: Some(1),
        key_minor: false,
        tracks: 1,
        ppqn: Some(480),
    };
    let out = super::write::rewrite_midi_meta(&data, "New title", &info, 0).unwrap();
    let song = parse_midi_bytes(&out, "fallback").unwrap();
    assert_eq!(song.title, "New title");
    assert_eq!(song.events.len(), 4);
    assert_eq!(song.events[1].time_ms, 600.0); // 120->100 BPM slows 480 ticks to 600 ms
    assert!(matches!(
        song.events[1].action,
        PlayAction::Midi {
            msg: SynthMsg::NoteOn { note: 64, vel: 90 },
            ..
        }
    ));
    let parsed = song.midi_info.unwrap();
    assert_eq!(parsed.time_sig, Some((3, 4)));
    assert_eq!(parsed.tempo_bpm.unwrap().round() as i32, 100);
    assert_eq!(parsed.key_sig.as_deref(), Some("G major"));
    assert_eq!(parsed.key_fifths, Some(1));

    // Clearing the key signature and saving an already-correct tempo keeps notes.
    info.time_sig = Some((4, 4));
    info.key_fifths = None;
    info.key_sig = None;
    info.tempo_bpm = Some(100.0);
    let out2 = super::write::rewrite_midi_meta(&out, "New title", &info, 0).unwrap();
    let song2 = parse_midi_bytes(&out2, "fallback").unwrap();
    let parsed2 = song2.midi_info.unwrap();
    assert_eq!(parsed2.key_sig, None);
    assert_eq!(parsed2.time_sig, Some((4, 4)));
    assert_eq!(parsed2.tempo_bpm.unwrap().round() as i32, 100);
    assert_eq!(song2.events.len(), 4);
}

#[test]
fn rewrite_midi_meta_inserts_missing_meta() {
    let mut ev = Vec::new();
    ev.extend_from_slice(&[0x00, 0x90, 60, 100]);
    ev.extend_from_slice(&vlq(480));
    ev.extend_from_slice(&[0x80, 60, 0]);
    ev.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);
    let data = smf(480, &[track(&ev)]);
    let info = MidiInfo {
        time_sig: Some((6, 8)),
        tempo_bpm: Some(90.0),
        key_sig: Some(midi_key_name(-2, true)),
        key_fifths: Some(-2),
        key_minor: true,
        tracks: 1,
        ppqn: Some(480),
    };
    let out = super::write::rewrite_midi_meta(&data, "Added", &info, 0).unwrap();
    let song = parse_midi_bytes(&out, "fallback").unwrap();
    assert_eq!(song.title, "Added");
    assert_eq!(song.events.len(), 2);
    let parsed = song.midi_info.unwrap();
    assert_eq!(parsed.time_sig, Some((6, 8)));
    assert_eq!(parsed.tempo_bpm.unwrap().round() as i32, 90);
    assert_eq!(parsed.key_sig.as_deref(), Some("G minor"));
    assert_eq!(parsed.key_fifths, Some(-2));
    assert_eq!(parsed.key_minor, true);
}

#[test]
fn midi_key_root_delta_and_mode_preservation() {
    // A minor -> G minor is down a whole tone; mode change keeps the tonic.
    assert_eq!(midi_key_root_delta(Some((0, true)), Some((-2, true))), -2);
    assert_eq!(midi_key_root_delta(Some((0, true)), Some((3, false))), 0);
    assert_eq!(midi_key_root_delta(Some((0, false)), Some((1, false))), -5);
    // Toggling mode preserves tonic pitch class.
    assert_eq!(
        midi_key_fifths_for_pc(midi_key_root_pc(0, true), false, Some(0)),
        Some(3)
    );
    assert_eq!(
        midi_key_fifths_for_pc(midi_key_root_pc(0, false), true, Some(0)),
        Some(-3)
    );
    assert_eq!(midi_key_root_pc(0, true), 9); // A minor
    assert_eq!(midi_key_root_pc(-3, true), 0); // C minor
}

#[test]
fn rewrite_midi_meta_transposes_note_events() {
    let mut ev = Vec::new();
    ev.extend_from_slice(&[0x00, 0x90, 60, 100]);
    ev.extend_from_slice(&vlq(480));
    ev.extend_from_slice(&[0x80, 60, 0]);
    ev.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);
    let data = smf(480, &[track(&ev)]);
    let info = MidiInfo {
        time_sig: Some((4, 4)),
        tempo_bpm: Some(120.0),
        key_sig: Some(midi_key_name(-2, true)),
        key_fifths: Some(-2),
        key_minor: true,
        tracks: 1,
        ppqn: Some(480),
    };
    let out = super::write::rewrite_midi_meta(&data, "Test", &info, -2).unwrap();
    let song = parse_midi_bytes(&out, "fallback").unwrap();
    assert!(matches!(
        song.events[0].action,
        PlayAction::Midi {
            msg: SynthMsg::NoteOn { note: 58, vel: 100 },
            ..
        }
    ));
    assert!(matches!(
        song.events[1].action,
        PlayAction::Midi {
            msg: SynthMsg::NoteOff { note: 58 },
            ..
        }
    ));
}

#[test]
fn midi_key_name_parses_back() {
    for sf in -7..=7 {
        for minor in [false, true] {
            let name = midi_key_name(sf, minor);
            assert_eq!(
                super::parse_midi_key_name(&name),
                Some((sf, minor)),
                "{name}"
            );
        }
    }
    assert_eq!(super::parse_midi_key_name("none"), None);
}

#[test]
fn compile_song_accepts_mid_extension() {
    let mut ev = Vec::new();
    ev.extend_from_slice(&[0x00, 0x90, 60, 100]);
    ev.extend_from_slice(&vlq(480));
    ev.extend_from_slice(&[0x80, 60, 0]);
    ev.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);
    let data = smf(480, &[track(&ev)]);
    let path = std::env::temp_dir().join(format!("kwpiano-midi-test-{}.mid", std::process::id()));
    std::fs::write(&path, &data).unwrap();
    let song = crate::song::compile_song(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(song.format, SongFormat::Midi);
    assert_eq!(song.duration_ms, 500.0);
}
