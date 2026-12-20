#requires -Version 7.2
param([Parameter(Mandatory)]$Packages,[Parameter(Mandatory)][string]$Output)
$ErrorActionPreference='Stop'
$out = $Output
New-Item -ItemType Directory -Path $out -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\..\LICENSE') -Destination (Join-Path $out 'Tiefsee4-MIT.txt')
Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\licenses\fluent-system-icons\LICENSE') -Destination (Join-Path $out 'Fluent-System-Icons-MIT.txt')
$index = foreach ($pkg in ($Packages | Sort-Object name,version)) {
    if ($null -eq $pkg.source) {continue}
    $id = "$($pkg.name)-$($pkg.version)"
    $from = Split-Path $pkg.manifest_path
    $to = Join-Path $out $id
    $licenses = Get-ChildItem -LiteralPath $from -File -Recurse | Where-Object {
        $_.Name -match '^(licen[cs]e|copying|unlicense|copyright|notice|ofl\.txt|ufl\.txt|emoji-icon-font-mit-license\.txt|Hack-Regular\.txt)' -and
        $_.Extension -notin '.rs','.toml'
    }
    # The 5.5.0 crate excludes the upstream license from its package include list.
    if (!$licenses -and $id -eq 'clipboard-win-5.5.0' -and $pkg.license -eq 'BSL-1.0') {
        $from = Join-Path $PSScriptRoot "..\licenses\$id"
        $licenses = Get-Item -LiteralPath (Join-Path $from 'LICENSE')
    }
    foreach($license in $licenses){
        $name = [IO.Path]::GetRelativePath($from,$license.FullName)
        $dest = Join-Path $to $name
        New-Item -ItemType Directory -Force -Path (Split-Path $dest) | Out-Null
        Copy-Item -LiteralPath $license.FullName -Destination $dest
    }
    if ($pkg.name -eq 'wgpu'){Copy-Item -LiteralPath (Join-Path $from 'LICENSE.APACHE') -Destination (Join-Path $out 'Apache-2.0.txt')}
    if (!$licenses -and $pkg.license -notmatch 'Apache-2.0|CC0-1.0'){throw "Check license for $id"}
    "$id | $($pkg.license) | https://crates.io/crates/$($pkg.name)/$($pkg.version) | $($pkg.repository)"
}
$index | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $out 'rust-sources.txt')
Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\THIRD-PARTY.md') -Destination (Join-Path $out 'THIRD-PARTY.md')
