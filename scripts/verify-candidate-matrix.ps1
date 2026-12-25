param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$ExpectedHash,
    [Parameter(Mandatory)][string]$Output,
    [switch]$IncludeReadOnly
)
. "$PSScriptRoot\candidate-common.ps1"
Assert-CandidateHash $Exe $ExpectedHash
$Exe = (Resolve-Path -LiteralPath $Exe).Path
if (Test-Path -LiteralPath $Output) { throw 'Matrix evidence already exists' }
New-Item -ItemType Directory -Path $Output | Out-Null
$Output = (Resolve-Path -LiteralPath $Output).Path
$records = @()
foreach ($backend in @('hardware','software')) {
    foreach ($count in @(100,1000,10000)) {
        $directory = Join-Path $Output "$backend-$count"
        $args = @('--smoke-output', "`"$directory`"", '--demo', "$count", '--malformed')
        if ($backend -eq 'software') { $args += '--software' }
        Wait-CandidateProcess (Start-Process -FilePath $Exe -ArgumentList $args -PassThru)
        $result = Read-CandidateSmoke $directory $count $backend
        $records += [PSCustomObject]@{ backend=$backend; requested_rows=$count; result=$result; sha256=$ExpectedHash }
    }
}
$readonly = $null
if ($IncludeReadOnly) {
    $directory = Join-Path $Output 'native-readonly-settings'
    Wait-CandidateProcess (Start-Process -FilePath $Exe -ArgumentList @('--read-only','--readonly-output', "`"$directory`"", '--screenshot-settings') -PassThru)
    $readonly = Get-Content -LiteralPath (Join-Path $directory 'smoke.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($readonly.version -ne '1.1.0' -or $readonly.mode -ne 'ReadOnly' -or $readonly.scenario -ne 'READ_ONLY_CHECK' -or
        -not $readonly.scenario_passed -or -not $readonly.screenshot_saved -or $readonly.error -or
        $readonly.device_type -eq 'Cpu' -or -not $readonly.font) { throw 'Native read-only settings check failed' }
    Add-Type -AssemblyName System.Drawing
    $image = [Drawing.Image]::FromFile((Join-Path $directory 'application.bmp'))
    try { $image.Save((Join-Path $directory 'application.png'), [Drawing.Imaging.ImageFormat]::Png) } finally { $image.Dispose() }
}
Assert-CandidateHash $Exe $ExpectedHash
[PSCustomObject]@{ schema_version=1; sha256=$ExpectedHash; demo_runs=$records; readonly=$readonly; scope='Actual staged EXE/windows, mock controller actions for each demo size. Explicit optional native read-only scan/settings, no config/preference writes or real app actions. 5000-row ten-sample/idle measurements are a separate verifier. These are not input-to-present or full manual function acceptance.' } | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath (Join-Path $Output 'matrix.json') -Encoding UTF8
Write-Output 'PASS extended demo matrix and requested read-only check'
