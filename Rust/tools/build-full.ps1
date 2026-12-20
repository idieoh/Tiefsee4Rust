#requires -Version 7.2
[CmdletBinding()]
param(
    [string]$Cache = "$PSScriptRoot\..\target\downloads",
    [switch]$ReuseWasm,
    [switch]$ReuseNodeModules,
    [switch]$SkipNative
)
$ErrorActionPreference = 'Stop'
function Invoke-Checked([string]$Tool, [string[]]$Options) {
    & $Tool @Options
    if ($LASTEXITCODE) { throw "$Tool failed ($LASTEXITCODE)" }
}
Push-Location (Join-Path $PSScriptRoot '..\..')
try {
    if (Get-Process -Name Tiefsee,TiefseeRust -ErrorAction SilentlyContinue) {
        throw 'Close running Tiefsee windows before building.'
    }
    if (!$SkipNative) { & "$PSScriptRoot\build.ps1" -Cache $Cache -Compatibility }
    if (!(Test-Path -LiteralPath .\Rust\dist\TiefseeRust.exe)) { throw 'Build the native viewer first.' }
    Push-Location .\Www
    try {
        if (!$ReuseNodeModules) { Invoke-Checked npm.cmd @('ci', '--no-audit', '--no-fund') }
        if (!$ReuseWasm) { Invoke-Checked .\node_modules\.bin\gulp.cmd @('build-rust') }
        foreach ($name in 'tiefsee_wasm.js','tiefsee_wasm_bg.wasm','tiefsee_wasm.d.ts') {
            if (!(Test-Path -LiteralPath ".\wasm\$name")) { throw "Missing $name" }
        }
        Invoke-Checked .\node_modules\.bin\tsc.cmd @('--noEmit','--pretty','false')
        Invoke-Checked npm.cmd @('test')
        Invoke-Checked .\node_modules\.bin\gulp.cmd @('--series','svg','ejs','scss','ts','copy-files')
    } finally { Pop-Location }
    $common = @('-p:BuildNativeHost=false','-p:RustCompanion=true')
    Invoke-Checked dotnet (@('run','--project','Tests/Tiefsee.Tests/Tiefsee.Tests.csproj') + $common)
    $out = [IO.Path]::GetFullPath("$PSScriptRoot\..\dist\full")
    Invoke-Checked dotnet (@('build','Tiefsee/Tiefsee.csproj','-c','Release','-p:UseAppHost=true','-o',$out) + $common)
    $web = Join-Path $out 'Www'
    $profile = Join-Path $out 'PortableMode'
    New-Item -ItemType Directory -Path $web,$profile -Force | Out-Null
    Copy-Item -Path '.\Output\Www\*' -Destination $web -Recurse -Force
    $ini = Join-Path $profile 'Start.ini'
    if (!(Test-Path -LiteralPath $ini)) {
        # QuickStart (2) exits with the last window. Never replace the user's choice.
        @('[setting]', 'startType=2') | Set-Content -LiteralPath $ini -Encoding ascii
    }
    foreach ($f in 'Tiefsee.exe','Tiefsee.dll','Tiefsee.runtimeconfig.json','Www\MainWindow.html',
        'Www\js\MainWindow.js','Www\wasm\tiefsee_wasm_bg.wasm','x64\7z.dll','sqlite3.dll') {
        if (!(Test-Path -LiteralPath (Join-Path $out $f))) { throw "Missing $f" }
    }
    "Full viewer ready in $out"
} finally { Pop-Location }
