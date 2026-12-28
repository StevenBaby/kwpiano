//! In-app viewport screenshots via egui's ScreenshotCallback.

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::viewport::{egui_ctx, viewport_id_for, viewport_is_open};

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xedb8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
        *slot = c;
    }
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc = table[((crc ^ b as u32) & 0xff) as usize] ^ (crc >> 8);
    }
    !crc
}

fn png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

fn encode_png(width: usize, height: usize, rgba: &[u8]) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("empty screenshot".to_string());
    }
    if rgba.len() < width * height * 4 {
        return Err("incomplete screenshot pixel data".to_string());
    }
    let mut raw = Vec::with_capacity(height * (1 + width * 4));
    for y in 0..height {
        raw.push(0);
        let start = y * width * 4;
        raw.extend_from_slice(&rgba[start..start + width * 4]);
    }
    let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    enc.write_all(&raw).map_err(|e| e.to_string())?;
    let idat = enc.finish().map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(width as u32).to_be_bytes());
    ihdr.extend_from_slice(&(height as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    png_chunk(&mut out, b"IHDR", &ihdr);
    png_chunk(&mut out, b"IDAT", &idat);
    png_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

fn save_path(window: &str, requested: Option<&str>) -> PathBuf {
    let dir = crate::paths::data_dir().join("screenshots");
    let (mut path, explicit) = match requested {
        Some(p) => {
            let pb = PathBuf::from(p);
            if pb.is_absolute() {
                (pb, true)
            } else {
                (dir.join(pb), true)
            }
        }
        None => {
            let ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            (dir.join(format!("kwpiano_{window}_{ms}.png")), false)
        }
    };
    if explicit && path.is_dir() {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        path = path.join(format!("kwpiano_{window}_{ms}.png"));
    }
    if path.extension().is_none() {
        path.set_extension("png");
    }
    path
}

pub(super) fn capture(window: &str, requested: Option<&str>) -> Value {
    use eframe::egui::{ScreenshotCallback, ViewportCommand};
    let Some(ctx) = egui_ctx() else {
        return json!({"error": "egui context not set"});
    };
    let Some(id) = viewport_id_for(window) else {
        return json!({"error": format!("unknown window: {window} (main|settings|log|export|vst|song|prelude|nocturne)")});
    };
    if !matches!(window, "main" | "root") && !viewport_is_open(window) {
        return json!({"error": format!("window not open: {window}")});
    }
    let path = save_path(window, requested);
    if let Some(parent) = path.parent()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        return json!({"error": format!("mkdir failed: {e}")});
    }
    let slot: Arc<(Mutex<Option<Value>>, Condvar)> = Arc::new((Mutex::new(None), Condvar::new()));
    let slot_cb = slot.clone();
    let window_cb = window.to_string();
    let path_cb = path.clone();
    let callback = ScreenshotCallback::new(move |image| {
        let [w, h] = image.resolution();
        let mut rgba = Vec::with_capacity(w * h * 4);
        for p in image.pixels() {
            rgba.extend_from_slice(&p.to_array());
        }
        let result = match encode_png(w, h, &rgba) {
            Ok(bytes) => match std::fs::write(&path_cb, &bytes) {
                Ok(()) => json!({
                    "ok": true,
                    "window": window_cb,
                    "path": path_cb.display().to_string(),
                    "width": w,
                    "height": h,
                    "bytes": bytes.len(),
                }),
                Err(e) => {
                    json!({"error": format!("write failed: {e}"), "path": path_cb.display().to_string()})
                }
            },
            Err(e) => json!({"error": format!("encode failed: {e}")}),
        };
        let (lock, cv) = &*slot_cb;
        if let Ok(mut g) = lock.lock() {
            *g = Some(result);
            cv.notify_all();
        }
    });
    ctx.send_viewport_cmd_to(id, ViewportCommand::Screenshot(callback));
    ctx.request_repaint_of(id);
    ctx.request_repaint();
    let (lock, cv) = &*slot;
    let deadline = std::time::Instant::now() + Duration::from_secs(4);
    let mut guard = match lock.lock() {
        Ok(g) => g,
        Err(_) => return json!({"error": "screenshot lock poisoned"}),
    };
    loop {
        if let Some(v) = guard.take() {
            return v;
        }
        let now = std::time::Instant::now();
        if now >= deadline {
            return json!({"error": format!("screenshot timed out: {window}")});
        }
        let (g, _) = match cv.wait_timeout(guard, deadline - now) {
            Ok(r) => r,
            Err(_) => return json!({"error": "screenshot wait poisoned"}),
        };
        guard = g;
    }
}
