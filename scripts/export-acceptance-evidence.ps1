param(
    [Parameter(Mandatory)][string]$UiSummary,
    [Parameter(Mandatory)][string]$PackageDirectory,
    [Parameter(Mandatory)][string]$Contracts,
    [Parameter(Mandatory)][string]$ToolProvenance,
    [Parameter(Mandatory)][string]$Output
)
. "$PSScriptRoot\candidate-common.ps1"
. "$PSScriptRoot\candidate-identity.ps1"
if (Test-Path -LiteralPath $Output) { throw 'Evidence output already exists' }
$ui = Get-Content -LiteralPath $UiSummary -Raw -Encoding UTF8 | ConvertFrom-Json
$tools = Get-Content -LiteralPath $ToolProvenance -Raw -Encoding UTF8 | ConvertFrom-Json
$manifest = Assert-PackageIdentity $PackageDirectory $ui $tools
if ($ui.sha256 -ne $manifest.sha256 -or $ui.runtime_bytes -ne $manifest.runtime_bytes -or $ui.samples_per_backend -lt 10) { throw 'Evidence identity/count mismatch' }
foreach ($backend in @('hardware','software')) {
    $samples=@($ui.samples | Where-Object backend -eq $backend)
    $idle=@($ui.idle | Where-Object backend -eq $backend)
    if ($samples.Count -ne $ui.samples_per_backend -or @($samples.sample | Sort-Object -Unique).Count -ne $samples.Count -or $idle.Count -ne 1) { throw 'Incomplete/duplicate UI samples or idle records' }
    foreach ($record in @($samples)+@($idle)) { if ($record.sha256 -ne $ui.sha256) { throw 'Mixed-build UI sample/idle record' } }
}
$exe = Join-Path $PackageDirectory 'GpuRoute\GpuRoute.exe'
Assert-CandidateHash $exe $ui.sha256
$pe = & "$PSScriptRoot\verify-pe-resources.ps1" -Exe $exe
$idle = @(foreach ($record in $ui.idle) {
    $gpu = @(foreach ($group in ($record.gpu_memory_counters | Group-Object { ($_.path -split '\\')[-1] })) {
        [PSCustomObject]@{ counter=$group.Name; bytes_sum_across_pid_adapter_instances=($group.Group | Measure-Object bytes -Sum).Sum; instances=@($group.Group | Select-Object instance,bytes,status) }
    })
    [PSCustomObject]@{
        backend=$record.backend; sha256=$record.sha256; adapter=$record.adapter; device_type=$record.device_type
        private_max_bytes=$record.private_max_bytes; private_mean_bytes=($record.samples | Measure-Object private_bytes -Average).Average
        working_set_max_bytes=($record.samples | Measure-Object working_set_bytes -Maximum).Maximum
        samples=$record.samples; observation_ms=$record.observation_ms
        cpu_percent_total_machine=$record.cpu_percent_total_machine; cpu_percent_one_core=$record.cpu_percent_one_core
        clean_exit=$record.clean_exit; modules=@($record.modules | Select-Object name,origin)
        gpu_memory=$gpu; gpu_memory_error=$record.gpu_memory_error
    }
})
$artifacts = @(foreach ($name in @('GpuRoute-v1.1.0-win64.exe','GpuRoute-v1.1.0-win64-portable.zip','GpuRoute-v1.1.0-Setup.exe')) {
    $file = Get-Item -LiteralPath (Join-Path $PackageDirectory $name)
    [PSCustomObject]@{name=$name;bytes=$file.Length;sha256=(Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash}
})
$contract = Get-Content -LiteralPath $Contracts -Raw -Encoding UTF8 | ConvertFrom-Json
$compile = Assert-InstallerCompile $PackageDirectory $manifest $tools
$invocation = $compile.invocation -replace '/DRuntimeSource="[^"]+"','/DRuntimeSource="<same-package-runtime>"' -replace '/O"[^"]+"','/O"<same-package-output>"' -replace '"[^"]*GpuRoute\.iss"','"installer/GpuRoute.iss"'
if ($invocation -match '[A-Za-z]:[\\/]|\\\\') { throw 'Unsanitized compiler invocation; no evidence written' }
$compile = $compile | Select-Object runtime_manifest_sha256,staged_exe_sha256,compiler_sha256,script_sha256,exit_code,elapsed_ms,installer_sha256,installer_bytes
$compile | Add-Member -NotePropertyName invocation -NotePropertyValue $invocation
$report = [PSCustomObject]@{
    schema_version=2; release_status='BLOCKED_NOT_ACCEPTED'; source_base='b4f2a13 plus scoped re-review fixes'
    installer_compile=$compile
    sha256=$ui.sha256; artifacts=$artifacts; pe=$pe; runtime_bytes=$ui.runtime_bytes; runtime_files=$ui.runtime_files
    os=$ui.os; cpu=$ui.cpu; logical_processors=$ui.logical_processors; measured_utc=$ui.measured_utc
    samples_per_backend=$ui.samples_per_backend
    sample_results=@($ui.samples | ForEach-Object { [PSCustomObject]@{backend=$_.backend;sample=$_.sample;language=$_.language;theme=$_.theme;process_to_clean_exit_ms=$_.process_to_clean_exit_ms;result=$_.result} })
    distributions=$ui.distributions; idle=$idle; failed_local_gates=$ui.failed_local_gates; contracts=$contract; tools=$tools
    external_gates=@(
        @{gate='Windows10 and clean Windows10/11 prerequisites';status='UNAVAILABLE_NOT_PASSED'},
        @{gate='Real fresh/actual-v1.0.3-upgrade/uninstall and residual policy';status='UNAVAILABLE_NOT_PASSED'},
        @{gate='Multiple physical GPU routing and authorized live actions';status='UNAVAILABLE_NOT_PASSED'},
        @{gate='First interactive and actual input-to-present latency';status='NOT_MEASURED'},
        @{gate='Cold boot/cache startup distribution';status='NOT_MEASURED'},
        @{gate='Native high-DPI/UI-scale boundary and manual scroll/input matrix';status='UNAVAILABLE_NOT_PASSED'},
        @{gate='Actual driver/render-init failure on an unsupported system';status='UNAVAILABLE_NOT_PASSED'},
        @{gate='Independent scoped re-review';status='PENDING_CONTROLLER'}
    )
    scope='Whitelisted sanitized engineering evidence, not release approval. No machine/user paths or hostnames. Warm-cache CPU callback/controller markers are not first-interactive/input-to-present. WDDM PID-correlated values are separate overlapping counters at one instant, not peak or additive process memory. Runtime sum includes every bundled file and all embedded code/notices; clean/transitive prerequisites still need external validation. Exact renderer restart and explicit WARP recovery proof is in scoped re-review report; physical adapter topology was not exported.'
}
$report | ConvertTo-Json -Depth 16 | Set-Content -LiteralPath $Output -Encoding UTF8
Write-Output 'Exported sanitized evidence; release remains BLOCKED'
