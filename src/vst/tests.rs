use super::*;

#[test]
fn midi_message_mapping() {
    let (m, n) = msg_to_midi3(SynthMsg::NoteOn { note: 69, vel: 100 });
    assert_eq!(n, 1);
    assert_eq!(m[0], [0x90, 69, 100]);
    let (m, _) = msg_to_midi3(SynthMsg::NoteOn { note: 60, vel: 0 });
    assert_eq!(m[0], [0x80, 60, 0]);
    let (m, _) = msg_to_midi3(SynthMsg::NoteOff { note: 60 });
    assert_eq!(m[0], [0x80, 60, 0]);
    let (m, _) = msg_to_midi3(SynthMsg::Sustain(true));
    assert_eq!(m[0], [0xB0, 64, 127]);
    let (m, _) = msg_to_midi3(SynthMsg::PitchBend(0.0));
    assert_eq!(m[0], [0xE0, 0, 64]);
    let (m, _) = msg_to_midi3(SynthMsg::PitchBend(2.0));
    assert_eq!(m[0], [0xE0, 0x7F, 0x7F]);
    let (m, _) = msg_to_midi3(SynthMsg::AllNotesOff);
    assert_eq!(m[0], [0xB0, 123, 0]);
    let (m, n) = msg_to_midi3(SynthMsg::AllSoundOff);
    assert_eq!(n, 2);
    assert_eq!(m[0], [0xB0, 120, 0]);
    assert_eq!(m[1], [0xB0, 123, 0]);
    let (_, n) = msg_to_midi3(SynthMsg::SetPreset(crate::synth::Preset::Grand));
    assert_eq!(n, 0);
}

#[test]
fn vst3_event_from_bytes() {
    assert!(matches!(
        super::instance::vst3_event_from_midi3([0x90, 69, 100]),
        Some(MidiEvent::NoteOn {
            note: 69,
            velocity: 100,
            ..
        })
    ));
    assert!(matches!(
        super::instance::vst3_event_from_midi3([0x80, 60, 0]),
        Some(MidiEvent::NoteOff { note: 60, .. })
    ));
    assert!(matches!(
        super::instance::vst3_event_from_midi3([0xB0, 64, 127]),
        Some(MidiEvent::ControlChange {
            controller: 64,
            value: 127,
            ..
        })
    ));
    assert!(matches!(
        super::instance::vst3_event_from_midi3([0xE0, 0, 64]),
        Some(MidiEvent::PitchBend { value: 8192, .. })
    ));
}

#[test]
fn state_blob_roundtrip_and_validation() {
    let path = Path::new(r"C:\Program Files\Common Files\VST3\Test.vst3");
    let enc = encode_state("UID123", path, b"payload-bytes");
    let (key, saved_path, blob) = decode_state(&enc).unwrap();
    assert_eq!(key, "UID123");
    assert!(saved_path.ends_with("Test.vst3"));
    assert_eq!(blob, b"payload-bytes");
    assert!(decode_state(b"not-a-state").is_none());
    assert!(decode_state(&enc[..12]).is_none());
    let p = state_path_for_key("UID123").unwrap();
    assert!(p.ends_with("UID123.vststate"));
}

#[test]
fn shared_render_without_plugin_is_silent() {
    let shared = VstShared::new();
    shared.push_msg(SynthMsg::NoteOn { note: 60, vel: 100 });
    let mut scratch = VstRenderScratch::default();
    let mut out = vec![1.0f32; CHUNK_FRAMES * 2];
    assert!(!shared.render(&mut scratch, &mut out, 48_000.0));
    assert!(out.iter().all(|&v| v == 0.0));
    assert!(shared.queue.len() > 0);
    shared.clear_queue();
}

#[test]
fn panic_queues_all_sound_off_and_notes_off() {
    let shared = VstShared::new();
    shared.panic();
    assert_eq!(shared.queue.len(), 2);
    assert!(matches!(shared.queue.pop(), Some(SynthMsg::AllSoundOff)));
    assert!(matches!(shared.queue.pop(), Some(SynthMsg::AllNotesOff)));
}

#[test]
fn scan_is_sorted_and_unique() {
    let list = scan_plugins_in(&all_standard_scan_dirs());
    for pair in list.windows(2) {
        let a = pair[0].name.to_lowercase();
        let b = pair[1].name.to_lowercase();
        assert!(
            a <= b,
            "scan not sorted: {} vs {}",
            pair[0].name,
            pair[1].name
        );
    }
    let mut keys: Vec<_> = list.iter().map(|e| (e.path.clone(), e.format)).collect();
    let before = keys.len();
    keys.sort();
    keys.dedup();
    assert_eq!(before, keys.len(), "duplicate plugin entries");
}

#[test]
fn scan_folders_lists_standard_and_extra_and_honours_removal() {
    let standard = all_standard_scan_dirs();
    assert!(!standard.is_empty());
    let removed = standard[0].clone();
    let extra = PathBuf::from(r"C:\Custom VST Folder");
    let folders = scan_folders(&[extra.clone(), removed.clone()], &[removed.clone()]);
    assert!(
        !folders.iter().any(|p| path_key(p) == path_key(&removed)),
        "removed standard folder must stay hidden even if also added as extra"
    );
    assert!(
        folders.iter().any(|p| path_key(p) == path_key(&extra)),
        "custom folder must be included"
    );
    let restored = scan_folders(&[extra.clone()], &[]);
    assert!(restored.iter().any(|p| path_key(p) == path_key(&removed)));
}

#[test]
fn dirs_and_format_detection() {
    assert!(!scan_dirs().is_empty());
    if let Some(u) = user_vst_dir() {
        assert!(scan_dirs().contains(&u));
    }
    let tmp = Path::new("nonexistent.dll");
    assert!(detect_format(tmp).is_err());
}

#[test]
fn vst3_classification_from_classes() {
    let fx = ["Fx".to_string(), "Dynamics".to_string()];
    let inst = ["Instrument".to_string(), "Synth".to_string()];
    let empty: [String; 0] = [];
    assert_eq!(
        classify_vst3_classes(&[
            ("Audio Module Class", &fx),
            ("Component Controller Class", &fx),
        ]),
        VstKind::Effect
    );
    assert_eq!(
        classify_vst3_classes(&[("Audio Module Class", &inst)]),
        VstKind::Instrument
    );
    assert_eq!(
        classify_vst3_classes(&[("Audio Module Class", &empty)]),
        VstKind::Unknown
    );
    // A bundle exporting both an instrument module and some fx helper is an instrument.
    assert_eq!(
        classify_vst3_classes(&[("Audio Module Class", &fx), ("Audio Module Class", &inst),]),
        VstKind::Instrument
    );
}
