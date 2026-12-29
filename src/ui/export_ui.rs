use super::*;
use crate::export::{
    ExportEncoder, ExportEngineConfig, ExportFormat, ExportGpu, ExportMsg, ExportRenderGpu,
    ExportSettings,
};

const RESOLUTIONS: [(u32, u32); 4] = [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)];

fn format_label(f: ExportFormat) -> &'static str {
    match f {
        ExportFormat::Mp3 => "MP3",
        ExportFormat::Wav => "WAV",
        ExportFormat::Mp4 => "MP4",
        ExportFormat::Midi => "MIDI",
    }
}

fn gpu_label(g: ExportGpu, lang: UiLang) -> &'static str {
    match g {
        ExportGpu::Auto => lang.pick(
            "自动（优先硬件，不可用时 CPU）",
            "Auto (hardware first, CPU fallback)",
        ),
        ExportGpu::Off => lang.pick("关闭（仅 CPU）", "Off (CPU only)"),
        ExportGpu::NvidiaNvenc => "NVIDIA NVENC",
        ExportGpu::IntelQsv => "Intel Quick Sync",
        ExportGpu::AmdAmf => "AMD AMF",
    }
}

fn encoder_label(e: ExportEncoder, lang: UiLang) -> &'static str {
    match e {
        ExportEncoder::Builtin => lang.pick("内置（OpenH264 + AAC）", "Built-in (OpenH264 + AAC)"),
        ExportEncoder::FFmpeg => "FFmpeg",
    }
}

fn export_render_gpu_label(g: &ExportRenderGpu, lang: UiLang) -> String {
    match g {
        ExportRenderGpu::MainWindow => lang.pick("跟随主窗口", "Same as window").to_string(),
        ExportRenderGpu::Dx12Auto => format!(
            "{} ({})",
            lang.pick("兼容模式", "Compatible"),
            crate::os::wgpu::wgpu_backend_name()
        ),
        ExportRenderGpu::Adapter(name) => name.clone(),
    }
}

fn normalize_export_path(path: &str, format: ExportFormat) -> String {
    let p = PathBuf::from(path.trim());
    p.with_extension(format.key()).to_string_lossy().to_string()
}

fn open_in_file_manager(path: &Path) {
    let dir = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    };
    let dir = if dir.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        dir
    };
    crate::os::shell::open_dir(&dir);
}

impl kwp {
    pub(super) fn open_export_dialog(&mut self) {
        let Some((source, title, _)) = crate::song::last_song() else {
            crate::log::log("export: no song loaded");
            return;
        };
        let format = ExportFormat::Mp3;
        let output = source
            .with_extension(format.key())
            .to_string_lossy()
            .to_string();
        let sample_rate = self.audio.sample_rate.max(48_000);
        self.export_dialog = Some(ExportDialogState {
            source,
            title,
            format,
            output,
            sample_rate: [44_100u32, 48_000, 96_000]
                .into_iter()
                .find(|r| *r == sample_rate)
                .unwrap_or(48_000),
            wav_bits: 24,
            mp3_kbps: 320,
            mp4_res_idx: 1,
            mp4_fps_num: 30,
            mp4_fps_den: 1,
            mp4_video_mbps: 8,
            mp4_audio_kbps: 256,
            mp4_export_audio: true,
            playback_speed: crate::song::playback_speed().clamp(0.25, 4.0),
            overwrite_existing: false,
            encoder: ExportEncoder::Builtin,
            export_render_gpu: ExportRenderGpu::MainWindow,
            gpu: ExportGpu::Auto,
            midi_ppqn: 480,
            progress: 0.0,
            status: String::new(),
            running: false,
            error: None,
            done: None,
            started_at: None,
            center: true,
            auto_h: 0.0,
        });
    }

