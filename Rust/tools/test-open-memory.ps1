#requires -Version 7.2
# One real viewer per sample. Use dedicated fixture folders, since neighboring
# files can trigger the thumbnail rail. MB = 1,000,000 bytes. No working set trim.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Directory,
    [Parameter(Mandatory)][string[]]$Files,
    [ValidateSet('CPU','Auto','DX12')][string[]]$Modes = @('CPU','Auto'),
    [ValidateRange(2,60)][int]$Seconds = 3,
    [ValidateRange(1,10)][int]$Runs = 1
)
$ErrorActionPreference='Stop'
$root = (Resolve-Path -LiteralPath $Directory).Path
$exe = (Resolve-Path -LiteralPath (Join-Path $root 'TiefseeRust.exe')).Path
if (Test-Path -LiteralPath (Join-Path $root 'PortableMode')) { throw 'Use a test copy without PortableMode' }
if (-not ('ViewerMemory.Job' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
namespace ViewerMemory {
    public sealed class Job : IDisposable {
        [DllImport("kernel32.dll", SetLastError=true)]
        static extern IntPtr CreateJobObjectW(IntPtr attributes, IntPtr name);
        [DllImport("kernel32.dll", SetLastError=true)]
        static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);
        [DllImport("kernel32.dll", SetLastError=true)]
        static extern bool QueryInformationJobObject(IntPtr job, int infoClass, [Out] IntPtr[] data, int size, IntPtr returned);
        [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
        readonly IntPtr handle;
        // JOBOBJECT_BASIC_PROCESS_ID_LIST starts with two DWORDs, then ULONG_PTRs.
        readonly IntPtr[] ids = new IntPtr[66];
        public Job(Process p) {
            handle = CreateJobObjectW(IntPtr.Zero,IntPtr.Zero);
            if(handle==IntPtr.Zero) throw new Win32Exception();
            if(!AssignProcessToJobObject(handle,p.Handle)) {
                var e = new Win32Exception();
                Dispose();
                throw e;
            }
        }
        public long Children(int parent) {
            if(!QueryInformationJobObject(handle,3,ids,ids.Length*IntPtr.Size,IntPtr.Zero)) throw new Win32Exception();
            long bytes=0;
            int n=IntPtr.Size==8 ? (int)(ids[0].ToInt64()>>32) : ids[1].ToInt32();
            for(int i=0;i<n;i++) {
                int pid=ids[8/IntPtr.Size+i].ToInt32();
                if(pid==parent) continue;
                try { using(var child=Process.GetProcessById(pid)) bytes+=child.WorkingSet64; }
                catch(ArgumentException) {} // Child exited between enumeration and sampling.
                catch(InvalidOperationException) {}
            }
            return bytes;
        }
        public void Dispose() { CloseHandle(handle); }
    }
}
'@
}
foreach ($file in $Files) {
    $path=(Resolve-Path -LiteralPath $file).Path
    $report = & $exe --inspect $path | ForEach-Object { $_ }
    if ($LASTEXITCODE -or $report -notmatch "\t(\d+x\d+)\t(\d+)\t([^\t]+)\t") {throw "Cannot decode $path $report"}
    $dimensions=$Matches[1]
    $frames=$Matches[2]
    $decoder=$Matches[3]
    foreach ($mode in $Modes) {
        for ($run=1; $run -le $Runs; $run++) {
            $si=[Diagnostics.ProcessStartInfo]::new($exe)
            $si.UseShellExecute=$false
            $si.WorkingDirectory=$root
            $si.ArgumentList.Add($path)
            foreach ($key in 'TIEFSEE_CPU','TIEFSEE_DX12','TIEFSEE_BENCH') { [void]$si.Environment.Remove($key) }
            if ($mode -eq 'CPU') { $si.Environment['TIEFSEE_CPU']='1' }
            if ($mode -eq 'DX12') { $si.Environment['TIEFSEE_DX12']='1' }
            $si.Environment['LOCALAPPDATA']=Join-Path ([IO.Path]::GetTempPath()) ('TiefseeOpen-'+[guid]::NewGuid().ToString('N'))
            $job=$null
            $proc=[Diagnostics.Process]::Start($si)
            try {
                $job=[ViewerMemory.Job]::new($proc)
                $timer=[Diagnostics.Stopwatch]::StartNew()
                $peak=0L
                $children=0L
                $lastChild=0
                $samples=[Collections.Generic.List[long]]::new()
                do {
                    if ($proc.HasExited) { throw "Unexpected exit for $path" }
                    $proc.Refresh()
                    $now=$timer.ElapsedMilliseconds
                    $ws=$proc.WorkingSet64
                    $child=$job.Children($proc.Id)
                    $peak=[Math]::Max($peak,($ws+$child))
                    $children=[Math]::Max($children,$child)
                    if ($child) { $lastChild=$now }
                    if (($now -ge $Seconds*1000-500) -and ($now-$lastChild -ge 500)) {
                        $samples.Add($ws)
                    }
                    if ($now -gt 90000) {throw "Timeout for $path"}
                    [Threading.Thread]::Sleep(10)
                } while ($now -lt $Seconds*1000 -or $now-$lastChild -lt 1000)
                if (!$proc.MainWindowHandle -or !$samples.Count) { throw "Missing window or samples for $path" }
                $samples.Sort()
                $gpuModule=[bool]($proc.Modules | Where-Object ModuleName -Match '^(vulkan-1|d3d12)\.dll$')
                [pscustomobject]@{
                    File=[IO.Path]::GetFileName($path); Mode=$mode; Run=$run; Size=$dimensions
                    Frames=$frames; Decoder=$decoder; GpuModule=$gpuModule
                    ViewMB=[Math]::Round($samples[[int][Math]::Floor($samples.Count/2)]/1e6,2)
                    PeakMB=[Math]::Round($proc.PeakWorkingSet64/1e6,2)
                    ChildPeakMB=[Math]::Round($children/1e6,2)
                    CombinedPeakMB=[Math]::Round($peak/1e6,2)
                    PrivateCommitMB=[Math]::Round($proc.PrivateMemorySize64/1e6,2)
                }
            } finally {
                try {
                    if (!$proc.HasExited) {
                        [void]$proc.CloseMainWindow()
                        if (!$proc.WaitForExit(5000)) {throw 'Test viewer did not close'}
                    }
                } finally {
                    $proc.Dispose()
                    if ($job) { $job.Dispose() }
                }
            }
        }
    }
}
