//! Embed the application icon (and version metadata from Cargo.toml) into the exe resource table.
//!
//! Also stamps build metadata into the crate as `option_env!(...)` values
//! (see `main.rs` `build_profile` / `build_time` / `build_commit` /
//! `version_label`): profile name, target triple, git commit and the build
//! timestamp shown in debug/fast window titles.

fn main() {
    println!("cargo:rerun-if-changed=assets/favicon.ico");
    emit_build_info();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/favicon.ico");
        res.set("ProductName", "kwpiano");
        res.set("FileDescription", "kwpiano");
        res.compile().expect("failed to embed Windows resources");
        // Export the hybrid-GPU preference markers (see main.rs).
        println!("cargo:rustc-link-arg-bins=/EXPORT:NvOptimusEnablement,DATA");
        println!("cargo:rustc-link-arg-bins=/EXPORT:AmdPowerXpressRequestHighPerformance,DATA");
    }
}

/// Build metadata exposed to the crate as `option_env!(...)` values.
fn emit_build_info() {
    // Re-run when the source tree changes so plain `cargo fast` on Linux
    // (without build.ps1's KWPIANO_BUILD_TIME) does not keep a stale label.
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-env-changed=KWPIANO_BUILD_TIME");
    // Cargo reports PROFILE="release" for any profile that inherits release
    // (`--profile fast` looks like release there), so read the profile
    // directory out of OUT_DIR (`target/<profile>/build/...`) instead.
    let profile = profile_dir().unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=KWPIANO_PROFILE={profile}");
    if profile != "release" {
        println!("cargo:rustc-env=KWPIANO_DEBUG_BUILD=1");
    }
    if let Ok(target) = std::env::var("TARGET") {
        println!("cargo:rustc-env=KWPIANO_TARGET={target}");
    }
    emit_git_commit();
    // `build.ps1 -Fast` sets KWPIANO_BUILD_TIME so the timestamp is baked in
    // at build time; a plain `cargo fast` gets the current local time here.
    let ts = std::env::var("KWPIANO_BUILD_TIME")
        .ok()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(build_time_local);
    if !ts.is_empty() {
        println!("cargo:rustc-env=KWPIANO_BUILD_TIME={ts}");
    }
}

/// Short git commit of the source tree (empty for snapshot dirs without
/// `.git`). Also makes the build script re-run when HEAD moves.
fn emit_git_commit() {
    let rev = std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output();
    let Ok(rev) = rev else { return };
    if !rev.status.success() {
        return;
    }
    let sha = String::from_utf8_lossy(&rev.stdout).trim().to_string();
    if sha.is_empty() {
        return;
    }
    let dirty = std::process::Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=no"])
        .output()
        .map(|o| !o.stdout.is_empty())
        .unwrap_or(false);
    let commit = if dirty { format!("{sha}-dirty") } else { sha };
    println!("cargo:rustc-env=KWPIANO_GIT_COMMIT={commit}");
    if let Ok(gd) = std::process::Command::new("git")
        .args(["rev-parse", "--git-dir"])
        .output()
        && gd.status.success()
    {
        let dir = String::from_utf8_lossy(&gd.stdout).trim().to_string();
        if !dir.is_empty() {
            println!("cargo:rerun-if-changed={dir}/HEAD");
        }
    }
}

/// Name of the cargo profile directory: `debug`, `fast` or `release`.
///
/// OUT_DIR is `<target>/<profile>/build/<pkg>[/<hash>]/out` — the layout
/// differs between cargo versions (the hash is a dir level on newer cargo), so
/// take the path component right before the last `build` component.
fn profile_dir() -> Option<String> {
    let dir = std::env::var("OUT_DIR").ok()?;
    let comps: Vec<_> = std::path::Path::new(&dir).components().collect();
    let pos = comps.iter().rposition(|c| c.as_os_str() == "build")?;
    if pos == 0 {
        return None;
    }
    Some(comps[pos - 1].as_os_str().to_string_lossy().into_owned())
}

/// Current local time as "YYYY-MM-DD HH:MM:SS".
fn build_time_local() -> String {
    if let Ok(out) = std::process::Command::new("date")
        .args(["+%Y-%m-%d %H:%M:%S"])
        .output()
        && out.status.success()
    {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
            return s;
        }
    }
    build_time_utc()
}

/// Current time as "YYYY-MM-DD HH:MM:SS" (UTC). Std-only, no chrono dep.
fn build_time_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let days = secs.div_euclid(86400);
    let tod = secs.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}",
        tod / 3600,
        (tod % 3600) / 60,
        tod % 60
    )
}

/// Howard Hinnant's days-to-civil algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}
