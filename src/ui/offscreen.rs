//! Offscreen GPU rendering for MP4 export.
//!
//! During video export the UI is rendered with an independent egui context into
//! an FBO at the requested output resolution, without presenting the window or
//! waiting for vsync. Frames are read back and piped to ffmpeg while a batch of
//! frames is rendered per eframe paint callback.

use super::*;
use eframe::egui_glow;
use eframe::glow;
use eframe::glow::HasContext as _;

pub(super) struct OffscreenRenderer {
    ctx: egui::Context,
    painter: egui_glow::Painter,
    fbo: glow::Framebuffer,
    tex: glow::Texture,
    gl: std::sync::Arc<glow::Context>,
    width: u32,
    height: u32,
    ppp: f32,
    logical_w: f32,
    logical_h: f32,
}

impl OffscreenRenderer {
    pub(super) fn new(
        gl: std::sync::Arc<glow::Context>,
        width: u32,
        height: u32,
        logical_w: f32,
        lang: UiLang,
        dark: bool,
    ) -> Result<Self, String> {
        let ctx = egui::Context::default();
        // Always include the CJK fallback font: English UI can still show
        // Chinese song titles / metadata, which would otherwise render as
        // missing-glyph boxes in the offscreen context.
        let _ = lang;
        ctx.set_fonts(super::theme::build_fonts(true));
        super::theme::install_style(&ctx);
        ctx.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        let ppp = width as f32 / logical_w.max(320.0);
        let logical_h = height as f32 / ppp;
        // egui applies pixels_per_point on the next pass; run one empty
        // warm-up pass so the very first rendered frame uses the right scale
        // (otherwise frame 0 comes out at the default zoom / smaller layout).
        ctx.set_pixels_per_point(ppp);
        let warmup = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(logical_w, logical_h),
            )),
            time: Some(0.0),
            focused: true,
            ..Default::default()
        };
        let _ = ctx.run_ui(warmup, |_ui| {});
        let painter = egui_glow::Painter::new(gl.clone(), "", None, true)
            .map_err(|e| format!("offscreen painter: {e}"))?;
        let (tex, fbo) = unsafe {
            let tex = gl
                .create_texture()
                .map_err(|e| format!("fbo texture: {e}"))?;
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                width as i32,
                height as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_S,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_T,
                glow::CLAMP_TO_EDGE as i32,
            );
            let fbo = gl.create_framebuffer().map_err(|e| format!("fbo: {e}"))?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(tex),
                0,
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            (tex, fbo)
        };
        Ok(Self {
            ctx,
            painter,
            fbo,
            tex,
            gl,
            width,
            height,
            ppp,
            logical_w,
            logical_h,
        })
    }

    fn render_frame(
        &mut self,
        app: &mut kwp,
        time_secs: f64,
        snap: &StatusSnapshot,
        dt: f32,
    ) -> Result<Vec<u8>, String> {
        self.ctx.set_pixels_per_point(self.ppp);
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(self.logical_w, self.logical_h),
            )),
            time: Some(time_secs),
            focused: true,
            ..Default::default()
        };
        let s = (self.logical_w / BASE_W).clamp(0.72, 2.6);
        let mut full = self.ctx.run_ui(raw, |ui| {
            app.paint_main_panel(ui, s, snap, dt);
        });
        let primitives = self.ctx.tessellate(full.shapes, self.ppp);
        let w = self.width as usize;
        let h = self.height as usize;
        let mut buf = vec![0u8; w * h * 4];
        unsafe {
            let c = app.pal.bg.to_normalized_gamma_f32();
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo));
            self.gl.viewport(0, 0, w as i32, h as i32);
            self.gl.clear_color(c[0], c[1], c[2], 1.0);
            self.gl.clear(glow::COLOR_BUFFER_BIT);
            self.painter.paint_and_update_textures(
                [self.width, self.height],
                self.ppp,
                &primitives,
                &mut full.textures_delta,
            );
            self.gl.read_pixels(
                0,
                0,
                w as i32,
                h as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut buf)),
            );
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
        // OpenGL reads bottom-up; flip rows into top-down video order.
        let row = w * 4;
        let mut out = vec![0u8; buf.len()];
        for y in 0..h {
            let src = y * row;
            let dst = (h - 1 - y) * row;
            out[dst..dst + row].copy_from_slice(&buf[src..src + row]);
        }
        Ok(out)
    }

    pub(super) fn destroy(&mut self) {
        unsafe {
            self.painter.destroy();
            self.gl.delete_framebuffer(self.fbo);
            self.gl.delete_texture(self.tex);
        }
    }
}

