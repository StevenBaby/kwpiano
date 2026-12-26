//! FreePiano `.fpm` container, header and event serialization.

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

pub(super) const MAGIC: &[u8; 14] = b"FreePianoSong\0";
pub(super) const FILE_VERSION: u32 = 0x0108_0000;
pub(super) const EVENT_SIZE: usize = 16;

// Event ids (FreePiano song.h).
pub(super) const SM_SYSTEM: u8 = 0x00;
pub(super) const SM_KEY_SIGNATURE: u8 = 0x01;
pub(super) const SM_OCTAVE: u8 = 0x02;
pub(super) const SM_VELOCITY: u8 = 0x03;
pub(super) const SM_CHANNEL: u8 = 0x04;
pub(super) const SM_VOLUME: u8 = 0x05;
pub(super) const SM_PLAY: u8 = 0x06;
pub(super) const SM_RECORD: u8 = 0x07;
pub(super) const SM_STOP: u8 = 0x08;
pub(super) const SM_SETTING_GROUP: u8 = 0x09;
pub(super) const SM_SETTING_GROUP_COUNT: u8 = 0x0a;
pub(super) const SM_TRANSPOSE: u8 = 0x0d;
pub(super) const SM_NOTE_OFF: u8 = 0x10;
pub(super) const SM_NOTE_ON: u8 = 0x11;
pub(super) const SM_NOTE_PRESSURE: u8 = 0x12;
pub(super) const SM_PRESSURE: u8 = 0x13;
pub(super) const SM_PITCH: u8 = 0x14;
pub(super) const SM_PROGRAM: u8 = 0x15;
pub(super) const SM_BANK_MSB: u8 = 0x16;
pub(super) const SM_BANK_LSB: u8 = 0x17;
pub(super) const SM_SUSTAIN: u8 = 0x18;
pub(super) const SM_MODULATION: u8 = 0x19;
pub(super) const SM_FOLLOW_KEY: u8 = 0x1a;

pub(super) const SMS_KEY_EVENT: u8 = 0x00;
pub(super) const SMS_KEY_MAP: u8 = 0x01;
pub(super) const SMS_KEY_LABEL: u8 = 0x02;
pub(super) const SMS_KEY_COLOR: u8 = 0x03;

pub(super) const SM_VALUE_SET: u8 = 0x00;
pub(super) const SM_VALUE_INC: u8 = 0x01;
pub(super) const SM_VALUE_DEC: u8 = 0x02;
pub(super) const SM_VALUE_FLIP: u8 = 0x03;
pub(super) const SM_VALUE_PRESS: u8 = 0x04;
pub(super) const SM_VALUE_SET10: u8 = 0x0a;
pub(super) const SM_VALUE_SET1: u8 = 0x0b;

/// One FreePiano song event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FpmEvent {
    pub time_ms: f64,
    pub a: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
}

/// Parsed/encodable FreePiano `.fpm` song.
#[derive(Clone, Debug)]
pub struct FpmFile {
    #[allow(dead_code)]
    pub version: u32,
    pub title: String,
    pub author: String,
    pub comment: String,
    pub instrument: String,
    pub events: Vec<FpmEvent>,
}

fn read_u32(data: &[u8], pos: &mut usize) -> Result<u32, String> {
    if *pos + 4 > data.len() {
        return Err("truncated uint32".to_string());
    }
    let v = u32::from_le_bytes(data[*pos..*pos + 4].try_into().unwrap());
    *pos += 4;
    Ok(v)
}

fn read_string(data: &[u8], pos: &mut usize) -> Result<String, String> {
    let len = read_u32(data, pos)? as usize;
    if *pos + len > data.len() {
        return Err("truncated string".to_string());
    }
    let raw = &data[*pos..*pos + len];
    *pos += len;
    // FreePiano on Chinese Windows writes titles/authors/comments in the
    // system ANSI code page (GBK). Prefer valid UTF-8; otherwise decode GBK so
    // Chinese song titles render instead of replacement characters.
    let s = match std::str::from_utf8(raw) {
        Ok(s) => s.to_string(),
        Err(_) => {
            let (cow, _, _) = encoding_rs::GB18030.decode(raw);
            cow.into_owned()
        }
    };
    Ok(s)
}

