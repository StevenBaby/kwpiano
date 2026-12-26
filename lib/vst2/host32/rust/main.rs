//! 32-bit VST2 host helper process. Loads one 32-bit VST2 DLL, renders audio
//! into the shared-memory ring on a worker thread, and services control
//! commands (editor window, state save/load, shutdown) on the main thread.

use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use kwp_vst2::bridge::{
    self, BLOCK_FRAMES, CMD_CLOSE_EDITOR, CMD_LOAD_STATE, CMD_OPEN_EDITOR, CMD_QUIT,
    CMD_SAVE_STATE, CMD_START, RES_ERR, RES_INFO, RES_OK, RES_STATE, SharedMemory,
};
use kwp_vst2::editor::{Vst2EditorWindow, pump_messages};
use kwp_vst2::{Vst2Instance, Vst2Scratch};

fn reply(tag: u32, payload: &[u8]) {
    let stdout = io::stdout();
    let mut lock = stdout.lock();
    let _ = bridge::write_msg(&mut lock, tag, payload);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--probe" {
        let path = PathBuf::from(&args[2]);
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            Vst2Instance::load(&path, 48_000, BLOCK_FRAMES)
        }));
        match res {
            Ok(Ok(inst)) => {
                let info = inst.info();
                println!(
                    "instrument\t{}\t{}",
                    info.vendor.replace(['\t', '\r', '\n'], " "),
                    info.name.replace(['\t', '\r', '\n'], " ")
                );
            }
            Ok(Err(e)) if e.contains("not a VST instrument") => println!("effect\t\t"),
            _ => println!("unknown\t\t"),
        }
        return;
    }
    let mut shm_name = String::new();
    let mut ev_name = String::new();
    let mut plugin = String::new();
    let mut sample_rate = 48_000u32;
    let mut frames = BLOCK_FRAMES;
    let mut i = 1;
    while i + 1 < args.len() {
        match args[i].as_str() {
            "--shm" => shm_name = args[i + 1].clone(),
            "--event" => ev_name = args[i + 1].clone(),
            "--plugin" => plugin = args[i + 1].clone(),
            "--sr" => sample_rate = args[i + 1].parse().unwrap_or(48_000),
            "--frames" => frames = args[i + 1].parse().unwrap_or(BLOCK_FRAMES),
            _ => {}
        }
        i += 2;
    }
    if frames != BLOCK_FRAMES {
        bridge::log_worker(&format!(
            "unsupported frame size {frames}, using {BLOCK_FRAMES}"
        ));
    }
    if shm_name.is_empty() || plugin.is_empty() {
        let _ = writeln!(
            io::stderr(),
            "usage: --shm <name> --event <name> --plugin <dll>"
        );
        std::process::exit(2);
    }
    let shm = match SharedMemory::open(&shm_name, &ev_name) {
        Ok(s) => s,
        Err(e) => {
            bridge::log_worker(&format!("open shm failed: {e}"));
            std::process::exit(3);
        }
    };
    shm.set_worker_alive(true);
    shm.set_sample_rate(sample_rate);
    let inst = match Vst2Instance::load(&PathBuf::from(&plugin), sample_rate, BLOCK_FRAMES) {
        Ok(i) => i,
        Err(e) => {
            bridge::log_worker(&format!("load failed: {e}"));
            reply(RES_ERR, e.as_bytes());
            std::process::exit(1);
        }
    };
    bridge::log_worker(&format!(
        "loaded {} by {} ({} in / {} out, editor={})",
        inst.info().name,
        inst.info().vendor,
        inst.info().inputs,
        inst.info().outputs,
        inst.info().has_editor
    ));
    reply(RES_INFO, &bridge::encode_info(inst.info()));

    // stdin reader thread -> channel (keeps main thread free for the editor
    // message pump and effEditIdle calls).
    let (tx, rx) = mpsc::channel::<(u32, Vec<u8>)>();
    std::thread::spawn(move || {
        let stdin = io::stdin();
        let mut lock = stdin.lock();
        loop {
            match bridge::read_msg(&mut lock) {
                Ok(msg) => {
                    if tx.send(msg).is_err() {
                        break;
                    }
                }
                Err(_) => {
                    // EOF: parent went away -> ask main loop to quit.
                    let _ = tx.send((0, Vec::new()));
                    break;
                }
            }
        }
    });

    let stop = Arc::new(AtomicBool::new(false));
    let mut audio_thread: Option<std::thread::JoinHandle<()>> = None;
    let mut editor: Option<Vst2EditorWindow> = None;
    let mut quit = false;
    let mut last_tick = Instant::now();
    while !quit {
        pump_messages();
        if let Some(win) = editor.as_mut() {
            win.tick();
            if win.closed_by_user() || !win.is_open() {
                win.close();
                editor = None;
                shm.set_editor_open(false);
                bridge::log_worker("editor closed by user");
            }
        }
        while let Ok((tag, payload)) = rx.try_recv() {
            match tag {
                CMD_START => {
                    if audio_thread.is_none() {
                        let inst2 = inst.clone();
                        let shm2 = shm.clone();
                        let stop2 = stop.clone();
                        audio_thread = Some(std::thread::spawn(move || {
                            audio_loop(inst2, shm2, stop2);
                        }));
                    }
                    reply(RES_OK, &[]);
                }
                CMD_OPEN_EDITOR => {
                    if editor.is_some() {
                        reply(RES_OK, &[]);
                    } else {
                        match inst.open_editor() {
                            Ok(win) => {
                                shm.set_editor_open(true);
                                editor = Some(win);
                                bridge::log_worker("editor opened");
                                reply(RES_OK, &[]);
                            }
                            Err(e) => {
                                bridge::log_worker(&format!("open editor failed: {e}"));
                                reply(RES_ERR, e.as_bytes());
                            }
                        }
                    }
                }
                CMD_CLOSE_EDITOR => {
                    if let Some(mut win) = editor.take() {
                        win.close();
                    }
                    shm.set_editor_open(false);
                    reply(RES_OK, &[]);
                }
                CMD_SAVE_STATE => match inst.save_state() {
                    Ok(blob) => reply(RES_STATE, &blob),
                    Err(e) => reply(RES_ERR, e.as_bytes()),
                },
                CMD_LOAD_STATE => match inst.load_state(&payload) {
                    Ok(()) => reply(RES_OK, &[]),
                    Err(e) => reply(RES_ERR, e.as_bytes()),
                },
                CMD_QUIT | 0 => {
                    quit = true;
                }
                other => {
                    bridge::log_worker(&format!("unknown command {other}"));
                    reply(RES_ERR, b"unknown command");
                }
            }
        }
        if last_tick.elapsed() >= Duration::from_millis(8) {
            last_tick = Instant::now();
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    if let Some(mut win) = editor.take() {
        win.close();
    }
    shm.set_editor_open(false);
    stop.store(true, Ordering::Release);
    shm.signal_space();
    if let Some(t) = audio_thread.take() {
        let _ = t.join();
    }
    drop(inst);
    shm.set_worker_alive(false);
    bridge::log_worker("worker exiting");
}

fn audio_loop(inst: Arc<Vst2Instance>, shm: Arc<SharedMemory>, stop: Arc<AtomicBool>) {
    let mut scratch = Vst2Scratch::default();
    let mut block = [0.0f32; BLOCK_FRAMES * 2];
    let mut events = [[0u8; 3]; 128];
    while !stop.load(Ordering::Relaxed) {
        if !shm.worker_write_available() {
            shm.wait_space(15);
            continue;
        }
        let n = shm.worker_drain_events(&mut events);
        if let Err(e) = inst.process(&mut scratch, &mut block, BLOCK_FRAMES, &events[..n]) {
            bridge::log_worker(&format!("process failed: {e}"));
            block.fill(0.0);
        }
        shm.worker_push_block(&block);
    }
}
