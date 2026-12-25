param([Parameter(Mandatory)][string]$Output)
. "$PSScriptRoot\candidate-common.ps1"
if (Test-Path -LiteralPath $Output) { throw 'Tool output already exists' }
New-Item -ItemType Directory -Path $Output | Out-Null
$Output = (Resolve-Path -LiteralPath $Output).Path
$innoUrl = 'https://github.com/jrsoftware/issrc/releases/download/is-6_7_4/innosetup-6.7.4.exe'
$innoHash = 'A549929319F9120716677C685535CA4671E4B937B5FDC87E2585F32D8EB30E8C'
$setup = Join-Path $Output 'innosetup-6.7.4.exe'
Invoke-WebRequest $innoUrl -UseBasicParsing -OutFile $setup -TimeoutSec 60
Assert-CandidateHash $setup $innoHash
$signature = Get-AuthenticodeSignature -LiteralPath $setup
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'Pyrsys B.V.') { throw 'Inno Setup publisher validation failed' }
$compiler = Join-Path $Output 'inno-portable'
# Upstream isportable.iss: no uninstall identity, previous directory, associations or icons.
# setup.iss suppresses postinstall launch under silent mode. Never run the product installer here.
Wait-CandidateProcess (Start-Process -FilePath $setup -ArgumentList @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', '/CURRENTUSER', '/PORTABLE=1', '/NOICONS', '/TASKS=', "/DIR=`"$compiler`"", "/LOG=`"$Output\portable-extraction.log`"") -PassThru) 60000
$iscc = Join-Path $compiler 'ISCC.exe'
if (-not (Test-Path -LiteralPath $iscc)) { throw 'Portable compiler missing' }
if (Test-Path -LiteralPath (Join-Path $compiler 'unins000.exe')) { throw 'Compiler extraction was not portable' }
$lintUrl = 'https://github.com/rhysd/actionlint/releases/download/v1.7.12/actionlint_1.7.12_windows_amd64.zip'
$lintHash = '6E7241B51E6817EA6A047693D8E6FED13B31819C9A0DD6C5A726E1592D22F6E9'
$zip = Join-Path $Output 'actionlint.zip'
Invoke-WebRequest $lintUrl -UseBasicParsing -OutFile $zip -TimeoutSec 60
Assert-CandidateHash $zip $lintHash
Expand-Archive -LiteralPath $zip -DestinationPath (Join-Path $Output 'actionlint')
[PSCustomObject]@{
    inno = @{ url = $innoUrl; sha256 = $innoHash; publisher = $signature.SignerCertificate.Subject; certificate = $signature.SignerCertificate.Thumbprint; compiler_sha256 = (Get-FileHash -LiteralPath $iscc -Algorithm SHA256).Hash }
    actionlint = @{ url = $lintUrl; sha256 = $lintHash }
    semantics = @('https://github.com/jrsoftware/issrc/blob/is-6_7_4/isportable.iss', 'https://github.com/jrsoftware/issrc/blob/is-6_7_4/setup.iss', 'https://jrsoftware.org/inno-setup/downloads/verify')
} | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $Output 'provenance.json') -Encoding UTF8
Write-Output "Portable tools ready: $Output"
