. "$PSScriptRoot\candidate-common.ps1"

function Expand-InnoLiteral([string]$Value) {
    # Narrow, non-installing constants contract: escaped literal braces only.
    # Reject dynamic constants instead of pretending to resolve host state.
    $result=''
    for ($i=0;$i -lt $Value.Length;$i++) {
        if ($Value[$i] -eq '{') {
            if ($i+1 -ge $Value.Length -or $Value[$i+1] -ne '{') { throw 'Dynamic/unescaped Inno constant outside literal identity contract' }
            $i++
        }
        $result += $Value[$i]
    }
    $result
}
function Get-LegacyInstallerIdentity([string]$Declaration) {
    # Inno escapes only the opening brace: '{{' -> '{'. A closing brace
    # outside a constant is literal. Do not normalize the historical trailing }}.
    if ($Declaration -cne '{{8D6E4A21-3C9B-4E12-9A77-21D9C04E6B11}}') { throw 'Unexpected production AppId declaration' }
    Expand-InnoLiteral $Declaration
}
function Assert-RuntimeManifest($Files, $Expected) {
    $actual = @{}; $wanted = @{}
    foreach ($pair in @(@{items=@($Files);map=$actual}, @{items=@($Expected);map=$wanted})) {
        foreach ($file in $pair.items) {
            $path = [string]$file.path
            if (-not $path -or $path -match '(^[\\/]|[:]|(^|[\\/])\.\.?([\\/]|$)|[ .]([\\/]|$))') { throw "Unsafe manifest path: $path" }
            $path = $path.Replace('\','/')
            if ($pair.map.ContainsKey($path)) { throw "Duplicate runtime path: $path" }
            if ([string]$file.bytes -notmatch '^(0|[1-9][0-9]*)$' -or $file.bytes -gt 20MB -or $file.sha256 -notmatch '^[A-Fa-f0-9]{64}$') { throw 'Invalid runtime metadata' }
            $pair.map[$path] = $file
        }
    }
    if (-not $actual.Count -or $actual.Count -ne $wanted.Count) { throw 'Runtime file count mismatch' }
    foreach ($path in $wanted.Keys) {
        if (-not $actual.ContainsKey($path) -or $actual[$path].path.Replace('\','/') -cne $wanted[$path].path.Replace('\','/') -or $actual[$path].bytes -ne $wanted[$path].bytes -or $actual[$path].sha256 -ne $wanted[$path].sha256) { throw "Runtime content mismatch: $path" }
    }
}
function Get-RuntimeIdentity([string]$Directory) {
    $root = (Resolve-Path -LiteralPath $Directory).Path.TrimEnd('\')
    @(Get-ChildItem -LiteralPath $root -Recurse -Force -File | ForEach-Object {
        if ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Runtime links not allowed' }
        [PSCustomObject]@{path=$_.FullName.Substring($root.Length+1); bytes=$_.Length; sha256=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash}
    })
}
function Assert-CandidateZip([string]$Zip, $Files) {
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $Zip).Path)
    try {
        $seen=@{}; $records=@(); $total=0
        foreach ($entry in $archive.Entries) {
            $name=$entry.FullName.Replace('\','/')
            if ($seen.ContainsKey($name)) { throw 'Duplicate ZIP entry' }; $seen[$name]=$true
            if ($name -cnotmatch '^GpuRoute/' -or $name -match '[:]|(^|/)\.\.?(/|$)|[ .](/|$)|//' -or ($entry.ExternalAttributes -shr 16 -band 0xF000) -eq 0xA000) { throw 'Unsafe ZIP entry' }
            if ($name.EndsWith('/')) {
                if ($entry.Length -ne 0 -or ($name -ne 'GpuRoute/' -and -not @($Files | Where-Object { ('GpuRoute/'+$_.path.Replace('\','/')).StartsWith($name, [StringComparison]::Ordinal) }).Count)) { throw 'Extra ZIP directory' }
                continue
            }
            $total += $entry.Length
            if ($entry.Length -gt 20MB -or $total -gt 20MB -or $seen.Count -gt 1024) { throw 'ZIP size/count limit' }
            $stream=$entry.Open(); $sha=[Security.Cryptography.SHA256]::Create()
            try { $hash=[BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-','') } finally { $sha.Dispose(); $stream.Dispose() }
            $records += [PSCustomObject]@{path=$name.Substring(9);bytes=$entry.Length;sha256=$hash}
        }
        Assert-RuntimeManifest $records $Files
    } finally { $archive.Dispose() }
}
function Get-CandidateCompilerHash { 'F02FA0E5F237B47D7ED1EDAE9B991866EC94FE02AF61EB6A73E94F92FE8E0604' }
function Get-CandidateInstallerScript { (Resolve-Path -LiteralPath "$PSScriptRoot\..\installer\GpuRoute.iss").Path }
function Get-CandidateInstallerArguments([string]$PackageDirectory, [string]$Version = '1.1.3') {
    if ($Version -notin @('1.1.0','1.1.1','1.1.3')) { throw 'Unreviewed installer version' }
    $root=(Resolve-Path -LiteralPath $PackageDirectory).Path
    $runtime=Join-Path $root 'GpuRoute'
    $script=Get-CandidateInstallerScript
    @("/DRuntimeSource=`"$runtime`"", "/O`"$root`"", "/DAppVersion=$Version", "/DOutputBaseFilename=GpuRoute-v$Version-Setup", "`"$script`"")
}
function Assert-InstallerCompile([string]$PackageDirectory, $Manifest, $Tools) {
    $version=[string]$Manifest.version
    if ($version -notin @('1.1.0','1.1.1','1.1.3')) { throw 'Unreviewed package version' }
    $record=Get-Content -LiteralPath (Join-Path $PackageDirectory 'installer-compile.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    Assert-CandidateHash (Join-Path $PackageDirectory 'manifest.json') $record.runtime_manifest_sha256
    Assert-RuntimeManifest $record.runtime_files $Manifest.runtime_files
    Assert-CandidateHash (Join-Path $PackageDirectory "GpuRoute-v$version-Setup.exe") $record.installer_sha256
    $expectedArgs=(Get-CandidateInstallerArguments $PackageDirectory $version) -join ' '
    $expectedCompiler=Get-CandidateCompilerHash
    if ($record.schema_version -ne 1 -or $record.exit_code -ne 0 -or $record.staged_exe_sha256 -ne $Manifest.sha256 -or $record.invocation -cne $expectedArgs) { throw 'Installer compile identity/invocation mismatch' }
    if ($record.compiler_sha256 -cne $expectedCompiler -or $Tools.inno.compiler_sha256 -cne $expectedCompiler -or $Tools.inno.sha256 -cne 'A549929319F9120716677C685535CA4671E4B937B5FDC87E2585F32D8EB30E8C') { throw 'Installer compiler provenance mismatch' }
    Assert-CandidateHash (Get-CandidateInstallerScript) $record.script_sha256
    if ((Get-Item -LiteralPath (Join-Path $PackageDirectory "GpuRoute-v$version-Setup.exe")).Length -ne $record.installer_bytes) { throw 'Installer size mismatch' }
    $record
}
function Assert-PackageIdentity([string]$PackageDirectory, $Ui, $Tools) {
    $manifest=Get-Content -LiteralPath (Join-Path $PackageDirectory 'manifest.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $version=[string]$manifest.version
    if ($version -notin @('1.1.0','1.1.1','1.1.3')) { throw 'Unreviewed package version' }
    if ($Ui.sha256 -ne $manifest.sha256 -or $Ui.runtime_bytes -ne $manifest.runtime_bytes) { throw 'UI/package build mismatch' }
    Assert-RuntimeManifest $Ui.runtime_files $manifest.runtime_files
    Assert-RuntimeManifest (Get-RuntimeIdentity (Join-Path $PackageDirectory 'GpuRoute')) $manifest.runtime_files
    $sum=($manifest.runtime_files | Measure-Object bytes -Sum).Sum
    if ($sum -ne $manifest.runtime_bytes -or $sum -gt 20MB) { throw 'Runtime sum mismatch' }
    Assert-CandidateHash (Join-Path $PackageDirectory 'GpuRoute\GpuRoute.exe') $Ui.sha256
    Assert-CandidateHash (Join-Path $PackageDirectory "GpuRoute-v$version-win64.exe") $Ui.sha256
    Assert-CandidateZip (Join-Path $PackageDirectory "GpuRoute-v$version-win64-portable.zip") $manifest.runtime_files
    $null=Assert-InstallerCompile $PackageDirectory $manifest $Tools
    $manifest
}
