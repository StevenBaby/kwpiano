use super::*;

/// Default no-op for non-Windows targets (the app only ships on Windows).
#[cfg(not(windows))]
#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    _shared: Arc<SynthShared>,
    _ctx: egui::Context,
    _state: Arc<PlayState>,
    _enabled: Arc<AtomicBool>,
    _background_play: Arc<AtomicBool>,
    _block_system_hotkeys: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    _pressed: Arc<PressedKeys>,
    _tx: Sender<KeyAction>,
    _keymap: KeyMap,
    _map_rx: Receiver<KeyMap>,
) {
    while !stop.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    shared: Arc<SynthShared>,
    ctx: egui::Context,
    state: Arc<PlayState>,
    enabled: Arc<AtomicBool>,
    background_play: Arc<AtomicBool>,
    block_system_hotkeys: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    pressed: Arc<PressedKeys>,
    tx: Sender<KeyAction>,
    mut keymap: KeyMap,
    map_rx: Receiver<KeyMap>,
) {
    use win::*;

    // 1 ms Sleep granularity for this process + Pro Audio scheduling class.
    unsafe {
        timeBeginPeriod(1);
    }
    crate::audio::ensure_pro_audio_thread();

    // The low-level hook is installed on the UI thread by main.rs / kwpiano::new;
    // this thread only reads its Enter state through globals.
    // Raw keyboard device tracking is only needed while MIDI IN logging is on,
    // and must be off while system-hotkey blocking is enabled (raw keyboard
    // registration suppresses low-level hook callbacks while we are focused).
    let mut raw_kbd: Option<raw_input::RawKeyboards> = None;

    let mut tables = Tables::build(&keymap);
    let mut down_state: Vec<bool> = vec![false; tables.watch.len()];

    let pid = unsafe { GetCurrentProcessId() };
    let mut held: Vec<(u16, u8, i8)> = Vec::with_capacity(16); // (vk, sounding note, input channel)
    let mut note_refs = [0u16; 128]; // several keys can share one note
    let mut sustain_held = false;
    let mut sustain_vk: Option<u16> = None;
    let mut last_manual_sustain = false;
    let mut last_manual_was_mouse = false;
    let mut last_sustain_sent = state.sustain_latched();
    let mut foreground = false;
    let epoch = Instant::now();
    let mut last_wake_ms: i64 = -1;

    // Repaint scheduling: coalesce fast note bursts (one wake per ~4 ms). The
    // immediate repaint is paced by vsync; the delayed 16 ms wake covers the
    // case where the audio thread had not consumed the note yet when the first
    // frame was painted (so the piano highlight shows up one frame later).
    let mut wake = |ctx: &egui::Context| {
        let now = epoch.elapsed().as_millis() as i64;
        if now - last_wake_ms >= 4 {
            last_wake_ms = now;
            ctx.request_repaint();
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    };

    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let block_setting_now = block_system_hotkeys.load(Ordering::Relaxed);
        let want_raw_kbd = crate::midi::midi_log_in_enabled() && !block_setting_now;
        if want_raw_kbd && raw_kbd.is_none() {
            raw_kbd = raw_input::RawKeyboards::open();
            if raw_kbd.is_none() {
                crate::log::log(
                    "raw keyboard device tracking unavailable; using generic PC keyboard",
                );
            }
        } else if !want_raw_kbd && raw_kbd.is_some() {
            raw_kbd = None;
            crate::keys::unregister_raw_keyboard_input();
        }
        if let Some(r) = raw_kbd.as_mut() {
            r.poll();
        }
        // Hot-swap the keymap when the user picks another one.
        if let Ok(new_map) = map_rx.try_recv() {
            // Drain any newer map, keep the latest one.
            let mut newest = new_map;
            while let Ok(m) = map_rx.try_recv() {
                newest = m;
            }
            release_all(&shared, &mut held, &mut note_refs);
            pressed.clear();
            sustain_held = false;
            keymap = newest;
            state.set_velocities(keymap.base_vel);
            tables = Tables::build(&keymap);
            down_state = vec![false; tables.watch.len()];
            let _ = tx.send(KeyAction::StateChanged);
            crate::log::log(format!("keymap: {}", keymap.name));
            wake(&ctx);
        }

        let fg = app_is_foreground(pid);
        let bg_play = background_play.load(Ordering::Relaxed);
        let active =
            (fg || bg_play) && enabled.load(Ordering::Relaxed) && !crate::song::input_locked();
        // Foreground: block system shortcut combinations (Win, Alt+Tab,
        // Ctrl+Esc, Alt+F4, …) while normal keys still reach the app.
        // Background: block only the Windows keys globally while the setting
        // stays on so the Start menu cannot open or steal focus.
        let block_setting = block_system_hotkeys.load(Ordering::Relaxed);
        hook::set_block(block_setting && fg, block_setting);
        if fg != foreground {
            foreground = fg;
            if !fg && !bg_play && (!held.is_empty() || sustain_held) {
                // Window lost focus: release everything we were holding (a
                // latched Sustain switch stays on until toggled off).
                release_all(&shared, &mut held, &mut note_refs);
                pressed.clear();
                sustain_held = false;
                wake(&ctx);
            }
        }
        if !active {
            if !held.is_empty() {
                release_all(&shared, &mut held, &mut note_refs);
            }
            pressed.clear();
            sustain_held = false;
        }

        // Ctrl / Alt held → leave the keys alone (Ctrl+, opens settings etc.).
        let blocked = key_down(VK_LCONTROL)
            || key_down(VK_RCONTROL)
            || key_down(0x12) // VK_MENU (generic Alt)
            || key_down(VK_LMENU)
            || key_down(VK_RMENU);

        // Physical key highlights for every computer-keyboard key, mapped or
        // not. Poll the full virtual-key range so blank/unmapped keycaps still
        // animate while the keyboard is active.
        let mut new_mask = [0u64; 4];
        if active {
            for vk in 8u16..=254 {
                let down = if hook::is_installed() && raw_kbd.is_none() {
                    hook::enter_state(vk).unwrap_or_else(|| key_down(vk))
                } else {
                    key_down(vk)
                };
                if down {
                    new_mask[(vk >> 6) as usize & 3] |= 1u64 << (vk & 63);
                }
            }
        }
        if new_mask != pressed.mask() {
            pressed.replace(new_mask);
            wake(&ctx);
        }

        for i in 0..tables.watch.len() {
            let vk = tables.watch[i];
            // Enter states come from the low-level hook, except while raw
            // keyboard input is registered (it suppresses hook callbacks).
            let down = if hook::is_installed() && raw_kbd.is_none() {
                hook::enter_state(vk).unwrap_or_else(|| key_down(vk))
            } else {
                key_down(vk)
            };
            let was = down_state[i];
            if down == was {
                continue;
            }
            down_state[i] = down;
            if !active {
                // Track state silently while inactive so refocusing does not
                // fire stale key edges.
                continue;
            }
            if down {
                if blocked {
                    continue;
                }
                if let Some(f) = tables.func[vk as usize] {
                    match f.kind {
                        FuncKind::Sustain => {
                            sustain_held = true;
                            sustain_vk = Some(vk);
                        }
                        FuncKind::SustainSwitch => {
                            state.set_sustain_latch(!state.sustain_latched());
                            let _ = tx.send(KeyAction::StateChanged);
                            wake(&ctx);
                        }
                        FuncKind::KeyUp | FuncKind::KeyDown => {
                            let delta = if f.kind == FuncKind::KeyUp {
                                f.step
                            } else {
                                -f.step
                            };
                            if state.adjust_key(delta) {
                                let _ = tx.send(KeyAction::StateChanged);
                                wake(&ctx);
                            }
                        }
                        FuncKind::OctUp | FuncKind::OctDown => {
                            let delta = if f.kind == FuncKind::OctUp {
                                f.step
                            } else {
                                -f.step
                            };
                            if state.adjust_octave(f.ch as usize, delta) {
                                let _ = tx.send(KeyAction::StateChanged);
                                wake(&ctx);
                            }
                        }
                        FuncKind::VelUp | FuncKind::VelDown => {
                            let delta = if f.kind == FuncKind::VelUp {
                                f.step
                            } else {
                                -f.step
                            };
                            if state.adjust_velocity(f.ch as usize, delta) {
                                let _ = tx.send(KeyAction::StateChanged);
                                wake(&ctx);
                            }
                        }
                        FuncKind::GroupUp | FuncKind::GroupDown => {
                            let delta = if f.kind == FuncKind::GroupUp {
                                f.step
                            } else {
                                -f.step
                            };
                            if state.adjust_group(delta) {
                                let _ = tx.send(KeyAction::StateChanged);
                                wake(&ctx);
                            }
                        }
                        FuncKind::GroupSet => {
                            if state.set_group(f.step.max(0) as usize) {
                                let _ = tx.send(KeyAction::StateChanged);
                                wake(&ctx);
                            }
                        }
                        FuncKind::Play => {
                            let _ = tx.send(KeyAction::SongPlay);
                            wake(&ctx);
                        }
                        FuncKind::Pause => {
                            let _ = tx.send(KeyAction::SongPause);
                            wake(&ctx);
                        }
                        FuncKind::Record => {
                            let _ = tx.send(KeyAction::SongRecord);
                            wake(&ctx);
                        }
                        FuncKind::Stop => {
                            let _ = tx.send(KeyAction::SongStop);
                            wake(&ctx);
                        }
                        FuncKind::PlayPause => {
                            let _ = tx.send(KeyAction::SongPlayPause);
                            wake(&ctx);
                        }
                        FuncKind::RecordStop => {
                            let _ = tx.send(KeyAction::SongRecordStop);
                            wake(&ctx);
                        }
                    }
                } else if let Some((off, ch)) = tables.note[vk as usize] {
                    let ch = state.map_channel(ch);
                    let ch_id = if ch == 0 {
                        crate::synth::channel_notes::LEFT_HAND_CHANNEL
                    } else {
                        crate::synth::channel_notes::RIGHT_HAND_CHANNEL
                    };
                    let key_code = state.key_sig();
                    let key_semi = match key_code.rem_euclid(15) {
                        12 => 1,  // C#
                        13 => 11, // Cb
                        14 => 6,  // Gb
                        v if v < 12 => v,
                        _ => 0,
                    };
                    let n = 60 + state.octave(ch) * 12 + off + key_semi;
                    if !(NOTE_MIN as i32..=NOTE_MAX as i32).contains(&n) {
                        continue;
                    }
                    let n = n as u8;
                    let vel = state.velocity(ch).clamp(1, 127) as u8;
                    crate::synth::channel_notes::note_on(ch_id, n);
                    if note_refs[n as usize] == 0 {
                        let msg = SynthMsg::NoteOn { note: n, vel };
                        if crate::midi::midi_log_in_enabled() {
                            let src = raw_kbd
                                .as_ref()
                                .and_then(|r| r.device_for_vk(vk))
                                .unwrap_or("PC keyboard");
                            crate::midi::log_input_msg(src, msg, None, None);
                        }
                        shared.send(msg);
                    }
                    note_refs[n as usize] += 1;
                    held.push((vk, n, ch_id));
                    wake(&ctx);
                }
            } else {
                if let Some(f) = tables.func[vk as usize] {
                    if f.kind == FuncKind::Sustain {
                        sustain_held = false;
                    }
                } else if let Some(pos) = held.iter().position(|&(v, _, _)| v == vk) {
                    let (_, n, ch) = held.swap_remove(pos);
                    crate::synth::channel_notes::note_off(ch, n);
                    note_refs[n as usize] = note_refs[n as usize].saturating_sub(1);
                    if note_refs[n as usize] == 0 {
                        let msg = SynthMsg::NoteOff { note: n };
                        if crate::midi::midi_log_in_enabled() {
                            let src = raw_kbd
                                .as_ref()
                                .and_then(|r| r.device_for_vk(vk))
                                .unwrap_or("PC keyboard");
                            crate::midi::log_input_msg(src, msg, None, None);
                        }
                        shared.send(msg);
                        wake(&ctx);
                    }
                }
            }
        }
        // Effective pedal = physical Esc key (this thread) OR the footer
        // Sustain latch OR the mouse-held Esc keycap. Send only on change.
        let manual = sustain_held || state.mouse_sustain();
        let mouse_sustain = state.mouse_sustain() && !sustain_held;
        let manual_src = if mouse_sustain || (last_manual_was_mouse && !manual) {
            "PC mouse"
        } else if sustain_held || last_manual_sustain {
            raw_kbd
                .as_ref()
                .and_then(|r| sustain_vk.and_then(|vk| r.device_for_vk(vk)))
                .unwrap_or("PC keyboard")
        } else {
            "PC keyboard"
        };
        if last_manual_sustain && !manual && state.sustain_latched() {
            // Piano/MIDI sustain was lifted while the footer master latch is
            // on: flash the locked Sustain button briefly and log the attempt.
            shared.pulse_sustain_off();
            crate::midi::log_input_msg(
                manual_src,
                SynthMsg::Sustain(false),
                None,
                Some("off (locked)"),
            );
            wake(&ctx);
        }
        if manual {
            last_manual_was_mouse = mouse_sustain;
        }
        last_manual_sustain = manual;
        let eff = manual || state.sustain_latched();
        if eff != last_sustain_sent {
            last_sustain_sent = eff;
            crate::midi::log_input_msg(manual_src, SynthMsg::Sustain(eff), None, None);
            shared.send(SynthMsg::Sustain(eff));
            wake(&ctx);
        }
        thread::sleep(Duration::from_millis(if fg { 1 } else { 4 }));
    }
    hook::set_block(false, false);
    release_all(&shared, &mut held, &mut note_refs);
    pressed.clear();
    if last_sustain_sent {
        shared.send(SynthMsg::Sustain(false));
    }
}

/// Send NoteOff for every note held by the keyboard thread (reference counted).
#[cfg(windows)]
fn release_all(shared: &SynthShared, held: &mut Vec<(u16, u8, i8)>, note_refs: &mut [u16; 128]) {
    for (_, n, ch) in held.drain(..) {
        crate::synth::channel_notes::note_off(ch, n);
        note_refs[n as usize] = note_refs[n as usize].saturating_sub(1);
    }
    for (n, count) in note_refs.iter_mut().enumerate() {
        if *count > 0 {
            *count = 0;
            shared.send(SynthMsg::NoteOff { note: n as u8 });
        }
    }
}
