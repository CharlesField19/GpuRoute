param(
    [string]$Exe = "$PSScriptRoot\..\target\release\GpuRoute.exe",
    [string]$Output = "$PSScriptRoot\..\artifacts\idle.json",
    [switch]$Software
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path -LiteralPath $Exe).Path
$arguments = @()
if ($Software) { $arguments += '--software' }
if ($arguments.Count) { $process = Start-Process -FilePath $Exe -ArgumentList $arguments -PassThru }
else { $process = Start-Process -FilePath $Exe -PassThru }
try {
    # Fixed observation windows, not polling for a background tool command.
    Start-Sleep -Seconds 5
    $process.Refresh()
    if ($process.HasExited) { throw 'GUI exited before measurement' }
    $before = $process.TotalProcessorTime.TotalMilliseconds
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $samples = @()
    for ($i = 0; $i -lt 10; $i++) {
        Start-Sleep -Seconds 1
        $process.Refresh()
        $samples += [PSCustomObject]@{ private_bytes = $process.PrivateMemorySize64; working_set_bytes = $process.WorkingSet64 }
    }
    $clock.Stop()
    $cpuMs = $process.TotalProcessorTime.TotalMilliseconds - $before
    $modules = @($process.Modules | ForEach-Object { [PSCustomObject]@{ name = $_.ModuleName; path = $_.FileName } })
    $report = [PSCustomObject]@{
        software = [bool]$Software
        idle_cpu_percent_total_machine = 100 * $cpuMs / $clock.Elapsed.TotalMilliseconds / [Environment]::ProcessorCount
        idle_cpu_percent_one_core = 100 * $cpuMs / $clock.Elapsed.TotalMilliseconds
        observation_ms = $clock.Elapsed.TotalMilliseconds
        samples = $samples; modules = $modules
        note = 'Preview technical probe; GPU memory is not included in private bytes. First-frame CPU timing is not time to first input.'
    }
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Output) | Out-Null
    $report | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $Output -Encoding UTF8
    $report | Select-Object software, idle_cpu_percent_total_machine, idle_cpu_percent_one_core, observation_ms
    foreach ($property in @('private_bytes', 'working_set_bytes')) {
        $stats = $samples | Measure-Object -Property $property -Average -Maximum
        Write-Output "$property average=$($stats.Average) max=$($stats.Maximum)"
    }
} finally {
    $process.Refresh()
    if (-not $process.HasExited) {
        $null = $process.CloseMainWindow()
        if (-not $process.WaitForExit(10000)) { Stop-Process -Id $process.Id -Force; throw 'GUI failed to close within ten seconds' }
    }
}
