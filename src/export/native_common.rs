use std::path::Path;

/// Reads a 16-bit PCM stereo WAV produced by the offline renderer.
pub(super) fn read_wav_i16_stereo(path: &Path) -> Result<(u32, Vec<i16>), String> {
    let data = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    if data.len() < 12 || &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return Err("无效的 WAV 文件头".to_string());
    }
    let mut sr = 0u32;
    let mut pcm: Option<&[u8]> = None;
    let mut off = 12usize;
    while off + 8 <= data.len() {
        let id = &data[off..off + 4];
        let size = u32::from_le_bytes([data[off + 4], data[off + 5], data[off + 6], data[off + 7]])
            as usize;
        let body = off + 8;
        if id == b"fmt " && size >= 16 && body + 16 <= data.len() {
            let format = u16::from_le_bytes([data[body], data[body + 1]]);
            let channels = u16::from_le_bytes([data[body + 2], data[body + 3]]);
            sr = u32::from_le_bytes([
                data[body + 4],
                data[body + 5],
                data[body + 6],
                data[body + 7],
            ]);
            let bits = u16::from_le_bytes([data[body + 14], data[body + 15]]);
            if format != 1 || bits != 16 || channels != 2 {
                return Err(format!(
                    "不支持的 WAV 格式 (format={format}, bits={bits}, channels={channels})"
                ));
            }
        } else if id == b"data" {
            let end = (body + size).min(data.len());
            pcm = Some(&data[body..end]);
            break;
        }
        off = body + size + (size & 1);
    }
    let pcm = pcm.ok_or_else(|| "WAV 缺少 data 块".to_string())?;
    if sr == 0 {
        return Err("WAV 缺少 fmt 块".to_string());
    }
    let mut samples = Vec::with_capacity(pcm.len() / 2);
    for chunk in pcm.chunks_exact(2) {
        samples.push(i16::from_le_bytes([chunk[0], chunk[1]]));
    }
    Ok((sr, samples))
}
