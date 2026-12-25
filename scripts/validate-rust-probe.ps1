param(
    [string]$Exe = "$PSScriptRoot\..\target\release\GpuRoute.exe",
    [string]$Output = "$PSScriptRoot\..\artifacts\phase0",
    [int]$Samples = 10
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path -LiteralPath $Exe).Path
New-Item -ItemType Directory -Force -Path $Output | Out-Null
$Output = (Resolve-Path -LiteralPath $Output).Path
$bytes = (Get-Item -LiteralPath $Exe).Length
if ($bytes -gt 15MB) { throw "EXE size gate failed: $bytes bytes" }
$records = @()
foreach ($backend in @('hardware', 'software')) {
    for ($i = 0; $i -lt $Samples; $i++) {
        $runDir = Join-Path $Output "$backend-$i"
        if (Test-Path -LiteralPath $runDir) { throw "Evidence directory already exists: $runDir" }
        $arguments = @('--probe-output', "`"$runDir`"")
        if ($backend -eq 'software') { $arguments += '--software' }
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $process = Start-Process -FilePath $Exe -ArgumentList $arguments -PassThru
        if (-not $process.WaitForExit(40000)) {
            Stop-Process -Id $process.Id -Force
            throw "Probe did not terminate within 40 seconds: $backend $i"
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
$report = [PSCustomObject]@{
    exe_bytes = $bytes
    sha256 = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
    os = (Get-CimInstance Win32_OperatingSystem | Select-Object Caption, Version, OSArchitecture)
    cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name)
    samples = $records
    scope = 'Rendering technical gate only. CPU UI submission timings are not input-to-present latency. No production settings or registry preferences accessed.'
}
$report | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $Output 'summary.json') -Encoding UTF8
$report | ConvertTo-Json -Depth 8