pub(super) struct WgpuOffscreenRenderer {
    ctx: egui::Context,
    device: eframe::wgpu::Device,
    queue: eframe::wgpu::Queue,
    renderer: eframe::egui_wgpu::Renderer,
    width: u32,
    height: u32,
    ppp: f32,
    logical_w: f32,
    logical_h: f32,
    target: Option<eframe::wgpu::Texture>,
    view: Option<eframe::wgpu::TextureView>,
}

impl WgpuOffscreenRenderer {
    pub(super) fn new(
        device: eframe::wgpu::Device,
        queue: eframe::wgpu::Queue,
        width: u32,
        height: u32,
        logical_w: f32,
        lang: UiLang,
        dark: bool,
    ) -> Self {
        let ctx = egui::Context::default();
        let _ = lang;
        ctx.set_fonts(super::theme::build_fonts(true));
        super::theme::install_style(&ctx);
        ctx.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        let ppp = width as f32 / logical_w.max(320.0);
        let logical_h = height as f32 / ppp;
        // Apply pixels_per_point before the first real frame (egui defers the
        // zoom change to the next pass).
        ctx.set_pixels_per_point(ppp);
        let warmup = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(logical_w, logical_h),
            )),
            time: Some(0.0),
            focused: true,
            ..Default::default()
        };
        let _ = ctx.run_ui(warmup, |_ui| {});
        let renderer = eframe::egui_wgpu::Renderer::new(
            &device,
            eframe::wgpu::TextureFormat::Rgba8Unorm,
            eframe::egui_wgpu::RendererOptions {
                msaa_samples: 1,
                depth_stencil_format: None,
                dithering: false,
                predictable_texture_filtering: false,
            },
        );
        Self {
            ctx,
            device,
            queue,
            renderer,
            width,
            height,
            ppp,
            logical_w,
            logical_h,
            target: None,
            view: None,
        }
    }

    fn render_frame(
        &mut self,
        app: &mut kwp,
        time_secs: f64,
        snap: &StatusSnapshot,
        dt: f32,
    ) -> Result<Vec<u8>, String> {
        use eframe::wgpu;
        self.ctx.set_pixels_per_point(self.ppp);
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(self.logical_w, self.logical_h),
            )),
            time: Some(time_secs),
            focused: true,
            ..Default::default()
        };
        let s = (self.logical_w / BASE_W).clamp(0.72, 2.6);
        let full = self.ctx.run_ui(raw, |ui| {
            app.paint_main_panel(ui, s, snap, dt);
        });
        let primitives = self.ctx.tessellate(full.shapes, self.ppp);
        for (id, deltas) in &full.textures_delta.set {
            for delta in deltas {
                self.renderer
                    .update_texture(&self.device, &self.queue, *id, delta);
            }
        }
        for id in &full.textures_delta.free {
            self.renderer.free_texture(id);
        }
        let w = self.width;
        let h = self.height;
        let padded = (w * 4).div_ceil(256) * 256;
        if self.target.is_none() {
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("kwpiano-offscreen-wgpu"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            self.target = Some(tex);
            self.view = Some(view);
        }
        let read_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kwpiano-offscreen-wgpu-read"),
            size: (padded * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("kwpiano-offscreen-wgpu-enc"),
            });
        let screen_desc = eframe::egui_wgpu::ScreenDescriptor {
            size_in_pixels: [w, h],
            pixels_per_point: self.ppp,
        };
        let mut extra_cmds = self.renderer.update_buffers(
            &self.device,
            &self.queue,
            &mut encoder,
            &primitives,
            &screen_desc,
        );
        {
            let bg = app.pal.bg.to_normalized_gamma_f32();
            let rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("kwpiano-offscreen-wgpu-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: self.view.as_ref().unwrap(),
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: bg[0] as f64,
                            g: bg[1] as f64,
                            b: bg[2] as f64,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let mut rpass = rpass.forget_lifetime();
            self.renderer.render(&mut rpass, &primitives, &screen_desc);
        }
        encoder.copy_texture_to_buffer(
            self.target.as_ref().unwrap().as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &read_buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        extra_cmds.push(encoder.finish());
        let sub = self.queue.submit(extra_cmds);
        let slice = read_buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: Some(sub),
            timeout: None,
        });
        let map_res = rx
            .recv()
            .map_err(|e| format!("wgpu readback channel: {e}"))?;
        map_res.map_err(|e| format!("wgpu readback map: {e}"))?;
        let data = slice
            .get_mapped_range()
            .map_err(|e| format!("wgpu readback range: {e}"))?;
        let row_bytes = (w * 4) as usize;
        let mut out = Vec::with_capacity(row_bytes * h as usize);
        for row in data.chunks(padded as usize) {
            out.extend_from_slice(&row[..row_bytes]);
        }
        drop(data);
        read_buf.unmap();
        Ok(out)
    }
}

