param(
    [Parameter(Mandatory)][string]$Installer,
    [Parameter(Mandatory)][string]$ExpectedInstallerHash,
    [Parameter(Mandatory)][string]$ExpectedExeHash,
    [Parameter(Mandatory)][string]$OldInstaller,
    [Parameter(Mandatory)][string]$ExpectedOldInstallerHash,
    [Parameter(Mandatory)][string]$Output,
    [switch]$ConfirmDisposableVm
)
. "$PSScriptRoot\candidate-common.ps1"
. "$PSScriptRoot\candidate-identity.ps1"
# A temp /DIR is NOT isolation: AppId, uninstall keys and shortcuts remain global.
if (-not $ConfirmDisposableVm) { throw 'Requires explicit disposable-VM acknowledgement; never run on the reference workstation' }
$machine = Get-CimInstance Win32_ComputerSystem -OperationTimeoutSec 10
if ($machine.Model -notmatch 'Virtual Machine|VMware|VirtualBox|KVM|QEMU' -or
    $env:GPUROUTE_DISPOSABLE_VM -ne 'SNAPSHOT_READY_NO_USER_DATA') { throw 'Requires a genuine disposable VM and snapshot acknowledgement; HypervisorPresent alone is insufficient' }
Assert-CandidateHash $Installer $ExpectedInstallerHash
Assert-CandidateHash $OldInstaller $ExpectedOldInstallerHash
if (Test-Path -LiteralPath $Output) { throw 'VM evidence output already exists' }
$id = (Get-LegacyInstallerIdentity '{{8D6E4A21-3C9B-4E12-9A77-21D9C04E6B11}}') + '_is1'
$uninstallKey = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$id"
if (Test-Path -LiteralPath $uninstallKey) { throw 'VM is not fresh; restore snapshot first' }
New-Item -ItemType Directory -Path $Output | Out-Null
$Output = (Resolve-Path -LiteralPath $Output).Path
$root = Join-Path $Output 'installed'
function Install([string]$Setup, [string]$Log) {
    Wait-CandidateProcess (Start-Process -FilePath $Setup -ArgumentList @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/SP-', "/DIR=`"$root`"", "/LOG=`"$Output\$Log`"") -PassThru) 120000
}
function Assert-Installed([string]$Scenario) {
    $exe = Join-Path $root 'GpuRoute.exe'
    Assert-CandidateHash $exe $ExpectedExeHash
    $null = & "$PSScriptRoot\verify-pe-resources.ps1" -Exe $exe
    $identity = Get-ItemProperty -LiteralPath $uninstallKey
    if ($identity.DisplayVersion -ne '1.1.0') { throw 'Uninstall identity/version mismatch' }
    $directory = Join-Path $Output "$Scenario-mock"
    Wait-CandidateProcess (Start-Process -FilePath $exe -ArgumentList @('--smoke-output', "`"$directory`"", '--demo','100','--malformed') -PassThru)
    $null = Read-CandidateSmoke $directory 100 'hardware'
    $shortcut = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'GpuRoute\GpuRoute.lnk'
    $shell = New-Object -ComObject WScript.Shell
    try {
        $link = $shell.CreateShortcut($shortcut)
        if ($link.TargetPath -ne $exe -or $link.Arguments -ne '--live') { throw 'Installed shortcut does not launch the real product' }
    } finally { [void][Runtime.InteropServices.Marshal]::ReleaseComObject($shell) }
}
function Uninstall {
    Wait-CandidateProcess (Start-Process -FilePath (Join-Path $root 'unins000.exe') -ArgumentList @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART') -PassThru) 120000
    if ((Test-Path -LiteralPath (Join-Path $root 'GpuRoute.exe')) -or (Test-Path -LiteralPath $uninstallKey)) { throw 'Uninstall left managed executable/identity' }
}
Install $Installer 'fresh-install.log'
Assert-Installed 'fresh'
Uninstall
Install $OldInstaller 'old-install.log'
if (-not (Test-Path -LiteralPath (Join-Path $root 'GpuRoute.exe'))) { throw 'Actual old packaged installation missing' }
$sentinel = Join-Path $root 'user-owned-preserve.txt'
'Disposable test sentinel, not a packaged application file' | Set-Content -LiteralPath $sentinel
$sentinelHash = (Get-FileHash -LiteralPath $sentinel -Algorithm SHA256).Hash
$oldFiles = @(Get-ChildItem -LiteralPath $root -File -Recurse | ForEach-Object { $_.FullName.Substring($root.Length + 1) })
Install $Installer 'upgrade-install.log'
Assert-Installed 'upgrade'
Assert-CandidateHash $sentinel $sentinelHash
Uninstall
Assert-CandidateHash $sentinel $sentinelHash
$residual = @(Get-ChildItem -LiteralPath $root -Recurse -File | ForEach-Object { $_.FullName.Substring($root.Length + 1) })
[PSCustomObject]@{ status='PASS_LOCAL_VM_LIFECYCLE_ONLY'; old_packaged_files=$oldFiles; residual_files=$residual; appid=$id; fresh=$true; actual_old_upgrade=$true; uninstall=$true; user_sentinel_preserved=$true; scope='No live app action/routing invoked. Configuration migration and GPU routing need separate authorized VM/hardware checks. Review residual file list; do not delete unknown files.' } | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $Output 'lifecycle.json') -Encoding UTF8
