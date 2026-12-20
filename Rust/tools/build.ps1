#requires -Version 7.2
[CmdletBinding()]
param([string]$Cache = "$PSScriptRoot\..\target\downloads",[switch]$Compatibility)
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $out = if ($Compatibility) { Join-Path $PWD 'dist' } else { Join-Path $PWD 'dist-native' }
    $features = @()
    if ($Compatibility) { $features = @('--features','webview-compat') }
    $target = (rustc -vV | Select-String '^host: ').Line.Split(' ')[1]
    if ($target -notlike 'x86_64-pc-windows-*'){throw 'Requires Windows x64 Rust toolchain'}
    cargo fetch --locked --target $target
    if ($LASTEXITCODE){throw 'Dependency download failed'}
    cargo fmt --all -- --check
    if ($LASTEXITCODE){throw 'Formatting checks failed'}
    cargo clippy --release --locked --offline @features --all-targets -- -D warnings
    if ($LASTEXITCODE){throw 'Clippy failed'}
    cargo test --release --locked --offline @features
    if ($LASTEXITCODE){throw 'Rust tests failed'}
    cargo build --release --locked --offline @features
    if ($LASTEXITCODE){throw 'Release build failed'}
    $meta = cargo metadata --locked --offline --format-version 1 --filter-platform $target | ConvertFrom-Json
    if ($LASTEXITCODE){throw 'Dependency metadata missing'}
    & "$PSScriptRoot\prepare-codecs.ps1" -Cache $Cache -Output (Join-Path $out codecs)
    Copy-Item -LiteralPath (Join-Path $meta.target_directory 'release\tiefsee-rust.exe') -Destination (Join-Path $out TiefseeRust.exe)
    & "$PSScriptRoot\notices.ps1" -Packages $meta.packages -Output (Join-Path $out licenses)
    & "$PSScriptRoot\test-formats.ps1" -Exe (Join-Path $out TiefseeRust.exe)
} finally { Pop-Location }
