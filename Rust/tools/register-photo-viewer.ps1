#requires -Version 5.1
# Register a candidate only. Windows Settings owns the user's default choices.
[CmdletBinding(SupportsShouldProcess, DefaultParameterSetName='Register')]
param(
    [Parameter(ParameterSetName='Register')]
    [string]$Exe = (Join-Path $PSScriptRoot 'TiefseeRust.exe'),
    [Parameter(Mandatory, ParameterSetName='Remove')]
    [switch]$Unregister
)
$ErrorActionPreference = 'Stop'
$user = [Microsoft.Win32.Registry]::CurrentUser
$name = 'Tiefsee4Rust'
$id = 'Tiefsee4Rust.Image'
$prog = "Software\Classes\$id"
$caps = "Software\$name\Capabilities"
$apps = 'Software\RegisteredApplications'
$extensions = '.jpg','.jpeg','.jpe','.jfif','.png','.apng','.bmp','.gif','.tif','.tiff','.webp'
$marker = 'Tiefsee4Rust.PhotoViewer.v1'

function Read-ViewerValue($Path, $Field) {
    $key = $user.OpenSubKey($Path)
    if ($key) {
        try { $key.GetValue($Field) } finally { $key.Dispose() }
    }
}
function Set-ViewerValues($Path, $Values) {
    $key = $user.CreateSubKey($Path)
    try {
        foreach ($entry in $Values.GetEnumerator()) { $key.SetValue($entry.Key, $entry.Value) }
    } finally { $key.Dispose() }
}
function Remove-ViewerValue($Path, $Field) {
    $key = $user.OpenSubKey($Path, $true)
    if ($key) {
        try { $key.DeleteValue($Field, $false) } finally { $key.Dispose() }
    }
}

# Refuse to replace an unrelated registration, even for the current user.
$registered = Read-ViewerValue $apps $name
if ($null -ne $registered -and $registered -ne $caps) { throw "Registration conflict for $name" }
foreach ($path in $prog, $caps) {
    $key = $user.OpenSubKey($path)
    if ($key) {
        try {
            if ($key.GetValue('RegistrationOwner') -ne $marker) { throw "Registration conflict at $path" }
        } finally { $key.Dispose() }
    }
}

if ($Unregister) {
    if ((Read-ViewerValue $prog 'RegistrationOwner') -ne $marker) { throw 'No managed registration found.' }
    foreach ($ext in $extensions) {
        $choice = "Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\$ext\UserChoice"
        if ((Read-ViewerValue $choice 'ProgId') -eq $id) {
            throw "Choose a different default for $ext in Windows Settings before unregistering."
        }
    }
    if (!$PSCmdlet.ShouldProcess("HKCU\$caps", 'Unregister photo viewer')) { return }
    if ($registered -eq $caps) { Remove-ViewerValue $apps $name }
    foreach ($ext in $extensions) { Remove-ViewerValue "Software\Classes\$ext\OpenWithProgids" $id }
    # Both private subtrees were checked for our marker above. Keep shared keys.
    $user.DeleteSubKeyTree($caps, $false)
    $user.DeleteSubKeyTree($prog, $false)
} else {
    $file = Get-Item -LiteralPath $Exe
    if ($file -isnot [IO.FileInfo] -or $file.Name -ne 'TiefseeRust.exe' -or $file.FullName.StartsWith('\\')) {
        throw 'Select the local TiefseeRust.exe in its permanent folder.'
    }
    if (!$PSCmdlet.ShouldProcess($file.FullName, 'Register current-user photo viewer candidate')) { return }
    $icon = '"' + $file.FullName + '",0'
    $command = '"' + $file.FullName + '" "%1"'
    $info = @{
        ApplicationName = $name
        ApplicationDescription = 'Tiefsee4Rust image viewer'
        ApplicationIcon = $icon
    }
    Set-ViewerValues $prog @{ RegistrationOwner=$marker; ''='Tiefsee4Rust Image' }
    Set-ViewerValues "$prog\Application" $info
    Set-ViewerValues "$prog\DefaultIcon" @{ ''=$icon }
    Set-ViewerValues "$prog\shell\open\command" @{ ''=$command }
    Set-ViewerValues $caps @{ RegistrationOwner=$marker }
    Set-ViewerValues $caps $info
    foreach ($ext in $extensions) {
        Set-ViewerValues "$caps\FileAssociations" @{ $ext=$id }
        $key = $user.CreateSubKey("Software\Classes\$ext\OpenWithProgids")
        try { $key.SetValue($id, [byte[]]@(), [Microsoft.Win32.RegistryValueKind]::None) }
        finally { $key.Dispose() }
    }
    Set-ViewerValues $apps @{ $name=$caps }
    "Registered $name for $($extensions -join ', ')"
    "Open command: $command"
    'Reopen Settings > Apps > Default apps and choose Tiefsee4Rust as your photo viewer.'
}
if (-not ('Tiefsee4Rust.ShellNotice' -as [type])) {
    Add-Type -Namespace Tiefsee4Rust -Name ShellNotice -MemberDefinition @'
        [System.Runtime.InteropServices.DllImport("shell32.dll")]
        public static extern void SHChangeNotify(int eventId, uint flags, System.IntPtr item1, System.IntPtr item2);
'@
}
# SHCNE_ASSOCCHANGED, SHCNF_IDLIST
[Tiefsee4Rust.ShellNotice]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
