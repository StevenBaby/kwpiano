//! User Prelude engine models stored as JSON files in `<data dir>\engine\prelude`.
//!
//! Each model captures one complete Prelude sound patch plus the global
//! Prelude controls (tune / width / sustain voices).

use crate::synth::{PreludeParams, PreludePatch};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PreludeUserEngine {
    pub params: PreludeParams,
    pub patch: PreludePatch,
}

impl PreludeUserEngine {
    pub fn clamped(self) -> Self {
        Self {
            params: self.params.clamped(),
            patch: self.patch.clamped(),
        }
    }
}

pub fn user_engine_dir() -> PathBuf {
    crate::paths::engine_dir().join("prelude")
}

pub fn ensure_user_engine_dir() -> Option<PathBuf> {
    let dir = user_engine_dir();
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

pub fn model_path(name: &str) -> PathBuf {
    user_engine_dir().join(format!("{name}.json"))
}

pub(crate) fn save_to_path(path: &Path, model: &PreludeUserEngine) -> Result<(), String> {
    let json = serde_json::to_string_pretty(model)
        .map_err(|e| format!("serialize Prelude engine: {e}"))?;
    std::fs::write(path, format!("{json}\n")).map_err(|e| format!("write {}: {e}", path.display()))
}

pub(crate) fn load_from_path(path: &Path) -> Result<PreludeUserEngine, String> {
    let text =
        std::fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("parse {}: {e}", path.display()))
}

pub fn save(name: &str, model: &PreludeUserEngine) -> Result<PathBuf, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("empty Prelude engine name".to_string());
    }
    let Some(dir) = ensure_user_engine_dir() else {
        return Err("cannot create user Prelude engine folder".to_string());
    };
    let path = dir.join(format!("{name}.json"));
    save_to_path(&path, model)?;
    Ok(path)
}

pub fn load_file(path: &Path) -> Result<(String, PreludeUserEngine), String> {
    let model = load_from_path(path)?.clamped();
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("engine")
        .to_string();
    Ok((name, model))
}

pub fn load_all() -> Vec<(String, PreludeUserEngine)> {
    let dir = user_engine_dir();
    if !dir.is_dir() {
        return Vec::new();
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|it| {
            it.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("json"))
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort_by_key(|p| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
    });
    let mut models: Vec<(String, PreludeUserEngine)> = Vec::new();
    for path in files {
        match load_file(&path) {
            Ok((name, model)) => {
                if let Some(pos) = models
                    .iter()
                    .position(|(n, _)| n.eq_ignore_ascii_case(&name))
                {
                    models[pos] = (name, model);
                } else {
                    models.push((name, model));
                }
            }
            Err(e) => crate::log::log(format!("Prelude engine skipped: {e}")),
        }
    }
    models
}

pub fn remove(name: &str) -> Result<(), String> {
    let path = model_path(name);
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| format!("remove {}: {e}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::Preset;

    #[test]
    fn user_prelude_engine_roundtrips_json() {
        let model = PreludeUserEngine {
            params: PreludeParams {
                tune_cents: 12.0,
                width: 120.0,
                sustain_voices: 20.0,
            },
            patch: PreludePatch::factory(Preset::Organ),
        }
        .clamped();
        let path = std::env::temp_dir().join(format!(
            "kwpiano-prelude-engine-test-{}.json",
            std::process::id()
        ));
        save_to_path(&path, &model).expect("save prelude model");
        let (name, back) = load_file(&path).expect("load prelude model");
        let _ = std::fs::remove_file(&path);
        assert_eq!(
            name,
            format!("kwpiano-prelude-engine-test-{}", std::process::id())
        );
        assert_eq!(back, model);
    }
}
