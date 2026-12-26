param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$ExpectedHash,
    [Parameter(Mandatory)][string]$RuntimeDirectory,
    [Parameter(Mandatory)][string]$Output,
    [ValidateRange(10, 100)][int]$Samples = 10,
    [ValidateSet('1.1.0','1.1.1')][string]$Version = '1.1.0'
)
. "$PSScriptRoot\candidate-common.ps1"
$Exe = (Resolve-Path -LiteralPath $Exe).Path
# Hold a read-only sharing lock for the entire run: no writer/delete/rename can
# replace the staged executable between hash verification and CreateProcess.
$exeLock = [IO.File]::Open($Exe, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
try {
$runtime = (Resolve-Path -LiteralPath $RuntimeDirectory).Path.TrimEnd('\')
if (-not $Exe.StartsWith($runtime + '\', [StringComparison]::OrdinalIgnoreCase)) { throw 'EXE must be inside complete runtime' }
Assert-CandidateHash $Exe $ExpectedHash
if (Test-Path -LiteralPath $Output) { throw 'Evidence directory already exists' }
$files = @(Get-ChildItem -LiteralPath $runtime -File -Recurse -Force | ForEach-Object {
    [PSCustomObject]@{ path = $_.FullName.Substring($runtime.Length + 1); bytes = $_.Length; sha256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash }
})
if ($files.path -match '\.(pdb|rlib|rmeta|obj)$') { throw 'Build artifact in runtime' }
$total = ($files | Measure-Object bytes -Sum).Sum
if ((Get-Item -LiteralPath $Exe).Length -gt 15MB -or $total -gt 20MB) { throw 'Distribution size gate failed' }
New-Item -ItemType Directory -Path $Output | Out-Null
$Output = (Resolve-Path -LiteralPath $Output).Path
$records = @()
$idle = @()
$failed = @()
foreach ($backend in @('hardware', 'software')) {
    for ($i = 0; $i -lt $Samples; $i++) {
        Assert-CandidateHash $Exe $ExpectedHash
        $directory = Join-Path $Output "$backend-$i"
        $language = 'zh_CN'; $theme = 'dark'
        if ($i % 2) { $language = 'en_US'; $theme = 'light' }
        $arguments = @('--smoke-output', "`"$directory`"", '--demo', '5000', '--malformed', '--language', $language, '--theme', $theme)
        if ($backend -eq 'software') { $arguments += '--software' }
        $clock = [Diagnostics.Stopwatch]::StartNew()
        Wait-CandidateProcess (Start-Process -FilePath $Exe -ArgumentList $arguments -PassThru)
        $clock.Stop()
        $result = Read-CandidateSmoke $directory 5000 $backend $Version
        $records += [PSCustomObject]@{ backend = $backend; sample = $i; language = $language; theme = $theme; sha256 = $ExpectedHash; process_to_clean_exit_ms = $clock.Elapsed.TotalMilliseconds; result = $result }
    }
    $directory = Join-Path $Output "$backend-idle"
    $arguments = @('--smoke-output', "`"$directory`"", '--hold-ms', '30000', '--demo', '5000', '--malformed')
    if ($backend -eq 'software') { $arguments += '--software' }
    $p = Start-Process -FilePath $Exe -ArgumentList $arguments -PassThru
    try {
        # Fixed bounded settling/observation windows; no discarded memory outliers.
        Start-Sleep -Seconds 5
        $p.Refresh()
        if ($p.HasExited) { throw 'Exited before idle observation' }
        $state = Read-CandidateSmoke $directory 5000 $backend $Version
        if ($p.Path -ne $Exe) { throw 'Wrong observed executable' }
        $before = $p.TotalProcessorTime.TotalMilliseconds
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $memory = @(for ($i = 0; $i -lt 10; $i++) {
            Start-Sleep -Seconds 1
            $p.Refresh()
            if ($p.HasExited) { throw 'Exited during observation' }
            [PSCustomObject]@{ private_bytes = $p.PrivateMemorySize64; working_set_bytes = $p.WorkingSet64 }
        })
        $clock.Stop()
        $cpu = 100 * ($p.TotalProcessorTime.TotalMilliseconds - $before) / $clock.Elapsed.TotalMilliseconds
        $modules = @($p.Modules | ForEach-Object {
            $origin = 'external-review-required'
            $path = $_.FileName
            if ($_.FileName.StartsWith($runtime + '\', [StringComparison]::OrdinalIgnoreCase)) { $origin = 'bundled-runtime' }
            elseif ($_.FileName.StartsWith($env:WINDIR + '\', [StringComparison]::OrdinalIgnoreCase)) { $origin = 'Windows-or-driver-store' }
            if ($origin -eq 'bundled-runtime') { $path = '<same-package-runtime>\' + $_.ModuleName }
            elseif ($origin -eq 'Windows-or-driver-store') { $path = '<Windows-or-driver-store>\' + $_.ModuleName }
            else { $path = '<external-review-required>\' + $_.ModuleName }
            [PSCustomObject]@{ name = $_.ModuleName; path = $path; origin = $origin }
        })
        $gpu = @(); $gpuError = $null
        try {
            $gpu = @((Get-Counter -Counter '\GPU Process Memory(*)\Dedicated Usage', '\GPU Process Memory(*)\Shared Usage', '\GPU Process Memory(*)\Total Committed' -MaxSamples 1 -ErrorAction Stop).CounterSamples |
                Where-Object { $_.InstanceName -like "pid_$($p.Id)_*" } |
                ForEach-Object { [PSCustomObject]@{ instance = $_.InstanceName; path = $_.Path; bytes = $_.CookedValue; status = $_.Status } })
            if (-not $gpu.Count -or @($gpu | Where-Object status -ne 0).Count) { throw 'No valid PID-correlated GPU memory counter samples' }
        } catch { $gpuError = $_.Exception.Message }
        $max = ($memory | Measure-Object private_bytes -Maximum).Maximum
        if ($max -ge 150MB) { $failed += "$backend private commit >=150MiB" }
        if ($cpu / [Environment]::ProcessorCount -ge 1) { $failed += "$backend idle total-machine CPU >=1%" }
        if (-not $p.CloseMainWindow()) { throw 'Close request failed' }
        $closing = $p
        $p = $null
        Wait-CandidateProcess $closing 10000
        $idle += [PSCustomObject]@{ backend = $backend; sha256 = $ExpectedHash; path = $Exe; adapter = $state.adapter; device_type = $state.device_type; samples = $memory; private_max_bytes = $max; cpu_percent_one_core = $cpu; cpu_percent_total_machine = $cpu / [Environment]::ProcessorCount; observation_ms = $clock.Elapsed.TotalMilliseconds; modules = $modules; gpu_memory_counters = $gpu; gpu_memory_error = $gpuError; clean_exit = $true }
    } finally {
        # Wait-CandidateProcess owns disposal after normal close; deadline paths still terminate only this child.
        if ($p -and -not $p.HasExited) {
            Stop-Process -Id $p.Id -Force
            if (-not $p.WaitForExit(5000)) { throw 'Owned idle child did not terminate after failure' }
            $p.Dispose()
        }
    }
}
$distributions = @()
foreach ($backend in @('hardware', 'software')) {
    $runs = @($records | Where-Object backend -eq $backend)
    if ($runs.Count -ne $Samples) { throw 'Incomplete sample count' }
    foreach ($metric in @('first_ui_cpu_ms', 'first_list_from_ready_cpu_ms', 'scan_commit_ms', 'search_controller_ms', 'search_through_next_ui_cpu_ms')) {
        $values = @($runs | ForEach-Object { if ($null -eq $_.result.$metric) { throw "Missing metric $metric" }; $_.result.$metric })
        $distributions += [PSCustomObject]@{ backend = $backend; metric = $metric; distribution = (Get-CandidateDistribution $values) }
    }
    $distributions += [PSCustomObject]@{ backend = $backend; metric = 'process_to_clean_exit_ms'; distribution = (Get-CandidateDistribution @($runs.process_to_clean_exit_ms)) }
}
Assert-CandidateHash $Exe $ExpectedHash
foreach ($file in $files) { Assert-CandidateHash (Join-Path $runtime $file.path) $file.sha256 }
$report = [PSCustomObject]@{
    sha256 = $ExpectedHash; exe_bytes = (Get-Item -LiteralPath $Exe).Length; runtime_files = $files; runtime_bytes = $total
    os = (Get-CimInstance Win32_OperatingSystem -OperationTimeoutSec 10 | Select-Object Caption, Version, OSArchitecture)
    cpu = (Get-CimInstance Win32_Processor -OperationTimeoutSec 10 | Select-Object -First 1 -ExpandProperty Name)
    logical_processors = [Environment]::ProcessorCount; measured_utc = [DateTime]::UtcNow.ToString('o')
    samples_per_backend = $Samples; samples = $records; distributions = $distributions; idle = $idle; failed_local_gates = $failed
    scope = 'Exact staged build, warm caches, real windows in mock-only mode. First sample is first observed, NOT a cold-boot measurement. CPU submission/controller times are NOT first-interactive or input-to-present. GPU memory counters are single PID-correlated WDDM observations, not peaks; errors mean NOT MEASURED, not zero. Module paths include OS/driver dependencies; clean-machine prerequisites remain UNAVAILABLE. No production configuration, routing writes or app actions.'
}
$report | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath (Join-Path $Output 'summary.json') -Encoding UTF8
if ($failed.Count) { throw ($failed -join '; ') }
Write-Output "PASS local exact-build UI/idle checks: $ExpectedHash"
} finally { $exeLock.Dispose() }
