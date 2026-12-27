# kwpiano

English | [简体中文](README-zh.md)

kwpiano is a Windows piano performance and practice tool: open it and play. It supports computer keyboards, MIDI keyboards and mouse input, includes built-in physically modelled pianos, and can also load VST plugins and system sound sources.

![screenshots1](./assets/screenshots/screenshots1.png)

## Highlights

- **Play immediately**: fresh installs start with Nocturne · Concert Grand, a physically modelled grand piano.
- **Multiple ways to play**: computer keyboard, MIDI keyboard, on-screen keycaps, and the 88-key piano (click or drag-glissando with the mouse).
- **Two built-in engines**:
  - **Nocturne**: physically modelled grand piano with factory sounds Concert Grand, Studio Grand and Warm Grand, plus 11 tone macros (brightness, touch, sustain, resonance, lid, space, etc.).
  - **Prelude**: lightweight synth engine with grand piano, upright piano, electric piano, marimba, music box, organ, strings, pad, lead and more.
- **User engine models**: in the Prelude / Nocturne engine windows you can save tuned sounds as custom engines, and load, save, save as or clear them.
- **VST instrument support**: VST3, 64-bit VST2 and 32-bit VST2 instruments, with a built-in plugin manager, plugin editors, and automatic plugin state saving/restoring.
- **System sound source**: Microsoft GS Wavetable Synth.
- **Flexible key mapping**: 104-key and 61-key computer-keyboard layouts with left/right hand zones; import kwpiano `.map` mappings (FreePiano-compatible format) and visually edit key bindings, channels, velocity, octave, key signature and special functions.
- **Song playback and recording**: play FreePiano `.fpm` and Standard MIDI `.mid` / `.midi` files; record and save as `.fpm`; includes progress bar, pause/resume, seek, loop playback, recent files and close file.
- **Friendly interface**: dark/light themes, Chinese/English switching, adjustable graphics quality, active-note fade time, Sustain button blink hint, window-state memory, and minimize to tray.
- **Low-latency audio**: WASAPI shared mode, WASAPI exclusive mode and ASIO output.
- **Portable**: settings, keymaps, user engines, song folder and logs live next to the executable by default; when the program folder is not writable, `%APPDATA%\kwpiano` is used automatically.

## Quick Start

1. Run `dist\kwpiano-latest.exe`.
2. Play directly with your computer keyboard, MIDI keyboard or mouse; the on-screen piano keys and keycaps light up in real time.
3. Right-click the main window, or press `Ctrl+,` to open Settings and choose audio output, MIDI input, sound source, keyboard layout, language and interface options.
4. Use the transport buttons in the top bar to open files, record, play/pause, stop and toggle loop playback; `.fpm`, `.mid` and `.midi` are supported.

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

- **Top status bar**: shows the current sound source, MIDI input, volume and theme switch.
- **Performance card**: shows the last note, held notes and chord, L/R level meters, voice count and sustain state.
- **Computer keyboard layout**: 104-key full size or 61-key compact layout; keycaps show note names or numbered solfège; only actually pressed keys light up.
- **88-key piano**: 2D flat and 3D top-down views; keys light up by pitch, and notes held by sustain fade out smoothly after release.
- **Bottom status bar**: quickly switch solfège mode, key signature, left/right velocity, left/right octave and Sustain latch.

## Sounds and Engines

- **Nocturne** is based on the open-source [Unsampled](https://github.com/mgth/unsampled-piano) piano project (see the upstream repository for its license).
- The top bar **Sound** menu switches between built-in engines, the system sound source and VST plugins.
- The right-click **Sound** menu or Settings lets you open:
  - **Prelude Engine Settings**
  - **Nocturne Engine Settings**
- The Prelude / Nocturne windows support loading, saving, saving as and clearing user engine models; user models are stored in the program folder's `engine` directory.
- The VST plugin manager scans standard VST3/VST2 folders, supports custom scan folders, search and collapsible grouping, and can open plugin editors.

## Song Playback and Recording

- Open `.fpm`, `.mid` or `.midi` files to play them.
- Recordings are saved as `.fpm` and can be played directly next launch.
- Supports pause/resume, drag-to-seek progress, loop playback and remembering the last opened folder.
- The File menu keeps recent playback and close file shortcuts.

## System Requirements

- Windows 10 / 11 (64-bit)
- An audio device supporting WASAPI; ASIO output requires an ASIO driver
- For 32-bit VST2 plugins, keep `kwpiano-vst2-host32-v*.exe` next to the main executable; other sound sources work without it
- VST plugins are third-party software and are governed by their own licenses

## Acknowledgements

- Thanks to [FreePiano](https://freepiano.tiwb.com/en/) for its keyboard playing workflow and the `.fpm` / `.map` formats.
- **Nocturne** is based on [Unsampled](https://github.com/mgth/unsampled-piano). Thanks to the Unsampled authors for their open-source physically modelled piano work.

## License

This project is licensed under the MIT License. See `LICENSE`.
