param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$ExpectedHash,
    [Parameter(Mandatory)][string]$NativeAdapterId,
    [Parameter(Mandatory)][string]$Output
)
. "$PSScriptRoot\candidate-common.ps1"
Assert-CandidateHash $Exe $ExpectedHash
$Exe=(Resolve-Path -LiteralPath $Exe).Path
if ($NativeAdapterId -notmatch '^[0-9A-F]{4}&[0-9A-F]{4}&[0-9A-F]{8}$') { throw 'Actual native full adapter ID required' }
if (Test-Path -LiteralPath $Output) { throw 'Renderer restart output already exists' }
New-Item -ItemType Directory -Path $Output | Out-Null
$Output=(Resolve-Path -LiteralPath $Output).Path

function Start-IsolatedPreview([string]$Directory,[switch]$Software) {
    $previous=@{}
    $argsList=@('--preview','--demo','100','--malformed')
    if ($Software) { $argsList += '--software' }
    try {
        foreach ($key in 'GPUROUTE_CONFIG_DIR','TEMP','TMP') {
            $previous[$key]=[Environment]::GetEnvironmentVariable($key,'Process')
            [Environment]::SetEnvironmentVariable($key,$Directory,'Process')
        }
        Start-Process -FilePath $Exe -ArgumentList $argsList -PassThru
    } finally {
        foreach ($key in $previous.Keys) { [Environment]::SetEnvironmentVariable($key,$previous[$key],'Process') }
    }
}
function New-PreviewConfig([string]$Role,[string]$Id) {
    $directory=Join-Path $Output $Role
    New-Item -ItemType Directory -Path $directory | Out-Null
    $settings=Join-Path $directory 'settings.json'
    $json=@{schema_version=1;render_gpu=$Id;hardware_accel=$true;language='en_US';test_isolated=$true}|ConvertTo-Json
    [IO.File]::WriteAllText($settings,$json,(New-Object Text.UTF8Encoding $false))
    [PSCustomObject]@{directory=$directory;settings=$settings;hash=(Get-FileHash -LiteralPath $settings -Algorithm SHA256).Hash}
}
function Stop-OwnedPreview($Process) {
    if ($Process) {
        if (-not $Process.HasExited) { Stop-Process -Id $Process.Id -Force; $null=$Process.WaitForExit(5000) }
        $Process.Dispose()
    }
}
function Assert-PreviewWindow($Config,[switch]$Software) {
    $p=Start-IsolatedPreview $Config.directory -Software:$Software
    try {
        $null=$p.Handle
        $clock=[Diagnostics.Stopwatch]::StartNew()
        do {
            Start-Sleep -Milliseconds 150
            $p.Refresh()
            if ($p.HasExited) { throw 'Isolated preview exited during startup' }
        } while ($p.MainWindowHandle -eq [IntPtr]::Zero -and $clock.ElapsedMilliseconds -lt 15000)
        if ($p.MainWindowHandle -eq [IntPtr]::Zero -or $p.Path -ne $Exe) { throw 'Verified preview window never arrived' }
        Start-Sleep -Seconds 3
        $p.Refresh()
        if ($p.HasExited) { throw 'Isolated preview exited before close was requested' }
        foreach ($attempt in 1..4) {
            $p.Refresh()
            if ($p.HasExited) { break }
            if (-not $p.CloseMainWindow()) { throw 'Owned preview window could not close' }
            if ($p.WaitForExit(3000)) { break }
        }
        $owned=$p; $p=$null
        Wait-CandidateProcess $owned 10000
        Assert-CandidateHash $Config.settings $Config.hash
    } finally { Stop-OwnedPreview $p }
}

$supported=New-PreviewConfig 'supported' $NativeAdapterId
1..2 | ForEach-Object { Assert-PreviewWindow $supported; Write-Output "PASS isolated exact-ID run $_" }
$missing=New-PreviewConfig 'missing' 'FFFF&FFFF&FFFFFFFF'
$p=Start-IsolatedPreview $missing.directory
try {
    $null=$p.Handle
    if (-not $p.WaitForExit(15000) -or $p.ExitCode -ne 1) { throw 'Missing exact renderer did not fail closed' }
} finally { Stop-OwnedPreview $p }
$errorFile=Join-Path $missing.directory 'opencode\gpuroute-preview\startup-error.txt'
$diagnostic=Get-Content -Raw -LiteralPath $errorFile
if ($diagnostic -notmatch 'FFFF&FFFF&FFFFFFFF' -or $diagnostic -notmatch 'No fallback was made.+--software') { throw 'Missing renderer did not explain the explicit recovery path' }
Assert-CandidateHash $missing.settings $missing.hash
Assert-PreviewWindow $missing -Software
Assert-CandidateHash $Exe $ExpectedHash
[PSCustomObject]@{sha256=$ExpectedHash;supported_clean_starts=2;missing_renderer_exit=1;explicit_software_recovery=$true;isolated_settings_unchanged=$true;scope='Mock preview only. Own-window close only. Not multi-GPU, renderer device-loss or presentation-timing evidence.'}|ConvertTo-Json | Set-Content -LiteralPath (Join-Path $Output 'restart.json') -Encoding UTF8
Write-Output 'PASS two exact-ID starts, unavailable-ID refusal, and explicit temporary WARP recovery'
