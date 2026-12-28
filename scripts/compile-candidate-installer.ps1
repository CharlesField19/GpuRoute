param(
    [Parameter(Mandatory)][string]$Compiler,
    [Parameter(Mandatory)][string]$ExpectedCompilerHash,
    [Parameter(Mandatory)][string]$PackageDirectory
)
. "$PSScriptRoot\candidate-identity.ps1"
if ($ExpectedCompilerHash -cne (Get-CandidateCompilerHash)) { throw 'Compiler hash must match the retained release compiler pin' }
Assert-CandidateHash $Compiler $ExpectedCompilerHash
$PackageDirectory=(Resolve-Path -LiteralPath $PackageDirectory).Path
$runtime=Join-Path $PackageDirectory 'GpuRoute'
$manifestPath=Join-Path $PackageDirectory 'manifest.json'
$manifestHash=(Get-FileHash -LiteralPath $manifestPath -Algorithm SHA256).Hash
$manifest=Get-Content -LiteralPath $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
Assert-RuntimeManifest (Get-RuntimeIdentity $runtime) $manifest.runtime_files
$version=[string]$manifest.version
if ($version -notin @('1.1.0','1.1.1','1.1.3')) { throw 'Unreviewed package version' }
$exeInfo=(Get-Item -LiteralPath (Join-Path $runtime 'GpuRoute.exe')).VersionInfo
if ($exeInfo.ProductVersion -ne $version -or $exeInfo.FileVersion -ne "$version.0") { throw 'Installer/runtime version mismatch' }
$installer=Join-Path $PackageDirectory "GpuRoute-v$version-Setup.exe"
$recordPath=Join-Path $PackageDirectory 'installer-compile.json'
if ((Test-Path -LiteralPath $installer) -or (Test-Path -LiteralPath $recordPath)) { throw 'Installer/compile evidence already exists' }
$scriptPath=Get-CandidateInstallerScript
$scriptHash=(Get-FileHash -LiteralPath $scriptPath -Algorithm SHA256).Hash
$arguments=Get-CandidateInstallerArguments $PackageDirectory $version
$clock=[Diagnostics.Stopwatch]::StartNew()
Wait-CandidateProcess (Start-Process -FilePath $Compiler -ArgumentList $arguments -RedirectStandardOutput (Join-Path $PackageDirectory 'installer-stdout.log') -RedirectStandardError (Join-Path $PackageDirectory 'installer-stderr.log') -PassThru) 120000
$clock.Stop()
Assert-CandidateHash $Compiler $ExpectedCompilerHash
Assert-CandidateHash $manifestPath $manifestHash
Assert-CandidateHash $scriptPath $scriptHash
Assert-RuntimeManifest (Get-RuntimeIdentity $runtime) $manifest.runtime_files
$file=Get-Item -LiteralPath $installer
[PSCustomObject]@{schema_version=1; runtime_manifest_sha256=$manifestHash; runtime_files=$manifest.runtime_files; staged_exe_sha256=$manifest.sha256; compiler_sha256=$ExpectedCompilerHash; script_sha256=$scriptHash; invocation=($arguments -join ' '); exit_code=0; elapsed_ms=$clock.Elapsed.TotalMilliseconds; installer_sha256=(Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash; installer_bytes=$file.Length} | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $recordPath -Encoding UTF8
Write-Output 'Compiled only; exact-runtime installer evidence recorded. Installer NOT executed.'
