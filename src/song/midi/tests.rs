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
