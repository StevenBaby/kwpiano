# kwpiano

English | [简体中文](README-zh.md)

kwpiano is a piano performance and practice tool for Windows and Linux: open it and play. It supports computer keyboards, MIDI keyboards and mouse input, includes built-in physically modelled pianos, and can also load VST plugins and system sound sources.

![screenshots](./assets/screenshots/screenshots2.png)

## Highlights

- **Play immediately**: fresh installs start with Nocturne · Concert Grand, a physically modelled grand piano.
- **Multiple ways to play**: computer keyboard, MIDI keyboard, on-screen keycaps, and the 88-key piano (click or drag-glissando with the mouse).
- **Two built-in engines**:
  - **Nocturne**: physically modelled grand piano with factory sounds Concert Grand, Studio Grand and Warm Grand, plus 11 tone macros (brightness, touch, sustain, resonance, lid, space, etc.).
  - **Prelude**: lightweight synth engine with grand piano, upright piano, electric piano, marimba, music box, organ, strings, pad, lead and more.
- **User engine models**: in the Prelude / Nocturne engine windows you can save tuned sounds as custom engines, and load, save, save as or clear them.
- **VST instrument support**: VST3, 64-bit VST2 and 32-bit VST2 instruments, with a built-in plugin manager, plugin editors, and automatic plugin state saving/restoring. The manager has Favorites and Recent tabs: favorites can store independent named states (rename, duplicate, drag to reorder, remove single/all), recent entries are tracked per plugin + state, and fresh loads from the main plugin list never overwrite saved states. Plugin groups are collapsed by default and the active tab / grouping tab is remembered; the Sound menu also provides Favorites and Recent submenus, showing renamed states as `Plugin (State)`.
- **System sound source**: Microsoft GS Wavetable Synth.
- **Flexible key mapping**: 104-key and 61-key computer-keyboard layouts with left/right hand zones; import kwpiano `.map` mappings (FreePiano-compatible format) and visually edit key bindings, channels, velocity, octave, key signature and special functions. The Key selector provides 15 keys ordered around C (`C# F# B E A D G C F Bb Eb Ab Db Gb Cb`, sharps left / flats right), and note/chord names are spelled according to the selected key signature. The Keyboard map menu can restore the default mapping (disabled while a custom user map is active), which also resets the key signature to C.
- **Song playback and recording**: play FreePiano `.fpm` and Standard MIDI `.mid` / `.midi` files; record and save as `.fpm`; includes progress bar, pause/resume, seek, loop playback, 0.5×–2× playback speed, recent files and close file. Drag and drop `.fpm` / `.mid` / `.midi` (or `.map` keymap) files onto the main window to open them directly. Double-click the info line above the progress bar to edit MIDI file info (title, key signature Key + major/minor, tempo, time signature); changing the key syncs `1=…` and piano-key labels and transposes playback/export, and metadata can be written back to the `.mid` file (with transposition baked into the notes).
- **Song export without ffmpeg**: export MIDI / MP3 / WAV / MP4 from the File menu. Built-in LAME (MP3) and OpenH264 + FDK-AAC + MP4 muxer (MP4) encoders work out of the box; optional FFmpeg mode adds NVENC / QSV / AMF hardware encoding when ffmpeg is installed.
- **Offline video and VST rendering**: MP4 export renders the full UI frame by frame on the GPU at 12–60 fps (including 23.976) up to 4K, with optional audio track, sample rate, bitrate and playback speed; current VST instruments (VST3 / VST2 64-bit / 32-bit VST2) are rendered offline with their loaded state.
- **Render GPU control**: choose Auto or a specific detected GPU for the main window, and pick a separate GPU for MP4 export without restarting the app.
- **Friendly interface**: dark/light themes, fullscreen button, Chinese/English switching, adjustable UI scale (auto or manual 75%–200%, scaling settings and dialogs too), adjustable graphics quality, active-note fade time, Sustain button blink hint, window-state memory, no-flash maximized startup, and minimize to tray. Single-instance by default: launching again activates the running window; multiple instances can be allowed in Settings.
- **Local MCP server & AI-agent control**: built-in local JSON-RPC over HTTP server with a browser dashboard, token authentication and 200+ tools covering computer-keyboard/MIDI performance, FPM/MIDI song playback and recording, settings, keymaps, VST, export, screenshots and diagnostics (including `file_drop`, `midi_info_get` / `midi_info_set`, `song_meta_save`, etc.). Disabled by default; enable live in **Settings → Advanced → MCP**. Includes bilingual (English / Chinese) LLM documentation and a copyable prompt.
- **Low-latency audio**: WASAPI shared mode, WASAPI exclusive mode and ASIO output; the repository also includes the Linux backend (ALSA / PulseAudio / PipeWire, ALSA sequencer MIDI, X11 / Wayland and evdev keyboard).
- **Portable**: settings, keymaps, user engines, song folder and logs live next to the executable by default; when the program folder is not writable, `%APPDATA%\kwpiano` is used automatically (XDG directories on Linux).