impl kwp {
    pub(super) fn run_offscreen_batch_wgpu(
        &mut self,
        ctx: &egui::Context,
        device: eframe::wgpu::Device,
        queue: eframe::wgpu::Queue,
    ) {
        let Some(mut ov) = self.offline_video.take() else {
            return;
        };
        const BATCH: u32 = 6;
        let mut rendered = 0u32;
        let mut failed = false;
        while rendered < BATCH && ov.next_frame < ov.total_frames {
            if ov.aborted.load(std::sync::atomic::Ordering::Relaxed) {
                failed = true;
                break;
            }
            let ms =
                ov.next_frame as f64 * ov.fps_den.max(1) as f64 * 1000.0 / ov.fps_num.max(1) as f64;
            crate::song::set_offline_position(ms);
            let mut snap = crate::song::offline_snapshot().unwrap_or_default();
            if let Ok(tl) = ov.voice_timeline.lock() {
                if let Some(&v) = tl.voices.get(ov.next_frame as usize) {
                    snap.voices = v;
                }
                if tl.voice_cap > 0 {
                    snap.voice_cap = tl.voice_cap;
                }
            }
            let dt = ov.virtual_dt;
            self.tick_visual_state(&snap, dt);
            if self.wgpu_offscreen.is_none() {
                let logical_w = ov
                    .window_logical
                    .0
                    .max(ov.window_logical.1 * ov.capture_w as f32 / ov.capture_h.max(1) as f32)
                    .max(640.0);
                self.wgpu_offscreen = Some(WgpuOffscreenRenderer::new(
                    device.clone(),
                    queue.clone(),
                    ov.capture_w,
                    ov.capture_h,
                    logical_w,
                    self.lang,
                    self.dark,
                ));
            }
            let mut r = self.wgpu_offscreen.take().unwrap();
            let res = r.render_frame(
                self,
                ov.next_frame as f64 * ov.fps_den.max(1) as f64 / ov.fps_num.max(1) as f64,
                &snap,
                dt,
            );
            self.wgpu_offscreen = Some(r);
            match res {
                Ok(rgba) => {
                    let batch_last = rendered + 1 >= BATCH || ov.next_frame + 1 >= ov.total_frames;
                    if batch_last {
                        let image = egui::ColorImage::from_rgba_premultiplied(
                            [ov.capture_w as usize, ov.capture_h as usize],
                            &rgba,
                        );
                        self.export_preview_tex = Some(ctx.load_texture(
                            "kwpiano-export-preview",
                            image,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                    if ov
                        .tx
                        .send(crate::export::VideoFrame {
                            width: ov.capture_w,
                            height: ov.capture_h,
                            rgba,
                        })
                        .is_err()
                    {
                        failed = true;
                        break;
                    }
                }
                Err(e) => {
                    crate::log::log(format!("wgpu offscreen render failed: {e}"));
                    failed = true;
                    break;
                }
            }
            ov.next_frame += 1;
            rendered += 1;
        }
        let finished = failed || ov.next_frame >= ov.total_frames;
        if finished {
            if failed {
                ov.aborted.store(true, std::sync::atomic::Ordering::Release);
            }
            drop(ov.tx);
            crate::song::finish_offline_playback(&self.shared);
            self.wgpu_offscreen = None;
            self.export_preview_tex = None;
            if failed {
                if let Some(d) = self.export_dialog.as_mut() {
                    d.error = Some(
                        self.lang
                            .pick("离屏画面渲染失败", "Offscreen frame rendering failed")
                            .to_string(),
                    );
                }
            } else if let Some(d) = self.export_dialog.as_mut() {
                d.progress = 0.98;
                d.status = self
                    .lang
                    .pick("正在写入视频…", "Finalizing video…")
                    .to_string();
            }
        } else {
            self.offline_video = Some(ov);
        }
        ctx.request_repaint();
    }

    pub(super) fn tick_visual_state(&mut self, snap: &StatusSnapshot, dt: f32) -> bool {
        let mut animating = false;
        for n in 0..128u8 {
            let held = snap.is_held(n);
            let on = snap.is_on(n);
            let h = &mut self.heat[n as usize];
            if held {
                // Key physically down: light up fully.
                *h = (*h + dt * 22.0).min(1.0);
            } else if on {
                // Key released but kept alive by the sustain pedal: fade out
                // over the configured active-note decay time.
                let decay_secs = self.active_note_decay.max(0.05);
                *h = (*h - dt / decay_secs).max(0.0);
            } else if *h > 0.0 {
                // Released without sustain: quick glow fade.
                *h = (*h - dt * 3.5).max(0.0);
            }
            if *h > 0.002 {
                animating = true;
            }
        }
        // Per-keycap glow for the computer-keyboard layout: driven only by the
        // physical keys actually held down (+ the keycap under the mouse), so
        // keys that share a pitch no longer light up together and MIDI notes
        // do not light the computer keyboard.
        for vk in 0..256u16 {
            let target = if self.kbd.is_pressed(vk)
                || self.probe_key_notes.contains_key(&vk)
                || self.mouse_layout_vk == Some(vk)
                || crate::song::song_key_held(vk)
            {
                1.0
            } else {
                0.0
            };
            let h = &mut self.key_heat[vk as usize];
            if *h < target {
                *h = (*h + dt * 22.0).min(target);
            } else if *h > target {
                *h = (*h - dt * 3.5).max(target);
            }
            if *h > 0.002 {
                animating = true;
            }
        }
        if (snap.peak_l - self.peak_l).abs() > 0.002 || (snap.peak_r - self.peak_r).abs() > 0.002 {
            animating = true;
        }

        animating
    }

    pub(super) fn paint_main_panel(
        &mut self,
        ui: &mut egui::Ui,
        s: f32,
        snap: &StatusSnapshot,
        dt: f32,
    ) -> (egui::Response, f32, f32, f32) {
        crate::probe::begin_frame();
        let bg = self.pal.bg;
        let mut content_h = 0.0f32;
        let mut layout_h_used = 0.0f32;
        let mut gap_used = 0.0f32;
        let panel = egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(bg).inner_margin(egui::Margin::ZERO))
            .show(ui, |ui| {
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(
                        (16.0 * s).round() as i8,
                        (10.0 * s).round() as i8,
                    ))
                    .show(ui, |ui| {
                        let content_top = ui.cursor().top();
                        let content_x = ui.cursor().left();
                        let content_w = ui.available_width();
                        let push_sec = |name: &'static str, y0: f32, y1: f32| {
                            crate::probe::section(
                                name,
                                egui::Rect::from_min_size(
                                    egui::pos2(content_x, y0),
                                    egui::vec2(content_w, y1 - y0),
                                ),
                            );
                        };
                        let t_hdr = std::time::Instant::now();
                        let y_hdr0 = ui.cursor().top();
                        self.header(ui, s);
                        let y_hdr1 = ui.cursor().top();
                        push_sec("header", y_hdr0, y_hdr1);
                        if self.perf_log {
                            self.perf_acc[1] += t_hdr.elapsed().as_secs_f64() * 1000.0;
                        }
                        ui.add_space(8.0 * s);

                        // Info card on top, the FreePiano computer-keyboard layout in
                        // the middle, the 88-key piano at the bottom.
                        let avail_w = ui.available_width();
                        let t_stage = std::time::Instant::now();
                        let y_stage0 = ui.cursor().top();
                        let stage_w = self.card_width(
                            super::card_resize::CardKind::Stage,
                            s,
                            avail_w,
                            STAGE_MIN_W,
                        );
                        let stage_h = self.card_height(
                            super::card_resize::CardKind::Stage,
                            STAGE_H,
                            STAGE_MIN_H,
                            STAGE_MAX_H,
                            s,
                        );
                        let (stage_row, _) = ui.allocate_exact_size(
                            egui::vec2(avail_w, stage_h),
                            egui::Sense::hover(),
                        );
                        let stage_rect =
                            egui::Rect::from_min_size(stage_row.min, egui::vec2(stage_w, stage_h));
                        self.paint_stage(ui, s, &snap, dt, stage_rect);
                        self.card_resize_handles(
                            ui,
                            stage_rect,
                            s,
                            super::card_resize::CardKind::Stage,
                            avail_w,
                            STAGE_MIN_W,
                            STAGE_MIN_H,
                            STAGE_MAX_H,
                        );
                        let y_stage1 = ui.cursor().top();
                        push_sec("stage", y_stage0, y_stage1);
                        if self.perf_log {
                            self.perf_acc[2] += t_stage.elapsed().as_secs_f64() * 1000.0;
                        }
                        ui.add_space(8.0 * s);

                        // Reserve room for the piano card below the layout card
                        // (the status footer lives inside the layout card).
                        let piano_h = if self.show_piano {
                            self.card_height(
                                super::card_resize::CardKind::Piano,
                                PIANO_H,
                                PIANO_MIN_H,
                                PIANO_MAX_H,
                                s,
                            )
                        } else {
                            0.0
                        };
                        let piano_w = if self.show_piano {
                            self.card_width(
                                super::card_resize::CardKind::Piano,
                                s,
                                avail_w,
                                PIANO_MIN_W,
                            )
                        } else {
                            0.0
                        };
                        let mut reserved = 8.0 * s;
                        if self.show_piano {
                            reserved += piano_h;
                        }
                        if self.show_layout {
                            // Cap the layout card at its natural height; when the
                            // window is taller the extra space becomes the gap
                            // between the layout card and the bottom-aligned piano.
                            let natural_layout = LAYOUT_FIT_H * s;
                            let default_lh = (ui.available_height() - reserved)
                                .max(LAYOUT_MIN_H * s)
                                .min(natural_layout);
                            let layout_h = self.card_height(
                                super::card_resize::CardKind::Layout,
                                default_lh / s,
                                LAYOUT_MIN_H,
                                LAYOUT_MAX_H,
                                s,
                            );
                            let layout_w = self.card_width(
                                super::card_resize::CardKind::Layout,
                                s,
                                avail_w,
                                LAYOUT_MIN_W,
                            );
                            let t_layout = std::time::Instant::now();
                            let y_layout0 = ui.cursor().top();
                            let (layout_row, _) = ui.allocate_exact_size(
                                egui::vec2(avail_w, layout_h),
                                egui::Sense::hover(),
                            );
                            let layout_rect = egui::Rect::from_min_size(
                                layout_row.min,
                                egui::vec2(layout_w, layout_h),
                            );
                            self.paint_layout(ui, s, layout_rect);
                            self.card_resize_handles(
                                ui,
                                layout_rect,
                                s,
                                super::card_resize::CardKind::Layout,
                                avail_w,
                                LAYOUT_MIN_W,
                                LAYOUT_MIN_H,
                                LAYOUT_MAX_H,
                            );
                            let y_layout1 = ui.cursor().top();
                            push_sec("layout", y_layout0, y_layout1);
                            if self.perf_log {
                                self.perf_acc[3] += t_layout.elapsed().as_secs_f64() * 1000.0;
                            }
                            layout_h_used = layout_h;
                            ui.add_space(8.0 * s);
                        }
                        if self.show_piano {
                            let rem = (ui.available_height() - piano_h).max(0.0);
                            if rem > 0.0 {
                                ui.add_space(rem);
                                gap_used = rem;
                            }
                            let t_piano = std::time::Instant::now();
                            let y_piano0 = ui.cursor().top();
                            let (piano_row, _) = ui.allocate_exact_size(
                                egui::vec2(avail_w, piano_h),
                                egui::Sense::hover(),
                            );
                            let piano_rect = egui::Rect::from_min_size(
                                piano_row.min,
                                egui::vec2(piano_w, piano_h),
                            );
                            self.paint_piano(ui, s, &snap, piano_rect);
                            self.card_resize_handles(
                                ui,
                                piano_rect,
                                s,
                                super::card_resize::CardKind::Piano,
                                avail_w,
                                PIANO_MIN_W,
                                PIANO_MIN_H,
                                PIANO_MAX_H,
                            );
                            let y_piano1 = ui.cursor().top();
                            push_sec("piano", y_piano0, y_piano1);
                            if self.perf_log {
                                self.perf_acc[4] += t_piano.elapsed().as_secs_f64() * 1000.0;
                            }
                        }
                        content_h = ui.min_rect().bottom() - content_top;
                    });
            });

        (panel.response, content_h, layout_h_used, gap_used)
    }

