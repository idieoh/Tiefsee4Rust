#requires -Version 5.1
# Launch a real, visible window without an input file. Report decimal MB.
# Only the process created by this script is measured and asked to close.
[CmdletBinding()]
param(
    [string]$Directory,
    [ValidateRange(1,10)][int]$Runs = 3,
    [switch]$Cpu
)
$ErrorActionPreference = 'Stop'
if (!$Directory) { $Directory = Join-Path $PSScriptRoot '..\dist-native' }
$root = (Resolve-Path -LiteralPath $Directory).Path
$exe = (Resolve-Path -LiteralPath (Join-Path $root 'TiefseeRust.exe')).Path
$si = [Diagnostics.ProcessStartInfo]::new($exe)
$si.UseShellExecute = $false
$si.WorkingDirectory = $root
$vars = $si.EnvironmentVariables
foreach ($name in 'TIEFSEE_BENCH','TIEFSEE_CPU','TIEFSEE_DX12') { $vars.Remove($name) }
$vars['LOCALAPPDATA'] = Join-Path ([IO.Path]::GetTempPath()) ('TiefseeIdle-' + [guid]::NewGuid().ToString('N'))
if ($Cpu) { $vars['TIEFSEE_CPU'] = '1' }
if (Test-Path -LiteralPath (Join-Path $root 'PortableMode') -PathType Container) {
    throw 'Use a clean distribution without PortableMode to avoid reading personal settings.'
}
$worst = 0L
for ($run = 1; $run -le $Runs; $run++) {
    $proc = [Diagnostics.Process]::Start($si)
    try {
        $timer = [Diagnostics.Stopwatch]::StartNew()
        while (!$proc.MainWindowHandle) {
            if ($proc.HasExited -or $timer.Elapsed.TotalSeconds -gt 15) {throw 'No viewer window'}
            Start-Sleep -Milliseconds 50
            $proc.Refresh()
        }
        Start-Sleep -Seconds 3
        $maxWorking = 0L
        $maxPrivate = 0L
        $maxCommit = 0L
        for ($sample = 0; $sample -lt 3; $sample++) {
            $stats = Get-CimInstance -ClassName Win32_PerfRawData_PerfProc_Process -Filter "IDProcess = $($proc.Id)"
            if (!$stats.WorkingSetPrivate) { throw 'No private working set counter available' }
            $proc.Refresh()
            if ($proc.HasExited -or !$proc.MainWindowHandle -or !$proc.Responding) {throw 'No active viewer window'}
            $maxWorking = [Math]::Max($maxWorking, [long]$proc.WorkingSet64)
            $maxPrivate = [Math]::Max($maxPrivate, [long]$stats.WorkingSetPrivate)
            $maxCommit = [Math]::Max($maxCommit, [long]$proc.PrivateMemorySize64)
            if ($sample -lt 2) { Start-Sleep -Milliseconds 350 }
        }
        $worst = [Math]::Max($worst,$maxWorking)
        $grade = if ($maxWorking -le 20000000) {'Perfect'} elseif ($maxWorking -le 50000000) {'Pass'} else {'Fail'}
        [pscustomobject]@{
            Run = $run
            WorkingSetMB = [math]::Round($maxWorking / 1e6,3)
            PrivateWorkingSetMB = [math]::Round($maxPrivate / 1e6,3)
            PrivateCommitMB = [math]::Round($maxCommit / 1e6,3)
            PeakWorkingSetMB = [math]::Round($proc.PeakWorkingSet64 / 1e6,3)
            Grade = $grade
        }
        if ($proc.Modules | Where-Object { $_.ModuleName -match '^(vulkan-1|d3d12|webview2loader|msedgewebview2|coreclr|hostfxr)\.dll$' }) {
            throw 'Unexpected graphics, browser or CLR module loaded before opening a file'
        }
    } finally {
        try {
            if (!$proc.HasExited) {
                [void]$proc.CloseMainWindow()
                if (!$proc.WaitForExit(5000)) {throw 'The test window did not close'}
            }
        } finally { $proc.Dispose() }
    }
}
if ($worst -gt 50000000) {throw 'Idle working set exceeds 50 MB'}
