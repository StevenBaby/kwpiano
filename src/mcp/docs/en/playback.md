## Song playback (FPM / MIDI) & transport (`playback`)

kwpiano plays songs through its own transport for `.fpm` (FreePiano) and `.mid/.midi`. Relative paths resolve against the song folder (usually `dist/song/`); absolute paths are accepted.

Tools:
- `song_open {path, autoplay?: true}`: open and (by default) play; FPM loads embedded keymap, setting groups, left/right channels, Sustain, etc.
- `file_drop {paths:[...]} / {path}`: simulate dropping files onto the main window using the drag/drop flow; `.fpm/.mid/.midi` open like `song_open`, `.map` loads a keymap; for multiple files the first supported file wins.
- `song_play` / `song_pause` / `song_stop`: play, pause, stop.
- `song_seek {position_ms}`, `song_loop {on}`, `song_speed {rate}` (0.25–4.0).
- `song_status`: returns `playing/paused/title/position_ms/duration_ms/path/loop/speed/is_fpm/meta/meta_dirty/midi_info`; `meta` has FPM title/author/instrument/comment; `midi_info` has MIDI title/tempo_bpm/time_signature/key_signature/tracks/ppqn.
- `song_close`: stop and close the current song.
- `song_record_start` / `song_record_stop {path?, title?}` / `song_record_status`: capture performance and save as `.fpm`.
- `song_meta_get` / `song_meta_set {title?, author?, instrument?, comment?}` / `song_meta_save` / `song_meta_save_as {path}`: read/edit/save FPM metadata; `song_meta_set` only changes memory — call `song_meta_save` (or `song_meta_save_as`) to persist. The save tools also write MIDI metadata/tempo-map edits.
- `midi_info_get` / `midi_info_set {title?, tempo_bpm?, time_signature?, key_signature?}`: read/edit MIDI info (title, tempo BPM 10-999, time signature like `"4/4"`, key signature like `"G major"`/`"E minor"`/`null`); changing the key root also transposes live playback/export, while major/minor changes are metadata only; tempo edits also affect live playback; call `song_meta_save` to write the `.mid` file (bakes the Key transposition into MIDI notes).
- MIDI playback transposition follows the live keyboard key signature (`keyboard_set` / `settings_apply` `key_signature` / footer `1=…`).

Notes:
- For multi-track MIDI songs, note tracks are assigned by order: first note-bearing track → left hand channel 0, second → right hand channel 1. Reorder tracks in the MIDI file to control hand colors.
- FPM can embed keymap, Sustain, setting groups and left/right channel colors; during playback the on-screen computer-keyboard keycaps and piano keys highlight together.
- Opening or reopening an FPM file overwrites the live keyboard mapping and initial setting group (key signature, velocities, L/R octaves) with the file's embedded values. Edits made during playback (key signature, velocity, keyboard mapping) apply immediately to the live keyboard and to FPM playback: the song keeps its original recorded physical key positions, translated through the current live mapping/settings (notes, transposition and velocity update live). Reopening the file overwrites the mapping again.
- `song_open` defaults to `autoplay:true` and runs on the UI thread.