    pub(super) fn schedule_offscreen_batch(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        if self.offline_video.is_none() {
            return;
        }
        let ptr = self as *mut kwp as usize;
        let ctx2 = ctx.clone();
        ui.painter().add(egui::PaintCallback {
            rect: ui.max_rect(),
            callback: std::sync::Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
                let app = unsafe { &mut *(ptr as *mut kwp) };
                app.run_offscreen_batch(painter, &ctx2, info);
            })),
        });
        ctx.request_repaint();
    }

    fn run_offscreen_batch(
        &mut self,
        painter: &egui_glow::Painter,
        ctx: &egui::Context,
        info: egui::PaintCallbackInfo,
    ) {
        let Some(mut ov) = self.offline_video.take() else {
            return;
        };
        const BATCH: u32 = 6;
        let mut rendered = 0u32;
        let mut failed = false;
        while rendered < BATCH && ov.next_frame < ov.total_frames {
            if ov.aborted.load(std::sync::atomic::Ordering::Relaxed) {
                failed = true;
                break;
            }
            let ms =
                ov.next_frame as f64 * ov.fps_den.max(1) as f64 * 1000.0 / ov.fps_num.max(1) as f64;
            crate::song::set_offline_position(ms);
            let mut snap = crate::song::offline_snapshot().unwrap_or_default();
            if let Ok(tl) = ov.voice_timeline.lock() {
                if let Some(&v) = tl.voices.get(ov.next_frame as usize) {
                    snap.voices = v;
                }
                if tl.voice_cap > 0 {
                    snap.voice_cap = tl.voice_cap;
                }
            }
            let dt = ov.virtual_dt;
            self.tick_visual_state(&snap, dt);
            if self.offscreen_renderer.is_none() {
                let logical_w = ov
                    .window_logical
                    .0
                    .max(ov.window_logical.1 * ov.capture_w as f32 / ov.capture_h.max(1) as f32)
                    .max(640.0);
                match OffscreenRenderer::new(
                    painter.gl().clone(),
                    ov.capture_w,
                    ov.capture_h,
                    logical_w,
                    self.lang,
                    self.dark,
                ) {
                    Ok(r) => self.offscreen_renderer = Some(r),
                    Err(e) => {
                        crate::log::log(format!("offscreen init failed: {e}"));
                        failed = true;
                        break;
                    }
                }
            }
            let mut r = self.offscreen_renderer.take().unwrap();
            let res = r.render_frame(
                self,
                ov.next_frame as f64 * ov.fps_den.max(1) as f64 / ov.fps_num.max(1) as f64,
                &snap,
                dt,
            );
            self.offscreen_renderer = Some(r);
            match res {
                Ok(rgba) => {
                    let batch_last = rendered + 1 >= BATCH || ov.next_frame + 1 >= ov.total_frames;
                    if batch_last {
                        let image = egui::ColorImage::from_rgba_premultiplied(
                            [ov.capture_w as usize, ov.capture_h as usize],
                            &rgba,
                        );
                        self.export_preview_tex = Some(ctx.load_texture(
                            "kwpiano-export-preview",
                            image,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                    if ov
                        .tx
                        .send(crate::export::VideoFrame {
                            width: ov.capture_w,
                            height: ov.capture_h,
                            rgba,
                        })
                        .is_err()
                    {
                        failed = true;
                        break;
                    }
                }
                Err(e) => {
                    crate::log::log(format!("offscreen render failed: {e}"));
                    failed = true;
                    break;
                }
            }
            ov.next_frame += 1;
            rendered += 1;
        }
        unsafe {
            let gl = painter.gl();
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.viewport(
                0,
                0,
                info.screen_size_px[0] as i32,
                info.screen_size_px[1] as i32,
            );
        }
        let finished = failed || ov.next_frame >= ov.total_frames;
        if finished {
            if failed {
                ov.aborted.store(true, std::sync::atomic::Ordering::Release);
            }
            drop(ov.tx);
            crate::song::finish_offline_playback(&self.shared);
            if let Some(mut r) = self.offscreen_renderer.take() {
                r.destroy();
            }
            self.export_preview_tex = None;
            if failed {
                if let Some(d) = self.export_dialog.as_mut() {
                    d.error = Some(
                        self.lang
                            .pick("离屏画面渲染失败", "Offscreen frame rendering failed")
                            .to_string(),
                    );
                }
            } else if let Some(d) = self.export_dialog.as_mut() {
                d.progress = 0.98;
                d.status = self
                    .lang
                    .pick("正在写入视频…", "Finalizing video…")
                    .to_string();
            }
        } else {
            self.offline_video = Some(ov);
        }
        ctx.request_repaint();
    }
}
