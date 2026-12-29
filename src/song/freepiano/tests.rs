use super::event::*;
use super::playback::*;
use super::recording::*;
use crate::song::{PlayAction, RecordedMidi};
use crate::synth::SynthMsg;

#[test]
fn fpm_roundtrip() {
    let file = FpmFile {
        version: FILE_VERSION,
        title: "Test".into(),
        author: "kwpiano".into(),
        comment: "comment".into(),
        instrument: "piano".into(),
        events: vec![
            FpmEvent {
                time_ms: 0.0,
                a: 0x90,
                b: 60,
                c: 100,
                d: 0,
            },
            FpmEvent {
                time_ms: 500.5,
                a: 0x80,
                b: 60,
                c: 0,
                d: 0,
            },
        ],
    };
    let bytes = encode_fpm_bytes(&file).expect("encode");
    let back = parse_fpm_bytes(&bytes).expect("parse");
    assert_eq!(back.title, "Test");
    assert_eq!(back.events.len(), 2);
    assert_eq!(back.events[1].time_ms, 500.5);
    let play = compile_playback(&back);
    let midi: Vec<_> = play
        .iter()
        .filter(|e| matches!(&e.action, PlayAction::Midi { .. }))
        .collect();
    assert_eq!(midi.len(), 2);
    assert!(matches!(
        midi[0].action,
        PlayAction::Midi {
            msg: SynthMsg::NoteOn { note: 60, vel: 100 },
            ..
        }
    ));
    assert!(matches!(
        midi[1].action,
        PlayAction::Midi {
            msg: SynthMsg::NoteOff { note: 60 },
            ..
        }
    ));
}

#[test]
fn fpm_keymap_translation_highlights_and_recording_setup() {
    let mut events = Vec::new();
    events.push(FpmEvent {
        time_ms: 0.0,
        a: SM_SETTING_GROUP_COUNT,
        b: 1,
        c: 0,
        d: 0,
    });
    events.push(FpmEvent {
        time_ms: 0.0,
        a: SM_SETTING_GROUP,
        b: 0,
        c: 0,
        d: 0,
    });
    events.push(FpmEvent {
        time_ms: 0.0,
        a: SM_OCTAVE,
        b: 0,
        c: 0,
        d: 255,
    });
    events.push(FpmEvent {
        time_ms: 0.0,
        a: SM_VELOCITY,
        b: 0,
        c: 0,
        d: 70,
    });
    // v1.8 key code 2 = DIK_1 → VK '1' (0x31); key 33 is out of range.
    events.push(FpmEvent {
        time_ms: 0.0,
        a: SM_SYSTEM,
        b: SMS_KEY_MAP,
        c: 2,
        d: 0,
    });
    events.push(FpmEvent {
        time_ms: 0.0,
        a: SM_NOTE_ON,
        b: 0,
        c: 67,
        d: 127,
    });
    events.push(FpmEvent {
        time_ms: 100.0,
        a: SM_SYSTEM,
        b: SMS_KEY_EVENT,
        c: 2,
        d: 127,
    });
    events.push(FpmEvent {
        time_ms: 600.0,
        a: SM_SYSTEM,
        b: SMS_KEY_EVENT,
        c: 2,
        d: 0,
    });
    let file = FpmFile {
        version: 0x0108_0000,
        title: "Keymap".into(),
        author: String::new(),
        comment: String::new(),
        instrument: String::new(),
        events,
    };
    let play = compile_playback(&file);
    assert!(play.iter().any(|e| matches!(
        &e.action,
        PlayAction::Config(c) if c.octave == [-1, 0] && c.velocity == [70, 127]
    )));
    // Embedded keymap: v1.8 key code 2 (DIK_1) → VK '1' with note 67
    // (offset 7; display octave -1 yields sounding note 55).
    let km = play
        .iter()
        .find_map(|e| match &e.action {
            PlayAction::KeyMap(km) => Some(km.clone()),
            _ => None,
        })
        .expect("embedded keymap");
    assert_eq!(km.notes.get(&0x31), Some(&(7, 0)));
    assert_eq!(km.base_vel, [70, 127]);
    // Keymap note-ons are emitted as FpmKey so playback re-maps the original
    // key position through the live keymap/settings; fallback fields keep the
    // original FPM rendering (note 55 = offset 7 + display octave -1, vel 70).
    let key_notes: Vec<_> = play
        .iter()
        .filter(|e| matches!(&e.action, PlayAction::FpmKey { .. }))
        .collect();
    assert_eq!(key_notes.len(), 2);
    assert_eq!(key_notes[0].time_ms, 100.0);
    assert!(matches!(
        key_notes[0].action,
        PlayAction::FpmKey {
            vk: 0x31,
            down: true,
            note: 55,
            vel: 70,
            ..
        }
    ));
    assert_eq!(key_notes[1].time_ms, 600.0);
    assert!(matches!(
        key_notes[1].action,
        PlayAction::FpmKey {
            vk: 0x31,
            down: false,
            note: 55,
            ..
        }
    ));
    let keys: Vec<_> = play
        .iter()
        .filter_map(|e| match e.action {
            PlayAction::Key { vk, down } => Some((e.time_ms, vk, down)),
            _ => None,
        })
        .collect();
    assert_eq!(keys, vec![(100.0, 0x31, true), (600.0, 0x31, false)]);

    // 2.x file: key code 15 = keyboard-order index for DIK_1 → VK '1'.
    let mut x2 = file.clone();
    x2.version = 0x0201_0000;
    x2.events[4].c = 15;
    x2.events[6].c = 15;
    x2.events[7].c = 15;
    let play2 = compile_playback(&x2);
    assert!(play2.iter().any(|e| matches!(
        e.action,
        PlayAction::Key {
            vk: 0x31,
            down: true
        }
    )));

    let recorded = vec![RecordedMidi {
        time_ms: 12.0,
        status: 0x90,
        data1: 60,
        data2: 100,
    }];
    let rec = build_recording_file("Rec", &recorded);
    let bytes = encode_fpm_bytes(&rec).expect("encode recording");
    let back = parse_fpm_bytes(&bytes).expect("parse recording");
    assert_eq!(back.title, "Rec");
    assert!(back.events.iter().any(|e| e.a == 0x90 && e.b == 60));
}

#[test]
fn chinese_titles_decode_and_roundtrip_as_gbk() {
    let file = FpmFile {
        version: FILE_VERSION,
        title: "初雪".into(),
        author: "踌躇月光".into(),
        comment: String::new(),
        instrument: "Pianissimo".into(),
        events: Vec::new(),
    };
    let bytes = encode_fpm_bytes(&file).expect("encode");
    let back = parse_fpm_bytes(&bytes).expect("parse");
    assert_eq!(back.title, "初雪");
    assert_eq!(back.author, "踌躇月光");
}

#[test]
fn v22_note_encoding_decodes_to_midi() {
    assert_eq!(decode_v22_note(63), 36); // C2
    assert_eq!(decode_v22_note(72), 41); // F2
    assert_eq!(decode_v22_note(86), 49); // C#3
    assert_eq!(decode_v22_note(126), 72); // C4
    assert_eq!(decode_v22_note(128), 73); // C#4
    assert_eq!(decode_v22_note(130), 73); // Db4 enharmonic
    assert_eq!(decode_v22_note(149), 85); // C#6
    assert_eq!(decode_v22_note(175), 99); // Eb7
}
