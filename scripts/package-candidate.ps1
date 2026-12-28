param(
    [string]$Exe = "$PSScriptRoot\..\target\release\GpuRoute.exe",
    [Parameter(Mandatory)][string]$Output,
    [string]$Version = '1.1.3',
    [ValidateSet('hardware','software')][string]$SmokeBackend = 'hardware'
)
. "$PSScriptRoot\candidate-common.ps1"
. "$PSScriptRoot\candidate-identity.ps1"
if ($Version -notin @('1.1.0','1.1.1','1.1.3')) { throw 'Candidate metadata must be reviewed for a new version' }
$Exe = (Resolve-Path -LiteralPath $Exe).Path
$pe = & "$PSScriptRoot\verify-pe-resources.ps1" -Exe $Exe -Version $Version
if (@($pe.direct_import_dlls | Where-Object { $_ -match '^(VCRUNTIME|MSVCP)\d+.*\.dll$' }).Count) { throw 'Candidate directly depends on an unbundled VC runtime; static CRT build required' }
$info = (Get-Item -LiteralPath $Exe).VersionInfo
if ($info.FileVersion -ne "$Version.0" -or $info.ProductVersion -ne $Version -or $info.ProductName -ne 'GpuRoute') { throw 'PE version identity mismatch' }
Add-Type -AssemblyName System.Drawing
$icon = [Drawing.Icon]::ExtractAssociatedIcon($Exe)
if (-not $icon) { throw 'Missing executable icon' }
$icon.Dispose()
if (Test-Path -LiteralPath $Output) { throw 'Package output already exists' }
New-Item -ItemType Directory -Path "$Output\GpuRoute" -Force | Out-Null
$Output = (Resolve-Path -LiteralPath $Output).Path
$runtime = Join-Path $Output 'GpuRoute'
$hash = (Get-FileHash -LiteralPath $Exe -Algorithm SHA256).Hash
Copy-Item -LiteralPath $Exe -Destination (Join-Path $runtime 'GpuRoute.exe')
Copy-Item -LiteralPath "$PSScriptRoot\..\LICENSE" -Destination $runtime
Copy-Item -LiteralPath "$PSScriptRoot\..\docs\candidate-README.txt" -Destination (Join-Path $runtime 'README.txt')
Copy-Item -LiteralPath "$PSScriptRoot\..\scripts\GpuRoute-live.cmd" -Destination $runtime
Copy-Item -LiteralPath "$PSScriptRoot\..\assets\third-party\NOTICES.txt" -Destination (Join-Path $runtime 'NOTICES.txt')
& "$PSScriptRoot\collect-third-party.ps1" -Output (Join-Path $Output 'notices-source')
# The complete readable texts are already in NOTICES.txt and embedded in the EXE.
# Do not distribute a third duplicate of every text; retain inventories/provenance.
New-Item -ItemType Directory -Path (Join-Path $runtime 'THIRD-PARTY-NOTICES') | Out-Null
foreach ($name in @('inventory.json', 'upstream-sources.json')) {
    Copy-Item -LiteralPath (Join-Path $Output "notices-source\$name") -Destination (Join-Path $runtime 'THIRD-PARTY-NOTICES')
}
$indexPath = Join-Path $runtime 'THIRD-PARTY-NOTICES\inventory.json'
$index = Get-Content -LiteralPath $indexPath -Raw -Encoding UTF8 | ConvertFrom-Json
$index | Add-Member -NotePropertyName runtime_notice_location -NotePropertyValue '../NOTICES.txt'
$index | Add-Member -NotePropertyName notice_path_scope -NotePropertyValue 'Per-crate notice paths identify the collection inputs, not additional distribution files. All complete texts are concatenated into NOTICES.txt and embedded in the EXE. Runtime-manifest paths are authoritative for bundled bytes.'
$index | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $indexPath -Encoding UTF8
Copy-Item -LiteralPath "$PSScriptRoot\..\assets\third-party\runtime-sources.json" -Destination (Join-Path $runtime 'THIRD-PARTY-NOTICES')
$export = Join-Path $Output 'exported-notices.txt'
Wait-CandidateProcess (Start-Process -FilePath (Join-Path $runtime 'GpuRoute.exe') -ArgumentList @('--export-notices', "`"$export`"") -PassThru)
Assert-CandidateHash $export (Get-FileHash -LiteralPath (Join-Path $runtime 'NOTICES.txt') -Algorithm SHA256).Hash
$files = @(Get-ChildItem -LiteralPath $runtime -File -Recurse | ForEach-Object { [PSCustomObject]@{ path = $_.FullName.Substring($runtime.Length + 1); bytes = $_.Length; sha256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash } })
$total = ($files | Measure-Object bytes -Sum).Sum
if ((Get-Item -LiteralPath $Exe).Length -gt 15MB -or $total -gt 20MB) { throw 'EXE/runtime size gate failed' }
Copy-Item -LiteralPath $Exe -Destination (Join-Path $Output "GpuRoute-v$Version-win64.exe")
# Registry archives commonly preserve epoch timestamps; ZIP requires 1980 or later.
# Normalize only our new staging copies, never the Cargo cache or user's source files.
Get-ChildItem -LiteralPath $runtime -Recurse -File | ForEach-Object { $_.LastWriteTimeUtc = [DateTime]'2000-01-01T00:00:00Z' }
Compress-Archive -LiteralPath $runtime -DestinationPath (Join-Path $Output "GpuRoute-v$Version-win64-portable.zip") -CompressionLevel Optimal
Assert-CandidateZip (Join-Path $Output "GpuRoute-v$Version-win64-portable.zip") $files
$extracted = Join-Path $Output 'zip-check'
Expand-Archive -LiteralPath (Join-Path $Output "GpuRoute-v$Version-win64-portable.zip") -DestinationPath $extracted
$extractedRuntime = Join-Path $extracted 'GpuRoute'
foreach ($file in $files) { Assert-CandidateHash (Join-Path $extractedRuntime $file.path) $file.sha256 }
Assert-RuntimeManifest (Get-RuntimeIdentity $extractedRuntime) $files
foreach ($entry in @(@{ name = 'staged'; exe = (Join-Path $runtime 'GpuRoute.exe') }, @{ name = 'zip-extracted'; exe = (Join-Path $extractedRuntime 'GpuRoute.exe') })) {
    Assert-CandidateHash $entry.exe $hash
    $directory = Join-Path $Output "$($entry.name)-smoke"
    $smokeArgs = @('--smoke-output', "`"$directory`"", '--demo', '100', '--malformed')
    if ($SmokeBackend -eq 'software') { $smokeArgs += '--software' }
    Wait-CandidateProcess (Start-Process -FilePath $entry.exe -ArgumentList $smokeArgs -PassThru)
    $null = Read-CandidateSmoke $directory 100 $SmokeBackend $Version
}
Assert-CandidateHash $Exe $hash
[PSCustomObject]@{ schema_version = 1; version = $Version; sha256 = $hash; runtime_bytes = $total; runtime_files = $files; scope = 'Candidate only, NOT accepted. Single EXE embeds notices and exports them with --export-notices NEW_FILE before UI initialization. ZIP/installer also contain readable notice files. Clean Windows prerequisites not proven.' } | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $Output 'manifest.json') -Encoding UTF8
Write-Output "Candidate packages and staged/ZIP smoke PASS: $hash; runtime=$total bytes"
