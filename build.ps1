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
# The helper does not embed kwpiano's package version, so an unchanged helper
# source produces a byte-identical exe across releases. Reuse the cached build
# (or an existing dist helper) while lib/vst2 and the icon are unchanged; the
# versioned helper filename is still created below for the current release.
$host32Exe = "target\i686-pc-windows-msvc\release\kwpiano-vst2-host32.exe"
$host32Inputs = @()
$host32Inputs += Get-ChildItem "lib\vst2" -Recurse -File |
    Where-Object { $_.Extension -in ".rs", ".toml" } |
    ForEach-Object { $_.FullName }
if (Test-Path "assets\favicon.ico") {
    $host32Inputs += (Resolve-Path "assets\favicon.ico").Path
}
$host32NewestInput = ($host32Inputs |
    ForEach-Object { (Get-Item $_).LastWriteTimeUtc } |
    Measure-Object -Maximum).Maximum

$host32Candidates = @()
if (Test-Path $host32Exe) {
    $host32Candidates += (Get-Item $host32Exe).FullName
}
$host32Candidates += Get-ChildItem "dist" -Filter "kwpiano-vst2-host32-v*.exe" -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTimeUtc -Descending |
    ForEach-Object { $_.FullName }
$host32Cached = $host32Candidates |
    Where-Object { (Get-Item $_).LastWriteTimeUtc -ge $host32NewestInput } |
    Select-Object -First 1

if ($host32Cached) {
    Write-Host "vst2 host32: reusing cached $(Split-Path $host32Cached -Leaf) (no lib/vst2 changes)"
    $host32ToCopy = $host32Cached
} else {
    $installed = (& rustup target list --installed 2>$null) -split "`r?`n"
    if ($installed -notcontains "i686-pc-windows-msvc") {
        rustup target add i686-pc-windows-msvc
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
    cargo build --release -p kwpiano-vst2-host32 --target i686-pc-windows-msvc
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    $host32ToCopy = $host32Exe
}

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
Copy-Item $host32ToCopy $helper -Force
Remove-Item "dist\kwpiano-vst2-host32.exe" -Force -ErrorAction SilentlyContinue
Write-Host "built $dst, dist\kwpiano-latest.exe and $helper"