## Quick Start

1. Run `dist\kwpiano-latest.exe`.
2. Play directly with your computer keyboard, MIDI keyboard or mouse; the on-screen piano keys and keycaps light up in real time.
3. Right-click the main window, or press `Ctrl+,` to open Settings and choose audio output, MIDI input, sound source, keyboard layout, language and interface options.
4. Use the transport buttons in the top bar to open files, record, play/pause, stop and toggle loop playback; `.fpm`, `.mid` and `.midi` are supported, and files can also be dragged onto the main window.
5. To export a song, right-click the main window and choose **File → Export…**; pick MIDI / MP3 / WAV / MP4 and configure format options in the export dialog.
6. To control kwpiano from an LLM/agent, open **Settings → Advanced → MCP**, enable **Enable MCP server** (off by default), and copy the prompt or dashboard link.

## Default Computer Keyboard Controls

- Main typing block (Z / A / Q / number rows) = left-hand zone
- Arrow keys, numpad and navigation block = right-hand zone
- `F3` / `F4`: key signature down / up a semitone
- `F5` / `F6`: left-hand octave down / up
- `F7` / `F8`: right-hand octave down / up
- `F9` / `F10`: left-hand velocity down / up
- `F11` / `F12`: right-hand velocity down / up
- `Esc`: hold for sustain pedal; the bottom `Sustain` button can also latch sustain on/off

These bindings can be changed in the right-click Keyboard map menu: switch bundled maps, load custom `.map` files or edit keys directly.

## Interface and Playing

- **Top status bar**: shows the current sound source, MIDI input, volume, theme switch and fullscreen button.
- **Performance card**: shows the last note, held notes and chord (note and chord spelling follows the selected key signature), L/R level meters, voice count, sustain state, and the active reference pitch / temperament.
- **Computer keyboard layout**: 104-key full size or 61-key compact layout; keycaps show note names or numbered solfège; only actually pressed keys light up.
- **88-key piano**: 2D flat and 3D top-down views; keys light up by pitch, and notes held by sustain fade out smoothly after release.
- **Bottom status bar**: quickly switch solfège mode, key signature (circle-of-fifths order), left/right velocity, left/right octave and Sustain latch.

## Sounds and Engines

