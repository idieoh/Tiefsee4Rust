#requires -Version 7.2
[CmdletBinding()]
param([string]$Cache = "$PSScriptRoot\..\target\downloads")
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $target = (rustc -vV | Select-String '^host: ').Line.Split(' ')[1]
    if ($target -notlike 'x86_64-pc-windows-*'){throw 'Requires Windows x64 Rust toolchain'}
    cargo fetch --locked --target $target
    if ($LASTEXITCODE){throw 'Dependency download failed'}
    cargo fmt --all -- --check
    if ($LASTEXITCODE){throw 'Formatting checks failed'}
    cargo clippy --release --locked --offline --all-targets -- -D warnings
    if ($LASTEXITCODE){throw 'Clippy failed'}
    cargo test --release --locked --offline
    if ($LASTEXITCODE){throw 'Rust tests failed'}
    cargo build --release --locked --offline
    if ($LASTEXITCODE){throw 'Release build failed'}
    $meta = cargo metadata --locked --offline --format-version 1 --filter-platform $target | ConvertFrom-Json
    if ($LASTEXITCODE){throw 'Dependency metadata missing'}
    & "$PSScriptRoot\prepare-codecs.ps1" -Cache $Cache
    Copy-Item -LiteralPath (Join-Path $meta.target_directory 'release\tiefsee-rust.exe') -Destination .\dist\TiefseeRust.exe
    & "$PSScriptRoot\notices.ps1" -Packages $meta.packages
    & "$PSScriptRoot\test-formats.ps1"
} finally { Pop-Location }