    pub(super) fn start_export_from_dialog(&mut self) {
        let Some(dlg) = self.export_dialog.clone() else {
            return;
        };
        let mut path_str = dlg.output.trim().to_string();
        if path_str.is_empty() {
            if let Some(d) = self.export_dialog.as_mut() {
                d.error = Some(
                    self.lang
                        .pick("请选择输出文件", "Choose an output file")
                        .to_string(),
                );
            }
            return;
        }
        path_str = normalize_export_path(&path_str, dlg.format);
        let output_exists = Path::new(&path_str).exists();
        crate::log::log(format!(
            "export: start clicked · format={} · output={} · exists={output_exists}",
            dlg.format.key(),
            path_str
        ));
        if output_exists && !dlg.overwrite_existing {
            let res = rfd::MessageDialog::new()
                .set_title(self.lang.pick("确认覆盖", "Confirm overwrite"))
                .set_description(format!(
                    "{}\n{}",
                    self.lang.pick(
                        "输出文件已存在，是否覆盖？",
                        "The output file already exists. Overwrite it?"
                    ),
                    path_str
                ))
                .set_level(rfd::MessageLevel::Warning)
                .set_buttons(rfd::MessageButtons::YesNo)
                .show();
            if res != rfd::MessageDialogResult::Yes {
                crate::log::log("export: overwrite cancelled by user");
                return;
            }
        }
        if let Some(parent) = Path::new(&path_str).parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        let (w, h) = RESOLUTIONS[dlg.mp4_res_idx.min(RESOLUTIONS.len() - 1)];
        let source_kind = if self.source_vst {
            crate::export::ExportSourceKind::Vst
        } else if self.source_gs {
            crate::export::ExportSourceKind::Gs
        } else {
            crate::export::ExportSourceKind::Synth
        };
        let vst = if source_kind == crate::export::ExportSourceKind::Vst {
            self.shared.vst.instance().map(|inst| {
                let state = inst.state_blob().ok();
                crate::export::ExportVstConfig {
                    path: inst.path().to_path_buf(),
                    state,
                }
            })
        } else {
            None
        };
        let engine = ExportEngineConfig {
            builtin_engine: self.builtin_engine,
            preset: self.preset,
            prelude_params: self.shared.prelude_params(),
            prelude_patch: self.shared.prelude_patch(self.preset),
            nocturne_model: self.active_nocturne_model(),
            a4: self.engine_a4,
            temperament: self.engine_temperament,
            master: self.shared.master(),
            reverb: self.shared.reverb_scale(),
        };
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let pid = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let voice_timeline =
            std::sync::Arc::new(std::sync::Mutex::new(crate::export::VoiceTimeline {
                fps: (dlg.mp4_fps_num as f64 / dlg.mp4_fps_den.max(1) as f64).round() as u32,
                voices: Vec::new(),
                voice_cap: 0,
            }));
        // Capture current live keyboard state (key signature, L/R velocities,
        // octaves, hand mapping, keymap) so exports reflect playback-time edits.
        let live_keys = Some(crate::keys::LiveKeySnapshot::build(
            &self.keymap,
            self.kbd.key_sig(),
            [self.kbd.octave(0), self.kbd.octave(1)],
            [self.kbd.velocity(0), self.kbd.velocity(1)],
            self.kbd.hand_channels(),
        ));
        let settings = ExportSettings {
            source: dlg.source.clone(),
            title: dlg.title.clone(),
            format: dlg.format,
            output: PathBuf::from(path_str),
            sample_rate: dlg.sample_rate,
            wav_bits: dlg.wav_bits,
            mp3_kbps: dlg.mp3_kbps,
            mp4_width: w,
            mp4_height: h,
            mp4_fps_num: dlg.mp4_fps_num,
            mp4_fps_den: dlg.mp4_fps_den,
            mp4_video_mbps: dlg.mp4_video_mbps,
            mp4_audio_kbps: dlg.mp4_audio_kbps,
            mp4_export_audio: dlg.mp4_export_audio,
            playback_speed: dlg.playback_speed.clamp(0.25, 4.0),
            encoder: dlg.encoder,
            export_render_gpu: dlg.export_render_gpu.clone(),
            gpu: dlg.gpu,
            midi_ppqn: dlg.midi_ppqn,
            source_kind,
            vst,
            engine,
            cancel: cancel.clone(),
            ffmpeg_pid: pid.clone(),
            voice_timeline,
            live_keys,
            english: matches!(self.lang, UiLang::En),
        };
        let (video_tx, video_rx) = if dlg.format == ExportFormat::Mp4 {
            let (vtx, vrx) = std::sync::mpsc::sync_channel(6);
            (Some(vtx), Some(vrx))
        } else {
            (None, None)
        };
        self.export_video_tx = video_tx;
        self.export_cancel = Some(cancel);
        self.export_ffmpeg_pid = pid;
        let (tx, rx) = std::sync::mpsc::channel();
        self.export_rx = Some(rx);
        crate::export::start_export(settings, video_rx, tx);
        if let Some(d) = self.export_dialog.as_mut() {
            d.running = true;
            d.started_at = Some(std::time::Instant::now());
            d.progress = 0.0;
            d.status = self.lang.pick("准备导出…", "Preparing export…").to_string();
            d.error = None;
            d.done = None;
            d.output = normalize_export_path(&dlg.output, dlg.format);
        }
    }

