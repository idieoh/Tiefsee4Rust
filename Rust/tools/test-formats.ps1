#requires -Version 7.2
[CmdletBinding()]
param([string]$Exe = "$PSScriptRoot\..\dist-native\TiefseeRust.exe", [string]$Guard)
$ErrorActionPreference = 'Stop'
$fixtureDir = Join-Path $PSScriptRoot '..\..\Tests\Tiefsee.Tests\TestData'
$source = Get-Content -LiteralPath "$PSScriptRoot\..\src\decode.rs" -Raw -Encoding utf8 -ErrorAction Stop
$formats = [regex]::Match($source,'pub const EXT: &str = "([^"]+)"').Groups[1].Value.Split(' ')
if ($formats.Count -lt 65) { throw 'Could not read the native image extensions' }
$fixtures = Get-ChildItem -File -LiteralPath $fixtureDir | Where-Object { $_.Extension.TrimStart('.') -in $formats }
if ($fixtures.Count -lt 63) {throw 'Test data or native format list is incomplete'}
$program = if ($Guard) {$Guard} else {$Exe}
$prefix = if ($Guard) { @('--formats', (Resolve-Path -LiteralPath $Exe).Path) } else { @() }
$lines = & $program @prefix --inspect $fixtures.FullName | ForEach-Object {$_}
if ($LASTEXITCODE -ne 0 -or $lines.Count -ne $fixtures.Count) {throw 'Unexpected decoder exit or incomplete report'}
$decoded = @{}
foreach ($line in $lines) {
    $cols = $line.Split([char]9)
    if ($cols.Length -ne 6 -or $cols[1] -notmatch '^[1-9][0-9]*x[1-9][0-9]*$') {throw $line}
    $decoded[$cols[0]] = $cols
    $line
}
foreach ($item in $fixtures) {
    if (-not $decoded.ContainsKey($item.Name)){throw "Missing $($item.Name)"}
}
foreach ($file in 'animation-late.apng','animation.apng','animation.gif','animation-loop4.gif','animation.webp'){
    if ($decoded[$file][2] -ne '2'){throw "Expected 2 frames in $file"}
}
if ($decoded['colors-orient-6.png'][1] -ne '64x96'){throw 'Unexpected EXIF orientation'}
foreach ($file in 'colors-alpha.png','colors-alpha.webp') {
    if ($decoded[$file][5] -notmatch ', 128\]$'){throw "Unexpected alpha in $file"}
}
foreach ($file in 'colors.png','colors.bmp','colors.jpg','colors.webp','colors.heic','colors.avif','colors.psd','colors.jxl','colors.jxr','colors.qoi','colors.jp2'){
    $rgba = $decoded[$file][5] | ConvertFrom-Json
    $target = 20,200,210,255
    foreach ($n in 0..3) {
        if ([Math]::Abs($rgba[$n] - $target[$n]) -gt 18) {throw "Unexpected center pixel in $file"}
    }
}
"Decoded $($decoded.Count) files, $(($fixtures.Extension | Sort-Object -Unique).Count) extensions."
