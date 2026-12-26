//! FreePiano `.fpm` recording writer and test helpers.

use super::event::*;
use crate::song::RecordedMidi;
use std::path::Path;

/// Build a saveable FreePiano song from format-neutral recorded MIDI events.
pub fn build_recording_file(title: &str, events: &[RecordedMidi]) -> FpmFile {
    let last = events.iter().map(|e| e.time_ms).fold(0.0, f64::max);
    let mut all = Vec::with_capacity(events.len() + 4);
    // Minimal setup: one setting group at index 0.
    all.push(FpmEvent {
        time_ms: 0.0,
        a: SM_SETTING_GROUP_COUNT,
        b: 1,
        c: 0,
        d: 0,
    });
    all.push(FpmEvent {
        time_ms: 0.0,
        a: SM_SETTING_GROUP,
        b: SM_VALUE_SET,
        c: 0,
        d: 0,
    });
    for ev in events {
        all.push(FpmEvent {
            time_ms: ev.time_ms,
            a: ev.status,
            b: ev.data1,
            c: ev.data2,
            d: 0,
        });
    }
    all.push(FpmEvent {
        time_ms: last + 0.25,
        a: SM_STOP,
        b: 0,
        c: 0,
        d: 0,
    });
    FpmFile {
        version: FILE_VERSION,
        title: title.to_string(),
        author: "kwpiano".to_string(),
        comment: "Recorded with kwpiano".to_string(),
        instrument: "kwpiano".to_string(),
        events: all,
    }
}

/// Encode and save a FreePiano `.fpm` recording.
pub(crate) fn write_recording(
    path: &Path,
    title: &str,
    events: &[RecordedMidi],
) -> Result<(), String> {
    let file = build_recording_file(title, events);
    save_fpm(path, &file)
}
