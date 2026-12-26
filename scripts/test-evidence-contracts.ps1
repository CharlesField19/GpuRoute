param([Parameter(Mandatory)][string]$Output)
. "$PSScriptRoot\candidate-identity.ps1"
if (Test-Path -LiteralPath $Output) { throw 'Evidence contracts output exists' }
New-Item -ItemType Directory -Path $Output | Out-Null
$Output=(Resolve-Path -LiteralPath $Output).Path
$checks=@()
function Fixture([string]$Name, [string]$Version = '1.1.0') {
    $root=Join-Path $Output $Name
    New-Item -ItemType Directory -Path "$root\GpuRoute" -Force | Out-Null
    'synthetic executable bytes, never executed' | Set-Content -LiteralPath "$root\GpuRoute\GpuRoute.exe"
    'synthetic full license fixture' | Set-Content -LiteralPath "$root\GpuRoute\LICENSE"
    Copy-Item -LiteralPath "$root\GpuRoute\GpuRoute.exe" -Destination "$root\GpuRoute-v$Version-win64.exe"
    Compress-Archive -LiteralPath "$root\GpuRoute" -DestinationPath "$root\GpuRoute-v$Version-win64-portable.zip"
    $files=Get-RuntimeIdentity "$root\GpuRoute"
    $hash=(Get-FileHash -LiteralPath "$root\GpuRoute\GpuRoute.exe" -Algorithm SHA256).Hash
    $manifest=[PSCustomObject]@{version=$Version;sha256=$hash;runtime_files=@($files);runtime_bytes=($files|Measure-Object bytes -Sum).Sum}
    $manifest|ConvertTo-Json -Depth 8|Set-Content -LiteralPath "$root\manifest.json" -Encoding UTF8
    'synthetic installer, never executed'|Set-Content -LiteralPath "$root\GpuRoute-v$Version-Setup.exe"
    $compile=@{schema_version=1;runtime_manifest_sha256=(Get-FileHash -LiteralPath "$root\manifest.json" -Algorithm SHA256).Hash;runtime_files=@($files);staged_exe_sha256=$hash;compiler_sha256=(Get-CandidateCompilerHash);script_sha256=(Get-FileHash -LiteralPath (Get-CandidateInstallerScript) -Algorithm SHA256).Hash;invocation=((Get-CandidateInstallerArguments $root $Version) -join ' ');exit_code=0;installer_sha256=(Get-FileHash -LiteralPath "$root\GpuRoute-v$Version-Setup.exe" -Algorithm SHA256).Hash;installer_bytes=(Get-Item -LiteralPath "$root\GpuRoute-v$Version-Setup.exe").Length}
    $compile|ConvertTo-Json -Depth 8|Set-Content -LiteralPath "$root\installer-compile.json" -Encoding UTF8
    [PSCustomObject]@{root=$root;ui=$manifest;tools=@{inno=@{compiler_sha256=(Get-CandidateCompilerHash);sha256='A549929319F9120716677C685535CA4671E4B937B5FDC87E2585F32D8EB30E8C'}};compile=(Get-Content -LiteralPath "$root\installer-compile.json" -Raw -Encoding UTF8 | ConvertFrom-Json)}
}
function Negative([string]$Name,[scriptblock]$Mutate) {
    $f=Fixture $Name; & $Mutate $f
    $rejected=$false
    try {$null=Assert-PackageIdentity $f.root $f.ui $f.tools} catch {$rejected=$true; $expectedError=$_.Exception.Message}
    if (-not $rejected) {throw "Mixed/unsafe evidence accepted: $Name"}
    # The public export path must fail before writing any report, too.
    $f.ui|Add-Member -NotePropertyName samples_per_backend -NotePropertyValue 10
    $f.ui|ConvertTo-Json -Depth 8|Set-Content -LiteralPath "$($f.root)\ui.json" -Encoding UTF8
    $report=Join-Path $f.root 'must-not-exist.json'
    $f.tools|ConvertTo-Json -Depth 4|Set-Content -LiteralPath "$($f.root)\tools.json" -Encoding UTF8
    try { & "$PSScriptRoot\export-acceptance-evidence.ps1" -UiSummary "$($f.root)\ui.json" -PackageDirectory $f.root -Contracts unused -ToolProvenance "$($f.root)\tools.json" -Output $report | Out-Null } catch { if ($_.Exception.Message -ne $expectedError) { throw } }
    if (Test-Path -LiteralPath $report) {throw "Fail-closed export wrote report: $Name"}
    $script:checks += $Name
}
function Edit-Zip($Fixture,[scriptblock]$Edit) {
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip=[IO.Compression.ZipFile]::Open("$($Fixture.root)\GpuRoute-v1.1.0-win64-portable.zip",[IO.Compression.ZipArchiveMode]::Update)
    try {& $Edit $zip} finally {$zip.Dispose()}
}
$positive=Fixture 'positive'; $null=Assert-PackageIdentity $positive.root $positive.ui $positive.tools
$positiveNew=Fixture 'positive-1.1.1' '1.1.1'; $null=Assert-PackageIdentity $positiveNew.root $positiveNew.ui $positiveNew.tools
$raw=Get-Content -LiteralPath "$PSScriptRoot\..\installer\GpuRoute.iss" -Raw
$declaration=[regex]::Match($raw,'(?m)^AppId=(.+)\r?$').Groups[1].Value.TrimEnd("`r")
$effective=Get-LegacyInstallerIdentity $declaration
if ((Expand-InnoLiteral '{{literal}}') -cne '{literal}}' -or (Expand-InnoLiteral '{{literal}') -cne '{literal}') {throw 'Inno opening-only escaping contract failed'}
if ($effective -cne '{8D6E4A21-3C9B-4E12-9A77-21D9C04E6B11}}' -or ($effective+'_is1') -cne '{8D6E4A21-3C9B-4E12-9A77-21D9C04E6B11}}_is1') {throw 'Effective legacy Inno identity mismatch'}
$reject=$false;try {Get-LegacyInstallerIdentity '{{8D6E4A21-3C9B-4E12-9A77-21D9C04E6B11}'|Out-Null}catch {$reject=$true};if(-not $reject){throw 'Changed AppId accepted'}
Negative 'different-standalone' {param($f) 'other build'|Set-Content "$($f.root)\GpuRoute-v1.1.0-win64.exe"}
Negative 'different-ui-inventory' {param($f) $f.ui.runtime_files[0].sha256='0'*64}
Negative 'extra-stage-file' {param($f) 'extra'|Set-Content "$($f.root)\GpuRoute\extra.dll"}
Negative 'zip-extra-file' {param($f) Edit-Zip $f {param($z) $null=$z.CreateEntry('GpuRoute/extra.dll')}}
Negative 'zip-missing-file' {param($f) Edit-Zip $f {param($z) ($z.Entries | Where-Object { $_.FullName.Replace('\','/') -eq 'GpuRoute/LICENSE' }).Delete()}}
Negative 'zip-duplicate-file' {param($f) Edit-Zip $f {param($z) $null=$z.CreateEntry('GpuRoute/LICENSE')}}
Negative 'zip-traversal' {param($f) Edit-Zip $f {param($z) $null=$z.CreateEntry('GpuRoute/../escape')}}
Negative 'zip-absolute' {param($f) Edit-Zip $f {param($z) $null=$z.CreateEntry('/GpuRoute/escape')}}
Negative 'zip-altered-content-size' {param($f) Edit-Zip $f {param($z) ($z.Entries | Where-Object { $_.FullName.Replace('\','/') -eq 'GpuRoute/LICENSE' }).Delete(); $null=$z.CreateEntry('GpuRoute/LICENSE')}}
Negative 'zip-same-size-wrong-hash' {param($f) Edit-Zip $f {param($z) $entry=($z.Entries | Where-Object { $_.FullName.Replace('\','/') -eq 'GpuRoute/LICENSE' }); $length=$entry.Length; $entry.Delete();$entry=$z.CreateEntry('GpuRoute/LICENSE');$s=$entry.Open();try{$s.Write((New-Object byte[] $length),0,$length)}finally{$s.Dispose()}}}
Negative 'stale-installer' {param($f) 'stale build installer'|Set-Content "$($f.root)\GpuRoute-v1.1.0-Setup.exe"}
Negative 'incorrect-installer-record-hash' {param($f) $f.compile.installer_sha256='0'*64; $f.compile|ConvertTo-Json -Depth 8|Set-Content "$($f.root)\installer-compile.json"}
Negative 'missing-compile-record' {param($f) Move-Item "$($f.root)\installer-compile.json" "$($f.root)\saved-compile.json"}
Negative 'stale-manifest-hash' {param($f) $f.compile.runtime_manifest_sha256='0'*64; $f.compile|ConvertTo-Json -Depth 8|Set-Content "$($f.root)\installer-compile.json"}
Negative 'stale-compile-runtime' {param($f) $f.compile.runtime_files[0].sha256='0'*64; $f.compile|ConvertTo-Json -Depth 8|Set-Content "$($f.root)\installer-compile.json"}
Negative 'failed-compiler-result' {param($f) $f.compile.exit_code=7; $f.compile|ConvertTo-Json -Depth 8|Set-Content "$($f.root)\installer-compile.json"}
Negative 'stale-compile-exe' {param($f) $f.compile.staged_exe_sha256='0'*64; $f.compile|ConvertTo-Json -Depth 8|Set-Content "$($f.root)\installer-compile.json"}
Negative 'bad-compiler-invocation' {param($f) $f.compile.invocation='ISCC other.iss'; $f.compile|ConvertTo-Json -Depth 8|Set-Content "$($f.root)\installer-compile.json"}
Negative 'invocation-mixed-runtime-directory' {param($f) $f.compile.invocation=$f.compile.invocation.Replace("$($f.root)\GpuRoute",'C:\other\GpuRoute'); $f.compile|ConvertTo-Json -Depth 8|Set-Content "$($f.root)\installer-compile.json"}
Negative 'both-invocation-roots-swapped' {param($f) $f.compile.invocation=$f.compile.invocation.Replace($f.root,$positive.root); $f.compile|ConvertTo-Json -Depth 8|Set-Content "$($f.root)\installer-compile.json"}
Negative 'invocation-script-path-swapped' {param($f) $f.compile.invocation=$f.compile.invocation.Replace((Get-CandidateInstallerScript),'C:\other\installer\GpuRoute.iss'); $f.compile|ConvertTo-Json -Depth 8|Set-Content "$($f.root)\installer-compile.json"}
Negative 'script-hash-swapped' {param($f) $f.compile.script_sha256='B'*64; $f.compile|ConvertTo-Json -Depth 8|Set-Content "$($f.root)\installer-compile.json"}
Negative 'supplied-compiler-provenance-swapped' {param($f) $f.tools.inno.compiler_sha256='A'*64}
Negative 'compiler-and-provenance-swapped-together' {param($f) $f.tools.inno.compiler_sha256='A'*64; $f.compile.compiler_sha256=$f.tools.inno.compiler_sha256; $f.compile|ConvertTo-Json -Depth 8|Set-Content "$($f.root)\installer-compile.json"}
[PSCustomObject]@{status='PASS_SYNTHETIC_ONLY';negative_cases=$checks;positive='Complete runtime/ZIP/standalone/installer correlation';effective_appid=$effective;uninstall_key=($effective+'_is1');scope='No product install or synthetic acceptance claim'}|ConvertTo-Json -Depth 6|Set-Content -LiteralPath "$Output\contracts.json" -Encoding UTF8
Write-Output "PASS same-build/effective-AppId contracts: $($checks.Count) negatives"