- **Nocturne** is based on the open-source [Unsampled](https://github.com/mgth/unsampled-piano) piano project (see the upstream repository for its license).
- The top bar **Sound** menu switches between built-in engines, the system sound source and VST plugins.
- The right-click **Sound** menu or Settings lets you open:
  - **Prelude Engine Settings**
  - **Nocturne Engine Settings**
- The Prelude / Nocturne windows support loading, saving, saving as and clearing user engine models; user models are stored in the program folder's `engine` directory.
- The VST plugin manager scans standard VST3/VST2 folders, supports custom scan folders, search and collapsible grouping, and can open plugin editors. Use Favorites to keep multiple named states per instrument (rename, duplicate, drag to reorder, remove single/all) and Recent to return to previously loaded plugin + state combinations; loading from the regular plugin list always starts with a fresh state and does not overwrite saved states. The manager remembers its active top tab and grouping tab.
- Settings → Engine sets the reference pitch (A4) and temperament for the built-in Prelude and Nocturne engines. VST plugins and the system GS source keep their own fixed tuning; for those sources the performance card shows the default A4 = 440 Hz / equal temperament instead of the built-in engine settings.

## Song Playback and Recording

- Open `.fpm`, `.mid` or `.midi` files to play them.
- Recordings are saved as `.fpm` and can be played directly next launch.
- Supports pause/resume, drag-to-seek progress, loop playback and remembering the last opened folder.
- FPM files carry embedded keyboard mappings and setting groups. Opening or reopening an `.fpm` applies its embedded keymap and initial group (key signature, velocities, L/R octaves) to the live keyboard; replaying from the start or dragging the progress bar to seek does **not** refresh the keyboard layout.
- While an FPM is playing you can edit key signature, velocity, keyboard mapping and group settings live: changes apply to both live computer-keyboard performance and to FPM playback, while the song keeps its original recorded physical key positions and highlights. FPM setting-group switches (including group-switch key bindings such as Right Ctrl) are parsed and applied during playback; signed key signatures follow FreePiano's `-4..+7` semitone range.
- MIDI playback transposition follows the live key selector (`1=…`): opening a MIDI file applies its key-signature root to the footer/piano-key labels, and changing the key transposes MIDI notes for playback, offline video/audio export and MIDI export. Double-click the info line above the progress bar to open the **MIDI file info** dialog and edit title, key signature (Key + major/minor), tempo and time signature; changing Key syncs the footer `1=…` and piano-key labels and transposes playback/export, while major/minor is metadata only. Tempo changes apply to live playback immediately. The transport Save button writes edited metadata/tempo map (and bakes Key transposition into the MIDI notes) back to the `.mid` file.
- The File menu keeps recent playback, replay-last and close file shortcuts.

## Song Export

- Right-click the main window and choose **File → Export…**; formats: MIDI / MP3 / WAV / MP4.
- **MP3 / WAV / MP4**: offline audio rendering with the current sound source (built-in engines or the active VST instrument). GS Wavetable Synth cannot be rendered offline and automatically falls back to the built-in engine.
- **MP4**: GPU offscreen rendering of the complete UI frame by frame, with resolutions from 1280×720 to 3840×2160, 12 / 15 / 23.976 / 24 / 25 / 30 / 48 / 50 / 60 fps, video bitrate, optional audio track, sample rate and audio bitrate.
- **Encoders**: Built-in encoder is the default and needs no external tools — LAME for MP3, OpenH264 + FDK-AAC + MP4 muxer for MP4. If ffmpeg is detected, it appears as an optional encoder with hardware acceleration (NVENC / QSV / AMF) or CPU encoding.
- **Export Render GPU**: choose which detected GPU renders the MP4 frames (same as window / a specific GPU / compatible DX12) independently of the main window setting.
- **Export Speed**: 0.5× / 0.75× / 1× / 1.25× / 1.5× / 2×, synchronized with the main playback speed; audio, video duration and the offline UI timeline are all scaled.
- **Export dialog**: auto-fitting height, Format label, output path picker, overwrite confirmation on every Start click, optional “Auto-overwrite existing file” checkbox (off by default), progress with rendering fps / speed and remaining time, and safe cancellation (existing target files are preserved until a successful export replaces them atomically).
- **File settings**: “Auto-play after opening a file”, recent-file handling and “Toolbar buttons” visibility can be configured in Settings → File.

## MCP Server and AI Agents

- The local MCP server is **disabled by default**. Enable **Settings → Advanced → MCP → Enable MCP server**; the toggle takes effect immediately (no restart). Host, port and access token are configurable there, and the token can be regenerated. Default endpoint: `http://127.0.0.1:47650/mcp`.
- All HTTP routes (dashboard, `/api/*` and `/mcp`) require the access token via `?token=`, the `X-KWPIANO-Token` header or `Authorization: Bearer`; a missing or invalid token returns HTTP 403. Dashboard and prompt links in Settings include the token.
- Browser dashboard (status, config, logs, play panel, docs): `http://127.0.0.1:47650/?token=<token>`.
- Bilingual LLM docs: English index `GET /api/docs/en/index`, Chinese index `GET /api/docs/index` (or MCP resources `kwpiano://docs/en/index` and `kwpiano://docs/index`); the `docs_get` tool accepts `lang: "en" | "zh"`. Settings includes a copyable LLM prompt pointing at the index.
- Tools include MIDI/computer-keyboard simulation, file-drop open (`file_drop`), FPM/MIDI song transport/recording/metadata/`midi_info_get`/`midi_info_set`/`song_meta_save`, settings/theme/language, channel colors, keymap bind/edit/reset (`keymap_reset`), VST manager, export, screenshots and runtime diagnostics.
- The server is gated by the default-on Cargo feature `mcp`; build with `--no-default-features --features serde` to exclude it from the executable.

## Building from Source

### Windows

Requires a stable Rust toolchain (MSVC) and Visual Studio C++ build tools.

- Full release build (main app + 32-bit VST2 host): `powershell -NoProfile -ExecutionPolicy Bypass -File build.ps1`
- Fast development build (`fast` profile): `powershell -NoProfile -ExecutionPolicy Bypass -File build.ps1 -Fast`

Artifacts are written to `dist\`: `kwpiano-v<version>.exe`, `kwpiano-latest.exe`, `kwpiano-vst2-host32-v<version>.exe`.

### Linux

The repository includes the Linux backend and builds with Cargo (requires a Rust toolchain plus system development packages for ALSA, X11/Wayland, etc.). Use the build script to produce versioned artifacts in `dist/`:

- Full release build: `./build-linux.sh` → `dist/kwpiano-v<version>` and `dist/kwpiano-latest`
- Fast development build (`fast` profile): `./build-linux.sh --fast` → only `dist/kwpiano-latest`

Direct Cargo builds also work (`cargo build --release` / `cargo build --profile fast`), producing `target/release/kwpiano` or `target/fast/kwpiano`. The Windows 32-bit VST2 host helper is not produced on Linux.

## System Requirements

- Windows 10 / 11 (64-bit); the Linux backend requires an X11 or Wayland desktop and an ALSA / PulseAudio / PipeWire audio environment
- An audio device supporting WASAPI; ASIO output requires an ASIO driver; Linux uses ALSA / PulseAudio / PipeWire
- No external encoder is required: MP3 / MP4 export uses built-in encoders. FFmpeg (with NVENC / QSV / AMF or CPU encoding) is optional and only used if installed
- For 32-bit VST2 plugins, keep `kwpiano-vst2-host32-v*.exe` next to the main executable (Windows only). The helper version may differ from the app version: the app prefers the matching version, then falls back to any `kwpiano-vst2-host32-v*.exe` or the legacy `kwpiano-vst2-host32.exe`; other sound sources work without it
- VST plugins are third-party software and are governed by their own licenses

## Acknowledgements

- Thanks to [FreePiano](https://freepiano.tiwb.com/en/) for its keyboard playing workflow and the `.fpm` / `.map` formats.
- **Nocturne** is based on [Unsampled](https://github.com/mgth/unsampled-piano). Thanks to the Unsampled authors for their open-source physically modelled piano work.

## License

This project is licensed under the MIT License. See `LICENSE`.
