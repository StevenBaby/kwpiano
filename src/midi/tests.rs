use super::*;

#[test]
fn parses_note_on_off_and_velocity_zero() {
    assert_eq!(
        parse_midi(&[0x90, 60, 100]),
        Some(SynthMsg::NoteOn { note: 60, vel: 100 })
    );
    assert_eq!(
        parse_midi(&[0x93, 64, 1]),
        Some(SynthMsg::NoteOn { note: 64, vel: 1 })
    );
    assert_eq!(
        parse_midi(&[0x90, 60, 0]),
        Some(SynthMsg::NoteOff { note: 60 })
    );
    assert_eq!(
        parse_midi(&[0x8F, 60, 64]),
        Some(SynthMsg::NoteOff { note: 60 })
    );
}

#[test]
fn parses_sustain_and_panic_ccs() {
    assert!(matches!(
        parse_midi(&[0xB0, 64, 127]),
        Some(SynthMsg::SustainLevel(l)) if (l - 1.0).abs() < 1e-6
    ));
    assert!(matches!(
        parse_midi(&[0xB0, 64, 64]),
        Some(SynthMsg::SustainLevel(l)) if (l - 64.0 / 127.0).abs() < 1e-6
    ));
    assert!(matches!(
        parse_midi(&[0xB0, 64, 63]),
        Some(SynthMsg::SustainLevel(l)) if (l - 63.0 / 127.0).abs() < 1e-6
    ));
    assert_eq!(
        parse_midi(&[0xB0, 66, 127]),
        Some(SynthMsg::ControlChange { cc: 66, val: 127 })
    );
    assert_eq!(
        parse_midi(&[0xB0, 67, 64]),
        Some(SynthMsg::ControlChange { cc: 67, val: 64 })
    );
    assert_eq!(parse_midi(&[0xB2, 123, 0]), Some(SynthMsg::AllNotesOff));
    assert_eq!(parse_midi(&[0xB0, 120, 0]), Some(SynthMsg::AllSoundOff));
    assert_eq!(
        parse_midi(&[0xB0, 1, 0x33]),
        Some(SynthMsg::ControlChange { cc: 1, val: 0x33 })
    );
    assert_eq!(
        parse_midi(&[0xB0, 7, 0x7F]),
        Some(SynthMsg::ControlChange { cc: 7, val: 0x7F })
    );
    assert_eq!(
        parse_midi(&[0xB0, 74, 0x40]),
        Some(SynthMsg::ControlChange { cc: 74, val: 0x40 })
    );
    assert_eq!(
        parse_midi(&[0xB0, 121, 0]),
        Some(SynthMsg::ControlChange { cc: 121, val: 0 })
    );
    assert_eq!(
        parse_midi(&[0xA0, 60, 40]),
        Some(SynthMsg::PolyAftertouch {
            note: 60,
            pressure: 40
        })
    );
    assert_eq!(
        parse_midi(&[0xD0, 40]),
        Some(SynthMsg::ChannelAftertouch(40))
    );
    assert_eq!(parse_midi(&[0xC0, 5]), Some(SynthMsg::ProgramChange(5)));
}

#[test]
fn parses_pitch_bend() {
    match parse_midi(&[0xE0, 0x00, 0x40]) {
        Some(SynthMsg::PitchBend(s)) => assert!(s.abs() < 1e-6),
        other => panic!("expected bend centre, got {other:?}"),
    }
    match parse_midi(&[0xE0, 0x7F, 0x7F]) {
        Some(SynthMsg::PitchBend(s)) => assert!((s - 2.0).abs() < 1e-3),
        other => panic!("expected +2 st, got {other:?}"),
    }
    match parse_midi(&[0xE0, 0x00, 0x00]) {
        Some(SynthMsg::PitchBend(s)) => assert!((s + 2.0).abs() < 1e-3),
        other => panic!("expected -2 st, got {other:?}"),
    }
}

#[test]
fn ignores_uninteresting_messages() {
    assert_eq!(parse_midi(&[]), None);
    assert_eq!(parse_midi(&[0xF8]), None);
}

#[test]
fn target_selection_prefers_hardware_and_saved() {
    let ports = vec![
        PortInfo {
            id: "a".into(),
            name: "loopMIDI Port1".into(),
        },
        PortInfo {
            id: "b".into(),
            name: "Digital Piano".into(),
        },
    ];
    assert_eq!(choose_target(&ports, Some("loopMIDI Port1"), None), Some(0));
    assert_eq!(choose_target(&ports, None, Some("loopMIDI Port1")), Some(0));
    // Default = first available input port (even if it is a virtual cable).
    assert_eq!(choose_target(&ports, None, None), Some(0));
    assert_eq!(
        choose_target(&ports, Some("Digital Piano"), Some("loopMIDI Port1")),
        Some(1)
    );
    // Saved/preferred device missing -> fall back to first available.
    assert_eq!(
        choose_target(&ports, Some("Gone"), Some("loopMIDI Port1")),
        Some(0)
    );
    assert_eq!(choose_target(&ports, None, Some("Gone")), Some(0));
    let virt = vec![PortInfo {
        id: "x".into(),
        name: "loopMIDI Port2".into(),
    }];
    assert_eq!(choose_target(&virt, None, None), Some(0));
    assert_eq!(choose_target(&[], None, None), None);
}

/// Needs loopMIDI (or any loopback MIDI cable): run with
/// `cargo test loopmidi_roundtrip -- --ignored --nocapture`.
#[test]
#[ignore]
fn loopmidi_roundtrip() {
    let ports = list_ports().expect("list ports");
    let Some(p) = ports
        .iter()
        .find(|p| p.name.to_ascii_lowercase().contains("loopmidi"))
    else {
        eprintln!("no loopMIDI port found; skipping");
        return;
    };
    let shared = SynthShared::new();
    // Connect an input to the port.
    let mut input = MidiInput::new("kwpiano-test").unwrap();
    input.ignore(Ignore::SysexAndTime);
    let plist = input.ports();
    let idx = plist
        .iter()
        .position(|q| input.port_name(q).map(|n| n == p.name).unwrap_or(false))
        .expect("port object");
    let s2 = shared.clone();
    let _conn = input
        .connect(
            &plist[idx],
            "test-in",
            move |_, bytes, _| {
                if let Some(m) = parse_midi(bytes) {
                    s2.send(m);
                }
            },
            (),
        )
        .expect("connect input");

    let output = midir::MidiOutput::new("kwpiano-test-out").unwrap();
    let oplist = output.ports();
    let oidx = oplist
        .iter()
        .position(|q| output.port_name(q).map(|n| n == p.name).unwrap_or(false))
        .expect("output port object");
    let mut out = output
        .connect(&oplist[oidx], "test-out")
        .expect("connect output");
    assert!(shared.queue.is_empty());
    out.send(&[0x90, 60, 100]).unwrap();
    std::thread::sleep(Duration::from_millis(150));
    out.send(&[0x80, 60, 0]).unwrap();
    std::thread::sleep(Duration::from_millis(150));
    let mut got = Vec::new();
    while let Some(m) = shared.queue.pop() {
        got.push(m);
    }
    println!("received via {}: {got:?}", p.name);
    assert!(
        got.contains(&SynthMsg::NoteOn { note: 60, vel: 100 }),
        "missing note on in {got:?}"
    );
    assert!(
        got.contains(&SynthMsg::NoteOff { note: 60 }),
        "missing note off in {got:?}"
    );
}
