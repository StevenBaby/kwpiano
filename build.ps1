# Build release exe and copy it to dist\kwpiano-v<version>.exe and dist\kwpiano-latest.exe
# Use -Fast for local development: skips LTO/single-CGU and skips versioned/32-bit builds.
param([switch]$Fast)
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

# cargo may not be on PATH when invoked from a non-shell session
$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if (Test-Path $cargoBin) { $env:PATH = "$cargoBin;$env:PATH" }

# Ask running instances to close gracefully first: killing a process that holds a
# WinMM MIDI input port can leave the USB MIDI endpoint wedged until the keyboard
# is re-plugged. Wait a moment, then force-kill whatever refused to exit.
function Stop-KwpianoGracefully {
    $procs = @()
    $procs += Get-Process -Name "kwpiano-latest", "kwpiano-v*" -ErrorAction SilentlyContinue
    # Leave debug builds (target\debug\kwpiano.exe) alone so an open dev window survives.
    $procs += Get-Process -Name "kwpiano" -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -like "*\target\release\kwpiano.exe" }
    foreach ($p in $procs) {
        try { [void]$p.CloseMainWindow() } catch {}
    }
    if ($procs.Count -gt 0) {
        # Wait up to 5 s for a graceful exit: force-killing a process that holds a
        # WinMM MIDI port can wedge the USB MIDI endpoint until the keyboard is
        # re-plugged, so only kill if the window really refuses to close.
        $deadline = (Get-Date).AddSeconds(5)
        while ((Get-Date) -lt $deadline) {
            $alive = @($procs | Where-Object { -not $_.HasExited })
            if ($alive.Count -eq 0) { break }
            Start-Sleep -Milliseconds 100
        }
        foreach ($p in $procs) {
            try { if (-not $p.HasExited) { $p.Kill() } } catch {}
        }
        Start-Sleep -Milliseconds 300
    }
}

Stop-KwpianoGracefully

$metaJson = & cargo metadata --no-deps --format-version 1
if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed" }
$version = (($metaJson | ConvertFrom-Json).packages | Where-Object { $_.name -eq "kwpiano" } | Select-Object -First 1).version
if (-not $version) { throw "cannot read kwpiano version from cargo metadata" }

$buildLabel = $null
if ($Fast) {
    # Match `cargo fast`: no RUSTFLAGS, so both commands share the incremental cache.
    Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
    $now = Get-Date
    Remove-Item Env:KWPIANO_BUILD_LABEL -ErrorAction SilentlyContinue
    $env:KWPIANO_BUILD_TIME = $now.ToString("yyyy-MM-dd HH:mm:ss")
    $buildLabel = "fast $($env:KWPIANO_BUILD_TIME)"
    Write-Host "fast build label: v$version $buildLabel"
    cargo build --profile fast
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    New-Item -ItemType Directory -Force dist | Out-Null
    $copied = $false
    for ($i = 0; $i -lt 10 -and -not $copied; $i++) {
        try {
            Copy-Item "target\fast\kwpiano.exe" "dist\kwpiano-latest.exe" -Force -ErrorAction Stop
            $copied = $true
        } catch {
            Stop-KwpianoGracefully
        }
    }
    if (-not $copied) { throw "cannot overwrite dist\kwpiano-latest.exe (still in use)" }
    Write-Host "fast-built dist\kwpiano-latest.exe (v$version $buildLabel; profile fast; versioned exe/32-bit host untouched)"
    exit 0
}
Remove-Item Env:KWPIANO_BUILD_LABEL -ErrorAction SilentlyContinue
Remove-Item Env:KWPIANO_BUILD_TIME -ErrorAction SilentlyContinue

# Strip local machine paths (cargo registry, rustup toolchain, repo root) from
# panic/debug location strings embedded in the shipped executables.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE ".rustup" }
$repoRoot = (Get-Location).Path
$env:RUSTFLAGS = @(
    "--remap-path-prefix=$cargoHome=cargo",
    "--remap-path-prefix=$rustupHome=rustup",
    "--remap-path-prefix=$repoRoot=kwpiano"
) -join " "

cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# 32-bit VST2 host helper (shared-memory audio bridge + editor window).
$installed = (& rustup target list --installed 2>$null) -split "`r?`n"
if ($installed -notcontains "i686-pc-windows-msvc") {
    rustup target add i686-pc-windows-msvc
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
cargo build --release -p kwpiano-vst2-host32 --target i686-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

New-Item -ItemType Directory -Force dist | Out-Null
$dst = Join-Path "dist" "kwpiano-v$version.exe"
Copy-Item "target\release\kwpiano.exe" $dst -Force
# kwpiano-latest.exe is the exe people double-click: it may be relaunched while cargo
# is compiling, so retry the copy (stopping the process again) a few times.
$copied = $false
for ($i = 0; $i -lt 10 -and -not $copied; $i++) {
    try {
        Copy-Item "target\release\kwpiano.exe" "dist\kwpiano-latest.exe" -Force -ErrorAction Stop
        $copied = $true
    } catch {
        Stop-KwpianoGracefully
    }
}
if (-not $copied) { throw "cannot overwrite dist\kwpiano-latest.exe (still in use)" }
$helper = "dist\kwpiano-vst2-host32-v$version.exe"
Copy-Item "target\i686-pc-windows-msvc\release\kwpiano-vst2-host32.exe" $helper -Force
Remove-Item "dist\kwpiano-vst2-host32.exe" -Force -ErrorAction SilentlyContinue
Write-Host "built $dst, dist\kwpiano-latest.exe and $helper"
