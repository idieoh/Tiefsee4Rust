# Official portable packages only. No PATH or registry changes.
#requires -Version 5.1
param([string]$Cache, [string]$Output)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$portable = Test-Path -LiteralPath (Join-Path $PSScriptRoot 'TiefseeRust.exe') -PathType Leaf
if (!$Cache) { $Cache = if ($portable) { "$PSScriptRoot\downloads" } else { "$PSScriptRoot\..\target\downloads" } }
if (!$Output) { $Output = if ($portable) { "$PSScriptRoot\codecs" } else { "$PSScriptRoot\..\dist\codecs" } }
$zip = Join-Path $env:ProgramFiles '7-Zip\7z.exe'
if (-not (Test-Path -LiteralPath $zip)) { $zip = (Get-Command 7z.exe -CommandType Application -ErrorAction SilentlyContinue).Source }
if (!$zip) { throw 'Please install 7-Zip before installing the optional codecs.' }
function Get-VerifiedPackage([string]$Name,[string]$Uri,[string]$Digest) {
    $path = Join-Path $Cache $Name
    if (-not (Test-Path -LiteralPath $path)) {
        Write-Output "Downloading $Name" | Out-Host
        Invoke-WebRequest -UseBasicParsing -Uri $Uri -OutFile $path
    }
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $path).Hash -ne $Digest) {throw "Checksum mismatch: $Name. Remove the cached archive and try again."}
    return $path
}
New-Item -ItemType Directory -Force -Path $Cache,$Output | Out-Null
$v = Get-VerifiedPackage 'vips.zip' 'https://github.com/libvips/build-win64-mxe/releases/download/v8.19.0/vips-dev-x64-all-8.19.0.zip' '93ec360ed025340fc50772a1cf708713c2b2f0031f79aaa56887073ec9ca49e9'
$m = Get-VerifiedPackage 'magick.7z' 'https://github.com/ImageMagick/ImageMagick/releases/download/7.1.2-38/ImageMagick-7.1.2-38-portable-Q16-HDRI-x64.7z' '709ceb8d7284812a6f0cf9ab233467271a8e5ed8915cb5383afe91e4fd1da320'
& $zip x $v "-o$Output" -y 'vips-dev-8.19/bin' 'vips-dev-8.19/share' 'vips-dev-8.19/etc' 'vips-dev-8.19/LICENSE' 'vips-dev-8.19/README.md' 'vips-dev-8.19/versions.json'
if ($LASTEXITCODE) {throw 'libvips unpack failed'}
& $zip x $m "-o$Output\magick" -y 'magick.exe' '*.xml' '*.txt' '*.icc' 'ChangeLog.md'
if ($LASTEXITCODE) {throw 'ImageMagick unpack failed'}
foreach($name in 'magick\magick.exe','magick\NOTICE.txt','vips-dev-8.19\bin\vips.exe','vips-dev-8.19\LICENSE') {
    if(-not (Test-Path -LiteralPath (Join-Path $Output $name))){ throw "Missing $name" }
}
"Verified and extracted codecs to $Output"
