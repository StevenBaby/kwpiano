use super::*;

// ----- state persistence (shared by VST3 / VST2 64 / VST2 32) -----

/// State file header: `KWPVST` + ASCII format version + NUL.
/// Version 1 is the current format (`KWPVST1\0`); future format changes bump
/// the version byte so old/new versions can detect each other's files.
const STATE_MAGIC_PREFIX: &[u8; 6] = b"KWPVST";
const STATE_FORMAT_VERSION: u8 = b'1';
const STATE_MAGIC: &[u8; 8] = b"KWPVST1\0";

/// `<data dir>\vst_state` — one saved parameter-state file per plug-in.
pub(super) fn sanitize_key(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    if out.is_empty() {
        out.push_str("plugin");
    }
    out
}

pub(super) fn fnv1a64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

pub(super) fn state_path_for_key(key: &str) -> Option<PathBuf> {
    Some(state_dir()?.join(format!("{}.vststate", sanitize_key(key))))
}

pub(super) fn encode_state(key: &str, path: &Path, state: &[u8]) -> Vec<u8> {
    let key_b = key.as_bytes();
    let path_b = path.to_string_lossy();
    let path_b = path_b.as_bytes();
    let mut out = Vec::with_capacity(8 + 4 + key_b.len() + 4 + path_b.len() + state.len());
    out.extend_from_slice(STATE_MAGIC);
    out.extend_from_slice(&(key_b.len() as u32).to_le_bytes());
    out.extend_from_slice(key_b);
    out.extend_from_slice(&(path_b.len() as u32).to_le_bytes());
    out.extend_from_slice(path_b);
    out.extend_from_slice(state);
    out
}

pub(super) fn decode_state(data: &[u8]) -> Option<(&str, &str, &[u8])> {
    if data.len() < 8 + 8 || &data[..8] != STATE_MAGIC {
        return None;
    }
    if data[6] != STATE_FORMAT_VERSION {
        return None;
    }
    let mut off = 8;
    let key_len = u32::from_le_bytes(data.get(off..off + 4)?.try_into().ok()?) as usize;
    off += 4;
    let key = std::str::from_utf8(data.get(off..off + key_len)?).ok()?;
    off += key_len;
    let path_len = u32::from_le_bytes(data.get(off..off + 4)?.try_into().ok()?) as usize;
    off += 4;
    let path = std::str::from_utf8(data.get(off..off + path_len)?).ok()?;
    off += path_len;
    Some((key, path, data.get(off..)?))
}

pub(super) fn save_state_blob(key: &str, path: &Path, blob: &[u8]) -> Result<usize, String> {
    let sp = state_path_for_key(key).ok_or("no data directory")?;
    let encoded = encode_state(key, path, blob);
    if let Some(dir) = sp.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = sp.with_extension("vststate.tmp");
    std::fs::write(&tmp, &encoded).map_err(|e| e.to_string())?;
    if std::fs::rename(&tmp, &sp).is_err() {
        let _ = std::fs::remove_file(&sp);
        std::fs::rename(&tmp, &sp).map_err(|e| e.to_string())?;
    }
    Ok(encoded.len())
}

pub(super) fn load_state_blob(key: &str, _path: &Path) -> Result<Option<Vec<u8>>, String> {
    let Some(sp) = state_path_for_key(key) else {
        return Ok(None);
    };
    let data = match std::fs::read(&sp) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    if data.len() >= 8 && &data[..6] == STATE_MAGIC_PREFIX && data[6] != STATE_FORMAT_VERSION {
        return Err(format!(
            "state file {} uses unsupported format version {} (written by a newer kwpiano); skipped",
            sp.display(),
            data[6] as char
        ));
    }
    let Some((saved_key, saved_path, blob)) = decode_state(&data) else {
        return Err(format!("invalid state file {}", sp.display()));
    };
    if saved_key != key {
        return Err(format!(
            "state file {} belongs to another plug-in ({})",
            sp.display(),
            saved_key
        ));
    }
    let _ = saved_path;
    Ok(Some(blob.to_vec()))
}

/// Delete the saved state file for `key`. Returns true when a file existed.
pub(super) fn remove_state_blob(key: &str) -> Result<bool, String> {
    let Some(sp) = state_path_for_key(key) else {
        return Ok(false);
    };
    match std::fs::remove_file(&sp) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

pub(super) fn vst3_state_key(info: &PluginInfo, path: &Path) -> String {
    let uid = info.uid.trim();
    if !uid.is_empty() {
        uid.to_string()
    } else {
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        format!(
            "{}_{:016x}",
            sanitize_key(&stem),
            fnv1a64(&path.to_string_lossy())
        )
    }
}
