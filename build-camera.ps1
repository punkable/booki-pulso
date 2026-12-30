# Build a self-contained Windows x64 preview from the checked-out sources.
param([switch]$Light, [switch]$Quality)
if ($Light -and $Quality) { throw "Choose either -Light or -Quality" }
$features = if ($Quality) { "quality" } else { "live" }
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
$flags = $env:RUSTFLAGS
$previous = $env:PULSE_CAMERA_DLL
try {
    $env:RUSTFLAGS = "$flags -C target-feature=+crt-static"
    cargo build --locked --release -p pulse-camera
    if ($LASTEXITCODE) { throw 'Camera build failed' }
    $env:RUSTFLAGS = $flags
    $env:PULSE_CAMERA_DLL = (Resolve-Path target/release/pulse_camera.dll).Path
    cargo rustc -p booki-pulse --bin booki-pulse --locked --release --features $features -- -C opt-level=s -C codegen-units=8
    if ($LASTEXITCODE) { throw 'Pulse build failed' }
    if ($env:GITHUB_ENV) {
        "PULSE_CAMERA_DLL=$env:PULSE_CAMERA_DLL" | Out-File $env:GITHUB_ENV -Append -Encoding utf8
    }
} finally {
    $env:RUSTFLAGS = $flags
    $env:PULSE_CAMERA_DLL = $previous
    Pop-Location
}