pub fn parse_fpm_bytes(data: &[u8]) -> Result<FpmFile, String> {
    if data.len() < MAGIC.len() + 4 {
        return Err("not a FreePiano song (too short)".to_string());
    }
    if &data[..MAGIC.len()] != MAGIC {
        return Err("missing FreePianoSong header".to_string());
    }
    let mut pos = MAGIC.len();
    let version = read_u32(data, &mut pos)?;
    let title = read_string(data, &mut pos)?;
    let author = read_string(data, &mut pos)?;
    let comment = read_string(data, &mut pos)?;
    let instrument = read_string(data, &mut pos)?;
    let packed = read_u32(data, &mut pos)? as usize;
    if pos + packed > data.len() {
        return Err("truncated compressed event data".to_string());
    }
    let mut decoder = ZlibDecoder::new(&data[pos..pos + packed]);
    let mut raw = Vec::new();
    decoder
        .read_to_end(&mut raw)
        .map_err(|e| format!("zlib decode failed: {e}"))?;
    if raw.len() % EVENT_SIZE != 0 {
        return Err(format!(
            "event stream size {} is not a multiple of {EVENT_SIZE}",
            raw.len()
        ));
    }
    let mut events = Vec::with_capacity(raw.len() / EVENT_SIZE);
    for chunk in raw.chunks_exact(EVENT_SIZE) {
        let time_ms = f64::from_le_bytes(chunk[..8].try_into().unwrap());
        if !time_ms.is_finite() {
            return Err("non-finite event time".to_string());
        }
        events.push(FpmEvent {
            time_ms: time_ms.max(0.0),
            a: chunk[8],
            b: chunk[9],
            c: chunk[10],
            d: chunk[11],
        });
    }
    Ok(FpmFile {
        version,
        title,
        author,
        comment,
        instrument,
        events,
    })
}

fn write_string(out: &mut Vec<u8>, s: &str) {
    // Match FreePiano's ANSI text encoding when the string has non-ASCII text
    // (GBK if representable, otherwise UTF-8).
    let bytes: Vec<u8> = if s.is_ascii() {
        s.as_bytes().to_vec()
    } else {
        let (cow, _, had_errors) = encoding_rs::GBK.encode(s);
        if had_errors {
            s.as_bytes().to_vec()
        } else {
            cow.into_owned()
        }
    };
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&bytes);
}

pub fn encode_fpm_bytes(file: &FpmFile) -> Result<Vec<u8>, String> {
    let mut raw = Vec::with_capacity(file.events.len() * EVENT_SIZE);
    for ev in &file.events {
        raw.extend_from_slice(&ev.time_ms.to_le_bytes());
        raw.push(ev.a);
        raw.push(ev.b);
        raw.push(ev.c);
        raw.push(ev.d);
        raw.extend_from_slice(&[0u8; 4]);
    }
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&raw)
        .map_err(|e| format!("zlib encode failed: {e}"))?;
    let packed = encoder
        .finish()
        .map_err(|e| format!("zlib finish failed: {e}"))?;
    let mut out = Vec::with_capacity(MAGIC.len() + 4 + 4 * 4 + 256 + packed.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&FILE_VERSION.to_le_bytes());
    write_string(&mut out, &file.title);
    write_string(&mut out, &file.author);
    write_string(&mut out, &file.comment);
    write_string(&mut out, &file.instrument);
    out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
    out.extend_from_slice(&packed);
    Ok(out)
}

pub fn load_fpm(path: &Path) -> Result<FpmFile, String> {
    let data = fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    parse_fpm_bytes(&data)
}

pub fn save_fpm(path: &Path, file: &FpmFile) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    let bytes = encode_fpm_bytes(file)?;
    fs::write(path, bytes).map_err(|e| format!("write {}: {e}", path.display()))
}