    pub(super) fn export_dialog_window(&mut self, ctx: &egui::Context) {
        // Drain background export messages.
        let mut msgs = Vec::new();
        if let Some(rx) = self.export_rx.as_ref() {
            while let Ok(m) = rx.try_recv() {
                msgs.push(m);
            }
        }
        let mut finished = false;
        for m in msgs {
            if let Some(d) = self.export_dialog.as_mut() {
                match m {
                    ExportMsg::Progress(p, s) => {
                        d.progress = p;
                        d.status = s;
                    }
                    ExportMsg::StartVideo {
                        fps_num,
                        fps_den,
                        render_frames,
                        width,
                        height,
                        voice_timeline,
                        render_device,
                        playback_speed,
                        live_keys,
                    } => {
                        let src = d.source.clone();
                        let tx = self.export_video_tx.take();
                        match (
                            tx,
                            crate::song::begin_offline_playback(
                                &src,
                                &self.shared,
                                playback_speed,
                                live_keys,
                            ),
                        ) {
                            (Some(vtx), Ok(_)) => {
                                egui::Popup::close_all(ctx);
                                let (win_w, win_h) = ctx.input(|i| {
                                    i.viewport()
                                        .inner_rect
                                        .map(|r| (r.width(), r.height()))
                                        .unwrap_or((1240.0, 780.0))
                                });
                                self.offline_video = Some(OfflineVideoRender {
                                    fps_num: fps_num.max(1),
                                    fps_den: fps_den.max(1),
                                    total_frames: render_frames,
                                    next_frame: 0,
                                    tx: vtx,
                                    aborted: std::sync::Arc::new(
                                        std::sync::atomic::AtomicBool::new(false),
                                    ),
                                    virtual_dt: fps_den.max(1) as f32 / fps_num.max(1) as f32,
                                    started: std::time::Instant::now(),
                                    capture_w: width,
                                    capture_h: height,
                                    window_logical: (win_w, win_h),
                                    voice_timeline,
                                    render_device,
                                    wait_frames: 3,
                                    last_viewport: None,
                                });
                                d.progress = 0.88;
                                d.status = self
                                    .lang
                                    .pick("正在离线渲染画面…", "Rendering frames offline…")
                                    .to_string();
                                ctx.request_repaint();
                            }
                            (_, Err(e)) => {
                                d.error = Some(e);
                            }
                            (None, _) => {
                                d.error = Some("missing video frame channel".to_string());
                            }
                        }
                    }
                    ExportMsg::Cancelled => {
                        d.running = false;
                        d.started_at = None;
                        d.progress = 0.0;
                        d.status = self.lang.pick("已取消", "Cancelled").to_string();
                        d.error = None;
                        d.done = None;
                        finished = true;
                    }
                    ExportMsg::Done(res) => {
                        d.running = false;
                        d.progress = 1.0;
                        match res {
                            Ok(p) => {
                                d.status =
                                    self.lang.pick("导出完成", "Export complete").to_string();
                                d.done = Some(p.to_string_lossy().to_string());
                                d.error = None;
                            }
                            Err(e) => {
                                d.status = self.lang.pick("导出失败", "Export failed").to_string();
                                d.error = Some(e);
                                d.done = None;
                            }
                        }
                        d.started_at = None;
                        finished = true;
                    }
                }
            }
        }
        if finished {
            self.export_rx = None;
            if self.offline_video.is_some() {
                self.stop_offline_video();
            }
            self.export_video_tx = None;
            self.export_cancel = None;
        }
        if self.export_dialog.is_none() {
            return;
        }
        crate::probe::window_tick("export");
        if self.export_rx.is_none() {
            if let Some(d) = self.export_dialog.as_mut() {
                d.running = false;
            }
        }
        if self.poll_gpu_cache(ctx) {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
        // Keep the export Speed selector in sync with the main transport
        // playback speed.
        if let Some(d) = self.export_dialog.as_mut()
            && !d.running
        {
            d.playback_speed = crate::song::playback_speed().clamp(0.25, 4.0);
        }
        let gpu_list = self.gpu_cache.clone().unwrap_or_default();

        let mut dlg = self.export_dialog.clone().unwrap();
        let lang = self.lang;
        let s = self.dialog_scale();
        let w = 520.0f32 * s;
        let initial_h = match dlg.format {
            ExportFormat::Midi => 250.0 * s,
            ExportFormat::Mp3 | ExportFormat::Wav => 320.0 * s,
            ExportFormat::Mp4 => 560.0 * s,
        };
        let h = if dlg.auto_h >= 180.0 {
            dlg.auto_h * s
        } else {
            initial_h
        };

        let viewport_id = egui::ViewportId::from_hash_of("kwpiano-export-dialog");
        let mut builder = egui::ViewportBuilder::default()
            .with_title(lang.pick("导出", "Export"))
            .with_icon(app_icon())
            .with_transparent(false)
            .with_resizable(false)
            .with_maximize_button(false)
            .with_inner_size([w, h])
            .with_min_inner_size([460.0 * s, 220.0 * s]);
        if dlg.center {
            dlg.center = false;
            if let Some(pos) = centered_viewport_pos(ctx, w, h) {
                builder = builder.with_position(pos);
            }
        }
        let mut close_requested = false;
        let mut start_requested = false;
        let mut cancel_export_requested = false;
        let mut open_folder_requested: Option<PathBuf> = None;
        let mut cancel = false;
        let mut measured_h = h;
        let ffmpeg_ok = crate::export::ffmpeg_available();
        let pal = self.pal;
        ctx.show_viewport_immediate(viewport_id, builder, |ui, _class| {
            if ui.ctx().input(|i| i.viewport().close_requested()) && !dlg.running {
                close_requested = true;
            }
            if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) && !dlg.running {
                close_requested = true;
            }
            let screen = ui.max_rect();
            let cur_size = screen.size();
            if (cur_size.x - w).abs() > 1.0 || (cur_size.y - h).abs() > 1.0 {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
            }
            let bg = pal.bg;
            ui.painter()
                .rect_filled(screen, egui::CornerRadius::ZERO, bg);
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::NONE
                        .fill(bg)
                        .inner_margin(egui::Margin::same((16.0 * s).round() as i8)),
                )
                .show(ui, |ui| {
                    let content_top = ui.cursor().top();
                    ui.spacing_mut().item_spacing.y = 8.0 * s;
                    let label_w = 126.0 * s;
                    let gap = 12.0 * s;
                    let control_w =
                        (ui.available_width() - label_w - gap).max(120.0 * s);
                    macro_rules! row {
                        ($label:expr, $body:expr) => {{
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                ui.allocate_ui_with_layout(
                                    egui::vec2(label_w, 24.0 * s),
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new($label).strong(),
                                        );
                                    },
                                );
                                ui.add_space(gap);
                                ui.allocate_ui_with_layout(
                                    egui::vec2(control_w, 24.0 * s),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        $body(ui);
                                    },
                                );
                            });
                        }};
                    }

                    // Source song
                    row!(lang.pick("源文件", "Source"), |ui: &mut egui::Ui| {
                        let mut shown = dlg.title.clone();
                        if shown.chars().count() > 38 {
                            shown = shown.chars().take(37).collect::<String>() + "…";
                        }
                        ui.add_sized(
                            [control_w, 22.0 * s],
                            egui::Label::new(egui::RichText::new(shown).color(pal.dim))
                                .truncate(),
                        )
                        .on_hover_text(dlg.source.display().to_string());
                    });
                    // Format dropdown
                    row!(lang.pick("格式", "Format"), |ui: &mut egui::Ui| {
                        let mut pick_format = dlg.format;
                        egui::ComboBox::from_id_salt("export-format")
                            .width(control_w)
                            .selected_text(format_label(dlg.format))
                            .show_ui(ui, |ui| {
                                for f in ExportFormat::ALL {
                                    ui.selectable_value(
                                        &mut pick_format,
                                        f,
                                        format_label(f),
                                    );
                                }
                            });
                        if pick_format != dlg.format {
                            dlg.format = pick_format;
                            dlg.auto_h = 0.0;
                            if !dlg.output.trim().is_empty() {
                                dlg.output =
                                    normalize_export_path(&dlg.output, pick_format);
                            }
                        }
                    });
                    // Output path
                    row!(lang.pick("输出文件", "Output"), |ui: &mut egui::Ui| {
                        let browse_w = 74.0 * s;
                        let edit_w = (control_w - browse_w - 6.0 * s).max(80.0 * s);
                        ui.add_sized(
                            [edit_w, 22.0 * s],
                            egui::TextEdit::singleline(&mut dlg.output)
                                .desired_width(edit_w),
                        );
                        ui.add_space(6.0 * s);
                        if ui
                            .add_enabled(
                                !dlg.running,
                                egui::Button::new(lang.pick("浏览…", "Browse…")),
                            )
                            .clicked()
                        {
                            let filter_name = match dlg.format {
                                ExportFormat::Mp3 => "MP3 audio",
                                ExportFormat::Wav => "WAV audio",
                                ExportFormat::Mp4 => "MP4 video",
                                ExportFormat::Midi => "MIDI file",
                            };
                            let mut fd = rfd::FileDialog::new()
                                .add_filter(filter_name, &[dlg.format.key()]);
                            let cur = PathBuf::from(dlg.output.trim());
                            if let Some(name) = cur.file_name().and_then(|s| s.to_str()) {
                                fd = fd.set_file_name(name);
                            }
                            if let Some(parent) = cur.parent()
                                && parent.is_dir()
                            {
                                fd = fd.set_directory(parent);
                            }
                            if let Some(path) = fd.save_file() {
                                dlg.output = normalize_export_path(
                                    &path.to_string_lossy(),
                                    dlg.format,
                                );
                            }
                        }
                    });
                    ui.add_space(2.0 * s);
                    match dlg.format {
                        ExportFormat::Midi => {
                            row!("PPQN", |ui: &mut egui::Ui| {
                                egui::ComboBox::from_id_salt("export-midi-ppqn")
                                    .width(control_w)
                                    .selected_text(format!("{}", dlg.midi_ppqn))
                                    .show_ui(ui, |ui| {
                                        for v in [480u16, 960] {
                                            ui.selectable_value(
                                                &mut dlg.midi_ppqn,
                                                v,
                                                format!("{v}"),
                                            );
                                        }
                                    });
                            });
                            ui.label(
                                egui::RichText::new(lang.pick(
                                    "固定 120 BPM；保留音符、延音、弯音与控制器",
                                    "120 BPM fixed; keeps notes, sustain, bend and controllers",
                                ))
                                .size(11.0 * s)
                                .color(pal.dim),
                            );
                        }
                        _ => {
                            match dlg.format {
                                ExportFormat::Wav => {
                                    row!(lang.pick("采样率", "Sample rate"), |ui: &mut egui::Ui| {
                                        egui::ComboBox::from_id_salt("export-sample-rate")
                                            .width(control_w)
                                            .selected_text(format!("{} Hz", dlg.sample_rate))
                                            .show_ui(ui, |ui| {
                                                for sr in [44_100u32, 48_000, 96_000] {
                                                    ui.selectable_value(
                                                        &mut dlg.sample_rate,
                                                        sr,
                                                        format!("{sr} Hz"),
                                                    );
                                                }
                                            });
                                    });
                                    row!(
                                        lang.pick("位深", "Bit depth"),
                                        |ui: &mut egui::Ui| {
                                            egui::ComboBox::from_id_salt("export-wav-bits")
                                                .width(control_w)
                                                .selected_text(match dlg.wav_bits {
                                                    16 => "16-bit PCM",
                                                    24 => "24-bit PCM",
                                                    _ => "32-bit float",
                                                })
                                                .show_ui(ui, |ui| {
                                                    for (v, s) in [
                                                        (16u8, "16-bit PCM"),
                                                        (24, "24-bit PCM"),
                                                        (32, "32-bit float"),
                                                    ] {
                                                        ui.selectable_value(
                                                            &mut dlg.wav_bits,
                                                            v,
                                                            s,
                                                        );
                                                    }
                                                });
                                        }
                                    );
                                }
                                ExportFormat::Mp3 => {
                                    row!(lang.pick("采样率", "Sample rate"), |ui: &mut egui::Ui| {
                                        egui::ComboBox::from_id_salt("export-sample-rate")
                                            .width(control_w)
                                            .selected_text(format!("{} Hz", dlg.sample_rate))
                                            .show_ui(ui, |ui| {
                                                for sr in [44_100u32, 48_000, 96_000] {
                                                    ui.selectable_value(
                                                        &mut dlg.sample_rate,
                                                        sr,
                                                        format!("{sr} Hz"),
                                                    );
                                                }
                                            });
                                    });
                                    row!(
                                        lang.pick("音频码率", "Bitrate"),
                                        |ui: &mut egui::Ui| {
                                            egui::ComboBox::from_id_salt("export-mp3-kbps")
                                                .width(control_w)
                                                .selected_text(format!(
                                                    "{} kbps",
                                                    dlg.mp3_kbps
                                                ))
                                                .show_ui(ui, |ui| {
                                                    for v in [128u32, 192, 256, 320] {
                                                        ui.selectable_value(
                                                            &mut dlg.mp3_kbps,
                                                            v,
                                                            format!("{v} kbps"),
                                                        );
                                                    }
                                                });
                                        }
                                    );
                                }
                                ExportFormat::Mp4 => {
                                    row!(
                                        lang.pick("分辨率", "Resolution"),
                                        |ui: &mut egui::Ui| {
                                            let cur = RESOLUTIONS
                                                [dlg.mp4_res_idx.min(RESOLUTIONS.len() - 1)];
                                            egui::ComboBox::from_id_salt("export-mp4-res")
                                                .width(control_w)
                                                .selected_text(format!(
                                                    "{}×{}",
                                                    cur.0, cur.1
                                                ))
                                                .show_ui(ui, |ui| {
                                                    for (i, (rw, rh)) in
                                                        RESOLUTIONS.iter().enumerate()
                                                    {
                                                        ui.selectable_value(
                                                            &mut dlg.mp4_res_idx,
                                                            i,
                                                            format!("{rw}×{rh}"),
                                                        );
                                                    }
                                                });
                                        }
                                    );
                                    row!("FPS", |ui: &mut egui::Ui| {
                                        let cur_label = crate::export::FPS_OPTIONS
                                            .iter()
                                            .find(|(n, d, _)| {
                                                *n == dlg.mp4_fps_num && *d == dlg.mp4_fps_den
                                            })
                                            .map(|(_, _, l)| *l)
                                            .unwrap_or("30");
                                        egui::ComboBox::from_id_salt("export-mp4-fps")
                                            .width(control_w)
                                            .selected_text(cur_label)
                                            .show_ui(ui, |ui| {
                                                for (n, d, label) in
                                                    crate::export::FPS_OPTIONS
                                                {
                                                    let selected = dlg.mp4_fps_num == n
                                                        && dlg.mp4_fps_den == d;
                                                    if ui.selectable_label(selected, label).clicked()
                                                    {
                                                        dlg.mp4_fps_num = n;
                                                        dlg.mp4_fps_den = d;
                                                    }
                                                }
                                            });
                                    });
                                    row!(
                                        lang.pick("视频码率", "Video bitrate"),
                                        |ui: &mut egui::Ui| {
                                            egui::ComboBox::from_id_salt("export-mp4-video")
                                                .width(control_w)
                                                .selected_text(format!(
                                                    "{} Mbps",
                                                    dlg.mp4_video_mbps
                                                ))
                                                .show_ui(ui, |ui| {
                                                    for v in [4u32, 8, 12, 20] {
                                                        ui.selectable_value(
                                                            &mut dlg.mp4_video_mbps,
                                                            v,
                                                            format!("{v} Mbps"),
                                                        );
                                                    }
                                                });
                                        }
                                    );
                                    row!(
                                        lang.pick("渲染显卡", "Render GPU"),
                                        |ui: &mut egui::Ui| {
                                            let mut opts: Vec<ExportRenderGpu> = vec![
                                                ExportRenderGpu::MainWindow,
                                            ];
                                            for (name, _) in &gpu_list {
                                                opts.push(ExportRenderGpu::Adapter(name.clone()));
                                            }
                                            opts.push(ExportRenderGpu::Dx12Auto);
                                            if !opts.contains(&dlg.export_render_gpu) {
                                                opts.push(dlg.export_render_gpu.clone());
                                            }
                                            let cur = export_render_gpu_label(&dlg.export_render_gpu, lang);
                                            egui::ComboBox::from_id_salt("export-mp4-render-gpu")
                                                .width(control_w)
                                                .selected_text(cur)
                                                .show_ui(ui, |ui| {
                                                    for g in &opts {
                                                        let label = export_render_gpu_label(g, lang);
                                                        if ui
                                                            .selectable_label(
                                                                &dlg.export_render_gpu == g,
                                                                label,
                                                            )
                                                            .clicked()
                                                        {
                                                            dlg.export_render_gpu = g.clone();
                                                        }
                                                    }
                                                    if gpu_list.is_empty()
                                                        && self.gpu_probe_rx.is_some()
                                                    {
                                                        ui.add_enabled(
                                                            false,
                                                            egui::Label::new(lang.pick(
                                                                "正在检测显卡…",
                                                                "Detecting GPUs…",
                                                            )),
                                                        );
                                                    }
                                                })
                                                .response
                                                .on_hover_text(lang.pick(
                                                    "仅影响视频帧生成的渲染显卡；独立于主窗口，无需重启（导出开始时创建临时 GPU 设备）",
                                                    "GPU used to render video frames only; independent of the main window, no restart needed (a temporary GPU device is created when export starts)",
                                                ));
                                        }
                                    );
                                    row!(lang.pick("编码器", "Encoder"), |ui: &mut egui::Ui| {
                                        egui::ComboBox::from_id_salt("export-mp4-encoder")
                                            .width(control_w)
                                            .selected_text(encoder_label(dlg.encoder, lang))
                                            .show_ui(ui, |ui| {
                                                ui.selectable_value(
                                                    &mut dlg.encoder,
                                                    ExportEncoder::Builtin,
                                                    encoder_label(ExportEncoder::Builtin, lang),
                                                );
                                                if ffmpeg_ok {
                                                    ui.selectable_value(
                                                        &mut dlg.encoder,
                                                        ExportEncoder::FFmpeg,
                                                        encoder_label(ExportEncoder::FFmpeg, lang),
                                                    );
                                                }
                                            });
                                    });
                                    row!(
                                        lang.pick("硬件加速", "Hardware acceleration"),
                                        |ui: &mut egui::Ui| {
                                            ui.add_enabled_ui(
                                                dlg.encoder == ExportEncoder::FFmpeg,
                                                |ui| {
                                                    egui::ComboBox::from_id_salt("export-mp4-gpu")
                                                        .width(control_w)
                                                        .selected_text(gpu_label(dlg.gpu, lang))
                                                        .show_ui(ui, |ui| {
                                                            for g in ExportGpu::ALL {
                                                                ui.selectable_value(
                                                                    &mut dlg.gpu,
                                                                    g,
                                                                    gpu_label(g, lang),
                                                                );
                                                            }
                                                        })
                                                        .response
                                                        .on_hover_text(lang.pick(
                                                            "仅加速 H.264 视频编码（NVENC / QSV / AMF），不可用时回退 CPU；不影响界面逐帧渲染速度",
                                                            "Accelerates H.264 encoding only (NVENC / QSV / AMF), falling back to CPU; does not speed up per-frame UI rendering",
                                                        ));
                                                },
                                            );
                                        }
                                    );
                                    row!(
                                        lang.pick("音频", "Audio"),
                                        |ui: &mut egui::Ui| {
                                            ui.checkbox(
                                                &mut dlg.mp4_export_audio,
                                                lang.pick("导出音频", "Export audio"),
                                            )
                                            .on_hover_text(lang.pick(
                                                "关闭后只输出视频画面，跳过离线音频渲染",
                                                "Off: video only; skips offline audio rendering",
                                            ));
                                        }
                                    );
                                    row!(lang.pick("采样率", "Sample rate"), |ui: &mut egui::Ui| {
                                        ui.add_enabled_ui(dlg.mp4_export_audio, |ui| {
                                            egui::ComboBox::from_id_salt("export-sample-rate")
                                                .width(control_w)
                                                .selected_text(format!("{} Hz", dlg.sample_rate))
                                                .show_ui(ui, |ui| {
                                                    for sr in [44_100u32, 48_000, 96_000] {
                                                        ui.selectable_value(
                                                            &mut dlg.sample_rate,
                                                            sr,
                                                            format!("{sr} Hz"),
                                                        );
                                                    }
                                                });
                                        });
                                    });
                                    row!(
                                        lang.pick("音频码率", "Audio bitrate"),
                                        |ui: &mut egui::Ui| {
                                            ui.add_enabled_ui(dlg.mp4_export_audio, |ui| {
                                                egui::ComboBox::from_id_salt("export-mp4-audio")
                                                    .width(control_w)
                                                    .selected_text(format!(
                                                        "{} kbps",
                                                        dlg.mp4_audio_kbps
                                                    ))
                                                    .show_ui(ui, |ui| {
                                                        for v in [128u32, 192, 256, 320] {
                                                            ui.selectable_value(
                                                                &mut dlg.mp4_audio_kbps,
                                                                v,
                                                                format!("{v} kbps"),
                                                            );
                                                        }
                                                    });
                                            });
                                        }
                                    );
                                }
                                ExportFormat::Midi => {}
                            }
                            if dlg.format != ExportFormat::Midi {
                                row!(lang.pick("倍速", "Speed"), |ui: &mut egui::Ui| {
                                    let cur = format!("{}×", dlg.playback_speed);
                                    egui::ComboBox::from_id_salt("export-speed")
                                        .width(control_w)
                                        .selected_text(cur)
                                        .show_ui(ui, |ui| {
                                            for v in [0.5f32, 0.75, 1.0, 1.25, 1.5, 2.0] {
                                                let label = if v == 1.0 {
                                                    "1×".to_string()
                                                } else {
                                                    format!("{v}×")
                                                };
                                                ui.selectable_value(
                                                    &mut dlg.playback_speed,
                                                    v,
                                                    label,
                                                );
                                            }
                                        });
                                });
                            }
                            row!(
                                lang.pick("覆盖", "Overwrite"),
                                |ui: &mut egui::Ui| {
                                    ui.checkbox(
                                        &mut dlg.overwrite_existing,
                                        lang.pick(
                                            "文件存在时自动覆盖",
                                            "Auto-overwrite existing file",
                                        ),
                                    );
                                }
                            );
                            ui.label(
                                egui::RichText::new(lang.pick(
                                    "音频导出使用当前音源离线渲染（内置引擎 / VST；GS 不支持离线，将回退到内置引擎）",
                                    "Audio is rendered offline with the current source (built-in engine / VST; GS is not available offline and falls back to the built-in engine)",
                                ))
                                .size(11.0 * s)
                                .color(pal.dim),
                            );
                            if dlg.format == ExportFormat::Mp4 {
                                ui.label(
                                    egui::RichText::new(lang.pick(
                                        "MP4 使用虚拟时钟离屏渲染完整界面画面，无需实时播放；导出期间输入已锁定，可切换到其他应用",
                                        "MP4 renders the full UI offscreen on a virtual clock (no real-time playback); input is locked during export and you can switch to other apps",
                                    ))
                                    .size(11.0 * s)
                                    .color(pal.dim),
                                );
                            }
                        }
                    }
                    if dlg.format == ExportFormat::Mp4 {
                        if dlg.encoder == ExportEncoder::Builtin {
                            let msg = if ffmpeg_ok {
                                lang.pick(
                                    "内置编码器为 CPU 软件编码；切换到 FFmpeg 可使用硬件加速",
                                    "Built-in encoder uses CPU software encoding; switch to FFmpeg for hardware acceleration",
                                )
                            } else {
                                lang.pick(
                                    "未检测到 ffmpeg：仅可使用内置 CPU 编码器",
                                    "ffmpeg not detected: only the built-in CPU encoder is available",
                                )
                            };
                            ui.label(egui::RichText::new(msg).size(11.0 * s).color(pal.dim));
                        } else if !ffmpeg_ok {
                            ui.label(
                                egui::RichText::new(lang.pick(
                                    "未找到 ffmpeg：无法使用 FFmpeg 编码器",
                                    "ffmpeg not found: FFmpeg encoder unavailable",
                                ))
                                .size(11.0 * s)
                                .color(pal.red),
                            );
                        }
                    }
                    if dlg.running || dlg.progress > 0.0 {
                        ui.add_space(2.0 * s);
                        let bar_w = ui.available_width();
                        let (bar_rect, _) = ui.allocate_exact_size(
                            egui::vec2(bar_w, 6.0 * s),
                            Sense::hover(),
                        );
                        let bp = ui.painter_at(bar_rect);
                        bp.rect_filled(bar_rect, cr(3.0 * s), pal.grid);
                        let frac = dlg.progress.clamp(0.0, 1.0);
                        if frac > 0.0 {
                            let fill = Rect::from_min_size(
                                bar_rect.min,
                                egui::vec2((bar_w * frac).max(6.0 * s), 6.0 * s),
                            );
                            bp.rect_filled(fill, cr(3.0 * s), pal.accent);
                        }
                    }
                    if !dlg.status.is_empty() {
                        let mut status = if dlg.progress > 0.0
                            && dlg.progress < 1.0
                            && !dlg.status.contains('%')
                        {
                            format!("{}  {:.0}%", dlg.status, dlg.progress * 100.0)
                        } else {
                            dlg.status.clone()
                        };
                        if dlg.running
                            && dlg.progress > 0.02
                            && dlg.progress < 0.999
                            && let Some(started) = dlg.started_at
                        {
                            let elapsed = started.elapsed().as_secs_f64();
                            let remaining = elapsed
                                * ((1.0 - dlg.progress as f64) / dlg.progress as f64);
                            if remaining.is_finite() && remaining >= 0.0 && remaining < 359_999.0 {
                                let secs = remaining.ceil() as u64;
                                let t = if secs >= 3600 {
                                    format!(
                                        "{:02}:{:02}:{:02}",
                                        secs / 3600,
                                        (secs % 3600) / 60,
                                        secs % 60
                                    )
                                } else {
                                    format!("{:02}:{:02}", secs / 60, secs % 60)
                                };
                                status.push_str(&format!(
                                    " · {} {t}",
                                    lang.pick("剩余", "remaining")
                                ));
                            }
                        }
                        ui.label(
                            egui::RichText::new(status)
                                .size(11.0 * s)
                                .color(if dlg.error.is_some() {
                                    pal.red
                                } else {
                                    pal.dim
                                }),
                        );
                    }
                    if let Some(err) = dlg.error.as_ref() {
                        ui.label(
                            egui::RichText::new(err)
                                .size(11.0 * s)
                                .color(pal.red),
                        );
                    }
                    if let Some(done) = dlg.done.as_ref() {
                        ui.label(
                            egui::RichText::new(done)
                                .size(11.0 * s)
                                .color(pal.green),
                        );
                    }
                    ui.add_space(2.0 * s);
                    ui.horizontal(|ui| {
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                                if ui
                                    .add_enabled(
                                        !dlg.running,
                                        egui::Button::new(lang.pick("关闭", "Close")),
                                    )
                                    .clicked()
                                {
                                    cancel = true;
                                }
                                let can_start = !dlg.running
                                    && !dlg.output.trim().is_empty()
                                    && (dlg.format != ExportFormat::Mp4
                                        || dlg.encoder != ExportEncoder::FFmpeg
                                        || ffmpeg_ok);
                                if dlg.running {
                                    if ui
                                        .add(egui::Button::new(lang.pick("取消", "Cancel")))
                                        .clicked()
                                    {
                                        cancel_export_requested = true;
                                    }
                                } else {
                                    if ui
                                        .add_enabled(
                                            can_start,
                                            egui::Button::new(lang.pick("开始", "Start")),
                                        )
                                        .clicked()
                                    {
                                        start_requested = true;
                                    }
                                    if let Some(done) = dlg.done.as_ref()
                                        && ui
                                            .add(egui::Button::new(
                                                lang.pick("打开文件夹", "Open Folder"),
                                            ))
                                            .clicked()
                                    {
                                        open_folder_requested = Some(PathBuf::from(done));
                                    }
                                }
                        },
                    );
                    });
                    let used_h = (ui.cursor().top() - content_top - ui.spacing().item_spacing.y)
                        .max(0.0);
                    measured_h = (used_h + 32.0 * s).max(220.0 * s);
                    dlg.auto_h = measured_h / s.max(0.5);
                });
            if (cur_size.y - measured_h).abs() > 0.5 {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, measured_h)));
            }
        });
        if cancel || close_requested {
            self.export_dialog = None;
            return;
        }
        let chosen_speed = dlg.playback_speed.clamp(0.25, 4.0);
        if (chosen_speed - crate::song::playback_speed()).abs() > 0.001 {
            crate::song::set_playback_speed(chosen_speed);
            crate::config::update(|c| c.playback_speed = Some(chosen_speed));
            crate::log::log(format!(
                "song: playback speed {} (synced from export dialog)",
                chosen_speed
            ));
        }
        self.export_dialog = Some(dlg);
        if cancel_export_requested {
            self.cancel_export();
            return;
        }
        if let Some(path) = open_folder_requested {
            open_in_file_manager(&path);
        }
        if start_requested {
            self.start_export_from_dialog();
        }
    }

    pub(super) fn cancel_export(&mut self) {
        if let Some(c) = self.export_cancel.take() {
            c.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let pid = self
            .export_ffmpeg_pid
            .swap(0, std::sync::atomic::Ordering::Relaxed);
        if pid != 0 {
            crate::export::kill_pid(pid);
        }
        if self.offline_video.is_some() {
            self.stop_offline_video();
        }
        self.export_video_tx = None;
        self.export_rx = None;
        if let Some(d) = self.export_dialog.as_mut() {
            d.running = false;
            d.started_at = None;
            d.progress = 0.0;
            d.status = self.lang.pick("已取消", "Cancelled").to_string();
            d.error = None;
            d.done = None;
        }
        crate::log::log("export: cancelled by user");
    }
}

impl kwp {
    fn stop_offline_video(&mut self) {
        self.export_preview_tex = None;
        self.wgpu_offscreen = None;
        if let Some(ov) = self.offline_video.take() {
            drop(ov.tx);
            crate::song::finish_offline_playback(&self.shared);
            crate::log::log(format!(
                "offline: rendered {} frames in {:.2}s ({:.1} fps)",
                ov.total_frames,
                ov.started.elapsed().as_secs_f64(),
                ov.total_frames as f64 / ov.started.elapsed().as_secs_f64().max(0.001)
            ));
        }
    }
}
