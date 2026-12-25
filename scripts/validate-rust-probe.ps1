param(
    [string]$Exe = "$PSScriptRoot\..\target\release\GpuRoute.exe",
    [string]$Output = "$PSScriptRoot\..\artifacts\phase0",
    [ValidateRange(10, 100)][int]$Samples = 10,
    # A runtime-only directory, not target/release (PDBs and build caches are not runtime files).
    [string]$RuntimeDirectory
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path -LiteralPath $Exe).Path
$bytes = (Get-Item -LiteralPath $Exe).Length
if ($bytes -gt 15MB) { throw "EXE size gate failed: $bytes bytes" }
$sourceHash = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
if (Test-Path -LiteralPath $Output) { throw "Evidence directory already exists: $Output" }
$files = @((Get-Item -LiteralPath $Exe))
if ($RuntimeDirectory) {
    $RuntimeDirectory = (Resolve-Path -LiteralPath $RuntimeDirectory).Path.TrimEnd('\')
    if (-not (Get-Item -LiteralPath $RuntimeDirectory).PSIsContainer) { throw 'RuntimeDirectory must be a directory' }
    if (-not $Exe.StartsWith($RuntimeDirectory + '\', [StringComparison]::OrdinalIgnoreCase)) { throw 'EXE must belong to the runtime set' }
    $files = @(Get-ChildItem -LiteralPath $RuntimeDirectory -File -Recurse -Force)
    foreach ($file in $files) {
        $relative = $file.FullName.Substring($RuntimeDirectory.Length + 1)
        if ($relative -match '(^|[\\/])(target|incremental|deps|build|\.fingerprint)([\\/]|$)|\.(pdb|rlib|rmeta|obj)$') {
            throw "Not a runtime-only package (debug/build artifact): $relative"
        }
    }
}
$totalBytes = ($files | Measure-Object -Property Length -Sum).Sum
if ($totalBytes -gt 20MB) { throw "Runtime size gate failed: $totalBytes bytes (limit 20 MiB)" }
New-Item -ItemType Directory -Path $Output | Out-Null
$Output = (Resolve-Path -LiteralPath $Output).Path
$stage = Join-Path $Output 'runtime'
New-Item -ItemType Directory -Path $stage | Out-Null
$inventory = @()
foreach ($file in $files) {
    $relative = $file.Name
    if ($RuntimeDirectory) { $relative = $file.FullName.Substring($RuntimeDirectory.Length + 1) }
    $destination = Join-Path $stage $relative
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $destination) | Out-Null
    Copy-Item -LiteralPath $file.FullName -Destination $destination
    $inventory += [PSCustomObject]@{ path = $relative; bytes = (Get-Item -LiteralPath $destination).Length; sha256 = (Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash }
    if ($file.FullName -eq $Exe) { $stagedExe = $destination }
}
if (-not $stagedExe -or (Get-FileHash -LiteralPath $stagedExe -Algorithm SHA256).Hash -ne $sourceHash) { throw 'Staged executable missing or changed' }
if (($inventory | Measure-Object -Property bytes -Sum).Sum -ne $totalBytes) { throw 'Runtime changed during staging' }
$manifest = [PSCustomObject]@{
    files = $inventory; total_bytes = $totalBytes; exe_source = $Exe; exe_staged = $stagedExe
    exclusions = 'Windows-installed system fonts, OS libraries and display drivers only; no bundled dependencies excluded. PDBs/build caches must not be in runtime input.'
    declaration = 'Caller supplies the complete runtime-only set; default probe requires only EXE. This manifest does not prove clean-machine compatibility.'
}
$manifest | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $Output 'runtime-manifest.json') -Encoding UTF8
$Exe = $stagedExe
$records = @()
foreach ($backend in @('hardware', 'software')) {
    for ($i = 0; $i -lt $Samples; $i++) {
        $runDir = Join-Path $Output "$backend-$i"
        if (Test-Path -LiteralPath $runDir) { throw "Evidence directory already exists: $runDir" }
        $arguments = @('--probe-output', "`"$runDir`"")
        if ($backend -eq 'software') { $arguments += '--software' }
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $process = Start-Process -FilePath $Exe -ArgumentList $arguments -PassThru
        try {
            if (-not $process.WaitForExit(40000)) { throw "Probe did not terminate within 40 seconds: $backend $i" }
        } finally {
            if (-not $process.HasExited) { Stop-Process -Id $process.Id -Force }
        }
        $clock.Stop()
        if ($process.ExitCode -ne 0) { throw "Probe failed: $backend $i exit $($process.ExitCode)" }
        $errorPath = Join-Path $runDir 'error.txt'
        if (Test-Path -LiteralPath $errorPath) { throw (Get-Content -LiteralPath $errorPath -Raw) }
        $probe = Get-Content -LiteralPath (Join-Path $runDir 'probe.json') -Raw -Encoding UTF8 | ConvertFrom-Json
        if ($probe.rows -ne 5000 -or -not $probe.worker_done -or -not $probe.font) { throw 'Incomplete probe' }
        if ($backend -eq 'software' -and $probe.device_type -ne 'Cpu') { throw 'Software mode selected a non-CPU adapter' }
        if ($backend -eq 'hardware' -and $probe.device_type -eq 'Cpu') { throw 'Hardware mode selected a CPU adapter' }
        if ($i -eq 0) {
            Add-Type -AssemblyName System.Drawing
            $image = [Drawing.Image]::FromFile((Join-Path $runDir 'chinese.bmp'))
            try { $image.Save((Join-Path $runDir 'chinese.png'), [Drawing.Imaging.ImageFormat]::Png) }
            finally { $image.Dispose() }
        }
        $records += [PSCustomObject]@{
            backend = $backend; sample = $i; first_ui_ms = $probe.first_ui_ms
            first_list_ui_ms = $probe.first_list_ui_ms; adapter = $probe.adapter
            device_type = $probe.device_type; total_probe_ms = $clock.Elapsed.TotalMilliseconds
        }
    }
}
foreach ($backend in @('hardware', 'software')) {
    if (@($records | Where-Object { $_.backend -eq $backend }).Count -ne $Samples) { throw "Incomplete sample count: $backend" }
}
if ((Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash -ne $sourceHash) { throw 'Executable changed during validation' }
$report = [PSCustomObject]@{
    exe_bytes = $bytes
    sha256 = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
    runtime = $manifest
    samples_per_backend = $Samples
    os = (Get-CimInstance Win32_OperatingSystem -OperationTimeoutSec 10 | Select-Object Caption, Version, OSArchitecture)
    cpu = (Get-CimInstance Win32_Processor -OperationTimeoutSec 10 | Select-Object -First 1 -ExpandProperty Name)
    samples = $records
    scope = 'Rendering technical gate only. CPU UI submission timings are not input-to-present latency. No production settings or registry preferences accessed.'
}
$report | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $Output 'summary.json') -Encoding UTF8
$report | ConvertTo-Json -Depth 8
