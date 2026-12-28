Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Wait-CandidateProcess($Process, [int]$TimeoutMs = 40000) {
    try {
        # Keep the owned process handle before waiting. Windows PowerShell's
        # Start-Process redirection path can otherwise lose ExitCode on exit.
        $null = $Process.Handle
        if (-not $Process.WaitForExit($TimeoutMs)) { throw "Process deadline exceeded: PID=$($Process.Id)" }
        if ($Process.ExitCode -ne 0) { throw "Process failed: PID=$($Process.Id), exit=$($Process.ExitCode)" }
    } finally {
        if (-not $Process.HasExited) {
            Stop-Process -Id $Process.Id -Force
            if (-not $Process.WaitForExit(5000)) { throw "Owned child did not terminate after deadline: PID=$($Process.Id)" }
        }
        $Process.Dispose()
    }
}

function Assert-CandidateHash([string]$Exe, [string]$ExpectedHash) {
    if ($ExpectedHash -notmatch '^[A-Fa-f0-9]{64}$') { throw 'Expected SHA256 must be explicit' }
    if ((Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash -ne $ExpectedHash) { throw 'Candidate hash mismatch' }
}

function Read-CandidateSmoke([string]$Directory, [int]$Rows, [string]$Backend, [string]$Version = '1.1.0') {
    if (Test-Path -LiteralPath (Join-Path $Directory 'error.txt')) { throw 'Panic diagnostic present' }
    $result = Get-Content -LiteralPath (Join-Path $Directory 'smoke.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($result.version -ne $Version -or $result.mode -ne 'Preview' -or $result.scenario -ne 'MOCK_CONTROLLER' -or
        -not $result.scenario_passed -or -not $result.screenshot_saved -or $result.rows -ne $Rows -or
        $result.error -or -not $result.font -or -not $result.adapter -or $result.frames -lt 2) { throw 'Incomplete or incorrect smoke state' }
    if (($Backend -eq 'software') -ne ($result.device_type -eq 'Cpu')) { throw 'Incorrect actual renderer' }
    if ($Backend -eq 'software' -and $result.adapter -notmatch 'Microsoft Basic Render Driver') { throw 'Expected Windows WARP adapter' }
    Add-Type -AssemblyName System.Drawing
    $image = [Drawing.Image]::FromFile((Join-Path $Directory 'application.bmp'))
    try {
        $minimumWidth = if ($Version -in @('1.1.1','1.1.3')) { 360 } else { 600 }
        if ($image.Width -lt $minimumWidth -or $image.Height -lt 400) { throw 'Screenshot is undersized' }
        $image.Save((Join-Path $Directory 'application.png'), [Drawing.Imaging.ImageFormat]::Png)
    } finally { $image.Dispose() }
    return $result
}

function Get-CandidateDistribution([double[]]$Values) {
    if ($Values.Count -eq 0) { throw 'Empty distribution' }
    $sorted = @($Values | Sort-Object)
    $n = $sorted.Count
    $median = $sorted[[int][Math]::Floor($n / 2)]
    if ($n % 2 -eq 0) { $median = ($sorted[$n / 2 - 1] + $sorted[$n / 2]) / 2 }
    [PSCustomObject]@{ n = $n; min = $sorted[0]; median = $median; p95 = $sorted[[int][Math]::Ceiling(0.95 * $n) - 1]; max = $sorted[-1] }
}
