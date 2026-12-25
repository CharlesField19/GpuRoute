param(
    [string]$Exe = "$PSScriptRoot\..\target\release\GpuRoute.exe",
    [string]$Output = "$PSScriptRoot\..\artifacts\idle.json",
    [switch]$Software,
    # A validate-rust-probe summary from this exact executable build; not live adapter telemetry.
    [Parameter(Mandatory = $true)][string]$AdapterMetadata
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path -LiteralPath $Exe).Path
$Output = [IO.Path]::GetFullPath($Output)
if (Test-Path -LiteralPath $Output) { throw "Evidence file already exists: $Output" }
$exeHash = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
$AdapterMetadata = (Resolve-Path -LiteralPath $AdapterMetadata).Path
$metadataHash = (Get-FileHash -LiteralPath $AdapterMetadata -Algorithm SHA256).Hash
$metadata = Get-Content -LiteralPath $AdapterMetadata -Raw -Encoding UTF8 | ConvertFrom-Json
if ($metadata.sha256 -ne $exeHash) { throw 'Adapter metadata executable hash does not match this build' }
$backend = 'hardware'
if ($Software) { $backend = 'software' }
$identities = @($metadata.samples | Where-Object { $_.backend -eq $backend } | Select-Object adapter, device_type -Unique)
if ($identities.Count -ne 1 -or -not $identities[0].adapter -or -not $identities[0].device_type) { throw 'Missing or ambiguous adapter identity for requested backend' }
if (($Software -and $identities[0].device_type -ne 'Cpu') -or (-not $Software -and $identities[0].device_type -eq 'Cpu')) { throw 'Adapter metadata backend mismatch' }
$os = Get-CimInstance Win32_OperatingSystem -OperationTimeoutSec 10 | Select-Object Caption, Version, OSArchitecture
$cpu = Get-CimInstance Win32_Processor -OperationTimeoutSec 10 | Select-Object -First 1 -ExpandProperty Name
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
        if ($process.HasExited) { throw 'GUI exited during measurement' }
        $samples += [PSCustomObject]@{ private_bytes = $process.PrivateMemorySize64; working_set_bytes = $process.WorkingSet64 }
    }
    $clock.Stop()
    $cpuMs = $process.TotalProcessorTime.TotalMilliseconds - $before
    $modules = @($process.Modules | ForEach-Object { [PSCustomObject]@{ name = $_.ModuleName; path = $_.FileName } })
    $report = [PSCustomObject]@{
        exe_path = $Exe; actual_process_path = $process.Path; sha256 = $exeHash
        os = $os; cpu = $cpu; measured_at_utc = [DateTime]::UtcNow.ToString('o')
        adapter = $identities[0]
        adapter_evidence = [PSCustomObject]@{ path = $AdapterMetadata; sha256 = $metadataHash; correlation = 'Matching executable SHA256 and backend from prior native probe; not adapter telemetry from this idle process.' }
        software = [bool]$Software
        idle_cpu_percent_total_machine = 100 * $cpuMs / $clock.Elapsed.TotalMilliseconds / [Environment]::ProcessorCount
        idle_cpu_percent_one_core = 100 * $cpuMs / $clock.Elapsed.TotalMilliseconds
        observation_ms = $clock.Elapsed.TotalMilliseconds
        samples = $samples; modules = $modules
        note = 'PrivateMemorySize64 is private committed memory, never replaced with working set. GPU memory is not included and remains unmeasured. Adapter identity is prior same-build evidence, not live verification. First-frame CPU timing is not time to first input.'
    }
    if ((Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash -ne $exeHash) { throw 'Executable changed during measurement' }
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
