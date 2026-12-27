use super::*;
use crate::synth::{SynthMsg, SynthShared};
use std::path::PathBuf;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

static SONG_TEST_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn recording_hook_captures_and_roundtrips() {
    let _guard = SONG_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let shared = SynthShared::new();
    start_recording();
    shared.send(SynthMsg::NoteOn { note: 60, vel: 90 });
    thread::sleep(Duration::from_millis(15));
    shared.send(SynthMsg::SustainLevel(0.5));
    thread::sleep(Duration::from_millis(10));
    shared.send(SynthMsg::NoteOff { note: 60 });
    let events = stop_recording();
    assert!(events.len() >= 3, "events={}", events.len());
    assert_eq!(events[0].status, 0x90);
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("song-recording-test.fpm");
    save_recording(&path, "Recorded", &events).expect("save recording");
    let compiled = compile_song(&path).expect("compile recording");
    let _ = std::fs::remove_file(&path);
    assert!(compiled.events.iter().any(|e| matches!(
        &e.action,
        PlayAction::Midi {
            msg: SynthMsg::NoteOn { note: 60, vel: 90 },
            ..
        }
    )));
    assert!(compiled.events.iter().any(|e| matches!(
        &e.action,
        PlayAction::Midi {
            msg: SynthMsg::NoteOff { note: 60 },
            ..
        }
    )));
    while shared.queue.pop().is_some() {}
}

#[test]
fn playback_thread_sends_written_events() {
    let _guard = SONG_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let events = vec![
        RecordedMidi {
            time_ms: 0.0,
            status: 0x90,
            data1: 62,
            data2: 80,
        },
        RecordedMidi {
            time_ms: 120.0,
            status: 0x80,
            data1: 62,
            data2: 0,
        },
    ];
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("song-playback-test.fpm");
    save_recording(&path, "Thread test", &events).expect("save test song");
    let shared = SynthShared::new();
    start_playback(&path, shared.clone()).expect("start playback");
    let mut seen_on = false;
    let mut seen_off = false;
    let deadline = Instant::now() + Duration::from_millis(700);
    while Instant::now() < deadline && !(seen_on && seen_off) {
        while let Some(msg) = shared.queue.pop() {
            match msg {
                SynthMsg::NoteOn { note: 62, vel: 80 } => seen_on = true,
                SynthMsg::NoteOff { note: 62 } => seen_off = true,
                _ => {}
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    stop_playback(&shared);
    let _ = std::fs::remove_file(&path);
    assert!(seen_on, "missing NoteOn from playback thread");
    assert!(seen_off, "missing NoteOff from playback thread");
}

#[test]
fn playback_pause_resume_and_seek() {
    let _guard = SONG_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let events = vec![
        RecordedMidi {
            time_ms: 0.0,
            status: 0x90,
            data1: 60,
            data2: 90,
        },
        RecordedMidi {
            time_ms: 280.0,
            status: 0x90,
            data1: 64,
            data2: 90,
        },
        RecordedMidi {
            time_ms: 320.0,
            status: 0x80,
            data1: 64,
            data2: 0,
        },
        RecordedMidi {
            time_ms: 340.0,
            status: 0x80,
            data1: 60,
            data2: 0,
        },
    ];
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("song-pause-seek-test.fpm");
    save_recording(&path, "Pause test", &events).expect("save test song");
    let shared = SynthShared::new();
    start_playback(&path, shared.clone()).expect("start playback");

    // Wait for the first note, then pause before the second one.
    let deadline = Instant::now() + Duration::from_millis(500);
    let mut seen_first = false;
    while Instant::now() < deadline && !seen_first {
        while let Some(msg) = shared.queue.pop() {
            if matches!(msg, SynthMsg::NoteOn { note: 60, .. }) {
                seen_first = true;
            }
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert!(seen_first, "first note did not play");
    assert_eq!(toggle_pause(&shared), Some(true));
    assert!(is_paused());
    while shared.queue.pop().is_some() {}
    thread::sleep(Duration::from_millis(360));
    let mut early_second = false;
    while let Some(msg) = shared.queue.pop() {
        if matches!(msg, SynthMsg::NoteOn { note: 64, .. }) {
            early_second = true;
        }
    }
    assert!(!early_second, "second note played while paused");

    // Seek to 270ms while paused, then resume: the second note is at 280ms.
    seek_playback(270.0, &shared).expect("seek while paused");
    assert!(is_paused(), "seek should preserve paused state");
    assert_eq!(toggle_pause(&shared), Some(false));
    let deadline = Instant::now() + Duration::from_millis(600);
    let mut seen_second = false;
    while Instant::now() < deadline && !seen_second {
        while let Some(msg) = shared.queue.pop() {
            if matches!(msg, SynthMsg::NoteOn { note: 64, .. }) {
                seen_second = true;
            }
        }
        thread::sleep(Duration::from_millis(2));
    }
    stop_playback(&shared);
    let _ = std::fs::remove_file(&path);
    assert!(seen_second, "second note did not play after seek+resume");
}

#[test]
fn loop_playback_restarts_after_end() {
    let _guard = SONG_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let events = vec![
        RecordedMidi {
            time_ms: 0.0,
            status: 0x90,
            data1: 67,
            data2: 90,
        },
        RecordedMidi {
            time_ms: 60.0,
            status: 0x80,
            data1: 67,
            data2: 0,
        },
    ];
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("song-loop-test.fpm");
    save_recording(&path, "Loop test", &events).expect("save loop song");
    let shared = SynthShared::new();
    set_loop_enabled(true);
    start_playback(&path, shared.clone()).expect("start loop playback");
    let mut note_ons = 0usize;
    let deadline = Instant::now() + Duration::from_millis(700);
    while Instant::now() < deadline && note_ons < 2 {
        while let Some(msg) = shared.queue.pop() {
            if matches!(msg, SynthMsg::NoteOn { note: 67, .. }) {
                note_ons += 1;
            }
        }
        thread::sleep(Duration::from_millis(4));
    }
    stop_playback(&shared);
    set_loop_enabled(false);
    let _ = std::fs::remove_file(&path);
    assert!(note_ons >= 2, "loop did not restart (note ons={note_ons})");
}
